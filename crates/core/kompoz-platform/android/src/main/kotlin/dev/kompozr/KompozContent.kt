package dev.kompozr

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ColorSpace
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.util.Log
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.nio.IntBuffer

/**
 * What a KompozR app reads from the network and other apps: an http(s) URL's body
 * through HttpURLConnection, a `content://` URI's bytes (or its file descriptor) through the ContentResolver, another
 * app's content provider's method called ([callProvider]), and the pictures our decoders
 * lack (HEIF, AVIF) decoded by BitmapFactory. Called from the app's worker threads (the image
 * loader's), attached to the VM; the app's context is the application's, kept as the first activity is created.
 */
internal object KompozContent {
    @Volatile
    @JvmStatic
    var context: Context? = null

    private val displayP3 = ColorSpace.get(ColorSpace.Named.DISPLAY_P3)

    /** The body of an http(s) GET (redirects followed, 15 s to connect, 20 s between reads), or null. */
    @JvmStatic
    fun httpGet(url: ByteArray): ByteArray? {
        val address = url.toString(Charsets.UTF_8)
        var connection: HttpURLConnection? = null
        return try {
            connection = URL(address).openConnection() as HttpURLConnection
            connection.connectTimeout = 15_000
            connection.readTimeout = 20_000
            connection.instanceFollowRedirects = true
            if (connection.responseCode / 100 != 2) {
                Log.w("kompoz", "$address: HTTP ${connection.responseCode}")
                null
            } else {
                connection.inputStream.use { readAll(it) }
            }
        } catch (e: Exception) { // (plain http:// needs the app's usesCleartextTraffic)
            Log.w("kompoz", "can't load $address: $e")
            null
        } finally {
            connection?.disconnect()
        }
    }

    /** A `content://` URI's bytes from its provider, or null. */
    @JvmStatic
    fun readContent(uri: ByteArray): ByteArray? {
        val c = context ?: return null
        val text = uri.toString(Charsets.UTF_8)
        return try {
            c.contentResolver.openInputStream(Uri.parse(text))?.use { readAll(it) }
        } catch (e: Exception) {
            Log.w("kompoz", "can't read $text: $e")
            null
        }
    }

    /**
     * A `content://` URI's document opened for reading through its provider: its file descriptor, detached (the
     * caller's to close: an image's header read from it without the rest), or -1.
     */
    @JvmStatic
    fun openContent(uri: ByteArray): Int {
        val c = context ?: return -1
        val text = uri.toString(Charsets.UTF_8)
        return try {
            c.contentResolver.openFileDescriptor(Uri.parse(text), "r")?.detachFd() ?: -1
        } catch (e: Exception) {
            Log.w("kompoz", "can't open $text: $e")
            -1
        }
    }

    /**
     * What tells a `content://` URI's content from what it was before it was changed: what its provider says of when it
     * was modified (MediaStore's time and generation, a document's time) and its size; null if it says none. Asked for
     * as columns, not of the opened file, which a cloud's provider would have to download.
     */
    @JvmStatic
    fun contentStamp(uri: ByteArray): ByteArray? {
        val c = context ?: return null
        val address = Uri.parse(uri.toString(Charsets.UTF_8))
        val columns = when {
            address.authority == "media" && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R ->
                arrayOf("date_modified", "_size", "generation_modified")
            address.authority == "media" -> arrayOf("date_modified", "_size")
            DocumentsContract.isDocumentUri(c, address) -> arrayOf("last_modified", "_size")
            else -> null
        }
        // (A provider may refuse columns it doesn't have: then those it gives by itself.)
        val stamp = (if (columns != null) columnsOf(c, address, columns) else null) ?: columnsOf(c, address, null)
        return stamp?.toByteArray()
    }

    /**
     * A content provider's method called (`ContentResolver.call(authority, method, arg, extras)`, API 29) for
     * kompoz-ui's ContentResolver: [request] is KompozBundleWire's call (the authority, the method, the arg, the
     * extras), the answer its answer (the bundle the provider gave) or failure (what it threw: a SecurityException,
     * the IllegalArgumentException of an authority no provider has, the provider's own). On the caller's thread,
     * blocking until the provider answers. An exception isn't thrown to Rust: it is the failure.
     */
    @JvmStatic
    fun callProvider(request: ByteArray): ByteArray = try {
        val c = context ?: throw IllegalStateException("kompoz: no application context yet")
        val call = KompozBundleWire.readProviderCall(request)
        val answer = c.contentResolver.call(call.authority, call.method, call.arg, KompozBundles.toBundle(call.extras))
        KompozBundleWire.providerAnswer(KompozBundles.toMap(answer))
    } catch (e: Exception) {
        KompozBundleWire.providerFailure(e.javaClass.name, e.message)
    }

