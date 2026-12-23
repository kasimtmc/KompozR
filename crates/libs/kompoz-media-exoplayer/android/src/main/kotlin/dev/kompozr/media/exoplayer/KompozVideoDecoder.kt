package dev.kompozr.media.exoplayer

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.util.UnstableApi
import androidx.media3.decoder.Decoder
import androidx.media3.decoder.DecoderException
import androidx.media3.decoder.DecoderInputBuffer
import androidx.media3.decoder.VideoDecoderOutputBuffer
import java.nio.ByteBuffer
import java.util.concurrent.Executor

/** (stage 18) Why [KompozVideoDecoder] couldn't be made. */
@OptIn(UnstableApi::class)
internal class KompozVideoDecoderException(message: String) : DecoderException(message)

/**
 * (stage 18) [KompozVideoRenderer]'s decoder: KompozR's own (kompoz-media-exoplayer's android/media3_video.rs, the
 * natives), decoding on a thread of its own. Media3's SimpleDecoder isn't used because it gives one output for each
 * input and none at the end of the stream, while AV1's and VP9's decoders hold frames back (frame threads, hidden
 * frames): here the samples queued are decoded in order, the frames they give wait natively, and each output buffer
 * the renderer asks for is the next of them (its `decoderPrivate` the native frame's id), the stream's end once every
 * frame of a drained decoder is out. A flush lets every waiting frame go and starts again from a key frame.
 */
