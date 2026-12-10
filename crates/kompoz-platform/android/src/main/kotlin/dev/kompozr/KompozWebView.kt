package dev.kompozr

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.PorterDuff
import android.graphics.Rect
import android.hardware.HardwareBuffer
import android.media.ImageReader
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Parcel
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.PointerIcon
import android.view.Surface
import android.view.View
import android.view.ViewGroup
import android.view.ViewParent
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import java.lang.ref.WeakReference
import java.nio.ByteBuffer

/**
 * A WebView composable's page (kompoz-platform's android::webview is its native side; C++ Kompoz's
 * KompozWebView.java): an android.webkit.WebView in the activity's window, laid out where the composable is (so that
 * its keyboard, selection handles and popups come where the page is shown), but drawing into an ImageReader's surface
 * instead of the screen: each frame goes to native code, which KompozR draws as any other content (clipped, drawn
 * over). It takes no touches of its own (what KompozR shows over it takes them): KompozR hands it the pointer when its
 * composable is pressed, and a mouse's hover over it; with the composable focused it has Android's focus, so the keys
 * and the keyboard are its own. The cursor the page asks for (the WebView sets it as its pointer icon) goes to native
 * code: KompozR's view shows it, as the composable's hover icon (the page's view isn't under the mouse: KompozR's is).
 * All on the UI thread, as the native app runs. Text crosses as UTF-8 byte arrays, as everywhere in KompozR's JNI.
 */
internal class KompozWebView private constructor(activity: KompozActivity, private val engine: Long) {
    private val host = Host(activity)
    private val web: WebView = object : WebView(activity) {
        // The page's cursor: Chromium sets it on its view as the page's CSS `cursor` under the mouse changes.
        override fun setPointerIcon(pointerIcon: PointerIcon?) {
            super.setPointerIcon(pointerIcon)
            if (alive) nativeCursor(engine, cursorType(context, pointerIcon))
        }
    }
    private var reader: ImageReader? = null
    private var surface: Surface? = null
    // (read on the frames thread too)
    @Volatile private var alive = true
    /** Held while a frame is read on the frames thread, and while the reader is changed or closed. */
    private val frameLock = Any()
    private val main = Handler(Looper.getMainLooper())
    private var bridgeName = ""
    private var capturing = false
    private var intercepting = false
    private var skipNext = false
    private var allowProtectedMedia = false
    private var allowMidiSysexMessages = false
    private var hideDefaultVideoPoster = false
    private var downTime = 0L

