package dev.kompozr.wake.lock

import android.content.Context
import android.os.PowerManager
import android.util.Log
import dev.kompozr.KompozRuntime
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong

/**
 * Wake locks for KompozR's kompoz-wake-lock (its Rust `android` module the native side): a
 * `PowerManager.PARTIAL_WAKE_LOCK` taken for a reason ([acquire]: the CPU kept on, the screen free to turn off),
 * kept under a number until it is released by it ([release]). Its tag is `<app>:<reason>`, as Android asks
 * (`dumpsys power` shows it). Each lock is held once (not reference counted), as the native guard is one lock.
 *
 * Called from native code on any thread. The reason crosses JNI as UTF-8 bytes. android.permission.WAKE_LOCK is
 * declared by this module's manifest; without it [acquire] gives 0.
 */
@Suppress("unused") // (the app's)
internal object KompozWakeLock {
    private const val TAG = "kompoz"

    private val held = ConcurrentHashMap<Long, PowerManager.WakeLock>()
    private val next = AtomicLong(0)

    /** A partial wake lock acquired for `reason`: its number (above 0), or 0 where none could be taken. */
    @JvmStatic
    fun acquire(reason: ByteArray): Long {
        val context = KompozRuntime.applicationContext ?: return 0
        val power = context.getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return 0
        val app = context.packageName.substringAfterLast('.')
        return try {
            val lock = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "$app:${reason.toString(Charsets.UTF_8)}")
            lock.setReferenceCounted(false)
            lock.acquire()
            val id = next.incrementAndGet()
            held[id] = lock
            id
        } catch (e: SecurityException) {
            Log.e(TAG, "kompoz: no wake lock (the WAKE_LOCK permission): $e")
            0
        }
    }

    /** The lock `id` released (one released already, or never taken, is nothing). */
    @JvmStatic
    fun release(id: Long) {
        val lock = held.remove(id) ?: return
        if (lock.isHeld) lock.release()
    }
}
