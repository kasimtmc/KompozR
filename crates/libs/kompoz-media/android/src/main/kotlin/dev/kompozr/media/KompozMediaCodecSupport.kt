package dev.kompozr.media

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.net.Uri
import android.os.Build
import android.util.Log
import dev.kompozr.KompozRuntime
import java.net.HttpURLConnection
import java.net.URL

/**
 * What KompozR's own media engine (stage 17 V8: kompoz-media's android/mediacodec, the NDK's MediaExtractor,
 * MediaCodec and AAudio — no ExoPlayer, no AndroidX) needs of the framework's Java side, in kompoz-media's own module
 * (`:kompoz-media`, which carries no AndroidX and no Media3: an app with the media library always has it): a
 * `content://` URI opened as a file descriptor (an "open with" from a gallery or a file manager), an http(s) media
 * read range by range with the session's headers, and the audio focus — asked for as a session plays, as its
 * interruption mode says — with the interruptions it brings (focus lost, ducking, headphones unplugged) told to the
 * session ([nativeInterruption]). Called from the sessions' threads (attached to the VM) and the UI thread.
 */
internal object KompozMediaCodecSupport {
    /** What [nativeInterruption] says: the focus lost for good or for a while, ducking asked, the focus back, the
     *  audio about to come out of the speaker (headphones unplugged). */
    private const val LOST = 0
    private const val LOST_TRANSIENT = 1
    private const val DUCK = 2
    private const val GAINED = 3
    private const val NOISY = 4

    private class Focus(val request: AudioFocusRequest)

    private val focus = HashMap<Long, Focus>()
    private var noisyReceiver: BroadcastReceiver? = null

    /** A `content://` (or `file://`) URI opened for reading: `[fd, start offset, length]` (length -1: to its end; the
     *  descriptor the caller's to close), or null. */
    @JvmStatic
    fun openContent(uri: ByteArray): LongArray? {
        val c = KompozRuntime.applicationContext ?: return null
        val text = uri.toString(Charsets.UTF_8)
        return try {
            val afd = c.contentResolver.openAssetFileDescriptor(Uri.parse(text), "r") ?: return null
            val start = afd.startOffset
            val length = afd.declaredLength
            val fd = afd.parcelFileDescriptor.detachFd()
            longArrayOf(fd.toLong(), start, length)
        } catch (e: Exception) {
            Log.w("kompoz", "can't open $text: $e")
            null
        }
    }

    /** Whether the device has a decoder for a MIME type. */
    @JvmStatic
    fun hasDecoder(mime: ByteArray): Boolean {
        val type = mime.toString(Charsets.UTF_8)
        return MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.any { info ->
            !info.isEncoder && info.supportedTypes.any { it.equals(type, ignoreCase = true) }
        }
    }

    /**
     * (stage 18) Whether one of the device's decoders of a MIME type lists one of [profiles]
     * (MediaCodecInfo.CodecProfileLevel's), or lists no profile at all (it says nothing of them): a 10-bit AV1 or a
     * VP9 of profile 2 needs a decoder that says it decodes them, else KompozR's own decodes it.
     */
    @JvmStatic
    fun hasDecoderProfile(mime: ByteArray, profiles: IntArray): Boolean {
        val type = mime.toString(Charsets.UTF_8)
        return MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.any { info ->
            !info.isEncoder && info.supportedTypes.any { it.equals(type, ignoreCase = true) } &&
                runCatching {
                    val listed = info.getCapabilitiesForType(type).profileLevels
                    listed.isEmpty() || listed.any { it.profile in profiles }
                }.getOrDefault(false)
        }
    }

    /**
     * Whether the device has a hardware-or-software encoder of `mime`; with `hdr`, one that encodes HEVC Main 10
     * HDR10 (the media transformer's HDR output).
     */
    @JvmStatic
    fun hasEncoder(mime: ByteArray, hdr: Boolean): Boolean {
        val type = mime.toString(Charsets.UTF_8)
        return MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.any { info ->
            info.isEncoder && info.supportedTypes.any { it.equals(type, ignoreCase = true) } &&
                (!hdr || runCatching {
                    info.getCapabilitiesForType(type).profileLevels.any {
                        it.profile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10HDR10 ||
                            it.profile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10
                    }
                }.getOrDefault(false))
        }
    }

    /** NUL-ended texts (name, value, name, value…) as headers. */
    private fun headersOf(bytes: ByteArray): List<Pair<String, String>> {
        val texts = bytes.toString(Charsets.UTF_8).split('\u0000').dropLast(1)
        return texts.chunked(2).filter { it.size == 2 }.map { it[0] to it[1] }
    }

    private fun connect(url: String, headers: ByteArray, range: String): HttpURLConnection {
        val connection = URL(url).openConnection() as HttpURLConnection
        connection.connectTimeout = 15_000
        connection.readTimeout = 20_000
        connection.instanceFollowRedirects = true
        headersOf(headers).forEach { (name, value) -> connection.setRequestProperty(name, value) }
        connection.setRequestProperty("Range", range)
        return connection
    }

    /** An http(s) media's length in bytes (its first byte asked for, with the session's headers): -1 if the server
     *  can't be reached, -2 if it answered with an error, -3 if it doesn't say (then read without a known end). */
    @JvmStatic
    fun httpLength(url: ByteArray, headers: ByteArray): Long {
        val address = url.toString(Charsets.UTF_8)
        var connection: HttpURLConnection? = null
        return try {
            connection = connect(address, headers, "bytes=0-0")
            val code = connection.responseCode
            when {
                code == 206 -> connection.getHeaderField("Content-Range")?.substringAfter('/')?.toLongOrNull() ?: -3
                code / 100 == 2 -> connection.contentLengthLong.takeIf { it >= 0 } ?: -3
                else -> {
                    Log.w("kompoz", "$address: HTTP $code")
                    -2
                }
            }
        } catch (e: java.io.IOException) {
            Log.w("kompoz", "can't reach $address: $e")
            -1
        } finally {
            connection?.disconnect()
        }
    }

