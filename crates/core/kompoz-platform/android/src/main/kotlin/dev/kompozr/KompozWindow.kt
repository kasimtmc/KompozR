package dev.kompozr

import android.annotation.TargetApi
import android.os.Build
import android.view.Display
import android.view.SurfaceControl
import android.view.SurfaceHolder
import android.view.View
import android.view.WindowManager
import android.view.WindowInsets
import android.view.WindowInsetsController
import java.util.function.Consumer

/**
 * What a KompozR app asks of its activity's window for a video (kompoz-ui's activity window, kompoz-lifecycle's
 * activity): whether the activity is in picture-in-picture and its actions' presses told back (stage 20 U2: entering
 * it and its parameters kompoz-pip's, KompozPip, which hands the presses over through the activity), the window's
 * screen brightness, the orientation the activity asks for (its own again when the app asks for none), the system
 * bars hidden (immersive, as androidx's WindowInsetsControllerCompat hides them), the window kept out of screenshots,
 * the recents screen's picture of it, whether it is the top resumed activity, and (stage 20) the app's night mode.
 *
 * Its methods `requestedOrientation`, `setRequestedOrientation`, `setScreenBrightness`, `setSystemBarsHidden`,
 * `setSecure` and `setRecentsScreenshotEnabled` are the app's to call (by name, from the native side, on this
 * thread); KompozActivity tells it of picture-in-picture.
 */
internal class KompozWindow(private val activity: KompozActivity, private val view: KompozView) {
    /** The orientation the activity had (its manifest's): what it asks for when the app asks for none. */
    private val ownOrientation = activity.requestedOrientation

    /** While the window is in HDR (Android 14). */
    private var hdr: Hdr34? = null

    /** Stops what it follows (as the activity is destroyed). */
    fun stop() {
        if (Build.VERSION.SDK_INT >= 34) hdr?.stop()
        hdr = null
    }

    // ---- Called by the activity ----

    fun pictureInPictureModeChanged(inPictureInPicture: Boolean) =
        nativePictureInPictureModeChanged(view, inPictureInPicture)

    /** An action of the picture-in-picture window pressed, by its id (kompoz-pip's receiver, through the activity). */
    fun pictureInPictureAction(action: Long) = nativePictureInPictureAction(view, action)

    private var isTopResumed = false

    fun topResumed(topResumed: Boolean, multiWindow: Boolean) {
        isTopResumed = topResumed
        nativeTopResumedActivityChanged(view, topResumed, multiWindow)
    }

    fun multiWindowModeChanged(multiWindow: Boolean) = nativeTopResumedActivityChanged(view, isTopResumed, multiWindow)

    // ---- Called by the app ----

    @Suppress("unused") // (the app's)
    fun requestedOrientation(): Int = activity.requestedOrientation

    /** The orientation the activity asks for (`SCREEN_ORIENTATION_UNSET`, -2: its own again). */
    @Suppress("unused") // (the app's)
    fun setRequestedOrientation(orientation: Int) {
        val wanted = if (orientation == ORIENTATION_UNSET) ownOrientation else orientation
        if (activity.requestedOrientation != wanted) activity.requestedOrientation = wanted
    }

    /**
     * (stage 17 V7) The window in HDR or back (Window.colorMode: COLOR_MODE_HDR while an HDR video shows on an HDR
     * display — the renderer's swapchain then in an HDR color space —, the default otherwise). Meanwhile the app is told
     * of the display's HDR/SDR ratio as it changes (Android 14: what an Ultra HDR picture is drawn by). `extended`: the
     * swapchain is in extended sRGB, relative to SDR white, which asks the system for the range itself. `wide`: without
     * HDR, the window in a wide gamut (COLOR_MODE_WIDE_COLOR_GAMUT, its swapchain in Display P3).
     */
    @Suppress("unused") // (the app's)
    fun setHdr(on: Boolean, extended: Boolean, wide: Boolean) {
        if (Build.VERSION.SDK_INT >= 34) {
            hdr?.stop()
            hdr = if (on) Hdr34(activity, view, extended) { nativeHdrSdrRatio(view) } else null
        }
        if (Build.VERSION.SDK_INT < 26) return
        val mode = when {
            on -> android.content.pm.ActivityInfo.COLOR_MODE_HDR
            wide -> android.content.pm.ActivityInfo.COLOR_MODE_WIDE_COLOR_GAMUT
            else -> android.content.pm.ActivityInfo.COLOR_MODE_DEFAULT
        }
        if (activity.window.colorMode != mode) activity.window.colorMode = mode
    }

