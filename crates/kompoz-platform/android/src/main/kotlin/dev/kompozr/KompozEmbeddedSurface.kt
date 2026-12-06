package dev.kompozr

import android.graphics.PixelFormat
import android.graphics.SurfaceTexture
import android.hardware.HardwareBuffer
import android.media.ImageReader
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLContext
import android.opengl.EGLDisplay
import android.opengl.EGLSurface
import android.opengl.GLES11Ext
import android.opengl.GLES20
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.util.Log
import android.view.Surface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * An AndroidEmbeddedExternalSurface composable's surface (kompoz-platform's android::external_surface is its native
 * side; Compose's AndroidEmbeddedExternalSurface, an AndroidView of a TextureView): as a TextureView's, a
 * SurfaceTexture the app's renderer draws into — what it draws drawn by KompozR as the composable's content, clipped,
 * transformed and drawn over as any other. Each frame the SurfaceTexture gets is drawn on a GL thread of its own (its
 * external texture sampled: a decoder's YUV turned into RGB, its transform applied; its alpha kept unless the
 * composable is opaque) into an ImageReader's RGBA surface of the buffers' size, and each image the reader gets is
 * handed to native code on the UI thread (its pixels read where they are, as KompozWebView's), which copies it into
 * the composable's picture.
 *
 * As a TextureView's, its surface is made once the composable has a size (or the buffers' size it asks for) and
 * lives until the composable leaves; its size follows the composable's (the buffers' size given: that one).
 */
internal class KompozEmbeddedSurface private constructor(private val id: Long) {
    private val main = Handler(Looper.getMainLooper())
    private val thread = HandlerThread("kompoz-embedded-surface").apply { start() }
    private val gl = Handler(thread.looper)

    // The GL thread's.
    private var display: EGLDisplay = EGL14.EGL_NO_DISPLAY
    private var context: EGLContext = EGL14.EGL_NO_CONTEXT
    private var config: EGLConfig? = null
    private var idle: EGLSurface = EGL14.EGL_NO_SURFACE
    private var window: EGLSurface = EGL14.EGL_NO_SURFACE
    private var reader: ImageReader? = null
    private var texture = 0
    private var program = 0
    private var surfaceTexture: SurfaceTexture? = null
    private val matrix = FloatArray(16)
    private var readerWidth = 0
    private var readerHeight = 0
    private var hasFrame = false
    @Volatile private var opaqueContent = true

    // The UI thread's.
    private var surface: Surface? = null
    private var fixedWidth = 0
    private var fixedHeight = 0
    private var viewWidth = 0
    private var viewHeight = 0
    private var width = 0
    private var height = 0
    private var alive = true
    private var sizing = false

    /** The composable's parameters: its content opaque (its alpha ignored), its buffers' size (0: its own). */
    fun configure(opaque: Boolean, width: Int, height: Int, @Suppress("UNUSED_PARAMETER") zOrder: Int, @Suppress("UNUSED_PARAMETER") secure: Boolean) {
        opaqueContent = opaque
        fixedWidth = width
        fixedHeight = height
        gl.post { if (hasFrame) draw() }
        resized()
    }

    /** Where the composable is (its size is the buffers', unless it asked for its own). */
    fun place(@Suppress("UNUSED_PARAMETER") x: Int, @Suppress("UNUSED_PARAMETER") y: Int, width: Int, height: Int,
              @Suppress("UNUSED_PARAMETER") visible: Boolean, @Suppress("UNUSED_PARAMETER") left: Int,
              @Suppress("UNUSED_PARAMETER") top: Int, @Suppress("UNUSED_PARAMETER") right: Int,
              @Suppress("UNUSED_PARAMETER") bottom: Int) {
        viewWidth = width
        viewHeight = height
        resized()
    }

    /** Its size looked at once the native call under way is done (as a TextureView's surface comes on its own turn of
     * the looper, not inside the app's layout). */
    private fun resized() {
        if (sizing) return
        sizing = true
        main.post {
            sizing = false
            sized()
        }
    }

    /** The surface made at the size it has now (TextureView's onSurfaceTextureAvailable), or its size told
     * (onSurfaceTextureSizeChanged). */
    private fun sized() {
        if (!alive) return
        val w = if (fixedWidth > 0 && fixedHeight > 0) fixedWidth else viewWidth
        val h = if (fixedWidth > 0 && fixedHeight > 0) fixedHeight else viewHeight
        if (w <= 0 || h <= 0 || (w == width && h == height && surface != null)) return
        width = w
        height = h
        val made = surface
        if (made == null) {
            val st = setUp(w, h) ?: return
            val s = Surface(st)
            surface = s
            nativeCreated(id, s, w, h)
        } else {
            gl.post {
                surfaceTexture?.setDefaultBufferSize(w, h)
                resizeReader(w, h)
            }
            nativeChanged(id, w, h)
        }
    }

