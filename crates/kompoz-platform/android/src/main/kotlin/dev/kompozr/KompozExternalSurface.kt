package dev.kompozr

import android.content.Context
import android.graphics.PixelFormat
import android.graphics.Rect
import android.os.Build
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import java.lang.ref.WeakReference

/**
 * An AndroidExternalSurface composable's surface (kompoz-platform's android::external_surface is its native side;
 * Compose's AndroidExternalSurface, an AndroidView of a SurfaceView): a SurfaceView of its own in the activity's
 * window, laid out where the composable is (its bounds, cut to the part that shows), composited by the system at the
 * composable's z order — behind KompozView (the app's content: its pixels transparent where the composable left a
 * hole), behind it over those (media overlay), or over it —, its surface's coming, changes and going told to the app
 * as they happen (the app stops drawing into it before [surfaceDestroyed] returns). It takes no input (KompozView,
 * under it, has all of it).
 *
 * KompozView is made translucent, and put over the surfaces behind it, only while there are any ([Surfaces]): an
 * app without them keeps its opaque surface (the compositor's fast path).
 */
internal class KompozExternalSurface private constructor(activity: KompozActivity, private val id: Long) :
    SurfaceHolder.Callback {
    private val owner = WeakReference(activity)
    private val view = SurfaceView(activity)
    private var zOrder = Z_BEHIND
    private var secure = false
    private var surfaceSecure = false
    private var attached = false
    private var alive = true

    init {
        view.holder.addCallback(this)
        view.isFocusable = false
        view.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    /** The composable's parameters: its content opaque, its buffers' size (0: the view's), its z order, secure. */
    fun configure(opaque: Boolean, width: Int, height: Int, zOrder: Int, secure: Boolean) {
        val holder = view.holder
        holder.setFormat(if (opaque) PixelFormat.OPAQUE else PixelFormat.TRANSLUCENT)
        if (width > 0 && height > 0) holder.setFixedSize(width, height) else holder.setSizeFromLayout()
        val reordered = zOrder != this.zOrder
        this.zOrder = zOrder
        applyZOrder()
        this.secure = secure
        val activity = owner.get() ?: return
        val resecured = applySecure(activity)
        if (!attached) {
            Surfaces.container(activity).addView(view, FrameLayout.LayoutParams(1, 1))
            attached = true
            Surfaces.add(activity, this)
        } else if (resecured) {
            remake(activity)
        }
        if (reordered) Surfaces.changed(activity)
    }

    /** Its surface secure, the composable's doing or with the window (before Android 12): whether that changed. */
    private fun applySecure(activity: KompozActivity): Boolean {
        val wanted = secure || Surfaces.isWindowSecure(activity)
        if (wanted == surfaceSecure) return false
        surfaceSecure = wanted
        view.setSecure(wanted)
        return true
    }

    /** SurfaceView's secure flag is its surface's, taken as it is made: made again, the app told. */
    private fun remake(activity: KompozActivity) {
        val container = Surfaces.container(activity)
        val params = view.layoutParams
        container.removeView(view)
        container.addView(view, params)
    }

    /**
     * Where the composable is in the window (px) and the part of it that shows, from its top left (none: none of it;
     * the view then put out of the window, its surface kept).
     */
    fun place(x: Int, y: Int, width: Int, height: Int, visible: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        val params = view.layoutParams ?: return
        if (params.width != width || params.height != height) {
            params.width = width.coerceAtLeast(1)
            params.height = height.coerceAtLeast(1)
            view.layoutParams = params
        }
        if (!visible) {
            view.translationX = OUT_OF_THE_WINDOW
            view.translationY = OUT_OF_THE_WINDOW
            return
        }
        view.translationX = x.toFloat()
        view.translationY = y.toFloat()
        val whole = left <= 0 && top <= 0 && right >= width && bottom >= height
        view.clipBounds = if (whole) null else Rect(left, top, right, bottom)
    }

    /** The composable left: the view taken out of the window (its surface destroyed, the app told, first). */
    fun destroy() {
        if (!alive) return
        val activity = owner.get()
        if (attached) (view.parent as? ViewGroup)?.removeView(view)
        attached = false
        alive = false
        if (activity != null) Surfaces.remove(activity, this)
    }

    /** Its layer among the window's, as Compose's update sets it (Android 16's composition order where it has it:
     * the surfaces behind KompozView's own order, see [KompozView.setExternalSurfaces]). */
    private fun applyZOrder() {
        if (Surfaces.compositionOrder(view, when (zOrder) {
                Z_BEHIND -> ORDER_BEHIND
                Z_MEDIA_OVERLAY -> ORDER_MEDIA_OVERLAY
                else -> ORDER_ON_TOP
            })
        ) return
        @Suppress("DEPRECATION")
        when (zOrder) {
            Z_BEHIND -> view.setZOrderMediaOverlay(false)
            Z_MEDIA_OVERLAY -> view.setZOrderMediaOverlay(true)
            else -> view.setZOrderOnTop(true)
        }
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        val frame = holder.surfaceFrame
        if (alive) nativeCreated(id, holder.surface, frame.width(), frame.height())
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        if (alive) nativeChanged(id, width, height)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) = nativeDestroyed(id)

    /** The activity's external surfaces: their container over KompozView (taking no input), KompozView told which
     * z orders there are. */
    internal object Surfaces {
        private val containers = java.util.WeakHashMap<KompozActivity, Container>()
        private val live = java.util.WeakHashMap<KompozActivity, MutableList<KompozExternalSurface>>()

        /** Whether this Android has SurfaceView's composition order (Android 16, behind a flag). */
        private var hasCompositionOrder = Build.VERSION.SDK_INT >= 36

        fun container(activity: KompozActivity): Container = containers.getOrPut(activity) {
            Container(activity).also {
                activity.addContentView(
                    it,
                    FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
                )
            }
        }

        private val secureWindows = java.util.WeakHashMap<KompozActivity, Boolean>()

        fun isWindowSecure(activity: KompozActivity) = secureWindows[activity] == true

        /** The window secure or no longer, its surfaces with it (KompozWindow.setSecure, before Android 12). */
        fun setWindowSecure(activity: KompozActivity, on: Boolean) {
            secureWindows[activity] = on
            for (s in live[activity].orEmpty().toList()) if (s.applySecure(activity) && s.attached) s.remake(activity)
        }

        fun add(activity: KompozActivity, surface: KompozExternalSurface) {
            live.getOrPut(activity) { ArrayList() }.add(surface)
            changed(activity)
        }

        fun remove(activity: KompozActivity, surface: KompozExternalSurface) {
            live[activity]?.remove(surface)
            changed(activity)
        }

        /**
         * KompozView told whether surfaces are behind it, and media overlays among them — after the native call under
         * way (a composable entering or leaving): its surface is made again then, which the app must hear of.
         */
        fun changed(activity: KompozActivity) {
            val view = activity.kompozView()
            view.post {
                val surfaces = live[activity].orEmpty()
                val behind = surfaces.any { it.zOrder == Z_BEHIND }
                val overlay = surfaces.any { it.zOrder == Z_MEDIA_OVERLAY }
                view.setExternalSurfaces(behind, overlay)
            }
        }

        /** `view`'s composition order set (Android 16): whether it could be. */
        fun compositionOrder(view: SurfaceView, order: Int): Boolean {
            if (!hasCompositionOrder) return false
            return try {
                view.compositionOrder = order
                true
            } catch (e: NoSuchMethodError) {
                hasCompositionOrder = false
                false
            } catch (e: UnsupportedOperationException) {
                hasCompositionOrder = false
                false
            }
        }
    }

    /** What the surfaces are laid out in: the window's size, over KompozView, letting every input through to it. */
    internal class Container(context: Context) : FrameLayout(context) {
        init {
            importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
            isFocusable = false
            if (Build.VERSION.SDK_INT >= 30) importantForContentCapture = IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
        }

        override fun dispatchTouchEvent(event: MotionEvent): Boolean = false

        override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean = false

        override fun dispatchHoverEvent(event: MotionEvent): Boolean = false
    }

    companion object {
        // The composable's z orders (kompoz-foundation's AndroidExternalSurfaceZOrder, in its order).
        const val Z_BEHIND = 0
        const val Z_MEDIA_OVERLAY = 1
        const val Z_ON_TOP = 2

        // Android 16's composition orders: the surfaces behind, KompozView over them (KompozView.ORDER_CONTENT),
        // the ones on top over the window.
        const val ORDER_BEHIND = -3
        const val ORDER_MEDIA_OVERLAY = -2
        const val ORDER_ON_TOP = 1

        /** Where a surface none of which shows is put (its surface kept, as a view scrolled away keeps its own). */
        private const val OUT_OF_THE_WINDOW = -100_000f

        /** A surface for the native engine `id`, in the activity's window once it is configured. */
        @JvmStatic
        fun make(id: Long): KompozExternalSurface? {
            val activity = KompozWebView.activity.get() ?: return null
            return KompozExternalSurface(activity, id)
        }

        @JvmStatic private external fun nativeCreated(id: Long, surface: android.view.Surface, width: Int, height: Int)
        @JvmStatic private external fun nativeChanged(id: Long, width: Int, height: Int)
        @JvmStatic private external fun nativeDestroyed(id: Long)
    }
}
