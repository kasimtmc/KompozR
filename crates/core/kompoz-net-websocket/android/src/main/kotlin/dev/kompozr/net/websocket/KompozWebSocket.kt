package dev.kompozr.net.websocket

import android.security.NetworkSecurityPolicy
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.ProxySelector
import java.net.Socket
import java.net.SocketTimeoutException
import java.net.URI
import java.net.UnknownHostException
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SNIHostName
import javax.net.ssl.SSLException
import javax.net.ssl.SSLPeerUnverifiedException
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

/**
 * The core WebSockets' connection on Android (kompoz-net's `android::websocket`): a socket to the host, through
 * the system's proxy for its URL (an HTTP proxy's `CONNECT` tunnel, or SOCKS), with TLS by the system's [SSLSocket]
 * for `wss://` (the app's network security config's trust, the host's name checked, SNI, ALPN's `http/1.1`); a
 * cleartext `ws://` only where that config permits it. The WebSocket's upgrade and framing are the Rust side's: this
 * class moves bytes. Each connection is a handle: [open] starts it on a thread of its own, [opened] tells when it is
 * (or why it failed), [read] takes what its reading thread got, [write] sends bytes whole, [close] ends it at once.
 * Called from the app's worker threads, attached to the VM.
 */
internal object KompozWebSocket {
    /** What [opened] and [read] tell: a status byte, then data or what failed (UTF-8). */
    private const val OK = 0
    private const val END = 1
    private const val WAITED = 2
    private const val FAILED = 3

    /** Why an open failed ([opened]'s status). */
    private const val CONNECT = 1
    private const val TIMEOUT = 2
    private const val CLEARTEXT = 3
    private const val TLS = 4
    private const val OTHER = 5

    /** What the reading thread got: bytes, their end (none), or why reading failed. */
    class Part(val bytes: ByteArray, val failure: String? = null)

    class Connection(val host: String, val port: Int, val tls: Boolean, val connectMillis: Int) {
        /** The open's outcome (one: [OK], or a failure's status and what it says). */
        val outcome = ArrayBlockingQueue<ByteArray>(1)
        /** What the reading thread got: parts, then an empty one (the end) or a failed one. */
        val parts = ArrayBlockingQueue<Part>(16)
        /** The part [read] is taking from (an end or a failure stays), and how far it has. */
        var part: Part? = null
        var taken = 0
        @Volatile var closed = false
        /** The sockets as they are made (the proxy's or host's, and TLS's over it): what [close] closes. */
        @Volatile var raw: Socket? = null
        @Volatile var socket: Socket? = null
        @Volatile var output: OutputStream? = null
        val writing = Any()

        fun end() {
            closed = true
            runCatching { raw?.close() }
            runCatching { socket?.close() }
        }
    }

    private val connections = ConcurrentHashMap<Long, Connection>()
    private val nextHandle = AtomicLong(1)

    private fun told(status: Int, what: String = ""): ByteArray = byteArrayOf(status.toByte()) + what.toByteArray()

    /** A connection to `host`:`port` started (TLS if `tls`; `connectMillis` 0: no timeout of its own). */
    @JvmStatic
    fun open(host: String, port: Int, tls: Boolean, connectMillis: Int): Long {
        val handle = nextHandle.getAndIncrement()
        val connection = Connection(host, port, tls, connectMillis)
        connections[handle] = connection
        Thread({ run(connection) }, "kompoz-websocket").start()
        return handle
    }

    /** The open's outcome, waited for `waitMillis` at most: null while it is still opening. */
    @JvmStatic
    fun opened(handle: Long, waitMillis: Int): ByteArray? {
        val connection = connections[handle] ?: return told(OTHER, "closed")
        val outcome = connection.outcome.poll(waitMillis.toLong(), TimeUnit.MILLISECONDS) ?: return null
        connection.outcome.offer(outcome)
        return outcome
    }

    /** Up to `max` bytes, waited for `waitMillis` at most: [OK] and them, [END], [WAITED] or [FAILED] and why. */
    @JvmStatic
    fun read(handle: Long, max: Int, waitMillis: Int): ByteArray {
        val c = connections[handle] ?: return told(FAILED, "closed")
        val part = c.part ?: c.parts.poll(waitMillis.toLong(), TimeUnit.MILLISECONDS) ?: return told(WAITED)
        val bytes = part.bytes
        if (part.failure != null || bytes.isEmpty()) {
            c.part = part
            return part.failure?.let { told(FAILED, it) } ?: told(END)
        }
        val n = minOf(max, bytes.size - c.taken)
        val out = ByteArray(n + 1)
        out[0] = OK.toByte()
        System.arraycopy(bytes, c.taken, out, 1, n)
        c.taken += n
        if (c.taken == bytes.size) {
            c.part = null
            c.taken = 0
        } else {
            c.part = part
        }
        return out
    }

    /** `bytes` written whole: false if the connection failed or is closed. */
    @JvmStatic
    fun write(handle: Long, bytes: ByteArray): Boolean {
        val c = connections[handle] ?: return false
        val output = c.output ?: return false
        return synchronized(c.writing) {
            try {
                output.write(bytes)
                output.flush()
                true
            } catch (_: IOException) {
                false
            }
        }
    }

    /** Ends the connection (a read or write waiting on it ends; again: nothing). */
    @JvmStatic
    fun close(handle: Long) {
        connections.remove(handle)?.end()
    }

