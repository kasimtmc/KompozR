package dev.kompozr.media.exoplayer

import androidx.annotation.OptIn
import androidx.media3.common.Format
import androidx.media3.common.util.UnstableApi
import androidx.media3.decoder.DecoderException
import androidx.media3.decoder.DecoderInputBuffer
import androidx.media3.decoder.SimpleDecoder
import androidx.media3.decoder.SimpleDecoderOutputBuffer
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** (stage 18) Why [KompozAudioDecoder] couldn't be made, or gave up on a stream. */
@OptIn(UnstableApi::class)
internal class KompozAudioDecoderException(message: String) : DecoderException(message)

/**
 * (stage 18) [KompozAudioRenderer]'s decoder: KompozR's own Opus, Vorbis, FLAC and MPEG audio decoders
 * (kompoz-media-exoplayer's android/media3_sound.rs, the natives), on Media3's SimpleDecoder thread: each sample in,
 * its samples out as 32-bit float PCM (WAVE channel order, Media3's). Opus's pre-skip is dropped at the stream's start and
 * its pre-roll after a seek ([format]'s initializationData: the OpusHead, the codec delay, the seek pre-roll), as
 * Media3's libopus extension does. A sample the decoder refuses is passed over; [MAX_ERRORS] in a row end the stream
 * with an error.
 */
@OptIn(UnstableApi::class)
internal class KompozAudioDecoder(format: Format) :
    SimpleDecoder<DecoderInputBuffer, SimpleDecoderOutputBuffer, KompozAudioDecoderException>(
        // (the arrays' places, filled by SimpleDecoder with createInputBuffer's and createOutputBuffer's)
        Array(BUFFERS) { DecoderInputBuffer(DecoderInputBuffer.BUFFER_REPLACEMENT_MODE_DIRECT) },
        Array(BUFFERS) { SimpleDecoderOutputBuffer { it.clear() } },
    ) {
    private val handle: Long
    private val mime = format.sampleMimeType ?: ""
    private val opus = mime == "audio/opus"

    /** Opus's samples to drop at the start, and after a seek. */
    private val preSkip: Int
    private val seekPreRoll: Int
    private var skip: Int
    private var errors = 0

    init {
        val data = format.initializationData
        handle = nativeOpen(mime.toByteArray(), data.getOrNull(0), data.getOrNull(1), format.sampleRate, format.channelCount)
        if (handle == 0L) throw KompozAudioDecoderException("KompozR's sound decoder can't decode $mime")
        val head = data.getOrNull(0)
        preSkip = if (opus && head != null && head.size >= 12) {
            (head[10].toInt() and 0xff) or ((head[11].toInt() and 0xff) shl 8)
        } else {
            0
        }
        val preRollNs = data.getOrNull(2)?.takeIf { it.size == 8 }?.let {
            ByteBuffer.wrap(it).order(ByteOrder.nativeOrder()).getLong()
        } ?: DEFAULT_SEEK_PRE_ROLL_NS
        seekPreRoll = if (opus) (preRollNs * OPUS_RATE / 1_000_000_000L).toInt() else 0
        skip = preSkip
        setInitialInputBufferSize(if (format.maxInputSize > 0) format.maxInputSize else INPUT_SIZE)
    }

    /** The decoder's rate and channels now (MPEG audio's from its first frame on). */
    val rate: Int get() = nativeRate(handle)
    val channels: Int get() = nativeChannels(handle)

    override fun getName(): String = NAME

    override fun createInputBuffer(): DecoderInputBuffer =
        DecoderInputBuffer(DecoderInputBuffer.BUFFER_REPLACEMENT_MODE_DIRECT)

    override fun createOutputBuffer(): SimpleDecoderOutputBuffer = SimpleDecoderOutputBuffer { releaseOutputBuffer(it) }

    override fun createUnexpectedDecodeException(error: Throwable): KompozAudioDecoderException =
        KompozAudioDecoderException("KompozR's sound decoder: $error")

    override fun decode(
        inputBuffer: DecoderInputBuffer,
        outputBuffer: SimpleDecoderOutputBuffer,
        reset: Boolean,
    ): KompozAudioDecoderException? {
        if (reset) {
            nativeReset(handle)
            skip = if (inputBuffer.timeUs == 0L) preSkip else seekPreRoll
        }
        val data = inputBuffer.data ?: return null
        if (!data.isDirect) return null
        val frames = nativeDecode(handle, data, data.position(), data.remaining())
        if (frames < 0) {
            outputBuffer.shouldBeSkipped = true
            return if (++errors >= MAX_ERRORS) KompozAudioDecoderException("KompozR's sound decoder: $mime: undecodable") else null
        }
        errors = 0
        val dropped = minOf(skip, frames)
        skip -= dropped
        val kept = frames - dropped
        if (kept == 0) {
            outputBuffer.shouldBeSkipped = true
            return null
        }
        val bytes = kept * nativeChannels(handle) * FLOAT_BYTES
        val out = outputBuffer.init(inputBuffer.timeUs, bytes)
        nativeTake(handle, out, dropped, kept)
        out.position(0)
        out.limit(bytes)
        return null
    }

    override fun release() {
        super.release()
        nativeRelease(handle)
    }

    companion object {
        const val NAME = "kompozr-software-sound"
        private const val BUFFERS = 16
        private const val INPUT_SIZE = 64 * 1024
        private const val FLOAT_BYTES = 4
        private const val OPUS_RATE = 48_000L
        private const val DEFAULT_SEEK_PRE_ROLL_NS = 80_000_000L
        private const val MAX_ERRORS = 25

        /** Whether KompozR decodes sound of [mime] (none: the app's library isn't loaded yet). */
        fun decodes(mime: String): Boolean = runCatching { nativeDecodes(mime.toByteArray()) }.getOrDefault(false)

        @JvmStatic private external fun nativeDecodes(mime: ByteArray): Boolean
        @JvmStatic private external fun nativeOpen(mime: ByteArray, first: ByteArray?, second: ByteArray?, rate: Int, channels: Int): Long
        @JvmStatic private external fun nativeRate(handle: Long): Int
        @JvmStatic private external fun nativeChannels(handle: Long): Int
        @JvmStatic private external fun nativeDecode(handle: Long, data: ByteBuffer, offset: Int, size: Int): Int
        @JvmStatic private external fun nativeTake(handle: Long, into: ByteBuffer, skip: Int, frames: Int)
        @JvmStatic private external fun nativeReset(handle: Long)
        @JvmStatic private external fun nativeRelease(handle: Long)
    }
}
