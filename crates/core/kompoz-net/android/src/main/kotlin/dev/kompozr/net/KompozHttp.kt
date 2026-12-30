package dev.kompozr.net

import android.os.Build
import android.os.ext.SdkExtensions
import android.util.Log
import dev.kompozr.KompozRuntime
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.ProtocolException
import java.net.SocketTimeoutException
import java.net.URL
import java.net.UnknownHostException
import java.net.UnknownServiceException
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong
import javax.net.ssl.SSLException

/**
 * The core HTTP layer's client on Android (kompoz-net's `android::http`): each exchange a handle, one hop
 * (redirects are followed by the Rust side's rules, never here), run on Cronet's `HttpEngine` where the system has
 * it ([KompozHttpEngine]: Android 14, or an older one whose system extensions are of S's 7th version on), on
 * HttpURLConnection where it doesn't. Its request comes as bytes ([open]), its body in parts ([write]: an empty part
 * ends it), and what comes back is taken an event at a time ([next]); [close] ends it at once. Neither client keeps
 * cookies (no cookie store here; HttpURLConnection's applies only if the app set one for the whole process) or
 * caches. Called from the app's worker threads, attached to the VM.
 */
internal object KompozHttp {
    /** One exchange: what its client tells ([events], taken by [next]) and its body's parts ([parts], [write]'s). */
    class Exchange(val request: Request) {
        val events = ArrayBlockingQueue<ByteArray>(16)
        val parts = ArrayBlockingQueue<ByteArray>(4)
        @Volatile var closed = false
        /** What ends the client's work (its connection disconnected, its request cancelled). */
        @Volatile var cancel: (() -> Unit)? = null

        /** Tells an event, waiting while [next] has fallen behind; false once the exchange is closed. */
        fun tell(event: ByteArray): Boolean {
            while (!closed) {
                if (events.offer(event, 200, TimeUnit.MILLISECONDS)) return true
            }
            return false
        }

        /** The body's next part (empty: its end), waiting for it; null once the exchange is closed. */
        fun part(): ByteArray? {
            while (!closed) {
                parts.poll(200, TimeUnit.MILLISECONDS)?.let { return it }
            }
            return null
        }
    }

    /** A hop as the Rust side sends it (`wire_request`). */
    class Request(
        val method: String,
        val url: String,
        val headers: List<Pair<String, String>>,
        /** -2 no body, -1 a body of no told length. */
        val bodyLength: Long,
        val connectMillis: Int,
        val socketMillis: Int,
    ) {
        fun has(name: String) = headers.any { it.first.equals(name, ignoreCase = true) }
    }

    private val exchanges = ConcurrentHashMap<Long, Exchange>()
    private val nextHandle = AtomicLong(1)

    /** Whether Cronet's HttpEngine is there (Android 14, or S's system extensions of the 7th version on). */
    val hasEngine: Boolean by lazy {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
            SdkExtensions.getExtensionVersion(Build.VERSION_CODES.S) >= 7
    }

    private fun text(input: DataInputStream): String {
        val bytes = ByteArray(input.readInt())
        input.readFully(bytes)
        return bytes.toString(Charsets.UTF_8)
    }

    private fun parse(bytes: ByteArray): Request {
        val input = DataInputStream(ByteArrayInputStream(bytes))
        val method = text(input)
        val url = text(input)
        val headers = List(input.readInt()) { text(input) to text(input) }
        val length = input.readLong()
        return Request(method, url, headers, length, input.readInt(), input.readInt())
    }

    private fun DataOutputStream.text(s: String) {
        val b = s.toByteArray(Charsets.UTF_8)
        writeInt(b.size)
        write(b)
    }

    private fun event(kind: Int, fill: DataOutputStream.() -> Unit): ByteArray {
        val out = ByteArrayOutputStream()
        DataOutputStream(out).apply {
            writeByte(kind)
            fill()
        }
        return out.toByteArray()
    }

    fun upload(sent: Long, total: Long) = event(0) {
        writeLong(sent)
        writeLong(total)
    }

    /** A head: its status, reason, version (10, 11, 20, 30), whether the client decoded the body, URL, headers. */
    fun head(
        status: Int,
        reason: String,
        version: Int,
        decoded: Boolean,
        url: String,
        headers: List<Pair<String, String>>,
    ) = event(1) {
        writeInt(status)
        text(reason)
        writeByte(version)
        writeByte(if (decoded) 1 else 0)
        text(url)
        writeInt(headers.size)
        headers.forEach { (k, v) ->
            text(k)
            text(v)
        }
    }

    fun data(bytes: ByteArray, length: Int): ByteArray {
        val out = ByteArray(length + 1)
        out[0] = 2
        System.arraycopy(bytes, 0, out, 1, length)
        return out
    }

    val end = byteArrayOf(3)

    /** Failure kinds as the Rust side reads them. */
    const val CONNECT = 0
    const val CONNECT_TIMEOUT = 1
    const val SOCKET_TIMEOUT = 2
    const val BODY = 3
    const val INSECURE = 4
    const val OTHER = 5
    const val UNSUPPORTED_METHOD = 6

    fun failed(kind: Int, what: String) = event(4) {
        writeByte(kind)
        text(what)
    }

