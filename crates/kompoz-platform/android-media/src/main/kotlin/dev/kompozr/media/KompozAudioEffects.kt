package dev.kompozr.media

import android.content.Context
import android.os.Handler
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.video.MediaCodecVideoRenderer
import androidx.media3.exoplayer.video.VideoRendererEventListener
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.MediaCodecAudioRenderer
import androidx.media3.exoplayer.audio.DefaultAudioSink
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * The media player's audio effects in ExoPlayer's audio chain (Nucleus's EffectsAudioProcessor): the loudness gain, the
 * equalizer's peaking filters and the output level, run by the native session — kompoz-media-engine's `audio`, the
 * same processing as every other platform's engine, so the level measured is the same everywhere. Each buffer is
 * copied into the processor's direct output buffer and processed there in place (16-bit or float PCM, interleaved).
 * The platform's own `Equalizer` would impose the device's bands, and its effects run past any measurement.
 *
 * Runs on ExoPlayer's playback thread; the parameters are set by the native session, from the main thread.
 */
@OptIn(UnstableApi::class)
internal class KompozAudioEffects(private val session: Long) : BaseAudioProcessor() {
    private var float = false

    override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        if (inputAudioFormat.encoding != C.ENCODING_PCM_16BIT && inputAudioFormat.encoding != C.ENCODING_PCM_FLOAT) {
            throw AudioProcessor.UnhandledAudioFormatException(inputAudioFormat)
        }
        float = inputAudioFormat.encoding == C.ENCODING_PCM_FLOAT
        KompozMediaPlayer.audioFormat(session, inputAudioFormat.channelCount, inputAudioFormat.sampleRate)
        return inputAudioFormat
    }

    // The buffer last handed out: ExoPlayer may give it back as the next input (C++ Kompoz saw it), and
    // replaceOutputBuffer would clear it under the samples (or `put` it into itself): then it is copied first.
    private var lastOutput: ByteBuffer? = null
    private var scratch: ByteBuffer = ByteBuffer.allocateDirect(0)

    override fun queueInput(inputBuffer: ByteBuffer) {
        val size = inputBuffer.remaining()
        if (size == 0) return
        val input = if (inputBuffer === lastOutput) {
            if (scratch.capacity() < size) scratch = ByteBuffer.allocateDirect(size)
            scratch.clear()
            scratch.put(inputBuffer)
            scratch.flip()
            scratch
        } else {
            inputBuffer
        }
        val out = replaceOutputBuffer(size).order(ByteOrder.nativeOrder())
        lastOutput = out
        out.put(input)
        out.flip()
        KompozMediaPlayer.processAudio(session, out, size / if (float) FLOAT_BYTES else SHORT_BYTES, float)
    }

    override fun onFlush() {
        KompozMediaPlayer.flushAudio(session)
    }

    private companion object {
        const val FLOAT_BYTES = 4
        const val SHORT_BYTES = 2
    }
}

/**
 * ExoPlayer's renderers with [effects] in their audio sink's chain (before its silence skipping and speed), and
 * (stage 18) KompozR's own decoders among the renderers as [softwareVideo] (the session's extension renderer mode)
 * says — its video decoders ([KompozVideoRenderer], session [session]'s) among the video renderers, its sound
 * decoders ([KompozAudioRenderer]) among the audio ones: Media3's EXTENSION_RENDERER_MODE_OFF (none), _ON (after
 * MediaCodec's: chosen for a track MediaCodec can't decode) or _PREFER (before it). Media3's own extension renderers (libvpx, dav1d, FFmpeg: not in
 * the app) are left as DefaultRenderersFactory's mode says, off.
 */
@OptIn(UnstableApi::class)
internal class KompozRenderersFactory(
    context: Context,
    private val effects: KompozAudioEffects,
    private val session: Long,
    private val softwareVideo: Int,
) : DefaultRenderersFactory(context) {
    override fun buildVideoRenderers(
        context: Context,
        extensionRendererMode: Int,
        mediaCodecSelector: MediaCodecSelector,
        enableDecoderFallback: Boolean,
        eventHandler: Handler,
        eventListener: VideoRendererEventListener,
        allowedVideoJoiningTimeMs: Long,
        out: ArrayList<Renderer>,
    ) {
        super.buildVideoRenderers(
            context,
            extensionRendererMode,
            mediaCodecSelector,
            enableDecoderFallback,
            eventHandler,
            eventListener,
            allowedVideoJoiningTimeMs,
            out,
        )
        if (softwareVideo == EXTENSION_RENDERER_MODE_OFF) return
        val ours = KompozVideoRenderer(session, allowedVideoJoiningTimeMs, eventHandler, eventListener)
        val mediaCodec = out.indexOfFirst { it is MediaCodecVideoRenderer }
        if (softwareVideo == EXTENSION_RENDERER_MODE_PREFER && mediaCodec >= 0) out.add(mediaCodec, ours) else out.add(ours)
    }

    override fun buildAudioRenderers(
        context: Context,
        extensionRendererMode: Int,
        mediaCodecSelector: MediaCodecSelector,
        enableDecoderFallback: Boolean,
        audioSink: AudioSink,
        eventHandler: Handler,
        eventListener: AudioRendererEventListener,
        out: ArrayList<Renderer>,
    ) {
        super.buildAudioRenderers(
            context,
            extensionRendererMode,
            mediaCodecSelector,
            enableDecoderFallback,
            audioSink,
            eventHandler,
            eventListener,
            out,
        )
        if (softwareVideo == EXTENSION_RENDERER_MODE_OFF) return
        val ours = KompozAudioRenderer(eventHandler, eventListener, audioSink)
        val mediaCodec = out.indexOfFirst { it is MediaCodecAudioRenderer }
        if (softwareVideo == EXTENSION_RENDERER_MODE_PREFER && mediaCodec >= 0) out.add(mediaCodec, ours) else out.add(ours)
    }

    override fun buildAudioSink(
        context: Context,
        enableFloatOutput: Boolean,
        enableAudioTrackPlaybackParams: Boolean,
    ): AudioSink =
        DefaultAudioSink.Builder(context)
            .setEnableFloatOutput(enableFloatOutput)
            .setEnableAudioTrackPlaybackParams(enableAudioTrackPlaybackParams)
            .setAudioProcessors(arrayOf(effects))
            .build()
}
