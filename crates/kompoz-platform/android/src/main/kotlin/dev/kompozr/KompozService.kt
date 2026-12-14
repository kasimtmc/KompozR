package dev.kompozr

import android.app.Service
import android.content.Intent
import android.os.IBinder

/**
 * (stage 19) A service of the app's run by Rust: KompozR started for the process ([KompozRuntime.ensureStarted]),
 * then the `BackgroundService` the app registered under this class's name (kompoz-platform's
 * `android::runtime::register_service`, in its process hook) told the service's life on the main thread — made, each
 * command (its intent's action, data and plain extras), a foreground service's time running out, destroyed.
 *
 * The app's service is a class extending this one, declared in its manifest (with its foreground service type and
 * permissions where it is one):
 * ```kotlin
 * class SyncService : KompozService()
 * ```
 * It is started (not bound: [onBind] answers null) by `startService` or `startForegroundService`; a foreground one
 * calls `startForeground` from its own Kotlin (Android asks it within seconds) or shows a long job's notification
 * through KompozR's NotificationManager.
 */
open class KompozService : Service() {
    /** Its Rust side (0: none registered under its name; logged). */
    private var native = 0L

    override fun onCreate() {
        super.onCreate()
        KompozRuntime.ensureStarted(this)
        native = nativeCreate(javaClass.name.toByteArray())
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (native == 0L) {
            stopSelf(startId)
            return START_NOT_STICKY
        }
        return nativeStartCommand(
            native,
            intent?.action?.toByteArray(),
            intent?.dataString?.toByteArray(),
            KompozRuntime.extras(intent),
            startId,
            intent == null,
        )
    }

    override fun onBind(intent: Intent?): IBinder? = null

    /** Android 15's: a foreground service's time used up. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        if (native != 0L) nativeTimeout(native, startId) else stopSelf()
    }

    override fun onDestroy() {
        if (native != 0L) nativeDestroy(native)
        native = 0L
        super.onDestroy()
    }

    private external fun nativeCreate(className: ByteArray): Long

    private external fun nativeStartCommand(
        native: Long,
        action: ByteArray?,
        data: ByteArray?,
        extras: ByteArray?,
        startId: Int,
        restarted: Boolean,
    ): Int

    private external fun nativeTimeout(native: Long, startId: Int)

    private external fun nativeDestroy(native: Long)
}