    /** The GL thread's context and external texture, and the SurfaceTexture of the buffers' size (null: GL
     * couldn't be set up; logged). */
    private fun setUp(w: Int, h: Int): SurfaceTexture? {
        val done = CountDownLatch(1)
        var made: SurfaceTexture? = null
        gl.post {
            made = runCatching { makeContext(w, h) }.getOrNull()
            done.countDown()
        }
        done.await(SET_UP_TIMEOUT_S, TimeUnit.SECONDS)
        if (made == null) Log.e("kompoz", "an embedded surface's GL couldn't be set up: it shows nothing")
        return made
    }

    private fun makeContext(w: Int, h: Int): SurfaceTexture? {
        display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
        val version = IntArray(2)
        if (!EGL14.eglInitialize(display, version, 0, version, 1)) return null
        val attributes = intArrayOf(
            EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8, EGL14.EGL_ALPHA_SIZE, 8,
            EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT,
            EGL14.EGL_SURFACE_TYPE, EGL14.EGL_WINDOW_BIT or EGL14.EGL_PBUFFER_BIT,
            EGL14.EGL_NONE,
        )
        val configs = arrayOfNulls<EGLConfig>(1)
        val count = IntArray(1)
        if (!EGL14.eglChooseConfig(display, attributes, 0, configs, 0, 1, count, 0) || count[0] == 0) return null
        config = configs[0]
        context = EGL14.eglCreateContext(
            display, config, EGL14.EGL_NO_CONTEXT, intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE), 0,
        )
        if (context == EGL14.EGL_NO_CONTEXT) return null
        idle = EGL14.eglCreatePbufferSurface(display, config, intArrayOf(EGL14.EGL_WIDTH, 1, EGL14.EGL_HEIGHT, 1, EGL14.EGL_NONE), 0)
        if (!EGL14.eglMakeCurrent(display, idle, idle, context)) return null
        val names = IntArray(1)
        GLES20.glGenTextures(1, names, 0)
        texture = names[0]
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, texture)
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE)
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE)
        program = program()
        if (program == 0) return null
        val st = SurfaceTexture(texture)
        st.setDefaultBufferSize(w, h)
        st.setOnFrameAvailableListener({ onFrame() }, gl)
        surfaceTexture = st
        resizeReader(w, h)
        return st
    }

    private fun shader(type: Int, source: String): Int {
        val shader = GLES20.glCreateShader(type)
        GLES20.glShaderSource(shader, source)
        GLES20.glCompileShader(shader)
        val ok = IntArray(1)
        GLES20.glGetShaderiv(shader, GLES20.GL_COMPILE_STATUS, ok, 0)
        if (ok[0] == 0) {
            GLES20.glDeleteShader(shader)
            return 0
        }
        return shader
    }

    private fun program(): Int {
        val vertex = shader(GLES20.GL_VERTEX_SHADER, VERTEX)
        val fragment = shader(GLES20.GL_FRAGMENT_SHADER, FRAGMENT)
        if (vertex == 0 || fragment == 0) return 0
        val p = GLES20.glCreateProgram()
        GLES20.glAttachShader(p, vertex)
        GLES20.glAttachShader(p, fragment)
        GLES20.glBindAttribLocation(p, 0, "position")
        GLES20.glLinkProgram(p)
        val ok = IntArray(1)
        GLES20.glGetProgramiv(p, GLES20.GL_LINK_STATUS, ok, 0)
        return if (ok[0] == 0) 0 else p
    }

    /** A reader of the buffers' size (the GL thread's): its images handed over on the UI thread. */
    private fun resizeReader(w: Int, h: Int) {
        if (w == readerWidth && h == readerHeight && reader != null) return
        dropWindow()
        readerWidth = w
        readerHeight = h
        val r = ImageReader.newInstance(
            w, h, PixelFormat.RGBA_8888, MAX_IMAGES,
            HardwareBuffer.USAGE_CPU_READ_OFTEN or HardwareBuffer.USAGE_GPU_COLOR_OUTPUT,
        )
        r.setOnImageAvailableListener({ handOver(it) }, main)
        reader = r
        window = EGL14.eglCreateWindowSurface(display, config, r.surface, intArrayOf(EGL14.EGL_NONE), 0)
        if (hasFrame) draw()
    }

    private fun onFrame() {
        val st = surfaceTexture ?: return
        EGL14.eglMakeCurrent(display, idle, idle, context)
        st.updateTexImage()
        st.getTransformMatrix(matrix)
        hasFrame = true
        draw()
    }

    /** The texture's frame drawn into the reader's surface (premultiplied, as a SurfaceTexture's content is). */
    private fun draw() {
        if (window == EGL14.EGL_NO_SURFACE) return
        if (!EGL14.eglMakeCurrent(display, window, window, context)) return
        GLES20.glViewport(0, 0, readerWidth, readerHeight)
        GLES20.glClearColor(0f, 0f, 0f, 0f)
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)
        GLES20.glUseProgram(program)
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0)
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, texture)
        GLES20.glUniform1i(GLES20.glGetUniformLocation(program, "frame"), 0)
        GLES20.glUniform1f(GLES20.glGetUniformLocation(program, "opaque"), if (opaqueContent) 1f else 0f)
        GLES20.glUniformMatrix4fv(GLES20.glGetUniformLocation(program, "transform"), 1, false, matrix, 0)
        GLES20.glEnableVertexAttribArray(0)
        GLES20.glVertexAttribPointer(0, 2, GLES20.GL_FLOAT, false, 0, QUAD)
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
        EGL14.eglSwapBuffers(display, window)
    }

    /** The reader's newest image to the native side (the UI thread), then let go. */
    private fun handOver(r: ImageReader) {
        val image = runCatching { r.acquireLatestImage() }.getOrNull() ?: return
        try {
            if (alive) {
                val plane = image.planes[0]
                nativeFrame(id, plane.buffer, image.width, image.height, plane.rowStride)
            }
        } finally {
            image.close()
        }
    }

    private fun dropWindow() {
        if (window != EGL14.EGL_NO_SURFACE) {
            EGL14.eglMakeCurrent(display, idle, idle, context)
            EGL14.eglDestroySurface(display, window)
            window = EGL14.EGL_NO_SURFACE
        }
        reader?.close()
        reader = null
    }

    /** The composable left: the app told its surface goes (TextureView's onSurfaceTextureDestroyed), then
     * everything let go on the GL thread, which ends. */
    fun destroy() {
        if (!alive) return
        alive = false
        if (surface != null) nativeDestroyed(id)
        val s = surface
        surface = null
        gl.post {
            dropWindow()
            s?.release()
            surfaceTexture?.release()
            surfaceTexture = null
            if (display != EGL14.EGL_NO_DISPLAY) {
                if (context != EGL14.EGL_NO_CONTEXT && EGL14.eglMakeCurrent(display, idle, idle, context)) {
                    if (texture != 0) GLES20.glDeleteTextures(1, intArrayOf(texture), 0)
                    if (program != 0) GLES20.glDeleteProgram(program)
                }
                EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
                if (idle != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, idle)
                if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context)
                EGL14.eglReleaseThread()
            }
            thread.quitSafely()
        }
    }

    companion object {
        private const val SET_UP_TIMEOUT_S = 5L
        private const val MAX_IMAGES = 3

        // A full-viewport strip; its texture coordinates the SurfaceTexture's transform of the unit square (GL's
        // bottom-up rows), so the reader's rows come top-down; premultiplied, its alpha 1 where the content is opaque.
        private const val VERTEX = """
            attribute vec2 position;
            uniform mat4 transform;
            varying vec2 coordinate;
            void main() {
                gl_Position = vec4(position, 0.0, 1.0);
                coordinate = (transform * vec4(position * 0.5 + 0.5, 0.0, 1.0)).xy;
            }
        """
        private const val FRAGMENT = """
            #extension GL_OES_EGL_image_external : require
            precision mediump float;
            uniform samplerExternalOES frame;
            uniform float opaque;
            varying vec2 coordinate;
            void main() {
                vec4 c = texture2D(frame, coordinate);
                gl_FragColor = opaque > 0.5 ? vec4(c.rgb, 1.0) : c;
            }
        """

        private val QUAD: FloatBuffer =
            ByteBuffer.allocateDirect(8 * 4).order(ByteOrder.nativeOrder()).asFloatBuffer().apply {
                put(floatArrayOf(-1f, -1f, 1f, -1f, -1f, 1f, 1f, 1f))
                position(0)
            }

        /** A surface for the native engine `id` (made as the composable is sized). */
        @JvmStatic
        fun make(id: Long): KompozEmbeddedSurface = KompozEmbeddedSurface(id)

        @JvmStatic private external fun nativeCreated(id: Long, surface: Surface, width: Int, height: Int)
        @JvmStatic private external fun nativeChanged(id: Long, width: Int, height: Int)
        @JvmStatic private external fun nativeDestroyed(id: Long)
        @JvmStatic private external fun nativeFrame(id: Long, pixels: ByteBuffer, width: Int, height: Int, rowStride: Int)
    }
}
