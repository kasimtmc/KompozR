package dev.kompozr.broadcast

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Looper
import android.util.Log
import dev.kompozr.KompozBundles
import dev.kompozr.KompozRuntime
import dev.kompozr.intent.KompozIntents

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
 * What crosses JNI is KompozBroadcastWire's records (on the core's KompozBundleWire and kompoz-intent's
 * KompozIntentWire: an intent is read as KompozIntents reads one); a bundle crosses as its values (KompozBundles: a
 * Parcelable other than a Bundle as its text, a Uri's string).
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
                KompozBundles.toMap(getResultExtras(false)), KompozIntents.fieldsOf(intent),
            )
            val answer = nativeOnReceive(id, delivery) ?: return
            if (!isOrderedBroadcast && !isInitialStickyBroadcast) return
            val result = KompozBroadcastWire.readResult(answer)
            setResult(result.code, result.data, KompozBundles.toBundle(result.extras))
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
        try {
            for (t in f.types) intentFilter.addDataType(t)
        } catch (e: IntentFilter.MalformedMimeTypeException) {
            Log.w(TAG, "kompoz: a broadcast receiver's filter has a type that isn't one: $e")
            return null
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
        return sticky?.let { KompozBroadcastWire.intent(KompozIntents.fieldsOf(it)) }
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
}
