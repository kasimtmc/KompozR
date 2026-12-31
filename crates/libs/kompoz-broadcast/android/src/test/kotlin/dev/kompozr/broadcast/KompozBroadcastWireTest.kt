package dev.kompozr.broadcast

import dev.kompozr.intent.KompozIntentWire
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The Kotlin half of the format of what crosses JNI, against the bytes kompoz-broadcast's Rust tests too. */
class KompozBroadcastWireTest {
    /**
     * A result: code -1, data "ok", extras { "count": 2, "ok": true, "uris": ["file:///a"] }, not aborted — the
     * bytes of the Rust tests' `SAMPLE` (kompoz-broadcast's src/android.rs).
     */
    private val sample = byteArrayOf(
        -1, -1, -1, -1,
        0, 0, 0, 2, 'o'.code.toByte(), 'k'.code.toByte(),
        0, 0, 0, 3,
        0, 0, 0, 5, 'c'.code.toByte(), 'o'.code.toByte(), 'u'.code.toByte(), 'n'.code.toByte(), 't'.code.toByte(),
        KompozBroadcastWire.INT.toByte(), 0, 0, 0, 2,
        0, 0, 0, 2, 'o'.code.toByte(), 'k'.code.toByte(), KompozBroadcastWire.BOOL.toByte(), 1,
        0, 0, 0, 4, 'u'.code.toByte(), 'r'.code.toByte(), 'i'.code.toByte(), 's'.code.toByte(),
        KompozBroadcastWire.STRING_LIST.toByte(), 0, 0, 0, 1, 0, 0, 0, 9,
        *"file:///a".toByteArray(),
        0,
    )

    private fun sampleExtras(): Map<String, Any?> =
        linkedMapOf("count" to 2, "ok" to true, "uris" to arrayListOf("file:///a"))

    @Test
    fun aResultIsReadAsRustWritesIt() {
        val r = KompozBroadcastWire.readResult(sample)
        assertEquals(-1, r.code)
        assertEquals("ok", r.data)
        assertEquals(sampleExtras(), r.extras)
        assertFalse(r.aborted)
    }

    @Test
    fun aResultIsWrittenAsRustReadsIt() {
        val bytes = KompozBroadcastWire.result(KompozBroadcastWire.Result(-1, "ok", sampleExtras(), false))
        assertArrayEquals(sample, bytes)
    }

    @Test
    fun anIntentComesBackWithEveryValue() {
        val extras = linkedMapOf<String, Any?>(
            "s" to "ş", "n" to null, "l" to (1L shl 40), "f" to 0.5f, "d" to 2.5, "short" to 3.toShort(),
            "ints" to intArrayOf(1, -2), "strings" to arrayOf("a", "b"), "inner" to mapOf("k" to 1),
            "bundles" to listOf(mapOf("x" to "y")), "intList" to arrayListOf(4, 5), "c" to 'z',
        )
        val i = KompozIntentWire.IntentFields(
            "com.plyg.airlink.action.FLUNG", "file:///sdcard/a.txt", "text/plain", null, "com.plyg.raf/com.plyg.raf.Main",
            0x10, listOf("android.intent.category.DEFAULT"), extras,
        )
        val back = KompozBroadcastWire.readIntent(KompozBroadcastWire.intent(i))
        assertEquals(i.action, back.action)
        assertEquals(i.data, back.data)
        assertEquals(i.type, back.type)
        assertNull(back.pkg)
        assertEquals(i.component, back.component)
        assertEquals(0x10, back.flags)
        assertEquals(i.categories, back.categories)
        val e = back.extras!!
        assertEquals("ş", e["s"])
        assertTrue(e.containsKey("n") && e["n"] == null)
        assertEquals(1L shl 40, e["l"])
        assertEquals(0.5f, e["f"])
        assertEquals(2.5, e["d"])
        assertEquals(3, e["short"])
        assertArrayEquals(intArrayOf(1, -2), e["ints"] as IntArray)
        assertArrayEquals(arrayOf("a", "b"), e["strings"] as Array<*>)
        assertEquals(mapOf("k" to 1), e["inner"])
        assertEquals(listOf(mapOf("x" to "y")), e["bundles"])
        assertEquals(listOf(4, 5), e["intList"])
        assertEquals("z", e["c"])
    }

    @Test
    fun aFilterIsReadAsRustWritesIt() {
        val f = KompozIntentWire.FilterFields(-3, listOf("a", "b"), listOf("c"), listOf("file"), listOf("text/*"))
        val back = KompozBroadcastWire.readFilter(KompozIntentWire.filter(f))
        assertEquals(-3, back.priority)
        assertEquals(f.actions, back.actions)
        assertEquals(f.categories, back.categories)
        assertEquals(f.schemes, back.schemes)
        assertEquals(f.types, back.types)
    }

    @Test
    fun aValueTheFormatHasntIsLeftOut() {
        val bytes = KompozBroadcastWire.result(
            KompozBroadcastWire.Result(0, null, linkedMapOf("o" to Any(), "kept" to 1, "mixed" to listOf(1, "x")), true),
        )
        val r = KompozBroadcastWire.readResult(bytes)
        assertEquals(mapOf("kept" to 1), r.extras)
        assertTrue(r.aborted)
        assertNull(r.data)
    }
}
