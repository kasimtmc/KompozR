package dev.kompozr

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.ImageFormat
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.ImageReader
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.provider.Settings
import android.util.Log
import android.view.Surface
import java.nio.ByteBuffer
import java.util.concurrent.Executor

/**
 * The cameras for KompozR's Camera (kompoz-ui's camera, kompoz-platform's android::camera its native side; what
 * kompoz-qr's QrScanner reads): Camera2's device streaming YUV_420_888 frames into an ImageReader on a thread of the
 * camera's own, each frame's planes handed to native code as they are (direct buffers) and closed after; and the
 * camera permission, asked from a transparent activity of this library's ([Permission]) whose answer is its own.
 *
 * android.permission.CAMERA is the app's own manifest's to declare (this module's doesn't); without it there is no
 * camera here, and the log says why. The permission's answers: [GRANTED], [NOT_DETERMINED], [DENIED] (the user may be
 * asked again, the system suggests saying why), [DENIED_PERMANENTLY] (only the settings allow it now),
 * [UNAVAILABLE]. The user's first answer is remembered (a preference) to tell "not asked" from "denied for good",
 * which Android reports alike.
 */
@Suppress("unused") // (the app's)
internal object KompozCamera {
    private const val GRANTED = 0
    private const val NOT_DETERMINED = 1
    private const val DENIED = 2
    private const val DENIED_PERMANENTLY = 3
    private const val UNAVAILABLE = 4

    // Errors (kompoz-ui's CameraError, in its order).
    private const val ERROR_NOT_AVAILABLE = 0
    private const val ERROR_PERMISSION = 1
    private const val ERROR_IN_USE = 2
    private const val ERROR_DISCONNECTED = 3
    private const val ERROR_FAILED = 4

    private const val PREFERENCES = "dev.kompozr.camera"
    private const val NO_PERMISSION = "kompoz: the camera needs " +
        "<uses-permission android:name=\"android.permission.CAMERA\" /> in the app's AndroidManifest.xml"

    private fun declared(context: Context): Boolean {
        val info = try {
            context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        } catch (e: PackageManager.NameNotFoundException) {
            return false
        }
        return info.requestedPermissions?.contains(Manifest.permission.CAMERA) == true
    }

    /** [permission], for native code. */
    @JvmStatic
    fun status(): Long = permission().toLong()

