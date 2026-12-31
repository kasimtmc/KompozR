package dev.kompozr.content.picker

import android.app.Activity
import android.content.ClipData
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import dev.kompozr.KompozActivity
import dev.kompozr.KompozFileProvider
import dev.kompozr.KompozRuntime
import java.io.File

/**
 * The activity other apps' GET_CONTENT and OPEN_DOCUMENT requests start (this module's manifest's filters), in a
 * process of its own (`:kompozr_picker`): a KompozActivity, so the app's own UI runs in it and answers the request
 * (kompoz-content-picker's `content_request`, `finish_content_request`). Its library is the app's own (the
 * application's or the launcher activity's `dev.kompozr.library` meta-data, as KompozRuntime finds it).
 */
class KompozContentPickerActivity : KompozActivity() {
    override fun library(): String {
        val pm = packageManager
        val own = try {
            if (Build.VERSION.SDK_INT >= 33) {
                pm.getApplicationInfo(packageName, PackageManager.ApplicationInfoFlags.of(PackageManager.GET_META_DATA.toLong()))
            } else {
                @Suppress("DEPRECATION")
                pm.getApplicationInfo(packageName, PackageManager.GET_META_DATA)
            }.metaData?.getString(LIBRARY_META_DATA)
        } catch (e: PackageManager.NameNotFoundException) {
            null
        }
        if (own != null) return own
        val launcher = pm.getLaunchIntentForPackage(packageName)?.component ?: return "main"
        return try {
            if (Build.VERSION.SDK_INT >= 33) {
                pm.getActivityInfo(launcher, PackageManager.ComponentInfoFlags.of(PackageManager.GET_META_DATA.toLong()))
            } else {
                @Suppress("DEPRECATION")
                pm.getActivityInfo(launcher, PackageManager.GET_META_DATA)
            }.metaData?.getString(LIBRARY_META_DATA) ?: "main"
        } catch (e: PackageManager.NameNotFoundException) {
            "main"
        }
    }

    private companion object {
        const val LIBRARY_META_DATA = "dev.kompozr.library"
    }
}

/**
 * The request's native side for kompoz-content-picker (its android.rs): [request] says what the activity was started
 * for (texts each ended by a NUL: `get` or `open`, `1` where several are taken, `1` where only local ones, then each
 * MIME type; empty: no request), [finish] gives files back (their paths each ended by a NUL) as content URIs of
 * KompozR's file provider, readable by the asking app, and closes the activity, [cancel] closes it without. Answers:
 * `ok`, `no request`, or what failed.
 */
internal object KompozContentPicker {
    private fun picker(): KompozContentPickerActivity? = KompozRuntime.activity as? KompozContentPickerActivity

    private fun asked(activity: Activity): Boolean =
        activity.intent?.action == Intent.ACTION_GET_CONTENT || activity.intent?.action == Intent.ACTION_OPEN_DOCUMENT

    @JvmStatic
    fun request(): ByteArray {
        val activity = picker() ?: return ByteArray(0)
        if (!asked(activity)) return ByteArray(0)
        val intent = activity.intent
        val types = intent.getStringArrayExtra(Intent.EXTRA_MIME_TYPES)?.toList()
            ?: listOfNotNull(intent.type)
        val fields = mutableListOf(
            if (intent.action == Intent.ACTION_OPEN_DOCUMENT) "open" else "get",
            if (intent.getBooleanExtra(Intent.EXTRA_ALLOW_MULTIPLE, false)) "1" else "0",
            if (intent.getBooleanExtra(Intent.EXTRA_LOCAL_ONLY, false)) "1" else "0",
        )
        fields.addAll(types)
        val out = StringBuilder()
        for (f in fields) out.append(f).append('\u0000')
        return out.toString().toByteArray()
    }

    @JvmStatic
    fun finish(paths: ByteArray): ByteArray {
        val activity = picker() ?: return "no request".toByteArray()
        if (!asked(activity)) return "no request".toByteArray()
        return try {
            val files = paths.toString(Charsets.UTF_8).split('\u0000').filter { it.isNotEmpty() }
            val uris = files.map { KompozFileProvider.uriOf(activity, File(it)) }
            val result = Intent()
            if (uris.isNotEmpty()) {
                result.data = uris[0]
                val clip = ClipData.newRawUri(null, uris[0])
                for (uri in uris.drop(1)) clip.addItem(ClipData.Item(uri))
                result.clipData = clip
                result.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            activity.runOnUiThread {
                activity.setResult(if (uris.isEmpty()) Activity.RESULT_CANCELED else Activity.RESULT_OK, result)
                activity.finish()
            }
            "ok".toByteArray()
        } catch (e: Exception) {
            e.toString().toByteArray()
        }
    }

    @JvmStatic
    fun cancel(): ByteArray {
        val activity = picker() ?: return "no request".toByteArray()
        if (!asked(activity)) return "no request".toByteArray()
        activity.runOnUiThread {
            activity.setResult(Activity.RESULT_CANCELED)
            activity.finish()
        }
        return "ok".toByteArray()
    }
}
