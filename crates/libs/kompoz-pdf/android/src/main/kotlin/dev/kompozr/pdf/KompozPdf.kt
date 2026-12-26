package dev.kompozr.pdf

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.LoadParams
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.Build
import android.os.ParcelFileDescriptor
import dev.kompozr.KompozRuntime
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.nio.ByteBuffer

/**
 * PDF documents' pages for KompozR's PdfRenderer (kompoz-pdf; its Rust `android` module the native side): Android's
 * [PdfRenderer] over a document opened from a path or a `content://` (or `file://`) URI ([open]), its page count, a
 * page's size in points and a page rendered into an ARGB_8888 bitmap filled white, whose bytes — RGBA in memory — are
 * returned ([render]).
 *
 * A document is a handle (a positive number) kept here until [close]; [open]'s failure a negative code (kompoz-pdf's
 * `ERROR_*`) with [lastError] its message. PdfRenderer opens one page at a time and isn't thread-safe: each document's
 * calls are made under its own lock, a page opened and closed in each.
 */
internal object KompozPdf {
    private const val ERROR_IO = -1L
    private const val ERROR_NOT_PDF = -2L
    private const val ERROR_PASSWORD = -3L
    private const val ERROR_UNSUPPORTED = -4L

    private class Document(val file: ParcelFileDescriptor, val renderer: PdfRenderer)

    private val documents = HashMap<Long, Document>()
    private var next = 1L
    private val lastErrors = ThreadLocal<String>()

    private fun fail(code: Long, e: Throwable?): Long {
        lastErrors.set(e?.message ?: e?.javaClass?.name ?: "")
        return code
    }

    /** The document at [source] (a path, or a `content://` / `file://` URI) opened, with its [password]; its handle. */
    @JvmStatic
    fun open(source: String, password: String?): Long {
        val file = try {
            if (source.startsWith("content://") || source.startsWith("file://")) {
                val context = KompozRuntime.applicationContext
                    ?: return fail(ERROR_IO, IllegalStateException("no application context"))
                context.contentResolver.openFileDescriptor(Uri.parse(source), "r")
                    ?: return fail(ERROR_IO, FileNotFoundException(source))
            } else {
                ParcelFileDescriptor.open(File(source), ParcelFileDescriptor.MODE_READ_ONLY)
            }
        } catch (e: Exception) {
            return fail(ERROR_IO, e)
        }
        val renderer = try {
            if (password != null) {
                if (Build.VERSION.SDK_INT < 35) {
                    file.close()
                    return fail(ERROR_UNSUPPORTED, UnsupportedOperationException("a password needs Android 15"))
                }
                PdfRenderer(file, LoadParams.Builder().setPassword(password).build())
            } else {
                PdfRenderer(file)
            }
        } catch (e: SecurityException) {
            file.close()
            return fail(ERROR_PASSWORD, e)
        } catch (e: IOException) {
            file.close()
            return fail(ERROR_NOT_PDF, e)
        } catch (e: Exception) {
            file.close()
            return fail(ERROR_NOT_PDF, e)
        }
        synchronized(documents) {
            val handle = next++
            documents[handle] = Document(file, renderer)
            return handle
        }
    }

    /** The message of this thread's last failed [open]. */
    @JvmStatic
    fun lastError(): String = lastErrors.get() ?: ""

    private fun document(handle: Long): Document? = synchronized(documents) { documents[handle] }

    /** How many pages it has. */
    @JvmStatic
    fun pageCount(handle: Long): Int {
        val d = document(handle) ?: return 0
        synchronized(d) { return d.renderer.pageCount }
    }

    /** Page [index]'s width and height in points; null where it can't be opened. */
    @JvmStatic
    fun pageSize(handle: Long, index: Int): FloatArray? {
        val d = document(handle) ?: return null
        synchronized(d) {
            return try {
                d.renderer.openPage(index).use { floatArrayOf(it.width.toFloat(), it.height.toFloat()) }
            } catch (e: Exception) {
                null
            }
        }
    }

    /**
     * Page [index] rendered to [width] x [height] pixels in [mode] (PdfRenderer's RENDER_MODE_*), white behind it:
     * its RGBA bytes, the top row first; null where it can't be.
     */
    @JvmStatic
    fun render(handle: Long, index: Int, width: Int, height: Int, mode: Int): ByteArray? {
        val d = document(handle) ?: return null
        synchronized(d) {
            var bitmap: Bitmap? = null
            return try {
                bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
                bitmap.eraseColor(Color.WHITE)
                d.renderer.openPage(index).use { it.render(bitmap, null, null, mode) }
                val buffer = ByteBuffer.allocate(bitmap.byteCount)
                bitmap.copyPixelsToBuffer(buffer)
                buffer.array()
            } catch (e: Exception) {
                null
            } catch (e: OutOfMemoryError) {
                null
            } finally {
                bitmap?.recycle()
            }
        }
    }

    /** Closes it. */
    @JvmStatic
    fun close(handle: Long) {
        val d = synchronized(documents) { documents.remove(handle) } ?: return
        synchronized(d) {
            d.renderer.close()
            d.file.close()
        }
    }
}
