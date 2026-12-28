package dev.kompozr.wallpaper.color.scheme

import android.app.WallpaperManager
import android.os.Handler
import android.os.Looper
import dev.kompozr.KompozRuntime

/**
 * The wallpaper's colors for KompozR's wallpaper palettes (kompoz-wallpaper-color-scheme; its Rust `android` module,
 * the native side, makes the palettes): the colors WallpaperManager picked from the wallpaper (primary, secondary,
 * tertiary), and its listener calling back as they change. Called by name, on the UI thread. (Stage 20: the core's
 * KompozServices' until then; the system's own colors, Android 12's, stay the core's.)
 */
@Suppress("unused") // (the app's)
internal object KompozWallpaperColorScheme {
    private var listener: WallpaperManager.OnColorsChangedListener? = null

    private fun manager(): WallpaperManager? = KompozRuntime.applicationContext?.let {
        try {
            WallpaperManager.getInstance(it)
        } catch (e: RuntimeException) {
            null
        }
    }

    /** The wallpaper's colours as the system picked them (primary, secondary, tertiary; 0: none); null: none. */
    @JvmStatic
    fun colors(): IntArray? = try {
        manager()?.getWallpaperColors(WallpaperManager.FLAG_SYSTEM)?.let {
            intArrayOf(it.primaryColor.toArgb(), it.secondaryColor?.toArgb() ?: 0, it.tertiaryColor?.toArgb() ?: 0)
        }
    } catch (e: RuntimeException) {
        null
    }

    /** Followed (`on`: `nativeChanged` called on the main thread as the colors change) or not any more. */
    @JvmStatic
    fun follow(on: Boolean) {
        val manager = manager() ?: return
        listener?.let { manager.removeOnColorsChangedListener(it) }
        listener = null
        if (on) {
            listener = WallpaperManager.OnColorsChangedListener { _, _ -> nativeChanged() }.also {
                manager.addOnColorsChangedListener(it, Handler(Looper.getMainLooper()))
            }
        }
    }

    @JvmStatic
    private external fun nativeChanged()
}
