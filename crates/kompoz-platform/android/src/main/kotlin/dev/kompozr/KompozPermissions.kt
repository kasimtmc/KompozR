package dev.kompozr

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.Settings
import android.util.Log

/**
 * The app's run-time permissions for KompozR's Permissions (kompoz-ui's permissions; kompoz-platform's
 * android::permissions its native side), the camera's and the notifications' among them: whether the app holds one
 * ([status]), asking the user for several at once from a transparent activity of this library's ([Request]: the
 * system's dialogs, then for all files access its settings page, the answer given as the user comes back), and the
 * app's page of the system's settings ([openSettings], its closing told).
 *
 * The answers ([GRANTED], [NOT_DETERMINED], [DENIED]: the user may be asked again, the system suggests saying why;
 * [DENIED_PERMANENTLY]: only the settings grant it now; [UNAVAILABLE]: the app's manifest doesn't declare it). The
 * user's first answer to each is remembered (a preference) to tell "not asked" from "denied for good", which Android
 * reports alike. All files access (MANAGE_EXTERNAL_STORAGE) is `Environment.isExternalStorageManager()` from Android 11,
 * the storage permissions on Android 10; POST_NOTIFICATIONS before Android 13 is whether the app's notifications are
 * on (the settings turn them on).
 *
 * Texts cross JNI as UTF-8 byte arrays, a list of them as one, each ended by a NUL.
 */
internal object KompozPermissions {
    private const val TAG = "kompoz"
    const val GRANTED = 0
    const val NOT_DETERMINED = 1
    const val DENIED = 2
    const val DENIED_PERMANENTLY = 3
    const val UNAVAILABLE = 4

    private const val PREFERENCES = "dev.kompozr.permissions"
    /** The camera's own preference before stage 19 (its first answer kept there). */
    private const val CAMERA_PREFERENCES = "dev.kompozr.camera"
    private const val ALL_FILES = "android.permission.MANAGE_EXTERNAL_STORAGE"

    @JvmStatic external fun nativeOnResult(request: Long, codes: IntArray)
    @JvmStatic external fun nativeOnSettingsClosed(request: Long)

    private fun context(): Context? = KompozFiles.context

    private fun ByteArray.utf8() = toString(Charsets.UTF_8)

    /** A list of names as native code sends it (each ended by a NUL). */
    private fun ByteArray.names(): List<String> = utf8().split('\u0000').filter { it.isNotEmpty() }

    private fun declared(context: Context, permission: String): Boolean = try {
        @Suppress("DEPRECATION")
        val info = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        info.requestedPermissions?.contains(permission) == true
    } catch (e: PackageManager.NameNotFoundException) {
        false
    }

