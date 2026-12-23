package dev.kompozr.media.exoplayer

import android.graphics.ImageFormat
import android.hardware.HardwareBuffer
import android.media.Image
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface

/**
 * A session's video frames as the decoder's own buffers (stage 17 V7): ExoPlayer decodes into [surface], an
 * ImageReader's of the decoder's private format with GPU-sampled usage, and each image's [HardwareBuffer] goes to the
 * native session (`nativeHardwareFrame`) — imported where it is by KompozR's Vulkan renderer (an AHardwareBuffer
 * sampled through a YCbCr conversion), never drawn or copied here. The image stays open until the renderer is done
 * with its frame (the native side asks for it to be closed: [release]); the reader then gives its buffer back to the
 * decoder.
 *
 * Where the renderer can't import such a buffer (its driver), the native side says so ([fallBack] is called once,
 * on this thread): the session switches to [KompozVideoFrames] (frames drawn into memory).
 */
internal class KompozVideoBuffers(private val session: Long, private val fallBack: () -> Unit) {
    private val thread = HandlerThread("kompoz-video-buffers").apply { start() }
    private val handler = Handler(thread.looper)
    private val reader: ImageReader? = runCatching {
        // (the decoder sets the buffers' size itself: this one is only the queue's default)
        ImageReader.newInstance(16, 16, ImageFormat.PRIVATE, MAX_IMAGES, HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE)
    }.getOrNull()

    /** What ExoPlayer decodes into; null where the reader couldn't be made. */
    val surface: Surface? = reader?.surface

    /**
     * (stage 17 V9) The media time of the frames released lately, by the time each was released at (what its image's
     * timestamp is): the native side looks up each frame's HDR10+ by it.
     */
    private val times = java.util.concurrent.ConcurrentHashMap<Long, Long>()
    @Volatile private var lastPresentedUs = -1L

    /** ExoPlayer is releasing the frame of [presentationTimeUs] at [releaseTimeNs] (its playback thread). */
    fun noteRelease(releaseTimeNs: Long, presentationTimeUs: Long) {
        times[releaseTimeNs] = presentationTimeUs
        lastPresentedUs = presentationTimeUs
        if (times.size > 32) {
            times.keys.filter { it < releaseTimeNs - 2_000_000_000L }.forEach { times.remove(it) }
        }
    }

    /** The images the renderer holds, by id (closed as it lets go of them). */
    private val held = HashMap<Long, Image>()
    private var next = 1L

    @Volatile private var released = false
    private var fellBack = false

    init {
        reader?.setOnImageAvailableListener({ handOver(it) }, handler)
    }

    private fun handOver(r: ImageReader) {
        if (released || fellBack) return
        if (KompozMediaPlayer.importFailed()) {
            fellBack = true
            fallBack()
            return
        }
        // (none when every image is still the renderer's: the decoder waits, as a display would make it)
        val image = try {
            r.acquireLatestImage()
        } catch (_: IllegalStateException) {
            null
        } ?: return
        // The decoder's writes waited for (Android 13: a PRIVATE image's buffer may still be written as it is
        // acquired; its fence tells when it's done — a renderer sampling it sooner saw half a frame).
        if (Build.VERSION.SDK_INT >= 33) {
            try {
                image.fence.use { fence -> if (fence.isValid) fence.await(java.time.Duration.ofSeconds(1)) }
            } catch (_: java.io.IOException) {
            }
        }
        val buffer = image.hardwareBuffer
        if (buffer == null) {
            image.close()
            return
        }
        val id = synchronized(held) {
            val id = next++
            held[id] = image
            id
        }
        val crop = image.cropRect
        val presentationTimeUs = times.remove(image.timestamp) ?: lastPresentedUs
        KompozMediaPlayer.hardwareFrame(
            session, id, presentationTimeUs, buffer, buffer.width, buffer.height, crop.left, crop.top, crop.right,
            crop.bottom,
        )
        // (the Java wrapper only: the native side took a reference of its own)
        buffer.close()
    }

    /** The renderer is done with image [id] (any thread): it goes back to the reader. */
    fun releaseImage(id: Long) {
        val image = synchronized(held) { held.remove(id) }
        image?.close()
    }

    /** Everything let go (after the player stopped decoding into [surface]). */
    fun release() {
        released = true
        handler.post {
            synchronized(held) {
                held.values.forEach(Image::close)
                held.clear()
            }
            reader?.close()
            thread.quitSafely()
        }
    }

    private companion object {
        /** Images the decoder and the renderer share: a few in flight at the renderer, a few for the decoder. */
        const val MAX_IMAGES = 6
    }
}
