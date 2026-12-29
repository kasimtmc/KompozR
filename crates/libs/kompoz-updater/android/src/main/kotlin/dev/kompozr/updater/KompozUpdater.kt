package dev.kompozr.updater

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
 * The APK's install for KompozR's app updater (kompoz-updater, its install/android the native side), after the
 * system's PackageInstaller:
 *
 * - "install unknown apps" not allowed ([canRequestInstalls] false): [askPermission] opens the system's page for the
 *   app (`ACTION_MANAGE_UNKNOWN_APP_SOURCES`, `package:<pkg>`) and, as the app's activity resumes after it, tells
 *   whether it is allowed now ([EVENT_PERMISSION]);
 * - [install]: a session (`MODE_FULL_INSTALL`, the app's package name, `INSTALL_REASON_USER`, on Android 12+
 *   `USER_ACTION_NOT_REQUIRED`: silent where the app is its own installer of record), the APK of the updater's
 *   folder streamed into it on a thread of its own, synced, committed with an explicit broadcast to [Receiver]
 *   (mutable on Android 12+: the system fills its extras);
 * - [Receiver]: each status told to the native side ([EVENT_STATUS]); the system's confirmation
 *   (`STATUS_PENDING_USER_ACTION`'s `EXTRA_INTENT`) started over the app's activity;
 * - [installer], [abis]: the app's installer of record (a store's copy updates from its store: [openStore]) and the
 *   device's ABIs (the APK's choice).
 *
 * This module's manifest (`:kompoz-updater`, merged into the app's) declares REQUEST_INSTALL_PACKAGES,
 * UPDATE_PACKAGES_WITHOUT_USER_ACTION (what makes Android 12+'s `USER_ACTION_NOT_REQUIRED` count) and the receiver. Texts and paths cross JNI as UTF-8 byte arrays.
 */
internal object KompozUpdater {
    private const val TAG = "kompoz"
    private const val EXTRA_ID = "dev.kompozr.updater.id"

    // What [nativeOnEvent] tells (kompoz-updater's install/android/mod.rs's).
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
            Log.w(TAG, "kompoz-updater: install $id's event ($kind, $status) before the app's library")
            return
        }
        nativeOnEvent(id, kind, status, message.toByteArray())
    }

    private fun ByteArray.utf8() = toString(Charsets.UTF_8)

    /** The app's installer of record (its package name; null: none, as for `adb`). */
    @JvmStatic
    fun installer(): ByteArray? {
        val context = context() ?: return null
        val pm = context.packageManager
        val name = try {
            if (Build.VERSION.SDK_INT >= 30) {
                pm.getInstallSourceInfo(context.packageName).installingPackageName
            } else {
                @Suppress("DEPRECATION")
                pm.getInstallerPackageName(context.packageName)
            }
        } catch (e: PackageManager.NameNotFoundException) {
            null
        }
        return name?.toByteArray()
    }

    /** The device's ABIs, the preferred first (`Build.SUPPORTED_ABIS`). */
    @JvmStatic
    fun abis(): Array<String> = Build.SUPPORTED_ABIS

    /** Whether the user lets the app install packages ("install unknown apps"). */
    @JvmStatic
    fun canRequestInstalls(): Boolean = context()?.packageManager?.canRequestPackageInstalls() == true

    /** `intent` started over the app's activity (else as a task of its own); false where nothing handles it. */
    private fun start(context: Context, intent: Intent): Boolean {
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
            Log.w(TAG, "kompoz-updater: $intent: $e")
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
     * The APK at [path] installed through a PackageInstaller session, written and committed on a thread of its own;
     * its statuses told for install [id] ([Receiver]; a failure to write it as `STATUS_FAILURE` with its message).
     */
    @JvmStatic
    fun install(id: Int, path: ByteArray): Boolean {
        val context = context() ?: return false
        val apk = File(path.utf8())
        Thread({ write(context, id, apk) }, "kompoz-updater-install").start()
        return true
    }

    private fun write(context: Context, id: Int, apk: File) {
        val installer = context.packageManager.packageInstaller
        var sessionId = -1
        try {
            val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                setAppPackageName(context.packageName)
                setInstallReason(PackageManager.INSTALL_REASON_USER)
                setSize(apk.length())
                if (Build.VERSION.SDK_INT >= 31) {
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

    /** The store [installer]'s page of the app (`market://details?id=<pkg>`), else the store itself, opened. */
    @JvmStatic
    fun openStore(installer: ByteArray): Boolean {
        val context = context() ?: return false
        val store = installer.utf8()
        val details = Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=${context.packageName}"))
            .setPackage(store)
        if (start(context, details)) return true
        // (the app's installer of record is always visible to it: no <queries> needed)
        val launch = context.packageManager.getLaunchIntentForPackage(store) ?: return false
        return start(context, launch)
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
