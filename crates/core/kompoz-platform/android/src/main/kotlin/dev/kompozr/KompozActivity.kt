package dev.kompozr

import android.annotation.TargetApi
import android.app.Activity
import android.app.UiModeManager
import android.content.BroadcastReceiver
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.AssetManager
import android.content.res.Configuration
import android.content.res.Resources
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper

/**
 * The activity a KompozR app runs in: it loads the app's library (the Rust app,
 * whose `android_app!` registers the natives below as it loads; [KompozRuntime]), shows a [KompozView] drawn edge to edge
 * ([KompozInsets]), and tells the app its lifecycle, its configuration (kept across every configuration change: the
 * manifest's `configChanges`, the density's too), the display's refresh rate and the time zone as they change, the
 * links it is opened with (its launch intent's and each new one's: deep links), back ([KompozBack]), memory running
 * short, the top resumed activity and multi-window mode changing, picture-in-picture entered and left and the user leaving ([KompozWindow]), and its saved state across a
 * process death. The system's other services are [KompozServices]', [KompozClipboard]'s, [KompozDragAndDrop]'s and
 * [KompozWindow]'s. The app itself lives in native code, on this, the UI thread.
 *
 * Picture-in-picture is the app's to allow: `android:supportsPictureInPicture="true"` on its activity in the
 * manifest (with `configChanges` taking the size changes, as KompozR's activity's do).
 *
 * An app's activity is this class, or one of its own extending it (to add what it needs). The library's name is the
 * manifest's `dev.kompozr.library` meta-data on the activity ([library]), "main" without it.
 *
 * (stage 19) Made again while the process lives (a configuration change the manifest's `configChanges` doesn't take,
 * "Don't keep activities", the system destroying it in the background), the activity gets the same app back: its
 * composition with every state in it (remembered values, view models, coroutines, the navigation's back stack, the
 * text fields), drawn into the new window. Only after a process death is the app made again, from the saved state.
 *
 * (stage 20) The app's night mode (kompoz-ui's `set_default_night_mode`, [setAppNightMode]) is the app's
 * configuration's: from Android 12 the system's (`UiModeManager.setApplicationNightMode`, kept across launches), on
 * Android 10 and 11 the activity's own (its resources' configuration and its theme made again with it, as AndroidX
 * AppCompat's night mode does for an activity taking `uiMode` changes). Its theme's light or dark form
 * (`android:isLightTheme`, what the floating toolbar of its context menus and of the text selection takes its
 * DeviceDefault light or dark theme from) follows the configuration's night mode ([toolbarTheme]), whatever the
 * manifest's theme is.
 */
open class KompozActivity : Activity() {
    /** The app's view: its surface drawn into, its input. */
    protected lateinit var view: KompozView
        private set

    private lateinit var insets: KompozInsets
    private lateinit var back: KompozBack
    private lateinit var services: KompozServices
    private lateinit var windowControls: KompozWindow

    private var displayListener: DisplayManager.DisplayListener? = null
    private var timeZoneReceiver: BroadcastReceiver? = null

    /** The night mode the window's bars were last set up for. */
    private var dark = false

    /** (stage 20) The app's night mode on Android 10 and 11 (0 the system's, 1 light, 2 dark): [setAppNightMode]. */
    private var appNightMode = 0

    /** Back is leaving the app ([leaveBack]): the system's own. */
    private var leaving = false

