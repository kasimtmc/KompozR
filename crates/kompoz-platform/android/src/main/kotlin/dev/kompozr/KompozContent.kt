package dev.kompozr

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ColorSpace
import android.net.Uri
import android.util.Log
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.nio.IntBuffer

/**
 * What a KompozR app reads from the network and other apps (C++'s KompozInput images): an http(s) URL's body
 * through HttpURLConnection, a `content://` URI's bytes through the ContentResolver, and the pictures our decoders
 * lack (HEIF, AVIF, GIF's first frame) decoded by BitmapFactory. Called from the app's worker threads (the image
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
     * allows (`width` by `height` px, 0 for the whole; `fill`: covering that box rather than fitting in it), and
     * further while it is past `maxWidth` by `maxHeight` px (Coil's `maxBitmapSize`; 0: no limit that way):
     * `[width, height, 0]` then its pixels as ARGB in sRGB; a picture in wider colors (a profile's: a phone's HEIF
     * photo) `[width, height, 1]` then its pixels in Display P3, straight, as they are in memory; or null.
     */
    @JvmStatic
    fun decodeImage(data: ByteArray, width: Int, height: Int, fill: Boolean, maxWidth: Int, maxHeight: Int): IntArray? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(data, 0, data.size, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        if (width > 0 && height > 0) {
            // How much larger the picture is than it needs to be: to cover the box, the lesser; to fit, the greater.
            val x = bounds.outWidth.toDouble() / width
            val y = bounds.outHeight.toDouble() / height
            val larger = if (fill) minOf(x, y) else maxOf(x, y)
            while (sample * 2 <= larger) sample *= 2
        }
        fun over(n: Int, max: Int) = max > 0 && (n + sample - 1) / sample > max
        while (sample < 65536 && (over(bounds.outWidth, maxWidth) || over(bounds.outHeight, maxHeight))) sample *= 2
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
        val out = IntArray(3 + w * h)
        out[0] = w
        out[1] = h
        val asTheyAre = bitmap.colorSpace == displayP3 && !bitmap.isPremultiplied &&
            bitmap.config == Bitmap.Config.ARGB_8888 && bitmap.rowBytes == w * 4
        if (asTheyAre) {
            out[2] = 1
            bitmap.copyPixelsToBuffer(IntBuffer.wrap(out, 3, w * h))
        } else {
            bitmap.getPixels(out, 3, w, 0, 0, w, h) // (these in sRGB, whatever the bitmap's)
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