    /**
     * (stage 17 V7) What HDR the window's display shows (Display.getHdrCapabilities): `[is HDR (1 or 0), desired max
     * luminance, max average, min, the HDR/SDR ratio now (Android 14; 0 where unknown), then its HDR types]`.
     */
    @Suppress("unused", "DEPRECATION") // (the app's; the HDR types' array: Android 14 has another way, the same)
    fun hdrCapabilities(): FloatArray {
        val display = (if (Build.VERSION.SDK_INT >= 30) activity.display else activity.windowManager.defaultDisplay)
            ?: return floatArrayOf(0f, 0f, 0f, 0f, 0f)
        val hdr = Build.VERSION.SDK_INT >= 26 && display.isHdr
        val caps = display.hdrCapabilities
        val ratio = if (Build.VERSION.SDK_INT >= 34 && display.isHdrSdrRatioAvailable) display.hdrSdrRatio else 0f
        val types = caps?.supportedHdrTypes ?: intArrayOf()
        return floatArrayOf(
            if (hdr) 1f else 0f,
            caps?.desiredMaxLuminance ?: 0f,
            caps?.desiredMaxAverageLuminance ?: 0f,
            caps?.desiredMinLuminance ?: 0f,
            ratio,
        ) + FloatArray(types.size) { types[it].toFloat() }
    }

    /** Whether the window's screen shows a wide gamut, and the device apps' windows in one (1 or 0). */
    @Suppress("unused") // (the app's)
    fun wideColorGamut(): Int =
        if (Build.VERSION.SDK_INT >= 26 && activity.resources.configuration.isScreenWideColorGamut) 1 else 0

    /** Whether FLAG_SECURE is this class's (an app's activity may have set its own: that one stays). */
    private var secured = false

    /**
     * The window kept out of screenshots, recordings and the recents screen's picture (FLAG_SECURE), or no longer.
     * Before Android 12 a SurfaceView's surface isn't secure with its window: the app's and the external surfaces' are
     * made so themselves, after the native call under way (they are made again, which the app must hear of).
     */
    /**
     * (stage 20) The app's night mode (kompoz-ui's `set_default_night_mode`): 0 the system's, 1 light, 2 dark
     * (KompozActivity's `setAppNightMode`).
     */
    @Suppress("unused") // (the app's)
    fun setNightMode(mode: Int) = activity.setAppNightMode(mode)

    @Suppress("unused") // (the app's)
    fun setSecure(on: Boolean) {
        val window = activity.window
        if (on) {
            if (window.attributes.flags and WindowManager.LayoutParams.FLAG_SECURE == 0) {
                window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                secured = true
            }
        } else if (secured) {
            window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            secured = false
        }
        if (Build.VERSION.SDK_INT < 31) {
            view.post {
                view.setWindowSecure(on)
                KompozExternalSurface.Surfaces.setWindowSecure(activity, on)
            }
        }
    }

    /** Whether the system may keep a picture of the activity for the recents screen (Android 13). */
    @Suppress("unused") // (the app's)
    fun setRecentsScreenshotEnabled(enabled: Boolean) {
        if (Build.VERSION.SDK_INT >= 33) activity.setRecentsScreenshotEnabled(enabled)
    }

    /** The window's screen brightness (0 to 1; -1: the user's). */
    @Suppress("unused") // (the app's)
    fun setScreenBrightness(brightness: Float) {
        val attributes = activity.window.attributes
        if (attributes.screenBrightness == brightness) return
        attributes.screenBrightness = brightness
        activity.window.attributes = attributes
    }

    /**
     * The system bars hidden (`types`: 0 none — all shown again —, 1 the system bars, 2 the status bars, 3 the
     * navigation bars), shown again as `behavior` says (0 by a swipe for a while, over the app; 1 the system's
     * default), as androidx's WindowInsetsControllerCompat does on each Android.
     */
    @Suppress("unused") // (the app's)
    fun setSystemBarsHidden(types: Int, behavior: Int) {
        if (Build.VERSION.SDK_INT >= 30) Api30.systemBars(activity, types, behavior) else systemBars29(types, behavior)
    }

