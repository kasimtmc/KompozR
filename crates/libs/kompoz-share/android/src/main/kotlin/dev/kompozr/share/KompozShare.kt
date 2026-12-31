package dev.kompozr.share

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log
import dev.kompozr.KompozFileProvider
import dev.kompozr.KompozRuntime
import java.io.File

/**
 * Sharing for KompozR's kompoz-share (its Rust `android` module the native side): one file, or texts alone, as
 * `ACTION_SEND`; several files as `ACTION_SEND_MULTIPLE` (`EXTRA_STREAM` their URIs); the texts as `EXTRA_TEXT`, the
 * title as `EXTRA_TITLE` and the chooser's. A local file goes as a `content://` URI of KompozR's file provider
 * (kompoz-platform's KompozFileProvider, every app's: nothing of this module's in the manifest), a `content://` URI
 * (a picked document) as it is, its type its provider's; the URIs are the intent's `ClipData` too and read permission
 * is granted (`FLAG_GRANT_READ_URI_PERMISSION`), so that the app chosen in the system's chooser
 * (`Intent.createChooser`) reads them.
 *
 * Called from native code on the UI thread. Texts cross JNI as UTF-8 byte arrays, a list as texts each ended by a
 * NUL (KompozShareWire).
 */
internal object KompozShare {
    private const val TAG = "kompoz"

    private fun context(): Context? = KompozRuntime.activity ?: KompozRuntime.applicationContext

    private fun uriOf(context: Context, path: String): Uri =
        if (path.startsWith("content://")) Uri.parse(path) else KompozFileProvider.uriOf(context, File(path))

    /** `paths` (their types in `types`, empty: the provider's), `texts` and `title` shared: "ok", or why not. */
    @JvmStatic
    fun share(paths: ByteArray, types: ByteArray, texts: ByteArray, title: ByteArray): ByteArray {
        val answer = try {
            share(KompozShareWire.texts(paths), KompozShareWire.texts(types), KompozShareWire.texts(texts),
                KompozShareWire.text(title))
        } catch (e: ActivityNotFoundException) {
            "no app here shares"
        } catch (e: RuntimeException) {
            Log.w(TAG, "kompoz-share: the chooser didn't start", e)
            e.toString()
        }
        return answer.toByteArray(Charsets.UTF_8)
    }

    private fun share(paths: List<String>, types: List<String>, texts: List<String>, title: String): String {
        val context = context() ?: return "no context"
        val uris = paths.map { uriOf(context, it) }
        val known = uris.mapIndexed { i, uri ->
            types.getOrNull(i)?.takeIf { it.isNotEmpty() } ?: (context.contentResolver.getType(uri) ?: "")
        }
        val type = if (uris.isEmpty()) "text/plain" else KompozShareWire.commonType(known)
        val send = Intent(KompozShareWire.action(uris.size)).setType(type)
        when (uris.size) {
            0 -> {}
            1 -> send.putExtra(Intent.EXTRA_STREAM, uris[0])
            else -> send.putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(uris))
        }
        KompozShareWire.extraText(texts)?.let { send.putExtra(Intent.EXTRA_TEXT, it) }
        if (title.isNotEmpty()) send.putExtra(Intent.EXTRA_TITLE, title)
        if (uris.isNotEmpty()) {
            // (the URIs as the intent's ClipData too: what the chooser grants the app chosen, and shows a preview of)
            val clip = ClipData.newRawUri(title.ifEmpty { null }, uris[0])
            for (u in uris.drop(1)) clip.addItem(ClipData.Item(u))
            send.clipData = clip
            send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        val chooser = Intent.createChooser(send, title.ifEmpty { null })
        if (uris.isNotEmpty()) chooser.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        if (KompozRuntime.activity == null) chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        context.startActivity(chooser)
        return "ok"
    }
}