@OptIn(UnstableApi::class)
internal class KompozVideoDecoder(format: Format) :
    Decoder<DecoderInputBuffer, VideoDecoderOutputBuffer, KompozVideoDecoderException> {
    private val lock = Object()
    private val handle: Long
    private val freeInputs = ArrayDeque<DecoderInputBuffer>()
    private val queuedInputs = ArrayDeque<DecoderInputBuffer>()
    private val freeOutputs = ArrayDeque<VideoDecoderOutputBuffer>()
    private var dequeuedInput: DecoderInputBuffer? = null

    /** Bumped by each flush: what the thread was decoding as it came is of before it. */
    private var generation = 0
    private var decoding = false

    /** The end of the stream was decoded (the decoder drained): once its frames are out, the end is handed over. */
    private var inputEnded = false
    private var endHandedOver = false
    private var released = false
    private var outputStartTimeUs = C.TIME_UNSET
    private var skipped = 0
    private var callback: Decoder.Callback? = null
    private var callbackExecutor: Executor? = null
    private val thread: Thread

    init {
        val mime = format.sampleMimeType ?: ""
        val config = format.initializationData.firstOrNull() ?: ByteArray(0)
        val color = format.colorInfo
        val numbers = intArrayOf(
            color?.colorSpace ?: Format.NO_VALUE,
            color?.colorRange ?: Format.NO_VALUE,
            color?.colorTransfer ?: Format.NO_VALUE,
            if (format.rotationDegrees == Format.NO_VALUE) 0 else format.rotationDegrees,
            if (format.pixelWidthHeightRatio > 0f) (format.pixelWidthHeightRatio * RATIO_SCALE).toInt() else RATIO_SCALE,
        )
        handle = nativeOpen(mime.toByteArray(), config, numbers, color?.hdrStaticInfo)
        if (handle == 0L) throw KompozVideoDecoderException("KompozR's video decoder can't decode $mime")
        repeat(INPUTS) { freeInputs.addLast(DecoderInputBuffer(DecoderInputBuffer.BUFFER_REPLACEMENT_MODE_DIRECT)) }
        repeat(OUTPUTS) { freeOutputs.addLast(VideoDecoderOutputBuffer(::releaseOutputBuffer)) }
        thread = Thread(::run, "kompoz-video-decoder").apply { start() }
    }

    override fun getName(): String = NAME

    override fun setOutputStartTimeUs(outputStartTimeUs: Long) {
        synchronized(lock) { this.outputStartTimeUs = outputStartTimeUs }
    }

    override fun setCallback(callback: Decoder.Callback, executor: Executor) {
        synchronized(lock) {
            this.callback = callback
            callbackExecutor = executor
        }
    }

    override fun dequeueInputBuffer(): DecoderInputBuffer? = synchronized(lock) {
        check(dequeuedInput == null)
        if (freeInputs.isEmpty()) return null
        freeInputs.removeFirst().also { dequeuedInput = it }
    }

    override fun queueInputBuffer(inputBuffer: DecoderInputBuffer) {
        synchronized(lock) {
            check(inputBuffer === dequeuedInput)
            dequeuedInput = null
            queuedInputs.addLast(inputBuffer)
            lock.notifyAll()
        }
    }

    override fun dequeueOutputBuffer(): VideoDecoderOutputBuffer? = synchronized(lock) {
        if (released) return null
        while (freeOutputs.isNotEmpty()) {
            val id = nativeNextFrame(handle)
            if (id == 0L) break
            // (the decoder may decode more now)
            lock.notifyAll()
            val timeUs = nativeFrameTime(handle, id)
            // (before where the renderer starts: decoded, not shown — SimpleDecoder's rule)
            if (outputStartTimeUs != C.TIME_UNSET && timeUs < outputStartTimeUs) {
                nativeDropFrame(handle, id)
                skipped++
                continue
            }
            val size = nativeFrameSize(handle, id)
            val buffer = freeOutputs.removeFirst()
            buffer.init(timeUs, C.VIDEO_OUTPUT_MODE_YUV, null)
            buffer.initForPrivateFrame((size ushr 32).toInt(), (size and 0xffffffffL).toInt())
            buffer.decoderPrivate = id
            buffer.skippedOutputBufferCount = skipped
            skipped = 0
            return buffer
        }
        if (inputEnded && !endHandedOver && !decoding && queuedInputs.isEmpty() && freeOutputs.isNotEmpty() &&
            nativePending(handle) == 0
        ) {
            endHandedOver = true
            val buffer = freeOutputs.removeFirst()
            buffer.addFlag(C.BUFFER_FLAG_END_OF_STREAM)
            return buffer
        }
        null
    }

    override fun flush() {
        synchronized(lock) {
            generation++
            dequeuedInput?.let { it.clear(); freeInputs.addLast(it) }
            dequeuedInput = null
            while (queuedInputs.isNotEmpty()) freeInputs.addLast(queuedInputs.removeFirst().apply { clear() })
            while (decoding) lock.wait()
            nativeReset(handle)
            inputEnded = false
            endHandedOver = false
            skipped = 0
        }
    }

    override fun release() {
        synchronized(lock) {
            released = true
            lock.notifyAll()
        }
        thread.join()
        nativeRelease(handle)
    }

    /**
     * The frame of [buffer], rendered: to session [session]'s output, at media time [mediaTimeUs] (the buffer's own
     * time is the renderer's, its stream offset in it).
     */
    fun publish(session: Long, buffer: VideoDecoderOutputBuffer, mediaTimeUs: Long) {
        synchronized(lock) {
            if (!released && buffer.decoderPrivate != 0L) {
                nativePublish(session, handle, buffer.decoderPrivate, mediaTimeUs)
            }
            buffer.decoderPrivate = 0L
        }
    }

    /** An output buffer given back (rendered, dropped, skipped or let go by a flush): its frame, if still there, too. */
    private fun releaseOutputBuffer(buffer: VideoDecoderOutputBuffer) {
        synchronized(lock) {
            if (!released && buffer.decoderPrivate != 0L) nativeDropFrame(handle, buffer.decoderPrivate)
            buffer.decoderPrivate = 0L
            buffer.clear()
            freeOutputs.addLast(buffer)
            lock.notifyAll()
        }
    }

    /** The decoding thread: the queued samples in order, never more than [PENDING] frames waiting. */
    private fun run() {
        while (true) {
            val input: DecoderInputBuffer
            val taken: Int
            synchronized(lock) {
                while (!released && (queuedInputs.isEmpty() || nativePending(handle) >= PENDING)) lock.wait()
                if (released) return
                input = queuedInputs.removeFirst()
                taken = generation
                decoding = true
            }
            val end = input.isEndOfStream
            if (end) {
                nativeDrain(handle)
            } else {
                val data = input.data
                // (Matroska's BlockAdditional beside a VP9 frame — WebM's HDR10+ — as Media3's extractor hands it over)
                val extra = input.supplementalData?.takeIf { input.hasSupplementalData() }?.let { s ->
                    ByteArray(s.remaining()).also { s.duplicate().get(it) }
                }
                if (data != null && data.isDirect) {
                    nativeDecode(handle, data, data.position(), data.remaining(), input.timeUs, extra)
                }
            }
            val told: Decoder.Callback?
            val executor: Executor?
            synchronized(lock) {
                decoding = false
                if (end && taken == generation) inputEnded = true
                input.clear()
                freeInputs.addLast(input)
                lock.notifyAll()
                told = callback
                executor = callbackExecutor
            }
            if (told != null && executor != null) {
                executor.execute {
                    told.onInputBufferAvailable()
                    told.onOutputBufferAvailable()
                }
            }
        }
    }

    companion object {
        const val NAME = "kompozr-software-video"
        private const val INPUTS = 8
        private const val OUTPUTS = 8
        private const val PENDING = 4
        private const val RATIO_SCALE = 1000

        /** Whether KompozR decodes video of [mime] (none: the app's library isn't loaded yet). */
        fun decodes(mime: String): Boolean = runCatching { nativeDecodes(mime.toByteArray()) }.getOrDefault(false)

        @JvmStatic private external fun nativeDecodes(mime: ByteArray): Boolean
        @JvmStatic private external fun nativeOpen(mime: ByteArray, config: ByteArray, numbers: IntArray, hdr: ByteArray?): Long
        @JvmStatic private external fun nativeDecode(
            handle: Long,
            data: ByteBuffer,
            offset: Int,
            size: Int,
            timeUs: Long,
            supplemental: ByteArray?,
        )
        @JvmStatic private external fun nativeDrain(handle: Long)
        @JvmStatic private external fun nativeReset(handle: Long)
        @JvmStatic private external fun nativePending(handle: Long): Int
        @JvmStatic private external fun nativeNextFrame(handle: Long): Long
        @JvmStatic private external fun nativeFrameTime(handle: Long, id: Long): Long
        @JvmStatic private external fun nativeFrameSize(handle: Long, id: Long): Long
        @JvmStatic private external fun nativeDropFrame(handle: Long, id: Long)
        @JvmStatic private external fun nativePublish(session: Long, handle: Long, id: Long, mediaTimeUs: Long)
        @JvmStatic private external fun nativeRelease(handle: Long)

        /** (stage 18) Session [session]'s renderer off: KompozR's layer in a native SurfaceView taken away. */
        fun rendererOff(session: Long) = runCatching { nativeRendererOff(session) }.getOrDefault(Unit)

        @JvmStatic private external fun nativeRendererOff(session: Long)
    }
}