    @Suppress("DEPRECATION")
    private fun systemBars29(types: Int, behavior: Int) {
        val decor = activity.window.decorView
        val hiding = View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
            View.SYSTEM_UI_FLAG_IMMERSIVE or View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
        var flags = decor.systemUiVisibility and hiding.inv()
        if (types == 1 || types == 2) flags = flags or View.SYSTEM_UI_FLAG_FULLSCREEN
        if (types == 1 || types == 3) flags = flags or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
        if (types != 0) {
            flags = flags or if (behavior == 0) View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY else View.SYSTEM_UI_FLAG_IMMERSIVE
        }
        decor.systemUiVisibility = flags
    }

    /**
     * The display's HDR/SDR ratio followed, `changed` called as it does; with `extended`, the view's surface asking for as
     * much of it as there is, and saying what its frames are drawn for (again for each surface the view gets). The
     * SurfaceControl a SurfaceView gives is its container's, its buffers in a child's: whether the system takes the
     * ratio from there is the device's to show, which is why extended sRGB is asked for, not the default.
     */
    @TargetApi(34)
    private class Hdr34(
        activity: KompozActivity,
        private val view: KompozView,
        private val extended: Boolean,
        private val changed: () -> Unit,
    ) : SurfaceHolder.Callback {
        private val display = activity.display?.takeIf { it.isHdrSdrRatioAvailable }
        private val listener = Consumer<Display> { tell() }

        init {
            display?.registerHdrSdrRatioChangedListener(activity.mainExecutor, listener)
            if (extended) view.holder.addCallback(this)
            // (Not from within the app's own call: after it.)
            view.post { tell() }
        }

        fun stop() {
            display?.unregisterHdrSdrRatioChangedListener(listener)
            if (extended) {
                view.holder.removeCallback(this)
                ask(1f, 1f)
            }
            stopped = true
        }

        private var stopped = false

        private fun tell() {
            if (stopped) return
            askForRange()
            changed()
        }

        private fun askForRange() {
            val now = display ?: return
            if (extended) ask(now.hdrSdrRatio.coerceAtLeast(1f), if (Build.VERSION.SDK_INT >= 36) now.highestHdrSdrRatio.coerceAtLeast(1f) else 8f)
        }

        private fun ask(current: Float, desired: Float) {
            if (Build.VERSION.SDK_INT >= 35) view.setDesiredHdrHeadroom(if (desired > 1f) desired else 0f)
            val surface = view.surfaceControl?.takeIf { it.isValid } ?: return
            SurfaceControl.Transaction().use { it.setExtendedRangeBrightness(surface, current, desired).apply() }
        }

        override fun surfaceCreated(holder: SurfaceHolder) {}

        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = askForRange()

        override fun surfaceDestroyed(holder: SurfaceHolder) {}
    }

    @TargetApi(30)
    private object Api30 {
        fun systemBars(activity: KompozActivity, types: Int, behavior: Int) {
            val controller = activity.window.insetsController ?: return
            val all = WindowInsets.Type.systemBars()
            if (types == 0) {
                controller.show(all)
                controller.systemBarsBehavior = WindowInsetsController.BEHAVIOR_DEFAULT
                return
            }
            val hidden = when (types) {
                2 -> WindowInsets.Type.statusBars()
                3 -> WindowInsets.Type.navigationBars()
                else -> all
            }
            controller.systemBarsBehavior =
                if (behavior == 0) WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                else WindowInsetsController.BEHAVIOR_DEFAULT
            controller.show(all and hidden.inv())
            controller.hide(hidden)
        }
    }

    private external fun nativePictureInPictureModeChanged(view: KompozView, inPictureInPicture: Boolean)

    private external fun nativeHdrSdrRatio(view: KompozView)

    private external fun nativeTopResumedActivityChanged(view: KompozView, topResumed: Boolean, multiWindow: Boolean)

    private external fun nativePictureInPictureAction(view: KompozView, action: Long)

    companion object {
        private const val ORIENTATION_UNSET = -2
    }
}
