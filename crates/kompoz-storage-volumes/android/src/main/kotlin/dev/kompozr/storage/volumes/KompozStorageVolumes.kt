package dev.kompozr.storage.volumes

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.os.StatFs
import android.os.storage.StorageManager
import android.os.storage.StorageVolume
import android.util.Log
import dev.kompozr.KompozRuntime
import java.io.File

/**
 * The device's storage volumes for KompozR's StorageManager (kompoz-storage-volumes; its Rust `android` module the
 * native side): StorageManager's volumes — the shared storage, SD cards, USB drives —
 * each one's id, UUID, description, directory, flags, state, kind and sizes ([volumes]), and their changes
 * ([watch]: Android 11's StorageVolumeCallback, the media broadcasts before it), told to native code on the main
 * thread ([nativeOnChanged]).
 *
 * A volume's directory is its `getDirectory()` from Android 11; on Android 10, the primary storage's and, for the
 * others, the root of the app's own folder on it (`getExternalFilesDirs`). Its sizes are StatFs's of its directory (of
 * the app's folder on it where its root can't be read). Whether a removable volume is an SD card or a USB drive isn't
 * public: its description says it ("USB").
 *
 * The list crosses JNI as one UTF-8 byte array: per volume [FIELDS] texts, each ended by a NUL.
 */
internal object KompozStorageVolumes {
    private const val TAG = "kompoz"
    /** Texts per volume: id, uuid, description, directory, flags, state, kind, total, free. */
    const val FIELDS = 9

    // Flags (kompoz-storage-volumes' android module's).
    private const val PRIMARY = 1
    private const val REMOVABLE = 2
    private const val EMULATED = 4

    // Kinds (StorageVolumeKind's, in its order).
    private const val INTERNAL = 0
    private const val SD_CARD = 1
    private const val USB = 2

    @JvmStatic external fun nativeOnChanged()

    private var callback: Any? = null
    private var receiver: BroadcastReceiver? = null

    private fun context(): Context? = KompozRuntime.applicationContext

    /** A state as StorageVolumeState's order. */
    private fun state(state: String?): Int = when (state) {
        Environment.MEDIA_MOUNTED -> 0
        Environment.MEDIA_MOUNTED_READ_ONLY -> 1
        Environment.MEDIA_UNMOUNTED -> 2
        Environment.MEDIA_CHECKING -> 3
        Environment.MEDIA_EJECTING -> 4
        Environment.MEDIA_REMOVED -> 5
        Environment.MEDIA_BAD_REMOVAL -> 6
        Environment.MEDIA_UNMOUNTABLE, Environment.MEDIA_NOFS -> 7
        else -> 8
    }

    /** A volume's directory (none where the app can't reach it by a path). */
    private fun directory(context: Context, volume: StorageVolume): File? {
        if (Build.VERSION.SDK_INT >= 30) return volume.directory
        if (volume.isPrimary) {
            @Suppress("DEPRECATION")
            return Environment.getExternalStorageDirectory()
        }
        // Android 10: the root of the app's own folder on it (`/storage/<uuid>/Android/data/<app>/files`).
        val uuid = volume.uuid ?: return null
        return context.getExternalFilesDirs(null).filterNotNull()
            .firstOrNull { it.path.startsWith("/storage/$uuid/") }
            ?.let { File("/storage/$uuid") }
    }

    /** A directory's total and free bytes (the app's folder on the same volume where its root can't be read). */
    private fun sizes(context: Context, dir: File?, uuid: String?, primary: Boolean): Pair<Long, Long> {
        val candidates = ArrayList<File>()
        dir?.let { candidates.add(it) }
        for (own in context.getExternalFilesDirs(null).filterNotNull()) {
            val mine = if (primary) own.path.startsWith("/storage/emulated/") else uuid != null && own.path.contains("/$uuid/")
            if (mine) candidates.add(own)
        }
        for (f in candidates) {
            try {
                val stat = StatFs(f.path)
                return stat.totalBytes to stat.availableBytes
            } catch (e: IllegalArgumentException) {
                // (not readable here: the next one)
            }
        }
        return 0L to 0L
    }

    /** The volumes now, encoded (see the class's text). */
    @JvmStatic
    fun volumes(): ByteArray {
        val context = context() ?: return ByteArray(0)
        val manager = context.getSystemService(StorageManager::class.java) ?: return ByteArray(0)
        val out = StringBuilder()
        val list = try {
            manager.storageVolumes
        } catch (e: RuntimeException) {
            Log.w(TAG, "kompoz: the storage volumes couldn't be read: $e")
            emptyList()
        }
        for (v in list) {
            val dir = try { directory(context, v) } catch (e: RuntimeException) { null }
            val (total, free) = if (state(v.state) <= 1) sizes(context, dir, v.uuid, v.isPrimary) else 0L to 0L
            val description = v.getDescription(context) ?: ""
            var flags = 0
            if (v.isPrimary) flags = flags or PRIMARY
            if (v.isRemovable) flags = flags or REMOVABLE
            if (v.isEmulated) flags = flags or EMULATED
            val kind = when {
                !v.isRemovable -> INTERNAL
                description.contains("USB", ignoreCase = true) -> USB
                else -> SD_CARD
            }
            val id = v.uuid ?: if (v.isPrimary) "primary" else (dir?.path ?: description)
            for (field in listOf(id, v.uuid ?: "", description, dir?.path ?: "", flags.toString(),
                                  state(v.state).toString(), kind.toString(), total.toString(), free.toString())) {
                out.append(field.replace('\u0000', ' ')).append('\u0000')
            }
        }
        return out.toString().toByteArray(Charsets.UTF_8)
    }

    /** The volumes' changes told to native code (on the main thread) while `on`. */
    @JvmStatic
    fun watch(on: Boolean) {
        val context = context() ?: return
        val main = Handler(Looper.getMainLooper())
        main.post {
            if (on) start(context) else stop(context)
        }
    }

    private fun start(context: Context) {
        if (callback != null || receiver != null) return
        val manager = context.getSystemService(StorageManager::class.java) ?: return
        if (Build.VERSION.SDK_INT >= 30) {
            val c = object : StorageManager.StorageVolumeCallback() {
                override fun onStateChanged(volume: StorageVolume) = nativeOnChanged()
            }
            manager.registerStorageVolumeCallback(context.mainExecutor, c)
            callback = c
            return
        }
        val r = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = nativeOnChanged()
        }
        val filter = IntentFilter().apply {
            for (action in listOf(Intent.ACTION_MEDIA_MOUNTED, Intent.ACTION_MEDIA_UNMOUNTED, Intent.ACTION_MEDIA_REMOVED,
                                  Intent.ACTION_MEDIA_BAD_REMOVAL, Intent.ACTION_MEDIA_EJECT, Intent.ACTION_MEDIA_CHECKING,
                                  Intent.ACTION_MEDIA_UNMOUNTABLE)) addAction(action)
            addDataScheme("file")
        }
        context.registerReceiver(r, filter)
        receiver = r
    }

    private fun stop(context: Context) {
        if (Build.VERSION.SDK_INT >= 30) {
            (callback as? StorageManager.StorageVolumeCallback)?.let {
                context.getSystemService(StorageManager::class.java)?.unregisterStorageVolumeCallback(it)
            }
        }
        callback = null
        receiver?.let { context.unregisterReceiver(it) }
        receiver = null
    }
}
