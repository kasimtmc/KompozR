package dev.kompozr.wallpaper

import android.app.WallpaperManager
import android.util.Log
import dev.kompozr.KompozRuntime
import java.io.File
import java.io.IOException

/**
 * "Set as wallpaper" for KompozR's kompoz-wallpaper (its Rust `android` module the native side): whether the app may
 * set the wallpaper ([isAllowed]: `WallpaperManager.isWallpaperSupported` and `isSetWallpaperAllowed`, which a
 * device policy may forbid) and a picture's file made the home screen's, the lock screen's or both's
 * ([setWallpaper]: `setStream` with `FLAG_SYSTEM`, `FLAG_LOCK`, both).
 *
 * Called from native code on a worker thread (decoding a large picture takes a while). Texts cross JNI as UTF-8 byte
 * arrays. android.permission.SET_WALLPAPER is declared by this module's manifest.
 */
@Suppress("unused") // (the app's)
internal object KompozWallpaper {
    private const val TAG = "kompoz"

    private fun manager(): WallpaperManager? =
        KompozRuntime.applicationContext?.let { WallpaperManager.getInstance(it) }

    /** Whether this app may set the wallpaper here. */
    @JvmStatic
    fun isAllowed(): Boolean {
        val wm = manager() ?: return false
        return wm.isWallpaperSupported && wm.isSetWallpaperAllowed
    }

    /** The picture at `path` made the wallpaper of `which` (FLAG_SYSTEM, FLAG_LOCK): `ok`, `not allowed`, else why not. */
    @JvmStatic
    fun setWallpaper(path: ByteArray, which: Int): ByteArray {
        val answer = try {
            val wm = manager()
            if (wm == null || !wm.isWallpaperSupported || !wm.isSetWallpaperAllowed) {
                "not allowed"
            } else {
                File(path.toString(Charsets.UTF_8)).inputStream().use { wm.setStream(it, null, true, which) }
                "ok"
            }
        } catch (e: SecurityException) {
            Log.e(TAG, "kompoz: the wallpaper wasn't set (the SET_WALLPAPER permission): $e")
            "not allowed"
        } catch (e: IOException) {
            e.message ?: e.toString()
        }
        return answer.toByteArray(Charsets.UTF_8)
    }
}