    /** A hop started on its client: its handle. */
    @JvmStatic
    fun open(request: ByteArray): Long {
        val exchange = Exchange(parse(request))
        val handle = nextHandle.getAndIncrement()
        exchanges[handle] = exchange
        val engine = KompozRuntime.applicationContext?.takeIf { hasEngine }
        if (engine != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            KompozHttpEngine.start(engine, exchange)
        } else {
            Thread({ connection(exchange) }, "kompoz-http").start()
        }
        return handle
    }

    /** A part of the request's body (empty: its end), waited for room [waitMillis] at most: whether it was taken. */
    @JvmStatic
    fun write(handle: Long, part: ByteArray, waitMillis: Int): Boolean {
        val exchange = exchanges[handle] ?: return true
        return exchange.parts.offer(part, waitMillis.toLong(), TimeUnit.MILLISECONDS)
    }

    /** The exchange's next event, waited for [waitMillis] at most: null if none came. */
    @JvmStatic
    fun next(handle: Long, waitMillis: Int): ByteArray? {
        val exchange = exchanges[handle] ?: return failed(OTHER, "the exchange was closed")
        return exchange.events.poll(waitMillis.toLong(), TimeUnit.MILLISECONDS)
    }

    /** Ends the exchange (again: nothing). */
    @JvmStatic
    fun close(handle: Long) {
        val exchange = exchanges.remove(handle) ?: return
        exchange.closed = true
        try {
            exchange.cancel?.invoke()
        } catch (e: Exception) {
            Log.w("kompoz", "closing an HTTP exchange: $e")
        }
    }

    /** `[client (0 HttpEngine, 1 HttpURLConnection), HTTP/2, HTTP/3, PATCH, S's system extensions' version]`. */
    @JvmStatic
    fun features(): IntArray {
        val extensions = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            SdkExtensions.getExtensionVersion(Build.VERSION_CODES.S)
        } else {
            0
        }
        return if (hasEngine) intArrayOf(0, 1, 1, 1, extensions) else intArrayOf(1, 0, 0, 0, extensions)
    }

    /** What an exception of HttpURLConnection's means: its failure kind (`answered`: the head came). */
    private fun kindOf(e: Exception, connected: Boolean, answered: Boolean): Int = when (e) {
        is ProtocolException -> if (connected) BODY else UNSUPPORTED_METHOD
        is SocketTimeoutException -> if (connected) SOCKET_TIMEOUT else CONNECT_TIMEOUT
        // (plain http:// that the app's network security config doesn't allow)
        is UnknownServiceException -> INSECURE
        is UnknownHostException, is SSLException -> CONNECT
        is IOException -> if (answered) BODY else CONNECT
        else -> OTHER
    }

    /** The version a status line names. */
    private fun versionOf(line: String?): Int = when {
        line == null -> 11
        line.startsWith("HTTP/1.0") -> 10
        line.startsWith("HTTP/2") -> 20
        else -> 11
    }

    /** One hop through HttpURLConnection, on a thread of its own: the body written as its parts come, the head and
     *  the body told as they arrive. */
    private fun connection(x: Exchange) {
        val r = x.request
        var connected = false
        var answered = false
        var c: HttpURLConnection? = null
        try {
            val conn = URL(r.url).openConnection() as HttpURLConnection
            c = conn
            x.cancel = { conn.disconnect() }
            if (x.closed) return
            conn.instanceFollowRedirects = false
            conn.useCaches = false
            conn.connectTimeout = r.connectMillis
            conn.readTimeout = r.socketMillis
            // (HttpURLConnection turns a GET with a body into a POST: not what was asked)
            if (r.bodyLength != -2L && (r.method == "GET" || r.method == "HEAD")) {
                throw ProtocolException("${r.method} with a body")
            }
            conn.requestMethod = r.method
            r.headers.forEach { (k, v) -> conn.addRequestProperty(k, v) }
            val decoded = !r.has("Accept-Encoding")
            if (r.bodyLength != -2L) {
                conn.doOutput = true
                if (r.bodyLength >= 0) {
                    conn.setFixedLengthStreamingMode(r.bodyLength)
                } else {
                    conn.setChunkedStreamingMode(64 * 1024)
                }
            }
            conn.connect()
            connected = true
            if (r.bodyLength != -2L) {
                var sent = 0L
                conn.outputStream.use { out ->
                    while (true) {
                        val part = x.part() ?: return
                        if (part.isEmpty()) break
                        out.write(part)
                        sent += part.size
                        x.tell(upload(sent, r.bodyLength))
                    }
                }
            }
            val status = conn.responseCode
            answered = true
            val headers = conn.headerFields.flatMap { (k, values) ->
                if (k == null) emptyList() else values.map { k to it }
            }
            val line = conn.getHeaderField(0)
            if (!x.tell(head(status, conn.responseMessage ?: "", versionOf(line), decoded, r.url, headers))) return
            val input: InputStream? = if (status >= 400) conn.errorStream else conn.inputStream
            input?.use {
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    val n = it.read(buffer)
                    if (n < 0) break
                    if (n > 0 && !x.tell(data(buffer, n))) return
                }
            }
            x.tell(end)
        } catch (e: Exception) {
            if (!x.closed) x.tell(failed(kindOf(e, connected, answered), e.toString()))
        } finally {
            c?.disconnect()
        }
    }
}
