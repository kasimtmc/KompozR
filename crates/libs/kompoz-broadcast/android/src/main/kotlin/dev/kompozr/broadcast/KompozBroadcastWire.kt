package dev.kompozr.broadcast

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream

/**
 * The format of what crosses JNI between KompozBroadcasts and kompoz-broadcast's Rust (its `android` module has the
 * table and the Rust half; both are tested against the same bytes): numbers big-endian (DataOutputStream's), a string
 * its UTF-8 bytes' count (-1: null) and the bytes, a bundle its entries' count (-1: null) and each entry's key, tag
 * and value. Plain Kotlin over plain values — a bundle is a `Map<String, Any?>` here, KompozBroadcasts turns it into
 * an android.os.Bundle and back — so that it runs on the JVM's tests.
 */
internal object KompozBroadcastWire {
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

    /** An intent's parts. */
    class IntentFields(
        val action: String?,
        val data: String?,
        val pkg: String?,
        val flags: Int,
        val categories: List<String>,
        val extras: Map<String, Any?>?,
    )

    /** A filter's parts. */
    class FilterFields(
        val priority: Int,
        val actions: List<String>,
        val categories: List<String>,
        val schemes: List<String>,
    )

    /** A broadcast's result as the Rust receiver leaves it. */
    class Result(val code: Int, val data: String?, val extras: Map<String, Any?>?, val aborted: Boolean)

    // ---- Writing ----

    private fun DataOutputStream.string(s: String?) {
        if (s == null) {
            writeInt(-1)
            return
        }
        val bytes = s.toByteArray(Charsets.UTF_8)
        writeInt(bytes.size)
        write(bytes)
    }

