package dev.kompozr

import android.annotation.TargetApi
import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Resources
import android.graphics.Rect
import android.graphics.drawable.Icon
import android.os.Build
import android.util.Log
import android.util.Rational
import android.view.Display
import android.view.SurfaceControl
import android.view.SurfaceHolder
import android.view.View
import android.view.WindowManager
import android.view.WindowInsets
import android.view.WindowInsetsController
import java.nio.ByteBuffer
import java.security.SecureRandom
import java.util.function.Consumer

/**
 * What a KompozR app asks of its activity's window for a video (kompoz-ui's activity window, kompoz-lifecycle's
 * activity): picture-in-picture — entered, its parameters set (Android's PictureInPictureParams: aspect ratio,
 * source rect hint, auto-enter, seamless resize, title, actions), its actions' presses (their PendingIntents' are
 * broadcasts to this class's own receiver, not exported, each with a token of the process's) and whether the activity
 * is in it told back —, the window's screen brightness, the orientation the activity asks for (its own again when the
 * app asks for none), the system bars hidden (immersive, as androidx's WindowInsetsControllerCompat hides them), the
 * window kept out of screenshots, the recents screen's picture of it, and whether it is the top resumed activity.
 *
 * Its methods `enterPictureInPicture`, `setPictureInPictureParams`, `maxPictureInPictureActions`,
 * `requestedOrientation`, `setRequestedOrientation`, `setScreenBrightness`, `setSystemBarsHidden`, `setSecure` and
 * `setRecentsScreenshotEnabled` are the app's to call (by name, from the native side, on this thread); KompozActivity tells it of picture-in-picture and of the user
 * leaving.
 */
internal class KompozWindow(private val activity: KompozActivity, private val view: KompozView) {
    /** The orientation the activity had (its manifest's): what it asks for when the app asks for none. */
    private val ownOrientation = activity.requestedOrientation

    /** The parameters as last given (what entering by itself on an older Android enters with). */
    private var params: PictureInPictureParams? = null
    private var autoEnter = false

    private val actionName = activity.packageName + ".KOMPOZ_PICTURE_IN_PICTURE_ACTION"
    private val token = SecureRandom().nextLong()
    private var receiver: BroadcastReceiver? = null

    /** While the window is in HDR (Android 14). */
    private var hdr: Hdr34? = null

