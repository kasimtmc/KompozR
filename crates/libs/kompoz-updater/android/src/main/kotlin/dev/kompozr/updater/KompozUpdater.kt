package dev.kompozr.updater

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.util.Log
import dev.kompozr.KompozRuntime

/**
 * What KompozR's app updater (kompoz-updater, its install/android the native side) asks of Android besides the APK's
 * install, which is the package installer's (`:kompoz-package-installer`'s KompozPackageInstaller, the updater's
 * dependency):
 *
 * - [installer], [abis]: the app's installer of record (a store's copy updates from its store: [openStore]) and the
 *   device's ABIs (the APK's choice).
 *
 * This module's manifest (`:kompoz-updater`, merged into the app's) declares UPDATE_PACKAGES_WITHOUT_USER_ACTION (what
 * makes Android 12+'s `USER_ACTION_NOT_REQUIRED` count). Texts cross JNI as UTF-8 byte arrays.
 */
internal object KompozUpdater {
    private const val TAG = "kompoz"

    private fun context(): Context? = KompozRuntime.applicationContext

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
}
