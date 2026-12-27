package dev.kompozr

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.DataInputStream

/** The Kotlin half of how a Bundle crosses JNI, against the bytes kompoz-platform-sys's `bundle_wire` tests too. */
class KompozBundleWireTest {
    /** { "ok": true, "response": "{}" } — the bytes of the Rust test `the_bytes_are_javas`. */
    private val sample = byteArrayOf(
        0, 0, 0, 2,
        0, 0, 0, 2, 'o'.code.toByte(), 'k'.code.toByte(), KompozBundleWire.BOOL.toByte(), 1,
        0, 0, 0, 8, *"response".toByteArray(),
        KompozBundleWire.STRING.toByte(), 0, 0, 0, 2, '{'.code.toByte(), '}'.code.toByte(),
    )

    private fun input(bytes: ByteArray) = DataInputStream(ByteArrayInputStream(bytes))

    @Test
    fun aBundleIsWrittenAsRustReadsIt() {
        val bytes = KompozBundleWire.bytes { KompozBundleWire.writeBundle(this, linkedMapOf("ok" to true, "response" to "{}")) }
        assertArrayEquals(sample, bytes)
        assertEquals(mapOf("ok" to true, "response" to "{}"), KompozBundleWire.readBundle(input(sample)))
    }

    @Test
    fun everyValueComesBack() {
        val m = linkedMapOf<String, Any?>(
            "s" to "ş", "n" to null, "l" to (1L shl 40), "f" to 0.5f, "d" to 2.5, "short" to 3.toShort(),
            "ints" to intArrayOf(1, -2), "strings" to arrayOf("a", "b"), "inner" to mapOf("k" to 1),
            "bundles" to listOf(mapOf("x" to "y")), "intList" to arrayListOf(4, 5), "c" to 'z',
            "list" to arrayListOf("a", null), "o" to Any(), "mixed" to listOf(1, "x"),
        )
        val back = KompozBundleWire.readBundle(input(KompozBundleWire.bytes { KompozBundleWire.writeBundle(this, m) }))!!
        assertEquals("ş", back["s"])
        assertEquals(true, back.containsKey("n") && back["n"] == null)
        assertEquals(1L shl 40, back["l"])
        assertEquals(0.5f, back["f"])
        assertEquals(2.5, back["d"])
        assertEquals(3, back["short"])
        assertArrayEquals(intArrayOf(1, -2), back["ints"] as IntArray)
        assertArrayEquals(arrayOf("a", "b"), back["strings"] as Array<*>)
        assertEquals(mapOf("k" to 1), back["inner"])
        assertEquals(listOf(mapOf("x" to "y")), back["bundles"])
        assertEquals(listOf(4, 5), back["intList"])
        assertEquals("z", back["c"])
        assertEquals(listOf("a", null), back["list"])
        // (what the format hasn't is left out)
        assertEquals(false, back.containsKey("o") || back.containsKey("mixed"))
        assertNull(KompozBundleWire.readBundle(input(KompozBundleWire.bytes { KompozBundleWire.writeBundle(this, null) })))
    }

    @Test
    fun aProviderCallCrossesBothWays() {
        val call = KompozBundleWire.ProviderCall("com.plyg.airlink.api", "request", "{\"id\":1}", mapOf("v" to 1))
        val back = KompozBundleWire.readProviderCall(KompozBundleWire.providerCall(call))
        assertEquals(call.authority, back.authority)
        assertEquals(call.method, back.method)
        assertEquals(call.arg, back.arg)
        assertEquals(call.extras, back.extras)
        // the answer: 0 and the bundle (Rust's read_provider_answer)
        assertArrayEquals(byteArrayOf(0, *sample), KompozBundleWire.providerAnswer(linkedMapOf("ok" to true, "response" to "{}")))
        assertArrayEquals(byteArrayOf(0, -1, -1, -1, -1), KompozBundleWire.providerAnswer(null))
        // what was thrown: 1, its class, its message
        val failure = KompozBundleWire.providerFailure("java.lang.SecurityException", null)
        val r = input(failure)
        assertEquals(1, r.readUnsignedByte())
        assertEquals("java.lang.SecurityException", KompozBundleWire.readString(r))
        assertNull(KompozBundleWire.readString(r))
    }
}