    /** The library to load (without `lib` and `.so`): the activity's `dev.kompozr.library` meta-data, else "main". */
    protected open fun library(): String {
        val info = if (Build.VERSION.SDK_INT >= 33) {
            packageManager.getActivityInfo(
                componentName,
                PackageManager.ComponentInfoFlags.of(PackageManager.GET_META_DATA.toLong()),
            )
        } else {
            @Suppress("DEPRECATION")
            packageManager.getActivityInfo(componentName, PackageManager.GET_META_DATA)
        }
        return info.metaData?.getString(LIBRARY_META_DATA) ?: "main"
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // (stage 20) The APK's R classes checked where a debuggable app's launch asks (KompozResourcesCheck).
        KompozResourcesCheck.runIfAsked(this)
        // (stage 19) The app's library loaded (in a debuggable app a build `cargo xtask dev android` pushed into its
        // files: hot restart, the tool bringing the app back through a process death) and KompozR's process runtime
        // started, if the application or a service didn't already.
        KompozRuntime.ensureStarted(this, library())
        KompozContent.context = applicationContext
        KompozRuntime.activityCreated(this)
        view = KompozView(this)
        setContentView(view)
        view.requestFocus()
        insets = KompozInsets(this, view)
        dark = night(resources.configuration)
        insets.enableEdgeToEdge(dark)
        toolbarTheme(dark)
        back = KompozBack(this, view)
        services = KompozServices(this, view)
        windowControls = KompozWindow(this, view)
        nativeCreate(
            view,
            assets,
            filesDir.path.toByteArray(),
            getExternalFilesDir(null)?.path?.toByteArray(),
            cacheDir.path.toByteArray(),
            savedInstanceState?.getByteArray(STATE_KEY),
        )
        nativeServices(insets, back, services, KompozClipboard(this), KompozDragAndDrop(this, view), windowControls)
        services.start()
        windowControls.topResumed(false, isInMultiWindowMode) // (until the system says so, after onResume)
        configurationChanged()
        // (The launch intent's link once: an activity made again after a process death was there already, as
        // Navigation's saved `deepLinkHandled` says.)
        if (savedInstanceState == null) deepLink(intent)
        // (An intent of a library's that opened the app — a notification clicked —: told once, as its link is.)
        if (savedInstanceState == null) KompozRuntime.opened(intent)
        // The refresh rate changes without a configuration change (a display's mode, a phone's adaptive rate).
        val displays = getSystemService(DisplayManager::class.java)
        displayListener = object : DisplayManager.DisplayListener {
            override fun onDisplayAdded(displayId: Int) {}
            override fun onDisplayRemoved(displayId: Int) {}
            override fun onDisplayChanged(displayId: Int) = configurationChanged()
        }.also { displays.registerDisplayListener(it, Handler(Looper.getMainLooper())) }
        // The time zone changes without one too, and the user's 12/24-hour clock (told by ACTION_TIME_CHANGED).
        timeZoneReceiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = configurationChanged()
        }.also {
            val filter = IntentFilter(Intent.ACTION_TIMEZONE_CHANGED).apply { addAction(Intent.ACTION_TIME_CHANGED) }
            if (Build.VERSION.SDK_INT >= 33) registerReceiver(it, filter, RECEIVER_NOT_EXPORTED)
            else registerReceiver(it, filter)
        }
    }

    /**
     * The app's view, KompozR's (its surface drawn into, its input): what a KompozR library's view laid over it (a
     * WebView's page) gives the keyboard's focus back to.
     */
    fun kompozView(): KompozView = view

    /** The configuration as the app reads it, told again. */
    private fun configurationChanged() {
        nativeConfiguration(
            KompozConfiguration.values(this),
            KompozConfiguration.languages(resources.configuration),
            KompozConfiguration.timeZone(),
            KompozConfiguration.hourFormat(this),
        )
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        // (Android 10 and 11: the system's configuration with the app's night mode, the activity's again)
        val config = withAppNightMode(newConfig)
        super.onConfigurationChanged(config)
        // The bars' icons follow the night mode (until the app sets them), the toolbars' theme too.
        if (night(config) != dark) {
            dark = night(config)
            insets.enableEdgeToEdge(dark)
        }
        toolbarTheme(dark)
        configurationChanged()
    }

    /**
     * (stage 20) The app's night mode (kompoz-ui's `set_default_night_mode`): 0 the system's, 1 light (night mode
     * off), 2 dark (on). Android 12 and later: the system's for the app (`UiModeManager.setApplicationNightMode`,
     * kept across launches; the configuration change follows, `uiMode` among the manifest's `configChanges`). Android
     * 10 and 11: the activity's resources' configuration and its theme, at once.
     */
    internal fun setAppNightMode(mode: Int) {
        if (Build.VERSION.SDK_INT >= 31) {
            Api31.setApplicationNightMode(this, mode)
            return
        }
        appNightMode = mode
        val system = Configuration(resources.configuration).apply {
            uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or
                (Resources.getSystem().configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK)
        }
        val config = withAppNightMode(system)
        if (config.uiMode != resources.configuration.uiMode) onConfigurationChanged(config)
    }

    /**
     * (stage 20) Android 10 and 11: `config` with the app's night mode's bits (as it is where the app follows the
     * system), the activity's resources and theme made again with them where they change (AppCompat's
     * `updateResourcesConfigurationForNightMode`: the theme applied again, its DayNight resources the new ones).
     */
    private fun withAppNightMode(config: Configuration): Configuration {
        if (Build.VERSION.SDK_INT >= 31 || appNightMode == 0) return config
        val night = if (appNightMode == 2) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
        val wanted = Configuration(config).apply {
            uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or night
        }
        if (resources.configuration.uiMode != wanted.uiMode) {
            @Suppress("DEPRECATION")
            resources.updateConfiguration(wanted, resources.displayMetrics)
            val themeId = packageManager.getActivityInfo(componentName, 0).themeResource
            if (themeId != 0) {
                setTheme(themeId)
                theme.applyStyle(themeId, true)
            }
        }
        return wanted
    }

    /**
     * (stage 20) The activity's theme light or dark as the app is (`dark`): its `android:isLightTheme` made so where
     * the theme says otherwise (a manifest theme without a night form) — what the floating toolbar of the context
     * menus and of the text selection takes its DeviceDefault light or dark theme from.
     */
    internal fun toolbarTheme(dark: Boolean) {
        val a = theme.obtainStyledAttributes(intArrayOf(android.R.attr.isLightTheme))
        val light = try { a.getBoolean(0, true) } finally { a.recycle() }
        if (light == dark) theme.applyStyle(if (dark) R.style.KompozDarkTheme else R.style.KompozLightTheme, true)
    }

    @TargetApi(31)
    private object Api31 {
        fun setApplicationNightMode(activity: Activity, mode: Int) {
            val modes = activity.getSystemService(UiModeManager::class.java) ?: return
            modes.setApplicationNightMode(
                when (mode) {
                    1 -> UiModeManager.MODE_NIGHT_NO
                    2 -> UiModeManager.MODE_NIGHT_YES
                    else -> UiModeManager.MODE_NIGHT_AUTO
                },
            )
        }
    }

    private fun night(configuration: Configuration) =
        configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

    /**
     * The app started again (its launch mode keeps one activity; a link it is opened with among it): a later launch
     * for the app (its SecondInstanceHandler), the link a deep link the app goes to.
     */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        val link = if (intent.action == Intent.ACTION_VIEW) intent.dataString else null
        nativeNewIntent(link?.toByteArray())
        KompozRuntime.opened(intent)
    }

    /** An intent's link (a VIEW intent's data: `kompoz://…`, an http link the app's filters take) for the app. */
    private fun deepLink(intent: Intent?) {
        if (intent?.action != Intent.ACTION_VIEW) return
        val link = intent.dataString ?: return
        nativeDeepLink(link.toByteArray())
    }

    /**
     * The back key (Android 12 and older, or an app that didn't opt in to Android 13's callbacks): the app's, which
     * leaves the app ([leaveBack]) if nothing in it takes back.
     */
    @Deprecated("Android 13's OnBackInvokedCallback is KompozBack's; this is the older Androids' back key")
    @Suppress("DEPRECATION")
    override fun onBackPressed() {
        if (leaving) super.onBackPressed() else back.pressed()
    }

    /** Back nothing in the app took: the system's own (the activity finished, or its task moved back). */
    @Suppress("DEPRECATION")
    internal fun leaveBack() {
        leaving = true
        try {
            onBackPressed()
        } finally {
            leaving = false
        }
    }

    /** Picture-in-picture entered or left: the app told (its UI shows the content alone there). */
    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        windowControls.pictureInPictureModeChanged(isInPictureInPictureMode)
    }

    /**
     * The activity the user interacts with, or no longer: told apart from paused, which comes later (the swipe to the
     * recents screen) or not at all (another window of a split screen has the focus).
     */
    override fun onTopResumedActivityChanged(isTopResumedActivity: Boolean) {
        super.onTopResumedActivityChanged(isTopResumedActivity)
        windowControls.topResumed(isTopResumedActivity, isInMultiWindowMode)
    }

    override fun onMultiWindowModeChanged(isInMultiWindowMode: Boolean, newConfig: Configuration) {
        super.onMultiWindowModeChanged(isInMultiWindowMode, newConfig)
        windowControls.multiWindowModeChanged(isInMultiWindowMode)
    }

    /**
     * (stage 20 U2) Told as the user leaves the app (home, recents: `onUserLeaveHint`): kompoz-pip's, which enters
     * picture-in-picture by itself there where the app's parameters say so and the system doesn't (before Android 12).
     */
    @JvmField
    var userLeaveHintListener: Runnable? = null

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        userLeaveHintListener?.run()
    }

    /** (stage 20 U2) An action of the picture-in-picture window pressed, by its id: the app told (kompoz-pip's). */
    fun pictureInPictureAction(action: Long) = windowControls.pictureInPictureAction(action)

    override fun onStart() {
        super.onStart()
        nativeLifecycle(LIFECYCLE_WILL_ENTER_FOREGROUND)
    }

    override fun onResume() {
        super.onResume()
        nativeLifecycle(LIFECYCLE_DID_ENTER_FOREGROUND)
    }

    override fun onPause() {
        nativeLifecycle(LIFECYCLE_WILL_ENTER_BACKGROUND)
        super.onPause()
    }

    override fun onStop() {
        nativeLifecycle(LIFECYCLE_DID_ENTER_BACKGROUND)
        super.onStop()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        nativeLifecycle(if (hasFocus) LIFECYCLE_FOCUS_GAINED else LIFECYCLE_FOCUS_LOST)
    }

    /**
     * Memory short (the system running low while the app runs — Android 13 and older say so —, or the app in the
     * background where the system may end it): the GPU's caches let go. The app's UI hidden is no shortage.
     */
    @Suppress("DEPRECATION")
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        val short = level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW ||
            level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL ||
            level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND
        if (short) nativeLifecycle(LIFECYCLE_LOW_MEMORY)
    }

    @Deprecated("onTrimMemory's levels say more; the system still calls this when memory is out")
    @Suppress("DEPRECATION")
    override fun onLowMemory() {
        super.onLowMemory()
        nativeLifecycle(LIFECYCLE_LOW_MEMORY)
    }

    /** The app's state (Compose's saved instance state), for the system to give back after a process death. */
    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        nativeSaveState()?.let { outState.putByteArray(STATE_KEY, it) }
    }

    override fun onDestroy() {
        services.stop()
        windowControls.stop()
        displayListener?.let { getSystemService(DisplayManager::class.java).unregisterDisplayListener(it) }
        timeZoneReceiver?.let { unregisterReceiver(it) }
        // (stage 19) Finishing: the app ends. Not (made again in this process: a configuration change the activity
        // doesn't take, "Don't keep activities", the system reclaiming it while stopped): the app is kept, its whole
        // state with it, for the activity made next to attach to.
        nativeDestroy(isFinishing)
        super.onDestroy()
    }

    private external fun nativeCreate(
        view: KompozView,
        assets: AssetManager,
        filesDir: ByteArray,
        externalFilesDir: ByteArray?,
        cacheDir: ByteArray,
        savedState: ByteArray?,
    )

    private external fun nativeServices(
        insets: KompozInsets,
        back: KompozBack,
        services: KompozServices,
        clipboard: KompozClipboard,
        dragAndDrop: KompozDragAndDrop,
        window: KompozWindow,
    )

    private external fun nativeDeepLink(link: ByteArray)

    private external fun nativeNewIntent(link: ByteArray?)

    private external fun nativeConfiguration(
        values: FloatArray,
        languages: ByteArray,
        timeZone: ByteArray,
        hourFormat: Int,
    )

    private external fun nativeLifecycle(event: Int)

    private external fun nativeSaveState(): ByteArray?

    private external fun nativeDestroy(finishing: Boolean)

    companion object {
        /** The activity's meta-data naming the app's library. */
        const val LIBRARY_META_DATA = "dev.kompozr.library"

        /** Where the app's state is in the saved instance state. */
        private const val STATE_KEY = "dev.kompozr.state"

        // The lifecycle as the app hears it (kompoz-platform's android::app LIFECYCLE, in this order).
        private const val LIFECYCLE_WILL_ENTER_BACKGROUND = 0
        private const val LIFECYCLE_DID_ENTER_BACKGROUND = 1
        private const val LIFECYCLE_WILL_ENTER_FOREGROUND = 2
        private const val LIFECYCLE_DID_ENTER_FOREGROUND = 3
        private const val LIFECYCLE_LOW_MEMORY = 4
        private const val LIFECYCLE_FOCUS_GAINED = 5
        private const val LIFECYCLE_FOCUS_LOST = 6
    }
}
