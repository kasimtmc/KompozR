package dev.kompozr

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.res.AssetManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import java.lang.ref.WeakReference

/**
 * (stage 19) KompozR's native side for the process, started without an activity as well as with one: the app's
 * library loaded (its `android_app!` registers the natives as it loads), then, on the main thread, what an app needs
 * whatever runs it — the assets, the cache, the files, the media engines' context, the main thread's queue Rust work
 * runs on (kompoz-platform's `android::runtime`) — and the app's process hook (`android_app!`'s `process = …`).
 *
 * [ensureStarted] is the entry point: KompozActivity calls it as it is created, [KompozApplication] as the process
 * starts, [KompozService] as a service of the app's is made, the notifications' receiver and service as the system
 * starts the process for them. An app's own component (a receiver, a worker, a tile) calls it before it needs Rust.
 * It may be called from any thread and any number of times: the library loads once, the rest is done once on the main
 * thread (posted there from another).
 *
 * The library's name: the application's `dev.kompozr.library` meta-data, else the launcher activity's (as
 * KompozActivity reads it), else "main". In a debuggable app, a build `cargo xtask dev android` pushed into the app's
 * files is loaded in its place.
 */
object KompozRuntime {
    /** The meta-data naming the app's library (on the application, or on the activity). */
    const val LIBRARY_META_DATA = "dev.kompozr.library"

    /** The library loaded (its name), once. */
    @Volatile
    private var loaded: String? = null

    /** The native side started (on the main thread), once. */
    @Volatile
    private var started = false

    /** KompozR started for the process of [context]: its library loaded (`library`: its name, else read as above). */
    @JvmStatic
    @JvmOverloads
    fun ensureStarted(context: Context, library: String? = null) {
        val app = context.applicationContext ?: context
        synchronized(this) {
            if (loaded == null) {
                val name = library ?: library(app)
                load(app, name)
                loaded = name
            }
        }
        KompozContent.context = app
        if (started) return
        if (Looper.myLooper() == Looper.getMainLooper()) start(app) else Handler(Looper.getMainLooper()).post { start(app) }
    }

    /**
     * The application's context once [ensureStarted] ran (null before): what a KompozR library's own Android code
     * (its Gradle module beside its crate) reaches the app through.
     */
    @JvmStatic
    val applicationContext: Context?
        get() = KompozContent.context

    /** The app's activity now (set as KompozActivity is created). */
    @Volatile
    private var currentActivity: WeakReference<KompozActivity> = WeakReference(null)

    /**
     * (stage 20) The app's activity while there is one (the KompozActivity made last; null before one, or once it is
     * gone): where a KompozR library's own Android code (its Gradle module beside its crate) shows its UI — lays out
     * its views over the app's ([KompozActivity.kompozView]: the WebView's pages), starts an activity of its own
     * (FileKit's dialogs, the authentication prompt's credential screen) or asks over it (a permission's dialog, the
     * camera's). The one public way for a library to reach the activity. Read on the main thread.
     */
    @JvmStatic
    val activity: KompozActivity?
        get() = currentActivity.get()

    /** [activity] set (KompozActivity, as it is created). */
    internal fun activityCreated(activity: KompozActivity) {
        currentActivity = WeakReference(activity)
    }

    /** The libraries' handlers of the intents that open the app ([addOpenedHandler]). */
    private val openedHandlers = java.util.concurrent.CopyOnWriteArrayList<(Intent) -> Unit>()

    /**
     * (stage 20) `handler` told each intent that opens the app's activity from now on (KompozActivity's first one,
     * not again as it is made anew after a process death, and each new one), on the main thread: where a KompozR
     * library hears that something of its own opened the app (kompoz-notifications: one of its notifications
     * clicked). A library adds it as its Kotlin side is loaded; the core names no library.
     */
    @JvmStatic
    fun addOpenedHandler(handler: (Intent) -> Unit) {
        openedHandlers.add(handler)
    }

    /** An intent that opened the app, told to the libraries' handlers (KompozActivity). */
    internal fun opened(intent: Intent?) {
        if (intent == null) return
        for (handler in openedHandlers) handler(intent)
    }

    /** Whether the native side started. */
    @JvmStatic
    fun isStarted(): Boolean = started

    private fun start(app: Context) {
        if (started) return
        started = true
        nativeStart(
            app,
            app.assets,
            app.filesDir.path.toByteArray(),
            app.getExternalFilesDir(null)?.path?.toByteArray(),
            app.cacheDir.path.toByteArray(),
        )
    }

    /** The library's name: the application's meta-data, the launcher activity's, else "main". */
    private fun library(context: Context): String {
        val pm = context.packageManager
        val own = try {
            if (Build.VERSION.SDK_INT >= 33) {
                pm.getApplicationInfo(context.packageName, PackageManager.ApplicationInfoFlags.of(PackageManager.GET_META_DATA.toLong()))
            } else {
                @Suppress("DEPRECATION")
                pm.getApplicationInfo(context.packageName, PackageManager.GET_META_DATA)
            }.metaData?.getString(LIBRARY_META_DATA)
        } catch (e: PackageManager.NameNotFoundException) {
            null
        }
        if (own != null) return own
        val launcher = pm.getLaunchIntentForPackage(context.packageName)?.component
        val activity = launcher?.let {
            try {
                if (Build.VERSION.SDK_INT >= 33) {
                    pm.getActivityInfo(it, PackageManager.ComponentInfoFlags.of(PackageManager.GET_META_DATA.toLong()))
                } else {
                    @Suppress("DEPRECATION")
                    pm.getActivityInfo(it, PackageManager.GET_META_DATA)
                }.metaData?.getString(LIBRARY_META_DATA)
            } catch (e: PackageManager.NameNotFoundException) {
                null
            }
        }
        return activity ?: "main"
    }

    /**
     * The app's library: the APK's, or in a debuggable app the one `cargo xtask dev android` pushed into its files
     * (`files/kompoz-dev/`), a newer build of it. A release build never looks there.
     */
    private fun load(context: Context, name: String) {
        val pushed = java.io.File(context.filesDir, "kompoz-dev/lib$name.so")
        if ((context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0 && pushed.isFile) {
            System.load(pushed.path)
        } else {
            System.loadLibrary(name)
        }
    }

    /** An intent's extras that are texts, numbers or booleans, as `key \u0000 value \u0000 …` (KompozService's). */
    internal fun extras(intent: Intent?): ByteArray? {
        val extras = intent?.extras ?: return null
        val text = StringBuilder()
        for (key in extras.keySet()) {
            @Suppress("DEPRECATION")
            val value = extras.get(key)
            if (value is CharSequence || value is Number || value is Boolean) {
                text.append(key).append('\u0000').append(value.toString()).append('\u0000')
            }
        }
        return text.toString().toByteArray()
    }

    @JvmStatic
    private external fun nativeStart(
        context: Context,
        assets: AssetManager,
        filesDir: ByteArray,
        externalFilesDir: ByteArray?,
        cacheDir: ByteArray,
    )
}