    init {
        host.addView(web, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        activity.addContentView(host, FrameLayout.LayoutParams(1, 1))
        web.webViewClient = Client()
        web.webChromeClient = Chrome()
        web.addJavascriptInterface(Bridge(), "kompozAndroid")
        @SuppressLint("SetJavaScriptEnabled")
        web.settings.javaScriptEnabled = true
    }

    fun destroy() {
        alive = false
        (host.parent as? ViewGroup)?.removeView(host)
        web.destroy()
        synchronized(frameLock) {
            reader?.close()
            reader = null
        }
        surface?.release()
        surface = null
    }

    // ---- Where it is, what it draws ---------------------------------------------------------------------------------

    /** Its size in px: a reader of that size for its frames. */
    fun resize(width: Int, height: Int) {
        if (width <= 0 || height <= 0) return
        val r = reader
        if (r != null && r.width == width && r.height == height) return
        synchronized(frameLock) { r?.close() }
        surface?.release()
        // (read by the CPU: the frame is copied into KompozR's own image)
        val next = ImageReader.newInstance(
            width, height, PixelFormat.RGBA_8888, 3,
            HardwareBuffer.USAGE_CPU_READ_OFTEN or HardwareBuffer.USAGE_GPU_COLOR_OUTPUT,
        )
        synchronized(frameLock) { reader = next }
        surface = next.surface
        // (its frames read, copied and made ready on a thread of their own: the UI thread only takes them)
        next.setOnImageAvailableListener({ frame(it) }, frames)
        host.layoutParams = host.layoutParams.apply {
            this.width = width
            this.height = height
        }
        host.invalidate()
    }

    /** Where its composable is in the window, px. */
    fun place(x: Float, y: Float) {
        host.translationX = x
        host.translationY = y
    }

    /** A frame of the page, on the frames thread: copied and made as KompozR's image keeps it there (the reader
     * not closed meanwhile: closing waits for it). */
    private fun frame(r: ImageReader) {
        synchronized(frameLock) {
            if (!alive || r !== reader) return
            val image = r.acquireLatestImage() ?: return
            try {
                val plane = image.planes[0]
                nativeFrame(engine, plane.buffer, image.width, image.height, plane.rowStride)
            } finally {
                image.close()
            }
        }
    }

    /** Its children drawn into the reader's surface; anything in it drawn again redraws it (as Flutter's texture
     * layer hybrid composition does). */
    private inner class Host(activity: KompozActivity) : FrameLayout(activity) {
        init {
            setWillNotDraw(false)
        }

        override fun draw(ignored: Canvas) {
            val s = surface ?: return
            if (!s.isValid) return
            val canvas = s.lockHardwareCanvas()
            try {
                canvas.drawColor(Color.TRANSPARENT, PorterDuff.Mode.CLEAR)
                super.draw(canvas)
            } finally {
                s.unlockCanvasAndPost(canvas)
            }
        }

        override fun onDescendantInvalidated(child: View, target: View) {
            super.onDescendantInvalidated(child, target)
            invalidate()
        }

        @Deprecated("Deprecated in Java")
        override fun invalidateChildInParent(location: IntArray?, dirty: Rect?): ViewParent? {
            invalidate()
            @Suppress("DEPRECATION")
            return super.invalidateChildInParent(location, dirty)
        }

        // (the window's touches are KompozR's: the page's come through pointer())
        override fun dispatchTouchEvent(event: MotionEvent): Boolean = false

        // What the page asks to be shown (the caret of a field typed in, as the keyboard comes up) goes to KompozR,
        // whose scrollables bring it into view (as Compose's AndroidView does).
        override fun requestChildRectangleOnScreen(child: View, rect: Rect, immediate: Boolean): Boolean {
            if (!alive) return false
            val x = child.left - child.scrollX
            val y = child.top - child.scrollY
            nativeBringIntoView(engine, rect.left + x, rect.top + y, rect.width(), rect.height())
            return true
        }
    }

    // ---- Input ------------------------------------------------------------------------------------------------------

    /** KompozR's pointer on the page (px from its top left): 0 down, 1 up, 2 move, 3 cancel; a mouse's hover 4
     * entering, 5 moving, 6 exiting. */
    fun pointer(action: Int, x: Float, y: Float, mouse: Boolean) {
        if (action in 4..6) return hover(action, x, y)
        val now = SystemClock.uptimeMillis()
        if (action == 0) downTime = now
        val a = when (action) {
            0 -> MotionEvent.ACTION_DOWN
            1 -> MotionEvent.ACTION_UP
            2 -> MotionEvent.ACTION_MOVE
            else -> MotionEvent.ACTION_CANCEL
        }
        val event = MotionEvent.obtain(downTime, now, a, x, y, 0)
        event.source = if (mouse) InputDevice.SOURCE_MOUSE else InputDevice.SOURCE_TOUCHSCREEN
        web.dispatchTouchEvent(event)
        event.recycle()
    }

    /** A mouse's hover as Android's own input gives it a view (a generic motion event of a mouse's: the page's
     * CSS `:hover`, its mouse events, its cursor follow it). */
    private fun hover(action: Int, x: Float, y: Float) {
        val now = SystemClock.uptimeMillis()
        val a = when (action) {
            4 -> MotionEvent.ACTION_HOVER_ENTER
            5 -> MotionEvent.ACTION_HOVER_MOVE
            else -> MotionEvent.ACTION_HOVER_EXIT
        }
        val properties = arrayOf(MotionEvent.PointerProperties().apply {
            id = 0
            toolType = MotionEvent.TOOL_TYPE_MOUSE
        })
        val coords = arrayOf(MotionEvent.PointerCoords().apply {
            this.x = x
            this.y = y
        })
        val event = MotionEvent.obtain(now, now, a, 1, properties, coords, 0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_MOUSE, 0)
        web.dispatchGenericMotionEvent(event)
        event.recycle()
    }

    fun scroll(x: Float, y: Float, dx: Float, dy: Float) {
        val now = SystemClock.uptimeMillis()
        val properties = arrayOf(MotionEvent.PointerProperties().apply {
            id = 0
            toolType = MotionEvent.TOOL_TYPE_MOUSE
        })
        val coords = arrayOf(MotionEvent.PointerCoords().apply {
            this.x = x
            this.y = y
            setAxisValue(MotionEvent.AXIS_VSCROLL, -dy) // (a notch down: Android's -1)
            setAxisValue(MotionEvent.AXIS_HSCROLL, dx)
        })
        val event = MotionEvent.obtain(now, now, MotionEvent.ACTION_SCROLL, 1, properties, coords, 0, 0, 1f, 1f, 0, 0,
            InputDevice.SOURCE_MOUSE, 0)
        web.dispatchGenericMotionEvent(event)
        event.recycle()
    }

    /** Its composable focused (the keyboard's typing to the page) or not (KompozR's again). */
    fun focus(focused: Boolean) {
        if (focused) web.requestFocus()
        else if (web.hasFocus()) owner.get()?.kompozView()?.requestFocus()
    }

    // ---- What it shows ----------------------------------------------------------------------------------------------

    /** A URL with its headers (names and values in turn, each ended by a NUL). */
    fun loadUrl(url: ByteArray, headers: ByteArray) {
        val parts = headers.text().split('\u0000')
        val map = HashMap<String, String>()
        var i = 0
        while (i + 1 < parts.size) {
            map[parts[i]] = parts[i + 1]
            i += 2
        }
        web.loadUrl(url.text(), map)
    }

    fun loadData(data: ByteArray, baseUrl: ByteArray?, mimeType: ByteArray, encoding: ByteArray, historyUrl: ByteArray?) =
        web.loadDataWithBaseURL(baseUrl?.text(), data.text(), mimeType.text(), encoding.text(), historyUrl?.text())

    fun postUrl(url: ByteArray, data: ByteArray) = web.postUrl(url.text(), data)

    fun goBack() = web.goBack()

    fun goForward() = web.goForward()

    fun reload() = web.reload()

    fun stopLoading() = web.stopLoading()

    /** A script run, its result (JSON) to the native callback `callback` (0: none). */
    fun evaluate(script: ByteArray, callback: Long) {
        web.evaluateJavascript(script.text(), if (callback == 0L) null else { value ->
            if (alive) nativeJsResult(engine, callback, (value ?: "null").toByteArray())
        })
    }

    /** The settings (WebSettings' and androidWebSettings', as compose-webview-multiplatform's Android applies them). */
    @SuppressLint("SetJavaScriptEnabled")
    fun apply(
        javaScript: Boolean, userAgent: ByteArray?, supportZoom: Boolean, fileAccessFromFileUrls: Boolean,
        universalAccessFromFileUrls: Boolean, backgroundColor: Int, allowFileAccess: Boolean, textZoom: Int,
        useWideViewPort: Boolean, standardFontFamily: ByteArray, defaultFontSize: Int, loadsImagesAutomatically: Boolean,
        algorithmicDarkening: Boolean, safeBrowsing: Boolean, domStorage: Boolean, mediaNeedsGesture: Boolean,
        protectedMedia: Boolean, midiSysex: Boolean, hideVideoPoster: Boolean, layerType: Int, zoom: Float,
    ) {
        val s = web.settings
        s.javaScriptEnabled = javaScript
        if (userAgent != null) s.userAgentString = userAgent.text()
        s.setSupportZoom(supportZoom)
        s.builtInZoomControls = supportZoom
        s.displayZoomControls = false
        @Suppress("DEPRECATION")
        s.allowFileAccessFromFileURLs = fileAccessFromFileUrls
        @Suppress("DEPRECATION")
        s.allowUniversalAccessFromFileURLs = universalAccessFromFileUrls
        s.allowFileAccess = allowFileAccess
        // (WebSettings.zoomLevel as the text's zoom, the library's Android's own way: a page has no zoom level)
        s.textZoom = (textZoom * zoom).toInt()
        s.useWideViewPort = useWideViewPort
        s.standardFontFamily = standardFontFamily.text()
        s.defaultFontSize = defaultFontSize
        s.loadsImagesAutomatically = loadsImagesAutomatically
        if (Build.VERSION.SDK_INT >= 33) s.isAlgorithmicDarkeningAllowed = algorithmicDarkening
        s.safeBrowsingEnabled = safeBrowsing
        s.domStorageEnabled = domStorage
        s.mediaPlaybackRequiresUserGesture = mediaNeedsGesture
        allowProtectedMedia = protectedMedia
        allowMidiSysexMessages = midiSysex
        hideDefaultVideoPoster = hideVideoPoster
        web.setBackgroundColor(backgroundColor)
        web.setLayerType(layerType, null)
    }

    // ---- The JS bridge, the console, the interceptor ----------------------------------------------------------------

    /** The bridge's script (KompozR's, its `post` the interface's), in each page as it finishes loading (as the
     * library's Android does) and the page shown now; empty: none. */
    fun setBridge(name: ByteArray, script: ByteArray) {
        bridgeName = name.text()
        bridgeScript = script.text()
        injectBridge()
    }

    private var bridgeScript = ""

    fun setConsole(capture: Boolean) {
        capturing = capture
    }

    fun setIntercepting(on: Boolean) {
        intercepting = on
    }

    fun skipNextDecision() {
        skipNext = true
    }

    private fun injectBridge() {
        if (bridgeName.isNotEmpty()) web.evaluateJavascript(bridgeScript, null)
    }

    // (called on the WebView's JavaBridge thread: to the UI thread)
    private inner class Bridge {
        @JavascriptInterface
        fun post(message: String) {
            main.post { if (alive && bridgeName.isNotEmpty()) nativeMessage(engine, message.toByteArray()) }
        }
    }

    // ---- What happens to it -----------------------------------------------------------------------------------------

    private inner class Client : WebViewClient() {
        override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
            if (alive) nativeLoading(engine, 0f, false)
        }

        override fun onPageFinished(view: WebView, url: String?) {
            if (!alive) return
            injectBridge()
            nativeLoading(engine, 1f, true)
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
            if (!alive) return
            nativeUrl(engine, (url ?: "").toByteArray())
            nativeHistory(engine, view.canGoBack(), view.canGoForward())
        }

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (alive) nativeError(engine, error.errorCode, error.description.toString().toByteArray(), request.isForMainFrame)
        }

