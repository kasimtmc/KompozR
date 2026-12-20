package dev.kompozr.haptics

import android.Manifest
import android.annotation.TargetApi
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.os.Build
import android.os.VibrationAttributes
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.provider.Settings
import android.util.Log
import dev.kompozr.KompozRuntime

/**
 * The vibrator for KompozR's HapticEngine (kompoz-haptics; its Rust `android` module, the native side, decides what
 * effect a pattern is): what it can do, effects made ahead, and played as touch feedback, so that the
 * user's setting for it decides whether and how strongly they are felt. Called by name, on the UI thread.
 *
 * android.permission.VIBRATE is declared by this module's manifest; an app that took it out of its merged manifest has
 * no vibrator here, and the native side says why.
 */
@Suppress("unused") // (the app's)
internal object KompozHaptics {
    /** Composition's primitives, PRIMITIVE_CLICK to PRIMITIVE_LOW_TICK: 1 to 8; Android 11 has them without these. */
    private const val PRIMITIVES = 8
    private val SINCE_12 = setOf(2, 3, 8) // (THUD, SPIN, LOW_TICK)

    private fun permitted(context: Context) =
        context.checkSelfPermission(Manifest.permission.VIBRATE) == PackageManager.PERMISSION_GRANTED

    private val vibrator: Vibrator? by lazy {
        val context = KompozRuntime.applicationContext?.takeIf { permitted(it) }
        if (Build.VERSION.SDK_INT >= 31) {
            context?.getSystemService(VibratorManager::class.java)?.defaultVibrator
        } else {
            @Suppress("DEPRECATION")
            context?.getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
        }
    }

    /**
     * What the vibrator can do: whether there is one, its amplitude control, each primitive's duration (0: Android 11
     * doesn't tell, -1: it hasn't it), an envelope's most points, shortest and longest time between two, longest time
     * (0: it takes none), whether the app lacks the permission.
     */
    @JvmStatic
    fun vibrator(): IntArray {
        val out = IntArray(2 + PRIMITIVES + 5) { if (it in 2 until 2 + PRIMITIVES) -1 else 0 }
        if (KompozRuntime.applicationContext?.let { permitted(it) } == false) out[14] = 1
        val v = vibrator?.takeIf { it.hasVibrator() } ?: return out
        out[0] = 1
        out[1] = if (v.hasAmplitudeControl()) 1 else 0
        if (Build.VERSION.SDK_INT >= 30) primitives(v, out)
        if (Build.VERSION.SDK_INT >= 36) envelope(v, out)
        return out
    }

    @TargetApi(30)
    private fun primitives(v: Vibrator, out: IntArray) {
        for (id in 1..PRIMITIVES) {
            if (Build.VERSION.SDK_INT < 31 && id in SINCE_12) continue
            if (!v.areAllPrimitivesSupported(id)) continue
            out[1 + id] = if (Build.VERSION.SDK_INT >= 31) v.getPrimitiveDurations(id)[0].coerceAtLeast(0) else 0
        }
    }

    @TargetApi(36)
    private fun envelope(v: Vibrator, out: IntArray) {
        if (!v.areEnvelopeEffectsSupported()) return
        val info = v.envelopeEffectInfo
        val int = { value: Long -> value.coerceAtMost(Int.MAX_VALUE.toLong()).toInt() }
        out[10] = info.maxSize
        out[11] = int(info.minControlPointDurationMillis)
        out[12] = int(info.maxControlPointDurationMillis)
        out[13] = int(info.maxDurationMillis)
    }

    /** An effect made by `make`; null where Android refuses it. */
    private fun made(make: () -> VibrationEffect): VibrationEffect? = try {
        make()
    } catch (e: RuntimeException) {
        Log.w("kompoz", "haptics: $e")
        null
    }

    /** Primitives, each `delays` milliseconds after the one before it. */
    @JvmStatic
    @TargetApi(30)
    fun composition(ids: IntArray, scales: FloatArray, delays: IntArray): VibrationEffect? = made {
        val composition = VibrationEffect.startComposition()
        for (i in ids.indices) composition.addPrimitive(ids[i], scales[i], delays[i])
        composition.compose()
    }

    /** An envelope: each point's intensity and sharpness in `values`, the time to it in `millis`. */
    @JvmStatic
    @TargetApi(36)
    fun envelope(initialSharpness: Float, values: FloatArray, millis: IntArray): VibrationEffect? = made {
        val builder = VibrationEffect.BasicEnvelopeBuilder().setInitialSharpness(initialSharpness)
        for (i in millis.indices) builder.addControlPoint(values[2 * i], values[2 * i + 1], millis[i].toLong())
        builder.build()
    }

    @JvmStatic
    fun waveform(timings: IntArray, amplitudes: IntArray, repeat: Int): VibrationEffect? = made {
        VibrationEffect.createWaveform(LongArray(timings.size) { timings[it].toLong() }, amplitudes, repeat)
    }

    @JvmStatic
    fun predefined(effect: Int): VibrationEffect? = made { VibrationEffect.createPredefined(effect) }

    /** Plays `effect` in place of what the app plays; whether the system was asked to. */
    @JvmStatic
    fun play(effect: VibrationEffect): Boolean {
        val v = vibrator ?: return false
        return try {
            if (Build.VERSION.SDK_INT >= 33) {
                v.vibrate(effect, VibrationAttributes.createForUsage(VibrationAttributes.USAGE_TOUCH))
            } else {
                if (!touchFeedback()) return false
                @Suppress("DEPRECATION")
                v.vibrate(effect, SONIFICATION)
            }
            true
        } catch (e: RuntimeException) {
            Log.w("kompoz", "haptics: $e")
            false
        }
    }

    @JvmStatic
    fun cancel() {
        try {
            vibrator?.cancel()
        } catch (e: RuntimeException) {
            Log.w("kompoz", "haptics: $e")
        }
    }

    /** Touch feedback before Android 13 (an AudioAttributes of this usage is touch to the vibrator's service). */
    private val SONIFICATION by lazy {
        AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build()
    }

    /** The user's touch feedback setting, which apps read themselves before Android 13. */
    @Suppress("DEPRECATION")
    private fun touchFeedback(): Boolean {
        val resolver = KompozRuntime.applicationContext?.contentResolver ?: return false
        return Settings.System.getInt(resolver, Settings.System.HAPTIC_FEEDBACK_ENABLED, 1) != 0
    }
}