    /** Listens for its actions' presses (as the activity is created). */
    fun start() {
        receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.getLongExtra(EXTRA_TOKEN, 0L) != token) return
                nativePictureInPictureAction(view, intent.getLongExtra(EXTRA_ACTION, 0L))
            }
        }.also {
            val filter = IntentFilter(actionName)
            if (Build.VERSION.SDK_INT >= 33) activity.registerReceiver(it, filter, Context.RECEIVER_NOT_EXPORTED)
            else activity.registerReceiver(it, filter)
        }
    }

    /** Stops listening (as the activity is destroyed). */
    fun stop() {
        receiver?.let { activity.unregisterReceiver(it) }
        receiver = null
        if (Build.VERSION.SDK_INT >= 34) hdr?.stop()
        hdr = null
    }

    // ---- Called by the activity ----

    fun pictureInPictureModeChanged(inPictureInPicture: Boolean) =
        nativePictureInPictureModeChanged(view, inPictureInPicture)

    private var isTopResumed = false

    fun topResumed(topResumed: Boolean, multiWindow: Boolean) {
        isTopResumed = topResumed
        nativeTopResumedActivityChanged(view, topResumed, multiWindow)
    }

    fun multiWindowModeChanged(multiWindow: Boolean) = nativeTopResumedActivityChanged(view, isTopResumed, multiWindow)

    /** The user leaving the app (`onUserLeaveHint`): picture-in-picture entered where the parameters say so and the
     * system doesn't by itself (before Android 12, as Android's guidance does). */
    fun userLeaveHint() {
        if (Build.VERSION.SDK_INT < 31 && autoEnter) params?.let { enter(it) }
    }

    // ---- Called by the app ----

    /** Picture-in-picture entered with these parameters (the native side's encoding): whether the system did. */
    @Suppress("unused") // (the app's)
    fun enterPictureInPicture(encoded: ByteArray): Boolean {
        val p = decode(encoded) ?: return false
        params = p
        return enter(p)
    }

    private fun enter(p: PictureInPictureParams): Boolean = try {
        val entered = activity.enterPictureInPictureMode(p)
        if (!entered) Log.w("kompoz", "picture-in-picture refused by the system (the activity not resumed, or leaving it)")
        entered
    } catch (e: RuntimeException) { // (IllegalStateException: not resumed, or no supportsPictureInPicture in the manifest)
        Log.w("kompoz", "picture-in-picture refused: $e")
        false
    }

    /** The activity's picture-in-picture parameters from now on. */
    @Suppress("unused") // (the app's)
    fun setPictureInPictureParams(encoded: ByteArray) {
        val p = decode(encoded) ?: return
        params = p
        try {
            activity.setPictureInPictureParams(p)
        } catch (e: RuntimeException) {
            Log.w("kompoz", "picture-in-picture parameters refused: $e")
        }
    }

    @Suppress("unused") // (the app's)
    fun maxPictureInPictureActions(): Int = try {
        activity.maxNumPictureInPictureActions
    } catch (e: RuntimeException) {
        0
    }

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

    // ---- The parameters (kompoz-platform's android::window encoding) ----

    /** The parameters the native side encoded (null: not readable; logged). */
    private fun decode(encoded: ByteArray): PictureInPictureParams? = try {
        val b = ByteBuffer.wrap(encoded)
        val flags = b.int
        val aspect = Rational(b.int, b.int)
        val expanded = Rational(b.int, b.int)
        val hint = Rect(b.int, b.int, b.int, b.int)
        val title = string(b)
        val subtitle = string(b)
        val actions = (0 until b.int).map { action(b) }
        val close = if (flags and HAS_CLOSE != 0) action(b) else null
        val builder = PictureInPictureParams.Builder()
        if (flags and HAS_ASPECT != 0) builder.setAspectRatio(clamped(aspect))
        if (flags and HAS_HINT != 0) builder.setSourceRectHint(hint)
        if (flags and HAS_ACTIONS != 0) builder.setActions(actions)
        autoEnter = flags and AUTO_ENTER != 0
        if (Build.VERSION.SDK_INT >= 31) {
            if (flags and AUTO_ENTER_SET != 0) Api31.autoEnter(builder, autoEnter)
            if (flags and SEAMLESS_SET != 0) Api31.seamless(builder, flags and SEAMLESS != 0)
        }
        if (Build.VERSION.SDK_INT >= 33) {
            if (flags and HAS_EXPANDED != 0) Api33.expanded(builder, expanded)
            if (flags and HAS_TITLE != 0) Api33.title(builder, title)
            if (flags and HAS_SUBTITLE != 0) Api33.subtitle(builder, subtitle)
            if (close != null) Api33.close(builder, close)
        }
        builder.build()
    } catch (e: RuntimeException) {
        Log.w("kompoz", "picture-in-picture parameters not readable: $e")
        null
    }

    /** An aspect ratio Android takes (1:2.39 to 2.39:1: it throws for one outside). */
    private fun clamped(r: Rational): Rational {
        val v = r.toFloat()
        return when {
            r.isNaN || r.isInfinite || r.isZero -> Rational(1, 1)
            v > MAX_ASPECT -> Rational(239, 100)
            v < 1 / MAX_ASPECT -> Rational(100, 239)
            else -> r
        }
    }

    private fun string(b: ByteBuffer): String {
        val bytes = ByteArray(b.int)
        b.get(bytes)
        return bytes.toString(Charsets.UTF_8)
    }

    private fun action(b: ByteBuffer): RemoteAction {
        val id = b.long
        val flags = b.int
        val title = string(b)
        val description = string(b)
        val icon = when (b.int) {
            ICON_DATA -> {
                val data = ByteArray(b.int)
                b.get(data)
                Icon.createWithData(data, 0, data.size)
            }
            else -> resourceIcon(string(b), string(b))
        }
        val intent = Intent(actionName).setPackage(activity.packageName)
            .putExtra(EXTRA_ACTION, id).putExtra(EXTRA_TOKEN, token)
        val pending = PendingIntent.getBroadcast(
            activity, (id and 0x7fffffff).toInt(), intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        return RemoteAction(icon, title, description, pending).apply {
            isEnabled = flags and ACTION_ENABLED != 0
            setShouldShowIcon(flags and ACTION_SHOWS_ICON != 0)
        }
    }

    /** A drawable of `pkg` by its name ("android": the system's; else an installed package's, the app's own). */
    private fun resourceIcon(pkg: String, name: String): Icon {
        val resources = if (pkg == "android") Resources.getSystem() else activity.packageManager.getResourcesForApplication(pkg)
        var id = resources.getIdentifier(name, "drawable", pkg)
        if (id == 0) id = resources.getIdentifier(name, "mipmap", pkg)
        if (id == 0) throw IllegalArgumentException("no drawable $name in $pkg")
        return Icon.createWithResource(pkg, id)
    }

    @TargetApi(31)
    private object Api31 {
        fun autoEnter(b: PictureInPictureParams.Builder, on: Boolean) {
            b.setAutoEnterEnabled(on)
        }

        fun seamless(b: PictureInPictureParams.Builder, on: Boolean) {
            b.setSeamlessResizeEnabled(on)
        }
    }

    @TargetApi(33)
    private object Api33 {
        fun expanded(b: PictureInPictureParams.Builder, r: Rational) {
            b.setExpandedAspectRatio(r)
        }

        fun title(b: PictureInPictureParams.Builder, t: String) {
            b.setTitle(t)
        }

        fun subtitle(b: PictureInPictureParams.Builder, t: String) {
            b.setSubtitle(t)
        }

        fun close(b: PictureInPictureParams.Builder, a: RemoteAction) {
            b.setCloseAction(a)
        }
    }

    private external fun nativePictureInPictureModeChanged(view: KompozView, inPictureInPicture: Boolean)

    private external fun nativeHdrSdrRatio(view: KompozView)

    private external fun nativeTopResumedActivityChanged(view: KompozView, topResumed: Boolean, multiWindow: Boolean)

    private external fun nativePictureInPictureAction(view: KompozView, action: Long)

    companion object {
        private const val EXTRA_ACTION = "dev.kompozr.action"
        private const val EXTRA_TOKEN = "dev.kompozr.token"
        private const val ORIENTATION_UNSET = -2
        private const val MAX_ASPECT = 2.39f

        // The encoding's flags (kompoz-platform's android::window).
        private const val HAS_ASPECT = 1
        private const val HAS_EXPANDED = 2
        private const val HAS_HINT = 4
        private const val AUTO_ENTER_SET = 8
        private const val AUTO_ENTER = 16
        private const val SEAMLESS_SET = 32
        private const val SEAMLESS = 64
        private const val HAS_TITLE = 128
        private const val HAS_SUBTITLE = 256
        private const val HAS_CLOSE = 512
        private const val HAS_ACTIONS = 1024
        private const val ACTION_ENABLED = 1
        private const val ACTION_SHOWS_ICON = 2
        private const val ICON_DATA = 0
    }
}