        // The interceptor: the main frame's navigations the page makes (Android doesn't ask of a subframe's http(s)
        // ones; another of a subframe's isn't the interceptor's either); not of loadUrl's, nor of the load a Modify made.
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (!alive || !intercepting || !request.isForMainFrame) return false
            if (skipNext) {
                skipNext = false
                return false
            }
            val headers = StringBuilder()
            for ((k, v) in request.requestHeaders ?: emptyMap()) headers.append(k).append('\u0000').append(v).append('\u0000')
            return !nativeNavigation(engine, request.url.toString().toByteArray(), headers.toString().toByteArray(),
                request.isForMainFrame, request.isRedirect, request.method.toByteArray())
        }
    }

    private inner class Chrome : WebChromeClient() {
        override fun onProgressChanged(view: WebView, newProgress: Int) {
            if (alive && newProgress < 100) nativeLoading(engine, newProgress / 100f, false)
        }

        override fun onReceivedTitle(view: WebView, title: String?) {
            if (alive) nativeTitle(engine, (title ?: "").toByteArray())
        }

        override fun onConsoleMessage(message: ConsoleMessage): Boolean {
            if (!alive || !capturing) return false
            val level = when (message.messageLevel()) {
                ConsoleMessage.MessageLevel.ERROR -> "error"
                ConsoleMessage.MessageLevel.WARNING -> "warn"
                ConsoleMessage.MessageLevel.TIP -> "info"
                ConsoleMessage.MessageLevel.DEBUG -> "debug"
                else -> "log"
            }
            nativeConsole(engine, level.toByteArray(), message.message().toByteArray(), message.sourceId()?.toByteArray(),
                message.lineNumber())
            return true
        }

        override fun onPermissionRequest(request: PermissionRequest) {
            val granted = request.resources.filter {
                (allowProtectedMedia && it == PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID) ||
                    (allowMidiSysexMessages && it == PermissionRequest.RESOURCE_MIDI_SYSEX)
            }
            if (granted.isEmpty()) request.deny() else request.grant(granted.toTypedArray())
        }

        override fun getDefaultVideoPoster(): Bitmap? =
            if (hideDefaultVideoPoster) Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888) else super.getDefaultVideoPoster()
    }

    // ---- Its saved state --------------------------------------------------------------------------------------------

    fun saveState(): ByteArray? {
        val bundle = Bundle()
        if (web.saveState(bundle) == null) return null
        val parcel = Parcel.obtain()
        return try {
            parcel.writeBundle(bundle)
            parcel.marshall()
        } finally {
            parcel.recycle()
        }
    }

    fun scrollOffset(): IntArray = intArrayOf(web.scrollX, web.scrollY)

    fun restoreState(bytes: ByteArray, scrollX: Int, scrollY: Int) {
        val parcel = Parcel.obtain()
        try {
            parcel.unmarshall(bytes, 0, bytes.size)
            parcel.setDataPosition(0)
            parcel.readBundle(javaClass.classLoader)?.let { web.restoreState(it) }
        } finally {
            parcel.recycle()
        }
        if (scrollX != 0 || scrollY != 0) web.scrollTo(scrollX, scrollY)
    }

    companion object {
        /** The thread the WebViews' frames are read on (one for all of them, made with the first). */
        private val frames: Handler by lazy {
            val thread = android.os.HandlerThread("kompoz-webview-frames")
            thread.start()
            Handler(thread.looper)
        }

        /** The app's activity (set as it is created), where the pages' views are laid out. */
        @JvmStatic
        var activity: WeakReference<KompozActivity> = WeakReference(null)

        /** A page for the native engine `engine`, or null without an activity. */
        @JvmStatic
        fun make(engine: Long): KompozWebView? = activity.get()?.let { KompozWebView(it, engine) }

        // ---- Cookies (CookieManager's: every WebView's) ---------------------------------------------------------

        @JvmStatic
        fun setCookie(url: ByteArray, cookie: ByteArray, done: Long) {
            CookieManager.getInstance().setCookie(url.text(), cookie.text()) { nativeCookiesDone(done, null) }
        }

        @JvmStatic
        fun getCookies(url: ByteArray, done: Long) {
            val cookies = CookieManager.getInstance().getCookie(url.text()) ?: ""
            Handler(Looper.getMainLooper()).post { nativeCookiesDone(done, cookies.toByteArray()) }
        }

        @JvmStatic
        fun removeAllCookies(done: Long) {
            CookieManager.getInstance().removeAllCookies { nativeCookiesDone(done, null) }
        }

        /** A URL's: getCookie gives their names only, so each is set expired as every cookie it may be — the host's
         * own or a domain's the host is in, for each path the URL's is in. */
        @JvmStatic
        fun removeCookies(url: ByteArray, done: Long) {
            val manager = CookieManager.getInstance()
            val u = url.text()
            val uri = android.net.Uri.parse(u)
            val host = uri.host
            val cookies = manager.getCookie(u)
            if (cookies != null && host != null) {
                val domains = mutableListOf("")
                var d: String = host
                while (d.indexOf('.') > 0) {
                    domains.add("; Domain=$d")
                    d = d.substring(d.indexOf('.') + 1)
                }
                val paths = mutableListOf("/")
                val path = uri.path ?: ""
                var slash = path.indexOf('/', 1)
                while (true) {
                    val prefix = if (slash < 0) path else path.substring(0, slash)
                    if (prefix.length > 1 && prefix !in paths) paths.add(prefix)
                    if (slash < 0) break
                    slash = path.indexOf('/', slash + 1)
                }
                for (pair in cookies.split(";")) {
                    val name = pair.substringBefore('=').trim()
                    if (name.isEmpty()) continue
                    for (domain in domains) for (p in paths) {
                        manager.setCookie(u, "$name=; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=$p$domain")
                    }
                }
            }
            manager.flush()
            Handler(Looper.getMainLooper()).post { nativeCookiesDone(done, null) }
        }

        private fun ByteArray.text() = toString(Charsets.UTF_8)

        /** The system's cursors a page's can be (CSS's, as Chromium sets them), each to its type. */
        private val CURSOR_TYPES = intArrayOf(
            PointerIcon.TYPE_ARROW, PointerIcon.TYPE_HAND, PointerIcon.TYPE_TEXT, PointerIcon.TYPE_VERTICAL_TEXT,
            PointerIcon.TYPE_CROSSHAIR, PointerIcon.TYPE_CELL, PointerIcon.TYPE_WAIT, PointerIcon.TYPE_HELP,
            PointerIcon.TYPE_CONTEXT_MENU, PointerIcon.TYPE_ALIAS, PointerIcon.TYPE_COPY, PointerIcon.TYPE_NO_DROP,
            PointerIcon.TYPE_ALL_SCROLL, PointerIcon.TYPE_HORIZONTAL_DOUBLE_ARROW, PointerIcon.TYPE_VERTICAL_DOUBLE_ARROW,
            PointerIcon.TYPE_TOP_LEFT_DIAGONAL_DOUBLE_ARROW, PointerIcon.TYPE_TOP_RIGHT_DIAGONAL_DOUBLE_ARROW,
            PointerIcon.TYPE_ZOOM_IN, PointerIcon.TYPE_ZOOM_OUT, PointerIcon.TYPE_GRAB, PointerIcon.TYPE_GRABBING,
        )

        /** An icon's `PointerIcon.TYPE_*`: PointerIcon.getType() isn't public (not even at API 36), but a system
         * icon equals the one of its type (`equals` compares the type); the default for none (a view's own) and for
         * an image's (a page's `url(...)` cursor). */
        @JvmStatic
        private fun cursorType(context: Context, icon: PointerIcon?): Int {
            if (icon == null) return PointerIcon.TYPE_ARROW
            return CURSOR_TYPES.firstOrNull { PointerIcon.getSystemIcon(context, it) == icon } ?: PointerIcon.TYPE_ARROW
        }

        @JvmStatic private external fun nativeFrame(engine: Long, pixels: ByteBuffer, width: Int, height: Int, rowStride: Int)
        @JvmStatic private external fun nativeLoading(engine: Long, progress: Float, finished: Boolean)
        @JvmStatic private external fun nativeTitle(engine: Long, title: ByteArray)
        @JvmStatic private external fun nativeUrl(engine: Long, url: ByteArray)
        @JvmStatic private external fun nativeHistory(engine: Long, back: Boolean, forward: Boolean)
        @JvmStatic private external fun nativeError(engine: Long, code: Int, description: ByteArray, mainFrame: Boolean)
        @JvmStatic private external fun nativeMessage(engine: Long, message: ByteArray)
        @JvmStatic private external fun nativeJsResult(engine: Long, callback: Long, value: ByteArray)
        @JvmStatic private external fun nativeConsole(engine: Long, level: ByteArray, content: ByteArray, sourceId: ByteArray?, line: Int)
        @JvmStatic private external fun nativeNavigation(
            engine: Long, url: ByteArray, headers: ByteArray, mainFrame: Boolean, redirect: Boolean, method: ByteArray,
        ): Boolean
        @JvmStatic private external fun nativeCookiesDone(done: Long, cookies: ByteArray?)
        @JvmStatic private external fun nativeBringIntoView(engine: Long, x: Int, y: Int, width: Int, height: Int)
        @JvmStatic private external fun nativeCursor(engine: Long, type: Int)
    }

    private val owner = WeakReference(activity)

    private fun ByteArray.text() = toString(Charsets.UTF_8)
}
