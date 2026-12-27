package dev.kompozr

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream

/**
 * How a Bundle crosses JNI as bytes: the Kotlin half of kompoz-platform-sys's `bundle_wire` (its table and the Rust
 * half; both are tested against the same bytes). Numbers big-endian (DataOutputStream's), a string its UTF-8 bytes'
 * count (-1: null) and the bytes, a bundle its entries' count (-1: null) and each entry's key, tag and value. Plain
 * Kotlin over plain values — a bundle is a `Map<String, Any?>` here, KompozBundles turns it into an
 * android.os.Bundle and back — so that it runs on the JVM's tests. KompozR's libraries build their own records on it
 * (kompoz-broadcast's intents and results; KompozContent's provider calls).
 */
object KompozBundleWire {
    const val NULL = 0
    const val BOOL = 1
    const val INT = 2
    const val LONG = 3
    const val FLOAT = 4
    const val DOUBLE = 5
    const val STRING = 6
    const val STRING_LIST = 7
    const val STRING_ARRAY = 8
    const val INT_ARRAY = 9
    const val LONG_ARRAY = 10
    const val FLOAT_ARRAY = 11
    const val DOUBLE_ARRAY = 12
    const val BOOLEAN_ARRAY = 13
    const val BUNDLE = 14
    const val BUNDLE_LIST = 15
    const val INT_LIST = 16

    // ---- Writing ----

    /** A string or null. */
    @JvmStatic
    fun writeString(out: DataOutputStream, s: String?) {
        if (s == null) {
            out.writeInt(-1)
            return
        }
        val bytes = s.toByteArray(Charsets.UTF_8)
        out.writeInt(bytes.size)
        out.write(bytes)
    }

    /** A list of strings: its count, the strings. */
    @JvmStatic
    fun writeStrings(out: DataOutputStream, list: List<String?>) {
        out.writeInt(list.size)
        for (s in list) writeString(out, s)
    }

    /** A value as its tag and what follows (false: a type the format hasn't, not written). */
    private fun DataOutputStream.value(v: Any?): Boolean {
        when (v) {
            null -> writeByte(NULL)
            is Boolean -> { writeByte(BOOL); writeBoolean(v) }
            is Int -> { writeByte(INT); writeInt(v) }
            is Short -> { writeByte(INT); writeInt(v.toInt()) }
            is Byte -> { writeByte(INT); writeInt(v.toInt()) }
            is Long -> { writeByte(LONG); writeLong(v) }
            is Float -> { writeByte(FLOAT); writeFloat(v) }
            is Double -> { writeByte(DOUBLE); writeDouble(v) }
            is Char -> { writeByte(STRING); writeString(this, v.toString()) }
            is CharSequence -> { writeByte(STRING); writeString(this, v.toString()) }
            is Map<*, *> -> {
                writeByte(BUNDLE)
                @Suppress("UNCHECKED_CAST")
                writeBundle(this, v as Map<String, Any?>)
            }
            is IntArray -> { writeByte(INT_ARRAY); writeInt(v.size); v.forEach { writeInt(it) } }
            is LongArray -> { writeByte(LONG_ARRAY); writeInt(v.size); v.forEach { writeLong(it) } }
            is FloatArray -> { writeByte(FLOAT_ARRAY); writeInt(v.size); v.forEach { writeFloat(it) } }
            is DoubleArray -> { writeByte(DOUBLE_ARRAY); writeInt(v.size); v.forEach { writeDouble(it) } }
            is BooleanArray -> { writeByte(BOOLEAN_ARRAY); writeInt(v.size); v.forEach { writeBoolean(it) } }
            is Array<*> -> {
                if (!v.all { it == null || it is CharSequence }) return false
                writeByte(STRING_ARRAY)
                writeStrings(this, v.map { it?.toString() })
            }
            is List<*> -> when {
                v.all { it == null || it is CharSequence } -> {
                    writeByte(STRING_LIST)
                    writeStrings(this, v.map { it?.toString() })
                }
                v.all { it is Int } -> {
                    writeByte(INT_LIST)
                    writeInt(v.size)
                    v.forEach { writeInt(it as Int) }
                }
                v.all { it is Map<*, *> } -> {
                    writeByte(BUNDLE_LIST)
                    writeInt(v.size)
                    @Suppress("UNCHECKED_CAST")
                    v.forEach { writeBundle(this, it as Map<String, Any?>) }
                }
                else -> return false
            }
            else -> return false
        }
        return true
    }

