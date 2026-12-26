package dev.kompozr.broadcast

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Bundle
import android.os.Looper
import android.os.Parcelable
import android.util.Log
import dev.kompozr.KompozRuntime

/**
 * The app's broadcast receivers for kompoz-broadcast (its Rust `android` module the native side): for each receiver
 * the app's Rust registers ([register], with its filter, the senders' permission and its flags), a BroadcastReceiver
 * registered with the app's context — on Android's main thread, KompozR's UI thread, where its onReceive runs too —
 * whose onReceive hands the broadcast to the Rust receiver ([nativeOnReceive]) and sets what it answers as the
 * broadcast's result before returning: an ordered broadcast is answered synchronously, from the app's state.
 *
 * Before Android 13 the flags are ContextCompat's: a receiver not exported (and given no permission) is given the
 * signature permission `<app>.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` this module's manifest declares.
 *
 * What crosses JNI is KompozBroadcastWire's format; a bundle crosses as its values (a Parcelable other than a Bundle
 * as its text: a Uri's string).
 */
internal object KompozBroadcasts {
    private const val TAG = "kompoz"
    private const val RECEIVER_VISIBLE_TO_INSTANT_APPS = 0x1
    private const val RECEIVER_NOT_EXPORTED = 0x4

    /** The receiver [id]'s answer to a delivery (KompozBroadcastWire's), null where it has none. */
    @JvmStatic external fun nativeOnReceive(id: Long, delivery: ByteArray): ByteArray?

    /** The receivers registered, by their Rust ids (the main thread's). */
    private val receivers = HashMap<Long, Receiver>()

    private class Receiver(val id: Long) : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val delivery = KompozBroadcastWire.delivery(
                isOrderedBroadcast, isInitialStickyBroadcast, resultCode, resultData,
                bundleToMap(getResultExtras(false)), fields(intent),
            )
            val answer = nativeOnReceive(id, delivery) ?: return
            if (!isOrderedBroadcast && !isInitialStickyBroadcast) return
            val result = KompozBroadcastWire.readResult(answer)
            setResult(result.code, result.data, mapToBundle(result.extras))
            if (result.aborted) abortBroadcast() else clearAbortBroadcast()
        }
    }

    /**
     * Registers the receiver [id] for the filter [filter] (KompozBroadcastWire's bytes), reached by senders holding
     * [permission], with Android's [flags]; the sticky intent it matches (KompozBroadcastWire's bytes), if any.
     */
    @JvmStatic
    fun register(id: Long, filter: ByteArray, permission: String?, flags: Int): ByteArray? {
        val context = KompozRuntime.applicationContext ?: return null
        if (Looper.myLooper() != Looper.getMainLooper()) {
            Log.w(TAG, "kompoz: a broadcast receiver registered off the main thread: not registered")
            return null
        }
        val f = KompozBroadcastWire.readFilter(filter)
        val intentFilter = IntentFilter().apply {
            for (a in f.actions) addAction(a)
            for (c in f.categories) addCategory(c)
            for (s in f.schemes) addDataScheme(s)
            priority = f.priority
        }
        val receiver = receivers.getOrPut(id) { Receiver(id) }
        val sticky = try {
            if (Build.VERSION.SDK_INT >= 33) {
                context.registerReceiver(receiver, intentFilter, permission, null, flags)
            } else {
                val notExported = flags and RECEIVER_NOT_EXPORTED != 0
                val given = if (notExported && permission == null) {
                    context.packageName + ".DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION"
                } else {
                    permission
                }
                context.registerReceiver(receiver, intentFilter, given, null, flags and RECEIVER_VISIBLE_TO_INSTANT_APPS)
            }
        } catch (e: RuntimeException) {
            Log.w(TAG, "kompoz: a broadcast receiver couldn't be registered: $e")
            return null
        }
        return sticky?.let { KompozBroadcastWire.intent(fields(it)) }
    }

    /** Unregisters the receiver [id] (every filter of it). */
    @JvmStatic
    fun unregister(id: Long) {
        val receiver = receivers.remove(id) ?: return
        val context = KompozRuntime.applicationContext ?: return
        try {
            context.unregisterReceiver(receiver)
        } catch (e: IllegalArgumentException) {
            // (never registered: its registration failed, and was logged)
        }
    }

    private fun fields(intent: Intent) = KompozBroadcastWire.IntentFields(
        intent.action, intent.dataString, intent.`package`, intent.flags,
        intent.categories?.toList() ?: emptyList(), bundleToMap(intent.extras),
    )

    /** A bundle's values as KompozBroadcastWire writes them (a Parcelable other than a Bundle as its text). */
    private fun bundleToMap(bundle: Bundle?): Map<String, Any?>? {
        bundle ?: return null
        val out = LinkedHashMap<String, Any?>()
        for (key in bundle.keySet()) {
            @Suppress("DEPRECATION")
            out[key] = plain(bundle.get(key))
        }
        return out
    }

    private fun plain(v: Any?): Any? = when (v) {
        is Bundle -> bundleToMap(v)
        is List<*> -> v.map { plain(it) }
        is Array<*> -> if (v.all { it == null || it is CharSequence }) v else v.map { plain(it) }
        is Parcelable -> v.toString()
        else -> v
    }

    /** A bundle of KompozBroadcastWire's values. */
    private fun mapToBundle(map: Map<String, Any?>?): Bundle? {
        map ?: return null
        val b = Bundle()
        for ((k, v) in map) {
            when (v) {
                null -> b.putString(k, null)
                is Boolean -> b.putBoolean(k, v)
                is Int -> b.putInt(k, v)
                is Long -> b.putLong(k, v)
                is Float -> b.putFloat(k, v)
                is Double -> b.putDouble(k, v)
                is String -> b.putString(k, v)
                is IntArray -> b.putIntArray(k, v)
                is LongArray -> b.putLongArray(k, v)
                is FloatArray -> b.putFloatArray(k, v)
                is DoubleArray -> b.putDoubleArray(k, v)
                is BooleanArray -> b.putBooleanArray(k, v)
                is Map<*, *> -> {
                    @Suppress("UNCHECKED_CAST")
                    b.putBundle(k, mapToBundle(v as Map<String, Any?>))
                }
                is Array<*> -> b.putStringArray(k, v.map { it as String? }.toTypedArray())
                is List<*> -> when {
                    v.all { it == null || it is String } -> {
                        @Suppress("UNCHECKED_CAST")
                        b.putStringArrayList(k, ArrayList(v as List<String?>))
                    }
                    v.all { it is Int } -> {
                        @Suppress("UNCHECKED_CAST")
                        b.putIntegerArrayList(k, ArrayList(v as List<Int>))
                    }
                    else -> {
                        @Suppress("UNCHECKED_CAST")
                        b.putParcelableArrayList(k, ArrayList((v as List<Map<String, Any?>?>).map { mapToBundle(it) }))
                    }
                }
            }
        }
        return b
    }
}