    private fun DataOutputStream.strings(list: List<String?>) {
        writeInt(list.size)
        for (s in list) string(s)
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
            is Char -> { writeByte(STRING); string(v.toString()) }
            is CharSequence -> { writeByte(STRING); string(v.toString()) }
            is Map<*, *> -> {
                writeByte(BUNDLE)
                @Suppress("UNCHECKED_CAST")
                bundle(v as Map<String, Any?>)
            }
            is IntArray -> { writeByte(INT_ARRAY); writeInt(v.size); v.forEach { writeInt(it) } }
            is LongArray -> { writeByte(LONG_ARRAY); writeInt(v.size); v.forEach { writeLong(it) } }
            is FloatArray -> { writeByte(FLOAT_ARRAY); writeInt(v.size); v.forEach { writeFloat(it) } }
            is DoubleArray -> { writeByte(DOUBLE_ARRAY); writeInt(v.size); v.forEach { writeDouble(it) } }
            is BooleanArray -> { writeByte(BOOLEAN_ARRAY); writeInt(v.size); v.forEach { writeBoolean(it) } }
            is Array<*> -> {
                if (!v.all { it == null || it is CharSequence }) return false
                writeByte(STRING_ARRAY)
                strings(v.map { it?.toString() })
            }
            is List<*> -> when {
                v.all { it == null || it is CharSequence } -> {
                    writeByte(STRING_LIST)
                    strings(v.map { it?.toString() })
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
                    v.forEach { bundle(it as Map<String, Any?>) }
                }
                else -> return false
            }
            else -> return false
        }
        return true
    }

    private fun DataOutputStream.bundle(m: Map<String, Any?>?) {
        if (m == null) {
            writeInt(-1)
            return
        }
        val entries = ByteArrayOutputStream()
        val out = DataOutputStream(entries)
        var count = 0
        for ((k, v) in m) {
            val entry = ByteArrayOutputStream()
            val e = DataOutputStream(entry)
            e.string(k)
            if (e.value(v)) {
                e.flush()
                out.write(entry.toByteArray())
                count++
            }
        }
        out.flush()
        writeInt(count)
        write(entries.toByteArray())
    }

    private fun bytes(fields: DataOutputStream.() -> Unit): ByteArray {
        val buffer = ByteArrayOutputStream()
        val out = DataOutputStream(buffer)
        out.fields()
        out.flush()
        return buffer.toByteArray()
    }

    private fun DataOutputStream.intent(i: IntentFields) {
        string(i.action)
        string(i.data)
        string(i.pkg)
        writeInt(i.flags)
        strings(i.categories)
        bundle(i.extras)
    }

    /** An intent's bytes (a sticky intent, given back as a receiver is registered). */
    fun intent(i: IntentFields): ByteArray = bytes { intent(i) }

    /** A delivery's bytes: whether the broadcast is ordered and the initial sticky one, its result so far, the intent. */
    fun delivery(ordered: Boolean, sticky: Boolean, code: Int, data: String?, extras: Map<String, Any?>?,
                 intent: IntentFields): ByteArray = bytes {
        writeBoolean(ordered)
        writeBoolean(sticky)
        writeInt(code)
        string(data)
        bundle(extras)
        intent(intent)
    }

    /** A result's bytes (the tests'; the Rust receiver writes them). */
    fun result(r: Result): ByteArray = bytes {
        writeInt(r.code)
        string(r.data)
        bundle(r.extras)
        writeBoolean(r.aborted)
    }

    /** A filter's bytes (the tests'; Rust writes them). */
    fun filter(f: FilterFields): ByteArray = bytes {
        writeInt(f.priority)
        strings(f.actions)
        strings(f.categories)
        strings(f.schemes)
    }

    // ---- Reading ----

    private fun DataInputStream.string(): String? {
        val n = readInt()
        if (n < 0) return null
        val bytes = ByteArray(n)
        readFully(bytes)
        return String(bytes, Charsets.UTF_8)
    }

    private fun DataInputStream.strings(): ArrayList<String?> {
        val n = readInt()
        return (0 until n).mapTo(ArrayList(maxOf(n, 0))) { string() }
    }

    private fun DataInputStream.value(): Any? = when (val tag = readUnsignedByte()) {
        NULL -> null
        BOOL -> readBoolean()
        INT -> readInt()
        LONG -> readLong()
        FLOAT -> readFloat()
        DOUBLE -> readDouble()
        STRING -> string()
        STRING_LIST -> strings()
        STRING_ARRAY -> strings().toTypedArray()
        INT_ARRAY -> IntArray(readInt()) { readInt() }
        LONG_ARRAY -> LongArray(readInt()) { readLong() }
        FLOAT_ARRAY -> FloatArray(readInt()) { readFloat() }
        DOUBLE_ARRAY -> DoubleArray(readInt()) { readDouble() }
        BOOLEAN_ARRAY -> BooleanArray(readInt()) { readBoolean() }
        BUNDLE -> bundle()
        BUNDLE_LIST -> (0 until readInt()).mapTo(ArrayList()) { bundle() }
        INT_LIST -> (0 until readInt()).mapTo(ArrayList()) { readInt() }
        else -> throw IllegalArgumentException("kompoz: a value of tag $tag")
    }

    private fun DataInputStream.bundle(): Map<String, Any?>? {
        val n = readInt()
        if (n < 0) return null
        val m = LinkedHashMap<String, Any?>()
        repeat(n) {
            val key = string() ?: ""
            m[key] = value()
        }
        return m
    }

    // (`fields`, not `read`: DataInputStream's own read() would be called)
    private fun <T> reading(bytes: ByteArray, fields: DataInputStream.() -> T): T =
        DataInputStream(ByteArrayInputStream(bytes)).fields()

    /** A result as the Rust receiver wrote it. */
    fun readResult(bytes: ByteArray): Result = reading(bytes) {
        Result(readInt(), string(), bundle(), readBoolean())
    }

    /** A filter as Rust wrote it. */
    fun readFilter(bytes: ByteArray): FilterFields = reading(bytes) {
        FilterFields(readInt(), strings().filterNotNull(), strings().filterNotNull(), strings().filterNotNull())
    }

    /** An intent as [intent] wrote it (the tests'). */
    fun readIntent(bytes: ByteArray): IntentFields = reading(bytes) {
        IntentFields(string(), string(), string(), readInt(), strings().filterNotNull(), bundle())
    }
}