    /** [length] bytes of an http(s) media from [offset] (fewer at its end), with the session's headers; null if the
     *  request failed. */
    @JvmStatic
    fun httpRead(url: ByteArray, headers: ByteArray, offset: Long, length: Int): ByteArray? {
        val address = url.toString(Charsets.UTF_8)
        var connection: HttpURLConnection? = null
        return try {
            connection = connect(address, headers, "bytes=$offset-${offset + length - 1}")
            val code = connection.responseCode
            if (code / 100 != 2) return null
            connection.inputStream.use { input ->
                // (a server ignoring ranges sends the whole body: what is before the offset skipped)
                if (code == 200 && offset > 0) input.skip(offset)
                val out = java.io.ByteArrayOutputStream(length)
                val buffer = ByteArray(64 * 1024)
                while (out.size() < length) {
                    val n = input.read(buffer, 0, minOf(buffer.size, length - out.size()))
                    if (n < 0) break
                    out.write(buffer, 0, n)
                }
                out.toByteArray()
            }
        } catch (e: java.io.IOException) {
            Log.w("kompoz", "can't read $address: $e")
            null
        } finally {
            connection?.disconnect()
        }
    }

    /** The answer to a request for [length] bytes of an http(s) media from [offset] (`probe_media`'s), whatever its
     *  status: the status (4 bytes), the whole media's length (8, -1 unknown), then the body's first bytes, no more than
     *  [length] (a server ignoring ranges sends the whole body from its start: the rest isn't read); null if there was
     *  no answer. */
    @JvmStatic
    fun httpPart(url: ByteArray, headers: ByteArray, offset: Long, length: Int): ByteArray? {
        val address = url.toString(Charsets.UTF_8)
        var connection: HttpURLConnection? = null
        return try {
            connection = connect(address, headers, "bytes=$offset-${offset + length - 1}")
            // (compressed, a body's bytes wouldn't be the media's)
            connection.setRequestProperty("Accept-Encoding", "identity")
            val code = connection.responseCode
            val total = if (code == 206) {
                connection.getHeaderField("Content-Range")?.substringAfter('/')?.trim()?.toLongOrNull() ?: -1
            } else {
                connection.contentLengthLong
            }
            val out = java.io.ByteArrayOutputStream()
            val data = java.io.DataOutputStream(out)
            data.writeInt(code)
            data.writeLong(total)
            if (code / 100 == 2) {
                connection.inputStream.use { input ->
                    val buffer = ByteArray(64 * 1024)
                    var left = length
                    while (left > 0) {
                        val n = input.read(buffer, 0, minOf(buffer.size, left))
                        if (n < 0) break
                        data.write(buffer, 0, n)
                        left -= n
                    }
                }
            }
            out.toByteArray()
        } catch (e: Exception) {
            // (an address that isn't one, cleartext the app doesn't allow, and no connection)
            Log.w("kompoz", "can't read $address: $e")
            null
        } finally {
            connection?.disconnect()
        }
    }

    /** Asks for the audio focus for [session] (mode 0: exclusive, 2: others duck; 1, mixing, asks nothing), and
     *  watches for headphones being unplugged while any session holds it. False: the system refused. */
    @JvmStatic
    @Synchronized
    fun requestFocus(session: Long, mode: Int): Boolean {
        val c = KompozRuntime.applicationContext ?: return true
        if (mode == 1 || focus.containsKey(session)) return true
        val manager = c.getSystemService(AudioManager::class.java) ?: return true
        val attributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
            .build()
        val gain = if (mode == 2) AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK else AudioManager.AUDIOFOCUS_GAIN
        val request = AudioFocusRequest.Builder(gain)
            .setAudioAttributes(attributes)
            .setWillPauseWhenDucked(false)
            .setOnAudioFocusChangeListener { change ->
                val kind = when (change) {
                    AudioManager.AUDIOFOCUS_LOSS -> LOST
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> LOST_TRANSIENT
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> DUCK
                    else -> GAINED
                }
                nativeInterruption(session, kind)
            }
            .build()
        val granted = manager.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
        if (granted) {
            focus[session] = Focus(request)
            watchNoisy(c)
        }
        return granted
    }

    /** Gives the audio focus [session] holds back. */
    @JvmStatic
    @Synchronized
    fun abandonFocus(session: Long) {
        val c = KompozRuntime.applicationContext ?: return
        val held = focus.remove(session) ?: return
        c.getSystemService(AudioManager::class.java)?.abandonAudioFocusRequest(held.request)
        if (focus.isEmpty()) {
            noisyReceiver?.let { runCatching { c.unregisterReceiver(it) } }
            noisyReceiver = null
        }
    }

    private fun watchNoisy(c: Context) {
        if (noisyReceiver != null) return
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.action != AudioManager.ACTION_AUDIO_BECOMING_NOISY) return
                val sessions = synchronized(this@KompozMediaCodecSupport) { focus.keys.toList() }
                sessions.forEach { nativeInterruption(it, NOISY) }
            }
        }
        val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
        if (Build.VERSION.SDK_INT >= 33) {
            c.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            c.registerReceiver(receiver, filter)
        }
        noisyReceiver = receiver
    }

    /** An interruption of [session]'s audio (one of the kinds above). */
    @JvmStatic
    external fun nativeInterruption(session: Long, kind: Int)
}