    /** Whether the app may use the cameras, as the native side's codes. */
    private fun permission(): Int {
        val context = KompozFiles.context ?: return UNAVAILABLE
        if (!context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) return UNAVAILABLE
        if (!declared(context)) {
            Log.e("kompoz", NO_PERMISSION)
            return UNAVAILABLE
        }
        if (context.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) return GRANTED
        val activity = KompozFiles.activity.get()
        if (activity?.shouldShowRequestPermissionRationale(Manifest.permission.CAMERA) == true) return DENIED
        val asked = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE).getBoolean("asked", false)
        return if (asked) DENIED_PERMANENTLY else NOT_DETERMINED
    }

    /** Asks the user: the answer comes to nativeOnPermission with `request`. */
    @JvmStatic
    fun request(request: Long) {
        val activity = KompozFiles.activity.get()
        val now = permission()
        if (activity == null || now == GRANTED || now == UNAVAILABLE) {
            nativeOnPermission(request, now)
            return
        }
        activity.startActivity(Intent(activity, Permission::class.java).putExtra("request", request))
        @Suppress("DEPRECATION")
        activity.overridePendingTransition(0, 0)
    }

    /** The app's page of the system's settings (where its permissions are changed): whether it opened. */
    @JvmStatic
    fun openSettings(): Boolean {
        val activity = KompozFiles.activity.get() ?: return false
        return try {
            activity.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.fromParts("package", activity.packageName, null)))
            true
        } catch (e: ActivityNotFoundException) {
            false
        }
    }

    /** The transparent activity that asks for the permission, its answer its own. */
    class Permission : Activity() {
        private var request = 0L

        override fun onCreate(savedInstanceState: Bundle?) {
            super.onCreate(savedInstanceState)
            request = intent.getLongExtra("request", 0)
            if (savedInstanceState == null) requestPermissions(arrayOf(Manifest.permission.CAMERA), 1)
        }

        override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, results: IntArray) {
            super.onRequestPermissionsResult(requestCode, permissions, results)
            // (an empty answer: the request was interrupted, nothing was decided)
            if (results.isNotEmpty()) {
                getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE).edit().putBoolean("asked", true).apply()
            }
            val code = when {
                results.firstOrNull() == PackageManager.PERMISSION_GRANTED -> GRANTED
                results.isEmpty() -> NOT_DETERMINED
                shouldShowRequestPermissionRationale(Manifest.permission.CAMERA) -> DENIED
                else -> DENIED_PERMANENTLY
            }
            nativeOnPermission(request, code)
            finish()
            @Suppress("DEPRECATION")
            overridePendingTransition(0, 0)
        }
    }

    /** A camera streaming: its thread, device, session and reader. */
    private class Running(val id: Long, val thread: HandlerThread, val handler: Handler) {
        @Volatile var device: CameraDevice? = null
        @Volatile var session: CameraCaptureSession? = null
        @Volatile var reader: ImageReader? = null
        @Volatile var stopped = false
        var sensorOrientation = 0
        var front = false
    }

    private val running = HashMap<Long, Running>()

    /** The camera facing `facing` (0 back, 1 front, 2 external; else the first there is). */
    private fun choose(manager: CameraManager, facing: Int): String? {
        val want = when (facing) {
            1 -> CameraCharacteristics.LENS_FACING_FRONT
            2 -> CameraCharacteristics.LENS_FACING_EXTERNAL
            else -> CameraCharacteristics.LENS_FACING_BACK
        }
        val ids = manager.cameraIdList
        return ids.firstOrNull { manager.getCameraCharacteristics(it).get(CameraCharacteristics.LENS_FACING) == want }
            ?: ids.firstOrNull()
    }

    /** The size of the camera's YUV outputs nearest `width` × `height`. */
    private fun size(manager: CameraManager, id: String, width: Int, height: Int): android.util.Size {
        val map = manager.getCameraCharacteristics(id).get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
        val sizes = map?.getOutputSizes(ImageFormat.YUV_420_888) ?: return android.util.Size(width, height)
        return sizes.minByOrNull { Math.abs(it.width * it.height - width * height) + Math.abs(it.width - width) }
            ?: android.util.Size(width, height)
    }

    /**
     * Starts the camera: frames go to nativeOnFrame with `id`, an error to nativeOnError. Whether it started (else
     * nativeOnError said why).
     */
    @SuppressLint("MissingPermission") // (asked before: the native side checks the permission first)
    @JvmStatic
    fun start(id: Long, facing: Int, width: Int, height: Int): Boolean {
        val context = KompozFiles.context
        if (context == null || permission() != GRANTED) {
            nativeOnError(id, if (context == null) ERROR_NOT_AVAILABLE else ERROR_PERMISSION, ByteArray(0))
            return false
        }
        val manager = context.getSystemService(CameraManager::class.java)
        val cameraId = try {
            manager?.let { choose(it, facing) }
        } catch (e: CameraAccessException) {
            null
        }
        if (manager == null || cameraId == null) {
            nativeOnError(id, ERROR_NOT_AVAILABLE, ByteArray(0))
            return false
        }
        val thread = HandlerThread("kompoz-camera").apply { start() }
        val r = Running(id, thread, Handler(thread.looper))
        val characteristics = manager.getCameraCharacteristics(cameraId)
        r.sensorOrientation = characteristics.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 0
        r.front = characteristics.get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_FRONT
        val size = size(manager, cameraId, width, height)
        val reader = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 2)
        r.reader = reader
        reader.setOnImageAvailableListener({ frame(r, it) }, r.handler)
        synchronized(running) { running[id] = r }
        try {
            manager.openCamera(cameraId, object : CameraDevice.StateCallback() {
                override fun onOpened(device: CameraDevice) {
                    if (r.stopped) {
                        device.close()
                        return
                    }
                    r.device = device
                    session(r, device, reader.surface)
                }

                override fun onDisconnected(device: CameraDevice) {
                    device.close()
                    if (!r.stopped) nativeOnError(id, ERROR_DISCONNECTED, ByteArray(0))
                }

                override fun onError(device: CameraDevice, error: Int) {
                    device.close()
                    val code = when (error) {
                        ERROR_CAMERA_IN_USE, ERROR_MAX_CAMERAS_IN_USE -> ERROR_IN_USE
                        ERROR_CAMERA_DISABLED -> ERROR_PERMISSION
                        else -> ERROR_FAILED
                    }
                    if (!r.stopped) nativeOnError(id, code, ("camera device error $error").toByteArray())
                }
            }, r.handler)
        } catch (e: Exception) { // (CameraAccessException, SecurityException, IllegalArgumentException)
            Log.w("kompoz", "camera: $e")
            stop(id)
            nativeOnError(id, if (e is SecurityException) ERROR_PERMISSION else ERROR_FAILED, (e.toString()).toByteArray())
            return false
        }
        return true
    }

    private fun session(r: Running, device: CameraDevice, surface: Surface) {
        val executor = Executor { r.handler.post(it) }
        val callback = object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) {
                if (r.stopped) {
                    session.close()
                    return
                }
                r.session = session
                try {
                    val request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                        addTarget(surface)
                        set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
                        set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON)
                    }
                    session.setRepeatingRequest(request.build(), null, r.handler)
                } catch (e: Exception) { // (CameraAccessException, IllegalStateException: closed meanwhile)
                    if (!r.stopped) nativeOnError(r.id, ERROR_FAILED, (e.toString()).toByteArray())
                }
            }

            override fun onConfigureFailed(session: CameraCaptureSession) {
                if (!r.stopped) nativeOnError(r.id, ERROR_FAILED, ("the capture session wasn't configured").toByteArray())
            }
        }
        try {
            device.createCaptureSession(SessionConfiguration(SessionConfiguration.SESSION_REGULAR,
                listOf(OutputConfiguration(surface)), executor, callback))
        } catch (e: Exception) {
            if (!r.stopped) nativeOnError(r.id, ERROR_FAILED, (e.toString()).toByteArray())
        }
    }

    /** The display's rotation, degrees. */
    private fun displayDegrees(): Int {
        val activity = KompozFiles.activity.get() ?: return 0
        @Suppress("DEPRECATION")
        val rotation = activity.display?.rotation ?: activity.windowManager.defaultDisplay.rotation
        return when (rotation) {
            Surface.ROTATION_90 -> 90
            Surface.ROTATION_180 -> 180
            Surface.ROTATION_270 -> 270
            else -> 0
        }
    }

    /** A frame to native code, on the camera's thread. */
    private fun frame(r: Running, reader: ImageReader) {
        val image = try {
            reader.acquireLatestImage()
        } catch (e: IllegalStateException) {
            null
        } ?: return
        try {
            if (r.stopped) return
            val planes = image.planes
            val display = displayDegrees()
            // (as the screen shows it: the sensor's turn less the display's, a front camera's the other way)
            val rotation = if (r.front) (r.sensorOrientation + display) % 360 else (r.sensorOrientation - display + 360) % 360
            nativeOnFrame(r.id, image.width, image.height, planes[0].buffer, planes[0].rowStride,
                planes[1].buffer, planes[2].buffer, planes[1].rowStride, planes[1].pixelStride,
                rotation, r.front, image.timestamp)
        } finally {
            image.close()
        }
    }

    /** Stops the camera; no frame is handed over after it returns. */
    @JvmStatic
    fun stop(id: Long) {
        val r = synchronized(running) { running.remove(id) } ?: return
        r.stopped = true
        // (closed on the camera's thread, after any frame it is handing over; waited for)
        val done = java.util.concurrent.CountDownLatch(1)
        val closed = r.handler.post {
            try {
                r.session?.close()
                r.device?.close()
                r.reader?.close()
            } finally {
                done.countDown()
            }
        }
        if (closed) done.await(2, java.util.concurrent.TimeUnit.SECONDS)
        r.thread.quitSafely()
    }

    @JvmStatic private external fun nativeOnPermission(request: Long, code: Int)

    @JvmStatic private external fun nativeOnFrame(id: Long, width: Int, height: Int, y: ByteBuffer, yRowStride: Int,
        u: ByteBuffer, v: ByteBuffer, uvRowStride: Int, uvPixelStride: Int, rotation: Int, mirrored: Boolean,
        timestamp: Long)

    @JvmStatic private external fun nativeOnError(id: Long, code: Int, message: ByteArray)
}