    private fun asked(context: Context, permission: String): Boolean {
        if (context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE).getBoolean(permission, false)) return true
        return permission == Manifest.permission.CAMERA &&
            context.getSharedPreferences(CAMERA_PREFERENCES, Context.MODE_PRIVATE).getBoolean("asked", false)
    }

    private fun setAsked(context: Context, permissions: Collection<String>) {
        val editor = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE).edit()
        for (p in permissions) editor.putBoolean(p, true)
        editor.apply()
    }

    /** What all files access is asked as on Android 10 (the storage permissions). */
    private val legacyStorage = listOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE)

    /** [status], for native code. */
    @JvmStatic
    fun status(permission: ByteArray): Int = status(permission.utf8())

    /** Whether the app holds `permission`, as the native side's codes. */
    fun status(permission: String): Int {
        val context = context() ?: return UNAVAILABLE
        if (permission == ALL_FILES) return allFilesStatus(context)
        if (permission == Manifest.permission.POST_NOTIFICATIONS && Build.VERSION.SDK_INT < 33) {
            val on = context.getSystemService(NotificationManager::class.java)?.areNotificationsEnabled() == true
            return if (on) GRANTED else DENIED_PERMANENTLY
        }
        if (!declared(context, permission)) {
            Log.e(TAG, "kompoz: $permission isn't declared in the app's AndroidManifest.xml " +
                "(<uses-permission android:name=\"$permission\" />): it can't be asked for")
            return UNAVAILABLE
        }
        if (context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED) return GRANTED
        val activity = KompozFiles.activity.get()
        if (activity?.shouldShowRequestPermissionRationale(permission) == true) return DENIED
        return if (asked(context, permission)) DENIED_PERMANENTLY else NOT_DETERMINED
    }

    private fun allFilesStatus(context: Context): Int {
        if (Build.VERSION.SDK_INT < 30) {
            val each = legacyStorage.map { status(it) }
            return each.firstOrNull { it != GRANTED } ?: GRANTED
        }
        if (Environment.isExternalStorageManager()) return GRANTED
        if (!declared(context, ALL_FILES)) {
            Log.e(TAG, "kompoz: all files access needs <uses-permission android:name=\"$ALL_FILES\" /> in the " +
                "app's AndroidManifest.xml")
            return UNAVAILABLE
        }
        // (a switch in the settings: never denied for good)
        return if (asked(context, ALL_FILES)) DENIED else NOT_DETERMINED
    }

    /**
     * Asks the user for `permissions` (a list): the answer comes to nativeOnResult with `request`, each one's code in
     * their order. Without an activity to ask from (the app's UI gone), at once with the statuses now.
     */
    @JvmStatic
    fun request(request: Long, permissions: ByteArray) {
        val names = permissions.names()
        val activity = KompozFiles.activity.get()
        if (activity == null || activity.isFinishing) {
            nativeOnResult(request, IntArray(names.size) { status(names[it]) })
            return
        }
        val intent = Intent(activity, Request::class.java)
            .putExtra(EXTRA_REQUEST, request)
            .putExtra(EXTRA_PERMISSIONS, names.toTypedArray())
        activity.startActivity(intent)
        @Suppress("DEPRECATION")
        activity.overridePendingTransition(0, 0)
    }

    /** The app's page of the system's settings: whether it opened; its closing told to nativeOnSettingsClosed. */
    @JvmStatic
    fun openSettings(request: Long): Boolean {
        val activity = KompozFiles.activity.get()
        if (activity == null || activity.isFinishing) {
            // (from a service: opened in a task of its own, its closing not seen — told at once)
            val context = context() ?: return false
            return try {
                context.startActivity(detailsIntent(context).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                nativeOnSettingsClosed(request)
                true
            } catch (e: ActivityNotFoundException) {
                false
            }
        }
        activity.startActivity(Intent(activity, Request::class.java).putExtra(EXTRA_REQUEST, request)
            .putExtra(EXTRA_SETTINGS, true))
        @Suppress("DEPRECATION")
        activity.overridePendingTransition(0, 0)
        return true
    }

    private fun detailsIntent(context: Context) =
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))

    private const val EXTRA_REQUEST = "dev.kompozr.permissions.request"
    private const val EXTRA_PERMISSIONS = "dev.kompozr.permissions.names"
    private const val EXTRA_SETTINGS = "dev.kompozr.permissions.settings"
    private const val ASK = 1
    private const val ALL_FILES_PAGE = 2
    private const val SETTINGS_PAGE = 3

    /**
     * The transparent activity that asks (finishing as it has its answer): the system's permission dialogs for the
     * run-time permissions, then all files access's settings page where it was asked for and isn't granted; or the
     * app's settings page alone. Made again meanwhile (the screen turned), the answers still come to it.
     */
    class Request : Activity() {
        private var request = 0L
        private var answered = false
        /** Each permission's answer from the dialogs (none: interrupted). */
        private var results: Map<String, Boolean>? = null

        private val permissions: List<String> by lazy {
            intent.getStringArrayExtra(EXTRA_PERMISSIONS)?.toList() ?: emptyList()
        }

        override fun onCreate(savedInstanceState: Bundle?) {
            super.onCreate(savedInstanceState)
            request = intent.getLongExtra(EXTRA_REQUEST, 0)
            if (savedInstanceState != null) {
                @Suppress("UNCHECKED_CAST", "DEPRECATION")
                results = savedInstanceState.getSerializable("results") as? HashMap<String, Boolean>
                return // (the system's dialog or page is still up: its result comes here)
            }
            if (intent.getBooleanExtra(EXTRA_SETTINGS, false)) {
                page(detailsIntent(this), SETTINGS_PAGE)
                return
            }
            val runtime = LinkedHashSet<String>()
            for (p in permissions) {
                when {
                    p == ALL_FILES && Build.VERSION.SDK_INT < 30 -> runtime.addAll(legacyStorage)
                    p == ALL_FILES -> {}
                    p == Manifest.permission.POST_NOTIFICATIONS && Build.VERSION.SDK_INT < 33 -> {}
                    else -> runtime.add(p)
                }
            }
            runtime.removeAll { checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }
            if (runtime.isEmpty()) afterDialogs() else requestPermissions(runtime.toTypedArray(), ASK)
        }

        override fun onSaveInstanceState(outState: Bundle) {
            super.onSaveInstanceState(outState)
            results?.let { outState.putSerializable("results", HashMap(it)) }
        }

        override fun onRequestPermissionsResult(requestCode: Int, asked: Array<out String>, grants: IntArray) {
            super.onRequestPermissionsResult(requestCode, asked, grants)
            // (an empty answer: the request was interrupted, nothing was decided)
            if (grants.isNotEmpty()) {
                setAsked(this, asked.toList())
                results = asked.indices.associate { asked[it] to (grants[it] == PackageManager.PERMISSION_GRANTED) }
            }
            afterDialogs()
        }

        /** The dialogs answered: all files access's page next where it is wanted, else the answer. */
        private fun afterDialogs() {
            if (ALL_FILES in permissions && Build.VERSION.SDK_INT >= 30 && !Environment.isExternalStorageManager()) {
                setAsked(this, listOf(ALL_FILES))
                val own = Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.fromParts("package", packageName, null))
                if (page(own, ALL_FILES_PAGE, Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))) return
            }
            answer()
        }

        /** Opens a settings page for its result (`fallback` where there is no such page): whether it opened. */
        private fun page(intent: Intent, code: Int, fallback: Intent? = null): Boolean {
            for (i in listOfNotNull(intent, fallback)) {
                try {
                    @Suppress("DEPRECATION")
                    startActivityForResult(i, code)
                    return true
                } catch (e: ActivityNotFoundException) {
                    Log.w(TAG, "kompoz: no settings page ${i.action}")
                }
            }
            if (code == SETTINGS_PAGE) settingsClosed() else answer()
            return false
        }

        @Deprecated("Deprecated in Java")
        override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
            @Suppress("DEPRECATION")
            super.onActivityResult(requestCode, resultCode, data)
            if (requestCode == SETTINGS_PAGE) settingsClosed() else answer()
        }

        /** Each permission's code: from the dialogs' answers where they gave one, else as it is now. */
        private fun answer() {
            if (answered) return
            answered = true
            val given = results
            val codes = IntArray(permissions.size) { i ->
                val p = permissions[i]
                val granted = given?.get(p)
                when {
                    p == ALL_FILES || granted == null -> status(p)
                    granted -> GRANTED
                    shouldShowRequestPermissionRationale(p) -> DENIED
                    else -> DENIED_PERMANENTLY
                }
            }
            nativeOnResult(request, codes)
            done()
        }

        private fun settingsClosed() {
            if (answered) return
            answered = true
            nativeOnSettingsClosed(request)
            done()
        }

        private fun done() {
            finish()
            @Suppress("DEPRECATION")
            overridePendingTransition(0, 0)
        }

        override fun onDestroy() {
            // (gone without an answer: the statuses read again)
            if (!answered && isFinishing) {
                answered = true
                if (intent.getBooleanExtra(EXTRA_SETTINGS, false)) nativeOnSettingsClosed(request)
                else nativeOnResult(request, IntArray(0))
            }
            super.onDestroy()
        }
    }
}
