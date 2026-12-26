package dev.kompozr

import android.app.Activity
import android.graphics.Rect
import android.os.Build
import android.os.Looper
import android.util.Log
import java.lang.reflect.Method
import java.lang.reflect.Proxy

/**
 * The window's folds and hinges as the app reads them (kompoz-platform's android::devices `folding_features`, what
 * Compose's adaptive `collectFoldingFeaturesAsState` and its media scope's posture are made of): the device's
 * WindowManager extensions (`androidx.window.extensions`, the system's shared library a foldable's maker ships and
 * androidx.window reads: the app's manifest uses it, not required) listened to as androidx.window's
 * `ExtensionWindowBackend` does — its `WindowLayoutComponent`'s `addWindowLayoutInfoListener` for the activity —,
 * each layout told as `[window width, window height, then each folding feature's left, top, right, bottom, type,
 * state]` (in the window, px; the native side translates them as androidx.window's adapter does).
 *
 * The extensions are reached by reflection, as KompozR adds no androidx library: their classes are the device's
 * (none on most phones, the emulator's foldable images have them), the listener a proxy of the consumer interface
 * the component's method takes (the extensions' own `Consumer` from vendor API level 2, `java.util.function.Consumer`
 * at level 1). Without them the window has no folds (nothing is told: the app's default).
 */
internal class KompozWindowLayout(private val view: KompozView) {
    private var component: Any? = null
    private var listener: Any? = null
    private var remove: Method? = null

    /** Listened to from now on (the view attached to its activity's window). */
    fun start() {
        if (listener != null) return
        val activity = view.context as? Activity ?: return
        try {
            listen(activity)
        } catch (e: Throwable) {
            // (an extension that fails as it is asked: as androidx.window, as if there were none)
            Log.w(TAG, "kompoz: the WindowManager extensions' window layout isn't read: $e")
        }
    }

    /** No longer listened to (the view detached). */
    fun stop() {
        val listener = listener ?: return
        try {
            remove?.invoke(component, listener)
        } catch (e: Throwable) {
            Log.w(TAG, "kompoz: the window layout's listener isn't removed: $e")
        }
        this.listener = null
        component = null
        remove = null
    }

    private fun listen(activity: Activity) {
        val provider = try {
            Class.forName("androidx.window.extensions.WindowExtensionsProvider")
        } catch (e: ClassNotFoundException) {
            logOnce("no WindowManager extensions")
            return
        } catch (e: LinkageError) {
            logOnce("no WindowManager extensions")
            return
        }
        val extensions = provider.getMethod("getWindowExtensions").invoke(null) ?: return
        val level = extensions.javaClass.getMethod("getVendorApiLevel").invoke(extensions) as Int
        if (level < 1) {
            logOnce("WindowManager extensions of vendor API level $level: no window layout")
            return
        }
        val component = extensions.javaClass.getMethod("getWindowLayoutComponent").invoke(extensions) ?: run {
            logOnce("WindowManager extensions (vendor API level $level) without a window layout component")
            return
        }
        // androidx.window's ExtensionWindowBackendApi2 (the extensions' own Consumer, any UI context) from level 2,
        // ExtensionWindowBackendApi1 (java.util.function.Consumer, an activity) at level 1.
        val wanted = if (level >= 2) CORE_CONSUMER else JAVA_CONSUMER
        val adds = component.javaClass.methods.filter { m ->
            m.name == "addWindowLayoutInfoListener" && m.parameterTypes.size == 2 &&
                m.parameterTypes[0].isAssignableFrom(activity.javaClass) && m.parameterTypes[1].isInterface
        }
        val add = adds.firstOrNull { it.parameterTypes[1].name == wanted }
            ?: adds.firstOrNull { it.parameterTypes[1].name == JAVA_CONSUMER || it.parameterTypes[1].name == CORE_CONSUMER }
            ?: run {
                logOnce("WindowManager extensions (vendor API level $level): no window layout listener")
                return
            }
        val consumer = add.parameterTypes[1]
        val remove = component.javaClass.methods.firstOrNull { m ->
            m.name == "removeWindowLayoutInfoListener" && m.parameterTypes.size == 1 && m.parameterTypes[0] == consumer
        }
        val listener = Proxy.newProxyInstance(consumer.classLoader, arrayOf(consumer)) { proxy, method, args ->
            when (method.name) {
                "accept" -> {
                    val info = args?.getOrNull(0)
                    if (Looper.myLooper() == Looper.getMainLooper()) tell(activity, info) else view.post { tell(activity, info) }
                    null
                }
                "equals" -> proxy === args?.getOrNull(0)
                "hashCode" -> System.identityHashCode(proxy)
                "toString" -> "KompozWindowLayout"
                else -> null
            }
        }
        add.invoke(component, activity, listener)
        this.component = component
        this.listener = listener
        this.remove = remove
        logOnce("WindowManager extensions of vendor API level $level: the window layout listened to")
    }

    /** A layout of the extensions' (`androidx.window.extensions.layout.WindowLayoutInfo`) told to the app. */
    private fun tell(activity: Activity, info: Any?) {
        if (listener == null || info == null) return
        val features = try {
            info.javaClass.getMethod("getDisplayFeatures").invoke(info) as? List<*> ?: emptyList<Any>()
        } catch (e: Throwable) {
            Log.w(TAG, "kompoz: a window layout isn't read: $e")
            return
        }
        val window = windowBounds(activity)
        val values = ArrayList<Int>(2 + 6 * features.size)
        values.add(window.width())
        values.add(window.height())
        for (feature in features) {
            if (feature == null) continue
            try {
                val c = feature.javaClass
                // (the extensions' FoldingFeature: its other display features have no type and state)
                val type = c.getMethod("getType").invoke(feature) as Int
                val state = c.getMethod("getState").invoke(feature) as Int
                val bounds = c.getMethod("getBounds").invoke(feature) as Rect
                values.addAll(listOf(bounds.left, bounds.top, bounds.right, bounds.bottom, type, state))
            } catch (e: NoSuchMethodException) {
                continue
            }
        }
        view.windowLayout(values.toIntArray())
    }

    /** The activity's window's bounds (androidx.window's WindowMetricsCalculator's current window metrics). */
    private fun windowBounds(activity: Activity): Rect = if (Build.VERSION.SDK_INT >= 30) {
        activity.windowManager.currentWindowMetrics.bounds
    } else {
        val decor = activity.window.decorView
        val at = IntArray(2)
        decor.getLocationOnScreen(at)
        Rect(at[0], at[1], at[0] + decor.width, at[1] + decor.height)
    }

    companion object {
        private const val TAG = "kompoz"
        private const val CORE_CONSUMER = "androidx.window.extensions.core.util.function.Consumer"
        private const val JAVA_CONSUMER = "java.util.function.Consumer"

        /** What the process found of the extensions, logged once (the emulator's checks read it). */
        private var logged = false

        private fun logOnce(message: String) {
            if (logged) return
            logged = true
            Log.i(TAG, "kompoz: window layout: $message")
        }
    }
}
