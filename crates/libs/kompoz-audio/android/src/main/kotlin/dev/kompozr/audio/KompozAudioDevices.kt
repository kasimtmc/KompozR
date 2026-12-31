package dev.kompozr.audio

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioMixerAttributes
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import dev.kompozr.KompozRuntime

/**
 * The device's sound outputs for KompozR's AudioManager (kompoz-audio; its Rust `android` module the native side):
 * AudioManager's output devices, each one's id, name, type, address, rates, channel counts, encodings and whether
 * media plays to it now ([devices]); their changes ([watch]: an AudioDeviceCallback on the main thread, told to native
 * code by [nativeOnChanged]); Android 14's mixer attributes of a device ([mixerAttributes]) and the app's preferred
 * ones ([setMixer]: bit-perfect playback to a USB DAC, its rate the stream's).
 *
 * Where media plays now is `getAudioDevicesForAttributes` from Android 13; before it, the device Android's routing
 * policy picks first (Bluetooth, then USB, then wired, then HDMI, then the speaker).
 *
 * The list crosses JNI as one UTF-8 byte array: per device [FIELDS] texts, each ended by a NUL (lists comma-separated).
 */
internal object KompozAudioDevices {
    private const val TAG = "kompoz"
    /** Texts per device: id, name, type, address, rates, channel counts, encodings, media's (1) or not (0). */
    const val FIELDS = 8

    @JvmStatic external fun nativeOnChanged()

    private var callback: AudioDeviceCallback? = null

    private fun manager(): AudioManager? =
        KompozRuntime.applicationContext?.getSystemService(Context.AUDIO_SERVICE) as? AudioManager

    private fun media(usage: Int): AudioAttributes = AudioAttributes.Builder().setUsage(usage).build()

    /** The order Android's routing prefers a device of a type (lower first). */
    private fun rank(type: Int): Int = when (type) {
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_BLE_SPEAKER,
        AudioDeviceInfo.TYPE_HEARING_AID -> 0
        AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_USB_DEVICE, AudioDeviceInfo.TYPE_USB_ACCESSORY -> 1
        AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_LINE_ANALOG,
        AudioDeviceInfo.TYPE_AUX_LINE -> 2
        AudioDeviceInfo.TYPE_HDMI, AudioDeviceInfo.TYPE_HDMI_ARC, AudioDeviceInfo.TYPE_HDMI_EARC,
        AudioDeviceInfo.TYPE_LINE_DIGITAL, AudioDeviceInfo.TYPE_DOCK -> 3
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> 4
        else -> 9
    }

    /** The ids of the devices a sound of `usage` plays to now. */
    private fun routed(manager: AudioManager, outputs: Array<AudioDeviceInfo>, usage: Int): Set<Int> {
        if (Build.VERSION.SDK_INT >= 33) {
            try {
                return manager.getAudioDevicesForAttributes(media(usage)).map { it.id }.toSet()
            } catch (e: RuntimeException) {
                Log.w(TAG, "kompoz: the media route couldn't be read: $e")
            }
        }
        return outputs.filter { rank(it.type) < 9 }.minByOrNull { rank(it.type) }?.let { setOf(it.id) } ?: emptySet()
    }

    private fun encode(outputs: Array<AudioDeviceInfo>, routed: Set<Int>): ByteArray {
        val out = StringBuilder()
        for (d in outputs) {
            val fields = arrayOf(
                d.id.toString(),
                d.productName?.toString() ?: "",
                d.type.toString(),
                d.address ?: "",
                d.sampleRates.joinToString(","),
                d.channelCounts.joinToString(","),
                d.encodings.joinToString(","),
                if (d.id in routed) "1" else "0",
            )
            for (f in fields) out.append(f.replace('\u0000', ' ')).append('\u0000')
        }
        return out.toString().toByteArray(Charsets.UTF_8)
    }

    /** The outputs now, encoded (see the class's text). */
    @JvmStatic
    fun devices(): ByteArray {
        val manager = manager() ?: return ByteArray(0)
        val outputs = manager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        return encode(outputs, routed(manager, outputs, AudioAttributes.USAGE_MEDIA))
    }

    /** The outputs a sound of `usage` plays to now, encoded. */
    @JvmStatic
    fun devicesFor(usage: Int): ByteArray {
        val manager = manager() ?: return ByteArray(0)
        val outputs = manager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        val routed = routed(manager, outputs, usage)
        return encode(outputs.filter { it.id in routed }.toTypedArray(), routed)
    }

    /** The outputs' changes told to native code (on) or not (off), on the main thread. */
    @JvmStatic
    fun watch(on: Boolean) {
        val manager = manager() ?: return
        Handler(Looper.getMainLooper()).post {
            if (on && callback == null) {
                val c = object : AudioDeviceCallback() {
                    override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>?) = nativeOnChanged()
                    override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>?) = nativeOnChanged()
                }
                manager.registerAudioDeviceCallback(c, Handler(Looper.getMainLooper()))
                callback = c
            } else if (!on) {
                callback?.let { manager.unregisterAudioDeviceCallback(it) }
                callback = null
            }
        }
    }

    private fun device(manager: AudioManager, id: Int): AudioDeviceInfo? {
        val outputs = manager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        if (id != 0) return outputs.firstOrNull { it.id == id }
        val routed = routed(manager, outputs, AudioAttributes.USAGE_MEDIA)
        return outputs.firstOrNull { it.id in routed }
    }

    /**
     * A device's mixer attributes (Android 14): per one its rate, encoding, channel mask and mixer behavior; none
     * before Android 14.
     */
    @JvmStatic
    fun mixerAttributes(id: Int): IntArray {
        if (Build.VERSION.SDK_INT < 34) return IntArray(0)
        val manager = manager() ?: return IntArray(0)
        val d = device(manager, id) ?: return IntArray(0)
        val out = ArrayList<Int>()
        try {
            for (m in manager.getSupportedMixerAttributes(d)) {
                out += listOf(m.format.sampleRate, m.format.encoding, m.format.channelMask, m.mixerBehavior)
            }
        } catch (e: RuntimeException) {
            Log.w(TAG, "kompoz: the mixer attributes couldn't be read: $e")
        }
        return out.toIntArray()
    }

    /**
     * The app's preferred mixer attributes for media on a device (0: where media plays now) set (`clear`: cleared),
     * Android 14's `setPreferredMixerAttributes`; whether Android took them (never before Android 14).
     */
    @JvmStatic
    fun setMixer(id: Int, rate: Int, encoding: Int, channelMask: Int, behavior: Int, clear: Boolean): Boolean {
        if (Build.VERSION.SDK_INT < 34) return false
        val manager = manager() ?: return false
        val d = device(manager, id) ?: return false
        val attributes = media(AudioAttributes.USAGE_MEDIA)
        return try {
            if (clear) {
                manager.clearPreferredMixerAttributes(attributes, d)
            } else {
                val format = AudioFormat.Builder().setSampleRate(rate).setEncoding(encoding)
                    .setChannelMask(channelMask).build()
                val mixer = AudioMixerAttributes.Builder(format).setMixerBehavior(behavior).build()
                manager.setPreferredMixerAttributes(attributes, d, mixer)
            }
        } catch (e: RuntimeException) {
            Log.w(TAG, "kompoz: the mixer attributes weren't taken: $e")
            false
        }
    }

    /** The Android version (`Build.VERSION.SDK_INT`): what the features it has follow. */
    @JvmStatic
    fun sdk(): Int = Build.VERSION.SDK_INT
}