    private fun columnsOf(context: Context, uri: Uri, columns: Array<String>?): String? = try {
        context.contentResolver.query(uri, columns, null, null, null)?.use { cursor ->
            if (!cursor.moveToFirst()) return null
            val values = listOf("date_modified", "last_modified", "generation_modified", "_size").map { name ->
                val i = cursor.getColumnIndex(name)
                if (i < 0 || cursor.isNull(i)) "" else cursor.getString(i).orEmpty()
            }
            if (values.all { it.isEmpty() }) null else values.joinToString("-")
        }
    } catch (e: Exception) { // (gone, not allowed, or no such column)
        null
    }

    /** A URI's content as `mimeType` (its provider's own type, or one it can turn it into), or null. */
    fun readTyped(context: Context, uri: Uri, mimeType: String): ByteArray? = try {
        val resolver = context.contentResolver
        val type = resolver.getType(uri)
        if (type != null && android.content.ClipDescription.compareMimeTypes(type, mimeType)) {
            resolver.openInputStream(uri)?.use { readAll(it) }
        } else {
            resolver.openTypedAssetFileDescriptor(uri, mimeType, null)?.use { d -> d.createInputStream().use { readAll(it) } }
        }
    } catch (e: Exception) {
        null
    }

    /**
     * A picture's bytes decoded by BitmapFactory, scaled down by a power of two as far as the size asked for
     * allows (`width` by `height` px, 0 for any that way; `fill`: covering that box rather than fitting in it), and
     * further while it is past `maxWidth` by `maxHeight` px (Coil's `maxBitmapSize`; 0: no limit that way) or what a
     * bitmap of KompozR's holds, as its own decoders do (kompoz-graphics' `image_sample_size`):
     * `[width, height, 0, full width, full height]` (the picture's own size after) then its pixels as ARGB in sRGB; a
     * picture in wider colors (a profile's: a phone's HEIF photo) `[width, height, 1, full width, full height]` then
     * its pixels in Display P3, straight, as they are in memory; or null.
     */
    @JvmStatic
    fun decodeImage(data: ByteArray, width: Int, height: Int, fill: Boolean, maxWidth: Int, maxHeight: Int): IntArray? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(data, 0, data.size, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        // How much larger the picture is than it needs to be: to cover the box, the lesser; to fit, the greater.
        val x = bounds.outWidth.toDouble() / width
        val y = bounds.outHeight.toDouble() / height
        val larger = when {
            width <= 0 && height <= 0 -> 1.0
            width <= 0 -> y
            height <= 0 -> x
            fill -> minOf(x, y)
            else -> maxOf(x, y)
        }
        while (sample < 65536 && sample * 2 <= larger) sample *= 2
        fun sampled(n: Int) = (n.toLong() + sample - 1) / sample
        fun over(n: Int, max: Int) = sampled(n) > if (max > 0) minOf(max, 32768) else 32768
        while (
            sample < 65536 && (
                over(bounds.outWidth, maxWidth) || over(bounds.outHeight, maxHeight) ||
                    sampled(bounds.outWidth) * sampled(bounds.outHeight) > 1L shl 28
                )
        ) sample *= 2
        val options = BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = Bitmap.Config.ARGB_8888
            if (bounds.outColorSpace?.isWideGamut == true) {
                inPreferredColorSpace = displayP3
                inPremultiplied = false
            }
        }
        val bitmap = BitmapFactory.decodeByteArray(data, 0, data.size, options) ?: return null
        val w = bitmap.width
        val h = bitmap.height
        val out = IntArray(5 + w * h)
        out[0] = w
        out[1] = h
        out[3] = bounds.outWidth
        out[4] = bounds.outHeight
        val asTheyAre = bitmap.colorSpace == displayP3 && !bitmap.isPremultiplied &&
            bitmap.config == Bitmap.Config.ARGB_8888 && bitmap.rowBytes == w * 4
        if (asTheyAre) {
            out[2] = 1
            bitmap.copyPixelsToBuffer(IntBuffer.wrap(out, 5, w * h))
        } else {
            bitmap.getPixels(out, 5, w, 0, 0, w, h) // (these in sRGB, whatever the bitmap's)
        }
        bitmap.recycle()
        return out
    }

    private fun readAll(input: InputStream): ByteArray {
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(16384)
        while (true) {
            val n = input.read(buffer)
            if (n <= 0) break
            out.write(buffer, 0, n)
        }
        return out.toByteArray()
    }
}