    /** A bundle or null (an entry of a type the format hasn't left out). */
    @JvmStatic
    fun writeBundle(out: DataOutputStream, m: Map<String, Any?>?) {
        if (m == null) {
            out.writeInt(-1)
            return
        }
        val entries = ByteArrayOutputStream()
        val body = DataOutputStream(entries)
        var count = 0
        for ((k, v) in m) {
            val entry = ByteArrayOutputStream()
            val e = DataOutputStream(entry)
            writeString(e, k)
            if (e.value(v)) {
                e.flush()
                body.write(entry.toByteArray())
                count++
            }
        }
        body.flush()
        out.writeInt(count)
        out.write(entries.toByteArray())
    }

    /** The bytes [fields] writes. */
    @JvmStatic
    fun bytes(fields: DataOutputStream.() -> Unit): ByteArray {
        val buffer = ByteArrayOutputStream()
        val out = DataOutputStream(buffer)
        out.fields()
        out.flush()
        return buffer.toByteArray()
    }

    // ---- Reading ----

    /** A string or null. */
    @JvmStatic
    fun readString(input: DataInputStream): String? {
        val n = input.readInt()
        if (n < 0) return null
        val bytes = ByteArray(n)
        input.readFully(bytes)
        return String(bytes, Charsets.UTF_8)
    }

    /** A list of strings. */
    @JvmStatic
    fun readStrings(input: DataInputStream): ArrayList<String?> {
        val n = input.readInt()
        return (0 until n).mapTo(ArrayList(maxOf(n, 0))) { readString(input) }
    }

    private fun DataInputStream.value(): Any? = when (val tag = readUnsignedByte()) {
        NULL -> null
        BOOL -> readBoolean()
        INT -> readInt()
        LONG -> readLong()
        FLOAT -> readFloat()
        DOUBLE -> readDouble()
        STRING -> readString(this)
        STRING_LIST -> readStrings(this)
        STRING_ARRAY -> readStrings(this).toTypedArray()
        INT_ARRAY -> IntArray(readInt()) { readInt() }
        LONG_ARRAY -> LongArray(readInt()) { readLong() }
        FLOAT_ARRAY -> FloatArray(readInt()) { readFloat() }
        DOUBLE_ARRAY -> DoubleArray(readInt()) { readDouble() }
        BOOLEAN_ARRAY -> BooleanArray(readInt()) { readBoolean() }
        BUNDLE -> readBundle(this)
        BUNDLE_LIST -> (0 until readInt()).mapTo(ArrayList()) { readBundle(this) }
        INT_LIST -> (0 until readInt()).mapTo(ArrayList()) { readInt() }
        else -> throw IllegalArgumentException("kompoz: a value of tag $tag")
    }

    /** A bundle or null. */
    @JvmStatic
    fun readBundle(input: DataInputStream): Map<String, Any?>? {
        val n = input.readInt()
        if (n < 0) return null
        val m = LinkedHashMap<String, Any?>()
        repeat(n) {
            val key = readString(input) ?: ""
            m[key] = input.value()
        }
        return m
    }

    /** What [fields] reads of [bytes] (`fields`, not `read`: DataInputStream's own read() would be called). */
    @JvmStatic
    fun <T> reading(bytes: ByteArray, fields: DataInputStream.() -> T): T =
        DataInputStream(ByteArrayInputStream(bytes)).fields()

    // ---- A content provider's call (KompozContent.callProvider) ----

    /** A provider's call as Rust asks it: the authority, the method, the arg, the extras. */
    class ProviderCall(val authority: String, val method: String, val arg: String?, val extras: Map<String, Any?>?)

    /** A call's bytes (the tests'; Rust writes them). */
    @JvmStatic
    fun providerCall(c: ProviderCall): ByteArray = bytes {
        writeString(this, c.authority)
        writeString(this, c.method)
        writeString(this, c.arg)
        writeBundle(this, c.extras)
    }

    /** A call as Rust wrote it. */
    @JvmStatic
    fun readProviderCall(bytes: ByteArray): ProviderCall = reading(bytes) {
        ProviderCall(readString(this) ?: "", readString(this) ?: "", readString(this), readBundle(this))
    }

    /** The provider's answer: 0, then the bundle it gave (null: none). */
    @JvmStatic
    fun providerAnswer(answer: Map<String, Any?>?): ByteArray = bytes {
        writeByte(0)
        writeBundle(this, answer)
    }

    /** What the call threw: 1, then its class's name and its message. */
    @JvmStatic
    fun providerFailure(className: String, message: String?): ByteArray = bytes {
        writeByte(1)
        writeString(this, className)
        writeString(this, message)
    }
}
