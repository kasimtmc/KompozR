package dev.kompozr.media.exoplayer

import android.os.Handler
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util
import androidx.media3.decoder.CryptoConfig
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DecoderAudioRenderer

/**
 * (stage 18) KompozR's own sound decoders in ExoPlayer — Opus, Vorbis, FLAC and MPEG audio (Layers I, II and III),
 * kompoz-media-engine's `SoundDecoder` through [KompozAudioDecoder] — as a Media3 extension renderer:
 * [KompozRenderersFactory] puts it among the audio renderers as the session's extension renderer mode says (OFF: not
 * at all; ON: after MediaCodec's, so that ExoPlayer's track selection gives it a track the device has no decoder of —
 * MPEG Layer I or II, Opus or FLAC on a device without them —; PREFER: before it). Media3's DecoderAudioRenderer
 * feeds its float PCM to the player's audio sink: the same sink as MediaCodec's renderer, so KompozR's effects,
 * the silence skipping and the speed apply alike.
 */
@OptIn(UnstableApi::class)
internal class KompozAudioRenderer(
    eventHandler: Handler?,
    eventListener: AudioRendererEventListener?,
    audioSink: AudioSink,
) : DecoderAudioRenderer<KompozAudioDecoder>(eventHandler, eventListener, audioSink) {
    override fun getName(): String = NAME

    override fun supportsFormatInternal(format: Format): Int {
        val mime = format.sampleMimeType
        val channels = if (format.channelCount > 0) format.channelCount else 2
        val rate = if (format.sampleRate > 0) format.sampleRate else DEFAULT_RATE
        return when {
            mime == null || !MimeTypes.isAudio(mime) || !KompozAudioDecoder.decodes(mime) -> C.FORMAT_UNSUPPORTED_TYPE
            format.cryptoType != C.CRYPTO_TYPE_NONE -> C.FORMAT_UNSUPPORTED_DRM
            !sinkSupportsFormat(Util.getPcmFormat(C.ENCODING_PCM_FLOAT, channels, rate)) -> C.FORMAT_UNSUPPORTED_SUBTYPE
            else -> C.FORMAT_HANDLED
        }
    }

    override fun createDecoder(format: Format, cryptoConfig: CryptoConfig?): KompozAudioDecoder =
        KompozAudioDecoder(format)

    override fun getOutputFormat(decoder: KompozAudioDecoder): Format =
        Util.getPcmFormat(C.ENCODING_PCM_FLOAT, decoder.channels, decoder.rate)

    companion object {
        const val NAME = "KompozAudioRenderer"
        private const val DEFAULT_RATE = 48_000
    }
}