    /** Opens `c` (on its own thread), then reads it until it ends. */
    private fun run(c: Connection) {
        val socket = try {
            connect(c)
        } catch (e: Exception) {
            c.end()
            c.outcome.offer(failure(e))
            return
        }
        val input: InputStream
        try {
            socket.soTimeout = 0
            input = socket.getInputStream()
            c.output = socket.getOutputStream()
        } catch (e: IOException) {
            c.end()
            c.outcome.offer(failure(e))
            return
        }
        c.outcome.offer(told(OK))
        val buffer = ByteArray(64 * 1024)
        try {
            while (!c.closed) {
                val n = input.read(buffer)
                if (n < 0) break
                if (n > 0 && !give(c, Part(buffer.copyOf(n)))) return
            }
            give(c, Part(ByteArray(0)))
        } catch (e: IOException) {
            // (told as a part of its own, read after what came before it)
            give(c, Part(ByteArray(0), e.message ?: e.toString()))
        }
    }

    /** A part told to [read], waiting while it has fallen behind; false once the connection is closed. */
    private fun give(c: Connection, part: Part): Boolean {
        while (!c.closed) {
            if (c.parts.offer(part, 200, TimeUnit.MILLISECONDS)) return true
        }
        return false
    }

    private fun failure(e: Exception): ByteArray = when (e) {
        is Refused -> told(e.status, e.message ?: "")
        is SocketTimeoutException -> told(TIMEOUT, e.message ?: "timed out")
        is SSLException -> told(TLS, e.message ?: e.toString())
        is UnknownHostException -> told(CONNECT, "unknown host: ${e.message}")
        is IOException -> told(CONNECT, e.message ?: e.toString())
        else -> told(OTHER, e.toString())
    }

    private class Refused(val status: Int, what: String) : IOException(what)

    /** The socket to the host (TLS's over it for `wss://`), through the system's proxy for its URL. */
    private fun connect(c: Connection): Socket {
        if (!c.tls && !NetworkSecurityPolicy.getInstance().isCleartextTrafficPermitted(c.host)) {
            throw Refused(CLEARTEXT, "cleartext traffic to ${c.host} is not permitted")
        }
        val authority = if (c.host.contains(':')) "[${c.host}]:${c.port}" else "${c.host}:${c.port}"
        val uri = URI(if (c.tls) "https" else "http", null, c.host, c.port, null, null, null)
        val selector = ProxySelector.getDefault()
        val proxies = selector?.select(uri)?.takeIf { it.isNotEmpty() } ?: listOf(Proxy.NO_PROXY)
        var failed: Exception? = null
        for (proxy in proxies) {
            if (c.closed) throw IOException("closed")
            try {
                val raw = through(c, proxy, authority)
                return if (c.tls) secure(c, raw) else raw
            } catch (e: Refused) {
                throw e
            } catch (e: IOException) {
                failed = e
                runCatching { c.raw?.close() }
                val address = proxy.address()
                if (selector != null && address != null) selector.connectFailed(uri, address, e)
            }
        }
        throw failed ?: IOException("no route to ${c.host}")
    }

    /** A plain socket to the host: directly, through SOCKS, or through an HTTP proxy's `CONNECT` tunnel. */
    private fun through(c: Connection, proxy: Proxy, authority: String): Socket {
        val socket = when (proxy.type()) {
            Proxy.Type.SOCKS -> Socket(proxy)
            else -> Socket()
        }
        c.raw = socket
        if (c.closed) throw IOException("closed")
        socket.soTimeout = c.connectMillis
        socket.tcpNoDelay = true
        when (proxy.type()) {
            Proxy.Type.HTTP -> {
                socket.connect(proxy.address(), c.connectMillis)
                tunnel(socket, authority)
            }
            Proxy.Type.SOCKS -> socket.connect(InetSocketAddress.createUnresolved(c.host, c.port), c.connectMillis)
            else -> socket.connect(InetSocketAddress(c.host, c.port), c.connectMillis)
        }
        return socket
    }

    /** An HTTP proxy's `CONNECT` tunnel to `authority` asked for and its answer read (a 2xx: the tunnel is open). */
    private fun tunnel(socket: Socket, authority: String) {
        val out = socket.getOutputStream()
        out.write("CONNECT $authority HTTP/1.1\r\nHost: $authority\r\nProxy-Connection: Keep-Alive\r\n\r\n".toByteArray())
        out.flush()
        val input = socket.getInputStream()
        val head = StringBuilder()
        // (byte by byte: what comes after the head is the tunnel's, never read here)
        while (!head.endsWith("\r\n\r\n")) {
            val b = input.read()
            if (b < 0) throw IOException("the proxy ended the connection before its answer")
            head.append(b.toChar())
            if (head.length > 16 * 1024) throw IOException("the proxy's answer is too long")
        }
        val status = head.lineSequence().first().split(' ').getOrNull(1)?.toIntOrNull()
        if (status == null || status !in 200..299) {
            throw IOException("the proxy refused the tunnel: ${head.lineSequence().first()}")
        }
    }

    /** TLS over `raw` to the host: its certificate by the system's (the app's) trust, its name checked, SNI. */
    private fun secure(c: Connection, raw: Socket): Socket {
        val factory = SSLSocketFactory.getDefault() as SSLSocketFactory
        val ssl = factory.createSocket(raw, c.host, c.port, true) as SSLSocket
        c.socket = ssl
        ssl.soTimeout = c.connectMillis
        val parameters = ssl.sslParameters
        parameters.endpointIdentificationAlgorithm = "HTTPS"
        parameters.applicationProtocols = arrayOf("http/1.1")
        if (!c.host.contains(':') && !c.host.all { it.isDigit() || it == '.' }) {
            parameters.serverNames = listOf(SNIHostName(c.host))
        }
        ssl.sslParameters = parameters
        ssl.startHandshake()
        if (!HttpsURLConnection.getDefaultHostnameVerifier().verify(c.host, ssl.session)) {
            throw SSLPeerUnverifiedException("the certificate isn't ${c.host}'s")
        }
        return ssl
    }
}
