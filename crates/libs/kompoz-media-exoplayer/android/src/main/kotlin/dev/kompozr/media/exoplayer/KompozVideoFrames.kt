package dev.kompozr.media.exoplayer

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
import android.view.Surface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * A session's video frames as RGBA for KompozR, which draws every pixel itself (no Android view shows the video):
 * ExoPlayer decodes into [surface], a SurfaceTexture's, on a GL thread of the session's own; each frame is drawn
 * there (the external texture's sampler turning the decoder's YUV into RGB, its transform the crop and the rotation)
 * into an ImageReader's RGBA_8888 surface of the picture's displayed size, and each image the reader gets is handed to
 * the native session (`nativeFrame`: its pixels read where they are, a direct buffer, as KompozWebView's are). The
 * reader's queue is what waits for the GPU (no glReadPixels stall on the GL thread).
 *
 * Why not a hardware buffer straight into KompozR's Vulkan (zero copies): that needs an external-image kind in
 * kompoz-gpu's display list (a YCbCr sampler per decoder format), shared with the other platforms' decoders' images;
 * until then a frame is one copy here and one upload there, as every KompozR engine's is.
 */
internal class KompozVideoFrames(private val session: Long) {
    private val thread = HandlerThread("kompoz-video").apply { start() }
    private val gl = Handler(thread.looper)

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
    private var width = 0
    private var height = 0

    /** Whether the texture holds a frame (drawn again into a new reader as the size changes). */
    private var hasFrame = false
    private var released = false

    /** What ExoPlayer decodes into; null where GL couldn't be set up (no frames then, the sound still plays). */
    val surface: Surface?

    init {
        val done = CountDownLatch(1)
        var made: Surface? = null
        gl.post {
            made = runCatching { setUp() }.getOrNull()
            done.countDown()
        }
        done.await(SET_UP_TIMEOUT_S, TimeUnit.SECONDS)
        surface = made
    }

    /** The EGL context (a pbuffer current until a reader comes), the external texture and its SurfaceTexture. */
    private fun setUp(): Surface? {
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
        st.setOnFrameAvailableListener({ onFrame() }, gl)
        surfaceTexture = st
        return Surface(st)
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

    /** The picture's displayed size (rotation and pixel aspect applied): a reader of that size from now on. */
    fun resize(w: Int, h: Int) {
        gl.post {
            if (released || w <= 0 || h <= 0 || (w == width && h == height)) return@post
            width = w
            height = h
            dropWindow()
            val r = ImageReader.newInstance(
                w, h, PixelFormat.RGBA_8888, MAX_IMAGES,
                HardwareBuffer.USAGE_CPU_READ_OFTEN or HardwareBuffer.USAGE_GPU_COLOR_OUTPUT,
            )
            r.setOnImageAvailableListener({ handOver(it) }, gl)
            reader = r
            window = EGL14.eglCreateWindowSurface(display, config, r.surface, intArrayOf(EGL14.EGL_NONE), 0)
            // (a frame that came before the size: drawn now, so a paused player's first picture isn't lost)
            if (hasFrame) draw()
        }
    }

    private fun onFrame() {
        val st = surfaceTexture ?: return
        if (released) return
        // (consumed even without a reader: the decoder's next frame waits for it)
        EGL14.eglMakeCurrent(display, idle, idle, context)
        st.updateTexImage()
        st.getTransformMatrix(matrix)
        hasFrame = true
        draw()
    }

    /** The texture's frame drawn into the reader's surface (none yet: kept for when it comes). */
    private fun draw() {
        if (window == EGL14.EGL_NO_SURFACE) return
        if (!EGL14.eglMakeCurrent(display, window, window, context)) return
        GLES20.glViewport(0, 0, width, height)
        GLES20.glUseProgram(program)
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0)
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, texture)
        GLES20.glUniform1i(GLES20.glGetUniformLocation(program, "frame"), 0)
        GLES20.glUniformMatrix4fv(GLES20.glGetUniformLocation(program, "transform"), 1, false, matrix, 0)
        GLES20.glEnableVertexAttribArray(0)
        GLES20.glVertexAttribPointer(0, 2, GLES20.GL_FLOAT, false, 0, QUAD)
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
        EGL14.eglSwapBuffers(display, window)
    }

    /** The reader's newest image to the native session, then let go (its buffer back to the queue). */
    private fun handOver(r: ImageReader) {
        val image = runCatching { r.acquireLatestImage() }.getOrNull() ?: return
        try {
            if (!released && r === reader) {
                val plane = image.planes[0]
                KompozMediaPlayer.frame(session, plane.buffer, image.width, image.height, plane.rowStride)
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

    /** Everything let go on the GL thread, which then ends (after the player stopped decoding into [surface]). */
    fun release() {
        gl.post {
            released = true
            dropWindow()
            surface?.release()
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

    private companion object {
        const val SET_UP_TIMEOUT_S = 5L
        const val MAX_IMAGES = 3

        // A full-viewport strip; its texture coordinates the SurfaceTexture's transform of the unit square (the
        // decoder's crop, its rotation, GL's bottom-up rows), so the reader's rows come top-down as displayed.
        const val VERTEX = """
            attribute vec2 position;
            uniform mat4 transform;
            varying vec2 coordinate;
            void main() {
                gl_Position = vec4(position, 0.0, 1.0);
                coordinate = (transform * vec4(position * 0.5 + 0.5, 0.0, 1.0)).xy;
            }
        """
        const val FRAGMENT = """
            #extension GL_OES_EGL_image_external : require
            precision mediump float;
            uniform samplerExternalOES frame;
            varying vec2 coordinate;
            void main() {
                gl_FragColor = vec4(texture2D(frame, coordinate).rgb, 1.0);
            }
        """

        val QUAD: FloatBuffer = ByteBuffer.allocateDirect(8 * 4).order(ByteOrder.nativeOrder()).asFloatBuffer().apply {
            put(floatArrayOf(-1f, -1f, 1f, -1f, -1f, 1f, 1f, 1f))
            position(0)
        }
    }
}
