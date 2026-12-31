package dev.kompozr.open.with

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ResolveInfo
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.util.Log
import dev.kompozr.KompozFileProvider
import dev.kompozr.KompozRuntime
import java.io.File

/**
 * "Open with" for KompozR's kompoz-open-with (its Rust `android` module the native side): the activities that view a
 * file of a type ([appsFor]: `ACTION_VIEW`, `queryIntentActivities` with `MATCH_DEFAULT_ONLY`, the default the one
 * `resolveActivity` names), an app's icon in pixels ([icon]), files opened with the activity chosen ([openWith]) and
 * the system's chooser ([chooseAppFor]: `Intent.createChooser`). A local file goes as a `content://` URI of KompozR's
 * file provider, read permission granted to the app that opens it; several files go as the intent's `ClipData` (its
 * data the first), for the apps that read more than one.
 *
 * Called from native code on a worker thread. Texts cross JNI as UTF-8 byte arrays; a list as texts each ended by a
 * NUL: per app its component (`package/.Activity`), its label, `1` for the default.
 */
internal object KompozOpenWith {
    private const val TAG = "kompoz"

    private fun context(): Context? = KompozRuntime.activity ?: KompozRuntime.applicationContext

    private fun text(bytes: ByteArray): String = bytes.toString(Charsets.UTF_8)

    private fun texts(bytes: ByteArray): List<String> =
        text(bytes).split('\u0000').dropLast(1)

    /** A file's URI for another app (KompozR's file provider's), or a URI of no file of that provider's. */
    private fun uriOf(context: Context, path: String): Uri =
        if (path.isEmpty()) {
            Uri.Builder().scheme("content").authority(KompozFileProvider.authority(context)).path("/").build()
        } else {
            KompozFileProvider.uriOf(context, File(path))
        }

    private fun viewIntent(context: Context, path: String, mimeType: String): Intent =
        Intent(Intent.ACTION_VIEW).setDataAndType(uriOf(context, path), mimeType)

    /** The activities that view a file at `path` (empty: any of the type) of `mimeType`, the default marked. */
    @JvmStatic
    fun appsFor(path: ByteArray, mimeType: ByteArray): ByteArray {
        val context = context() ?: return ByteArray(0)
        val pm = context.packageManager
        val intent = viewIntent(context, text(path), text(mimeType))
        val found: List<ResolveInfo> = pm.queryIntentActivities(intent, PackageManager.MATCH_DEFAULT_ONLY)
        // (no default: the system's resolver, Android's own package, would be shown)
        val default = pm.resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo
        val out = StringBuilder()
        for (r in found) {
            val a = r.activityInfo ?: continue
            val isDefault = default != null && default.packageName == a.packageName && default.name == a.name
            out.append(ComponentName(a.packageName, a.name).flattenToShortString()).append('\u0000')
            out.append(r.loadLabel(pm).toString().replace('\u0000', ' ')).append('\u0000')
            out.append(if (isDefault) "1" else "0").append('\u0000')
        }
        return out.toString().toByteArray(Charsets.UTF_8)
    }

    /** The icon of the activity `id`, `size` pixels square: its width, its height, its ARGB pixels; none if not found. */
    @JvmStatic
    fun icon(id: ByteArray, size: Int): IntArray? {
        val context = context() ?: return null
        val component = ComponentName.unflattenFromString(text(id)) ?: return null
        return try {
            val drawable = context.packageManager.getActivityIcon(component)
            val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
            drawable.setBounds(0, 0, size, size)
            drawable.draw(Canvas(bitmap))
            val pixels = IntArray(size * size)
            bitmap.getPixels(pixels, 0, size, 0, 0, size, size)
            bitmap.recycle()
            intArrayOf(size, size) + pixels
        } catch (e: PackageManager.NameNotFoundException) {
            null
        }
    }

    /** `paths` (NUL-ended texts; their types in `mimeTypes`) opened with the activity `id`: "ok", "no such app", or why not. */
    @JvmStatic
    fun openWith(id: ByteArray, paths: ByteArray, mimeTypes: ByteArray): ByteArray {
        val context = context() ?: return "no context".toByteArray()
        val component = ComponentName.unflattenFromString(text(id)) ?: return "no such app".toByteArray()
        val files = texts(paths)
        val types = texts(mimeTypes)
        if (files.isEmpty()) return "ok".toByteArray()
        val intent = viewIntent(context, files[0], types.firstOrNull() ?: "application/octet-stream")
            .setComponent(component)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        if (files.size > 1) {
            val clip = ClipData.newRawUri(null, uriOf(context, files[0]))
            for (f in files.drop(1)) clip.addItem(ClipData.Item(uriOf(context, f)))
            intent.clipData = clip
        }
        return start(context, intent)
    }

    /** The system's chooser of the apps that view the file at `path` (of `mimeType`): "ok", or why not. */
    @JvmStatic
    fun chooseAppFor(path: ByteArray, mimeType: ByteArray): ByteArray {
        val context = context() ?: return "no context".toByteArray()
        val view = viewIntent(context, text(path), text(mimeType)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        val chooser = Intent.createChooser(view, null)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        return start(context, chooser)
    }

    private fun start(context: Context, intent: Intent): ByteArray {
        val answer = try {
            context.startActivity(intent)
            "ok"
        } catch (e: ActivityNotFoundException) {
            "no such app"
        } catch (e: RuntimeException) {
            Log.w(TAG, "kompoz-open-with: ${intent.component} didn't start", e)
            e.toString()
        }
        return answer.toByteArray(Charsets.UTF_8)
    }
}
