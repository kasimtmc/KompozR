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

/**
 * What KompozR's own media engine (stage 17 V8: kompoz-media's android/mediacodec, the NDK's MediaExtractor, MediaCodec
 * and AAudio — no ExoPlayer, no AndroidX) needs of the framework's Java side, in kompoz-media's own module
 * (`:kompoz-media`, which carries no AndroidX and no Media3: an app with the media library always has it): a
 * `content://` URI opened as a file descriptor (an "open with" from a gallery or a file manager) and the audio focus —
 * asked for as a session plays, as its interruption mode says — with the interruptions it brings (focus lost, ducking,
 * headphones unplugged) told to the session ([nativeInterruption]). (Its http(s) media are read through the core HTTP
 * layer since stage 20: KompozHttp, kompoz-platform's.) Called from the sessions' threads (attached to the VM) and the
 * UI thread.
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
