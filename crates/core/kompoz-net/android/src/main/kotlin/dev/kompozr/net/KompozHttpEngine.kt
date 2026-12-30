package dev.kompozr.net

import android.annotation.SuppressLint
import android.content.Context
import android.net.http.HttpEngine
import android.net.http.HttpException
import android.net.http.NetworkException
import android.net.http.UploadDataProvider
import android.net.http.UploadDataSink
import android.net.http.UrlRequest
import android.net.http.UrlResponseInfo
import java.nio.ByteBuffer
import java.util.concurrent.Executors

/**
 * [KompozHttp]'s hops on Cronet's `HttpEngine` (the system's, where it has one: Android 14, or S's system extensions
 * of the 7th version on): HTTP/2, HTTP/3 (QUIC) and Brotli, no cache, no cookies kept. A redirect isn't followed here:
 * its head is told as the answer and the request cancelled (the Rust side's rules follow it). A body is read from the
 * exchange's parts as the engine asks for it. The engine has no timeouts of a request: the Rust side keeps them.
 */
// (used only where KompozHttp.hasEngine says the system has HttpEngine: S's 7th extensions, which lint can't see)
@SuppressLint("NewApi")
internal object KompozHttpEngine {
    @Volatile private var engine: HttpEngine? = null

    /** The callbacks' and the body's threads (a body's read waits for its parts). */
    private val executor = Executors.newCachedThreadPool { r ->
        Thread(r, "kompoz-http-engine").apply { isDaemon = true }
    }

    /** The app's one engine, made as it is first wanted. */
    private fun engine(context: Context): HttpEngine = engine ?: synchronized(this) {
        engine ?: HttpEngine.Builder(context.applicationContext)
            .setEnableHttp2(true)
            .setEnableQuic(true)
            .setEnableBrotli(true)
            .setEnableHttpCache(HttpEngine.Builder.HTTP_CACHE_DISABLED, 0)
            .build()
            .also { engine = it }
    }

    private fun versionOf(protocol: String?): Int = when (protocol?.lowercase()) {
        "h2" -> 20
        "h3", "quic" -> 30
        "http/1.0" -> 10
        else -> 11
    }

    private fun headOf(info: UrlResponseInfo): ByteArray {
        val headers = info.headers.asList.map { it.key to it.value }
        // (the engine decodes the encodings it knows whatever the request asked for)
        return KompozHttp.head(
            info.httpStatusCode,
            info.httpStatusText ?: "",
            versionOf(info.negotiatedProtocol),
            true,
            info.url,
            headers,
        )
    }

    /** What the engine's failure means: its kind for the Rust side (`answered`: the head came). */
    private fun kindOf(e: HttpException, answered: Boolean): Int {
        if (e !is NetworkException) return KompozHttp.OTHER
        return when (e.errorCode) {
            NetworkException.ERROR_CONNECTION_TIMED_OUT -> KompozHttp.CONNECT_TIMEOUT
            NetworkException.ERROR_TIMED_OUT -> if (answered) KompozHttp.SOCKET_TIMEOUT else KompozHttp.CONNECT_TIMEOUT
            NetworkException.ERROR_HOSTNAME_NOT_RESOLVED,
            NetworkException.ERROR_INTERNET_DISCONNECTED,
            NetworkException.ERROR_CONNECTION_REFUSED,
            NetworkException.ERROR_ADDRESS_UNREACHABLE,
            -> KompozHttp.CONNECT
            NetworkException.ERROR_CONNECTION_CLOSED,
            NetworkException.ERROR_CONNECTION_RESET,
            NetworkException.ERROR_NETWORK_CHANGED,
            NetworkException.ERROR_QUIC_PROTOCOL_FAILED,
            -> if (answered) KompozHttp.BODY else KompozHttp.CONNECT
            else -> if (answered) KompozHttp.BODY else KompozHttp.OTHER
        }
    }

    /** The exchange's body as the engine reads it: its parts, as they come. */
    private class Body(val x: KompozHttp.Exchange) : UploadDataProvider() {
        private var part: ByteArray? = null
        private var at = 0
        private var sent = 0L

        override fun getLength(): Long = if (x.request.bodyLength >= 0) x.request.bodyLength else -1

        override fun read(sink: UploadDataSink, buffer: ByteBuffer) {
            var p = part
            if (p == null || at == p.size) {
                p = x.part()
                if (p == null) {
                    sink.onReadError(java.io.IOException("the exchange was closed"))
                    return
                }
                part = p
                at = 0
                if (p.isEmpty()) {
                    sink.onReadSucceeded(true)
                    return
                }
            }
            val n = minOf(buffer.remaining(), p.size - at)
            buffer.put(p, at, n)
            at += n
            sent += n
            x.tell(KompozHttp.upload(sent, x.request.bodyLength))
            sink.onReadSucceeded(false)
        }

        override fun rewind(sink: UploadDataSink) {
            // (a streamed body is sent once: a retry that needs it again fails)
            sink.onRewindError(java.io.IOException("the request body can't be sent again"))
        }
    }

    /** What the engine tells of one exchange, told on to it. */
    private class Callback(val x: KompozHttp.Exchange) : UrlRequest.Callback {
        private val buffer = ByteBuffer.allocateDirect(64 * 1024)
        @Volatile private var answered = false
        @Volatile private var done = false

        override fun onRedirectReceived(request: UrlRequest, info: UrlResponseInfo, location: String) {
            // (not followed here: the redirect is the answer, its body left)
            done = true
            x.tell(headOf(info))
            x.tell(KompozHttp.end)
            request.cancel()
        }

        override fun onResponseStarted(request: UrlRequest, info: UrlResponseInfo) {
            answered = true
            if (!x.tell(headOf(info))) return request.cancel()
            request.read(buffer)
        }

        override fun onReadCompleted(request: UrlRequest, info: UrlResponseInfo, data: ByteBuffer) {
            data.flip()
            val bytes = ByteArray(data.remaining())
            data.get(bytes)
            data.clear()
            if (bytes.isNotEmpty() && !x.tell(KompozHttp.data(bytes, bytes.size))) return request.cancel()
            request.read(data)
        }

        override fun onSucceeded(request: UrlRequest, info: UrlResponseInfo) {
            done = true
            x.tell(KompozHttp.end)
        }

        override fun onFailed(request: UrlRequest, info: UrlResponseInfo?, error: HttpException) {
            done = true
            x.tell(KompozHttp.failed(kindOf(error, answered), error.toString()))
        }

        override fun onCanceled(request: UrlRequest, info: UrlResponseInfo?) {
            if (!done && !x.closed) x.tell(KompozHttp.failed(KompozHttp.OTHER, "the request was cancelled"))
        }
    }

    /** The exchange's hop started on the engine. */
    fun start(context: Context, x: KompozHttp.Exchange) {
        val r = x.request
        try {
            val builder = engine(context).newUrlRequestBuilder(r.url, executor, Callback(x))
                .setHttpMethod(r.method)
                .setCacheDisabled(true)
            r.headers.forEach { (k, v) -> builder.addHeader(k, v) }
            if (r.bodyLength != -2L) {
                // (the engine refuses a body without a type)
                if (!r.has("Content-Type")) builder.addHeader("Content-Type", "application/octet-stream")
                builder.setUploadDataProvider(Body(x), executor)
            }
            val request = builder.build()
            x.cancel = { request.cancel() }
            if (!x.closed) request.start()
        } catch (e: Exception) {
            // (a URL or a header the engine refuses)
            x.tell(KompozHttp.failed(KompozHttp.OTHER, e.toString()))
        }
    }
}
