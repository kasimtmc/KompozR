package dev.kompozr

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.util.Log

/**
 * What KompozR's own media engine (stage 17 V8: kompoz-platform's android/mediacodec, the NDK's MediaExtractor,
 * MediaCodec and AAudio — no ExoPlayer, no AndroidX) needs of the framework's Java side, in the core module so that
 * every app has it: a `content://` URI opened as a file descriptor (an "open with" from a gallery or a file manager),
 * and the audio focus — asked for as a session plays, as its [interruption mode](https://developer.android.com/media/optimize/audio-focus)
 * says — with the interruptions it brings (focus lost, ducking, headphones unplugged) told to the session
 * ([nativeInterruption]). Called from the sessions' threads (attached to the VM) and the UI thread.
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
        val c = KompozContent.context ?: return null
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

    /** Asks for the audio focus for [session] (mode 0: exclusive, 2: others duck; 1, mixing, asks nothing), and
     *  watches for headphones being unplugged while any session holds it. False: the system refused. */
    @JvmStatic
    @Synchronized
    fun requestFocus(session: Long, mode: Int): Boolean {
        val c = KompozContent.context ?: return true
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
        val c = KompozContent.context ?: return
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
