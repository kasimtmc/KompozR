package dev.kompozr.media.exoplayer

import android.os.Handler
import android.view.Surface
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.decoder.CryptoConfig
import androidx.media3.decoder.VideoDecoderOutputBuffer
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.RendererCapabilities
import androidx.media3.exoplayer.video.DecoderVideoRenderer
import androidx.media3.exoplayer.video.VideoDecoderOutputBufferRenderer
import androidx.media3.exoplayer.video.VideoRendererEventListener

/**
 * (stage 18) KompozR's own video decoders in ExoPlayer — AV1, VP9, VP8 and Theora, kompoz-media-engine's
 * `software_video` through [KompozVideoDecoder] — as a Media3 extension renderer: [KompozRenderersFactory] puts it
 * among the video renderers as the session's extension renderer mode says (OFF: not at all; ON: after MediaCodec's,
 * so that ExoPlayer's track selection gives it a track MediaCodec can't decode — no decoder of its codec, or none
 * of its profile or depth —; PREFER: before it). Media3's DecoderVideoRenderer times the frames (joining, dropping
 * late ones, the counts, the frame metadata listener the player's stats and displayed frame come from); each one it
 * renders goes straight to the native session's output ([KompozVideoDecoder.publish]): never to a Surface, so the
 * player's surfaces (KompozVideoBuffers, KompozVideoFrames, a native SurfaceView's) are left to MediaCodec's
 * renderer. (stage 18) With a native SurfaceView, the session shows these frames in a layer of its own in the view's
 * window (its colours and HDR10 metadata told to the compositor), taken away when this renderer is disabled.
 */
@OptIn(UnstableApi::class)
internal class KompozVideoRenderer(
    private val session: Long,
    allowedJoiningTimeMs: Long,
    eventHandler: Handler?,
    eventListener: VideoRendererEventListener?,
) : DecoderVideoRenderer(allowedJoiningTimeMs, eventHandler, eventListener, MAX_DROPPED_FRAMES_TO_NOTIFY) {
    private var decoder: KompozVideoDecoder? = null

    /** Where the rendered frames go: the native session's output (the renderer's "YUV" output). */
    private val publisher = VideoDecoderOutputBufferRenderer { buffer ->
        decoder?.publish(session, buffer, renderingUs)
        buffer.release()
    }

    /**
     * The media time of the frame being rendered, as [renderOutputBuffer] is told it (the buffers' times are the
     * renderer's, the stream's offset in them: a trillion microseconds on): what the session finds the frame's
     * HDR10+ by in the container where Media3's extractor handed none over with the sample (found by the buffer's
     * time, every frame had the clip's last one's).
     */
    private var renderingUs = 0L

    override fun renderOutputBuffer(
        outputBuffer: VideoDecoderOutputBuffer,
        presentationTimeUs: Long,
        outputFormat: Format,
    ) {
        renderingUs = presentationTimeUs
        super.renderOutputBuffer(outputBuffer, presentationTimeUs, outputFormat)
    }

    override fun getName(): String = NAME

    override fun supportsFormat(format: Format): Int {
        val mime = format.sampleMimeType
        return when {
            mime == null || !MimeTypes.isVideo(mime) -> RendererCapabilities.create(C.FORMAT_UNSUPPORTED_TYPE)
            !KompozVideoDecoder.decodes(mime) -> RendererCapabilities.create(C.FORMAT_UNSUPPORTED_SUBTYPE)
            format.cryptoType != C.CRYPTO_TYPE_NONE -> RendererCapabilities.create(C.FORMAT_UNSUPPORTED_DRM)
            else -> RendererCapabilities.create(
                C.FORMAT_HANDLED,
                RendererCapabilities.ADAPTIVE_SEAMLESS,
                RendererCapabilities.TUNNELING_NOT_SUPPORTED,
            )
        }
    }

    override fun createDecoder(format: Format, cryptoConfig: CryptoConfig?): KompozVideoDecoder =
        KompozVideoDecoder(format).also { decoder = it }

    override fun handleMessage(messageType: Int, message: Any?) {
        // (the player's surface is MediaCodec's renderer's: this one's frames go to the native session's output)
        if (messageType == Renderer.MSG_SET_VIDEO_OUTPUT) {
            setOutput(publisher)
            return
        }
        super.handleMessage(messageType, message)
    }

    override fun onEnabled(joining: Boolean, mayRenderStartOfStream: Boolean) {
        super.onEnabled(joining, mayRenderStartOfStream)
        setOutput(publisher)
    }

    override fun onDisabled() {
        super.onDisabled()
        decoder = null
        // (stage 18) its frames' layer off a native SurfaceView: MediaCodec's renderer draws there now
        KompozVideoDecoder.rendererOff(session)
    }

    /** Never called: the output is [publisher] alone. */
    override fun renderOutputBufferToSurface(outputBuffer: VideoDecoderOutputBuffer, surface: Surface) {
        outputBuffer.release()
    }

    override fun setDecoderOutputMode(outputMode: Int) {}

    companion object {
        const val NAME = "KompozVideoRenderer"
        private const val MAX_DROPPED_FRAMES_TO_NOTIFY = 50
    }
}
