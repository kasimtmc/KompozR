package dev.kompozr.packageinstaller

import android.app.Activity
import android.app.Application
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.util.Log
import dev.kompozr.KompozRuntime
import java.io.File
import java.io.FileInputStream

/**
 * An APK's install through the system's PackageInstaller for KompozR's package installer (kompoz-package-installer,
 * its android.rs the native side; the updater and kompoz-apk install with it):
 *
 * - "install unknown apps" not allowed ([canRequestInstalls] false): [askPermission] opens the system's page for the
 *   app (`ACTION_MANAGE_UNKNOWN_APP_SOURCES`, `package:<pkg>`) and, as the app's activity resumes after it, tells
 *   whether it is allowed now ([EVENT_PERMISSION]);
 * - [install]: a session (`MODE_FULL_INSTALL`, `INSTALL_REASON_USER`, the package's name where one is given, on
 *   Android 12+ `USER_ACTION_NOT_REQUIRED` where no confirmation is asked for), the APK streamed into it on a thread
 *   of its own, synced, committed with an explicit broadcast to [Receiver] (mutable on Android 12+: the system fills
 *   its extras);
 * - [Receiver]: each status told to the native side ([EVENT_STATUS]); the system's confirmation
 *   (`STATUS_PENDING_USER_ACTION`'s `EXTRA_INTENT`) started over the app's activity.
 *
 * This module's manifest (`:kompoz-package-installer`, merged into the app's) declares REQUEST_INSTALL_PACKAGES and
 * the receiver. Texts and paths cross JNI as UTF-8 byte arrays.
 */
internal object KompozPackageInstaller {
    private const val TAG = "kompoz"
    private const val EXTRA_ID = "dev.kompozr.packageinstaller.id"

    // What [nativeOnEvent] tells (kompoz-package-installer's session.rs's).
    private const val EVENT_STATUS = 0
    private const val EVENT_PERMISSION = 1

    /** The native side is there (its native registered): events go to it. */
    @Volatile
    private var attachedToNative = false

    @JvmStatic external fun nativeOnEvent(id: Int, kind: Int, status: Int, message: ByteArray)

    private fun context(): Context? = KompozRuntime.applicationContext

    /** The native side is there. */
    @JvmStatic
    fun attached() {
        attachedToNative = true
    }

    /** An install's event told to the native side (dropped before it is there: an earlier process's session). */
    private fun report(id: Int, kind: Int, status: Int, message: String) {
        if (!attachedToNative) {
            Log.w(TAG, "kompoz-package-installer: install $id's event ($kind, $status) before the app's library")
            return
        }
        nativeOnEvent(id, kind, status, message.toByteArray())
    }

    private fun ByteArray.utf8() = toString(Charsets.UTF_8)

    /** Whether the user lets the app install packages ("install unknown apps"). */
    @JvmStatic
    fun canRequestInstalls(): Boolean = context()?.packageManager?.canRequestPackageInstalls() == true

    /** `intent` started over the app's activity (else as a task of its own); false where nothing handles it. */
    internal fun start(context: Context, intent: Intent): Boolean {
        val activity = KompozRuntime.activity
        return try {
            if (activity != null) {
                activity.startActivity(intent)
            } else {
                context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
            true
        } catch (e: ActivityNotFoundException) {
            false
        } catch (e: SecurityException) {
            Log.w(TAG, "kompoz-package-installer: $intent: $e")
            false
        }
    }

    /**
     * The system's "install unknown apps" page for the app opened; as the app's activity resumes after it (once it
     * was left), whether the app may install now told for install [id]. False where the page couldn't be opened.
     */
    @JvmStatic
    fun askPermission(id: Int): Boolean {
        val context = context() ?: return false
        val app = context as? Application ?: return false
        val callbacks = object : Application.ActivityLifecycleCallbacks {
            private var left = false
            override fun onActivityPaused(activity: Activity) {
                left = true
            }
            override fun onActivityResumed(activity: Activity) {
                if (!left) return
                app.unregisterActivityLifecycleCallbacks(this)
                report(id, EVENT_PERMISSION, if (canRequestInstalls()) 1 else 0, "")
            }
            override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {}
            override fun onActivityStarted(activity: Activity) {}
            override fun onActivityStopped(activity: Activity) {}
            override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
            override fun onActivityDestroyed(activity: Activity) {}
        }
        app.registerActivityLifecycleCallbacks(callbacks)
        val page = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
        if (!start(context, page)) {
            app.unregisterActivityLifecycleCallbacks(callbacks)
            return false
        }
        return true
    }

    /**
     * The APK at [path] installed through a PackageInstaller session, written and committed on a thread of its own,
     * the package [packageName] (empty: unsaid), the system's confirmation asked for or not ([requireUserAction]);
     * its statuses told for install [id] ([Receiver]; a failure to write it as `STATUS_FAILURE` with its message).
     */
    @JvmStatic
    fun install(id: Int, path: ByteArray, packageName: ByteArray, requireUserAction: Boolean): Boolean {
        val context = context() ?: return false
        val apk = File(path.utf8())
        val name = packageName.utf8().ifEmpty { null }
        Thread({ write(context, id, apk, name, requireUserAction) }, "kompoz-package-installer").start()
        return true
    }

    private fun write(context: Context, id: Int, apk: File, packageName: String?, requireUserAction: Boolean) {
        val installer = context.packageManager.packageInstaller
        var sessionId = -1
        try {
            val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                if (packageName != null) setAppPackageName(packageName)
                setInstallReason(PackageManager.INSTALL_REASON_USER)
                setSize(apk.length())
                if (Build.VERSION.SDK_INT >= 31 && !requireUserAction) {
                    setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
                }
            }
            sessionId = installer.createSession(params)
            installer.openSession(sessionId).use { session ->
                FileInputStream(apk).use { input ->
                    session.openWrite("base.apk", 0, apk.length()).use { output ->
                        input.copyTo(output, 1 shl 16)
                        session.fsync(output)
                    }
                }
                val intent = Intent(context, Receiver::class.java)
                    .setPackage(context.packageName)
                    .putExtra(EXTRA_ID, id)
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
                val pending = PendingIntent.getBroadcast(context, id, intent, flags)
                session.commit(pending.intentSender)
            }
        } catch (e: Exception) {
            if (sessionId != -1) {
                try {
                    installer.abandonSession(sessionId)
                } catch (ignored: Exception) {
                    // (already gone)
                }
            }
            report(id, EVENT_STATUS, PackageInstaller.STATUS_FAILURE, e.toString())
        }
    }

    /** PackageInstaller's statuses of a session ([install]), on the main thread. */
    class Receiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val id = intent.getIntExtra(EXTRA_ID, 0)
            val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
            val message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE).orEmpty()
            if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                val confirm = if (Build.VERSION.SDK_INT >= 33) {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_INTENT)
                }
                if (confirm == null || !start(context, confirm)) {
                    report(id, EVENT_STATUS, PackageInstaller.STATUS_FAILURE, "the system's confirmation can't be shown")
                    return
                }
            }
            report(id, EVENT_STATUS, status, message)
        }
    }
}
