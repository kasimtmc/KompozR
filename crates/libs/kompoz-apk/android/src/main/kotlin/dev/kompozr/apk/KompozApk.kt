package dev.kompozr.apk

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Build
import dev.kompozr.KompozRuntime
import java.io.ByteArrayOutputStream

/**
 * An APK's details for KompozR's APK library (kompoz-apk, its android.rs the native side): PackageManager's
 * `getPackageArchiveInfo` with `GET_PERMISSIONS`, the archive's `sourceDir` and `publicSourceDir` set to the file (so
 * that `loadLabel` and `loadIcon` read the APK's own resources, not an installed package's).
 *
 * [info]'s answer: texts each ended by a NUL — `ok`, the package name, the label, the version's name, the version
 * code, the minimum and target SDK levels, then each permission —, or `invalid`, or what failed (kompoz-apk's
 * decode.rs reads it). [icon]: the icon drawn into a bitmap of the size asked for, a PNG (empty: none). Paths cross
 * JNI as UTF-8 byte arrays. No permission of its own: the app reads only the files it may.
 */
internal object KompozApk {
    private fun context(): Context? = KompozRuntime.applicationContext

    private fun ByteArray.utf8() = toString(Charsets.UTF_8)

    private fun archive(context: Context, path: String): PackageInfo? {
        val pm = context.packageManager
        val info = if (Build.VERSION.SDK_INT >= 33) {
            pm.getPackageArchiveInfo(path, PackageManager.PackageInfoFlags.of(PackageManager.GET_PERMISSIONS.toLong()))
        } else {
            @Suppress("DEPRECATION")
            pm.getPackageArchiveInfo(path, PackageManager.GET_PERMISSIONS)
        } ?: return null
        info.applicationInfo?.let {
            it.sourceDir = path
            it.publicSourceDir = path
        }
        return info
    }

    private fun answer(vararg texts: String): ByteArray {
        val out = StringBuilder()
        for (t in texts) out.append(t).append('\u0000')
        return out.toString().toByteArray()
    }

    /** What the APK at [path] is (the texts above). */
    @JvmStatic
    fun info(path: ByteArray): ByteArray {
        val context = context() ?: return answer("no context")
        return try {
            val info = archive(context, path.utf8()) ?: return answer("invalid")
            val app = info.applicationInfo
            val label = app?.loadLabel(context.packageManager)?.toString() ?: info.packageName
            val code = if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else {
                @Suppress("DEPRECATION")
                info.versionCode.toLong()
            }
            val fields = mutableListOf(
                "ok",
                info.packageName,
                label,
                info.versionName.orEmpty(),
                code.toString(),
                (app?.minSdkVersion ?: 0).toString(),
                (app?.targetSdkVersion ?: 0).toString(),
            )
            info.requestedPermissions?.let { fields.addAll(it) }
            answer(*fields.toTypedArray())
        } catch (e: Exception) {
            answer(e.toString())
        }
    }

    /** The APK at [path]'s icon drawn [size] pixels square, a PNG; empty where it has none. */
    @JvmStatic
    fun icon(path: ByteArray, size: Int): ByteArray {
        val context = context() ?: return ByteArray(0)
        return try {
            val app = archive(context, path.utf8())?.applicationInfo ?: return ByteArray(0)
            val drawable = app.loadIcon(context.packageManager)
            val side = size.coerceIn(1, 1024)
            val bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
            drawable.setBounds(0, 0, side, side)
            drawable.draw(Canvas(bitmap))
            val out = ByteArrayOutputStream()
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
            bitmap.recycle()
            out.toByteArray()
        } catch (e: Exception) {
            ByteArray(0)
        }
    }
}
