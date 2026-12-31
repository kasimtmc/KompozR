package dev.kompozr.intent

import dev.kompozr.KompozBundleWire
import dev.kompozr.KompozBundleWire.readString
import dev.kompozr.KompozBundleWire.reading
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The Kotlin half of the format of what crosses JNI, against the bytes kompoz-intent's Rust tests too. */
class KompozIntentWireTest {
    /**
     * An intent: action "a.V", data "geo:0", type "t/p", no package, component "p.q/p.q.A", flags 0x10000000,
     * categories ["c"], extras { "n": 2 } — the bytes of the Rust tests' `SAMPLE` (kompoz-intent's src/wire.rs).
     */
    private val sample = byteArrayOf(
        0, 0, 0, 3, 'a'.code.toByte(), '.'.code.toByte(), 'V'.code.toByte(),
        0, 0, 0, 5, *"geo:0".toByteArray(),
        0, 0, 0, 3, *"t/p".toByteArray(),
        -1, -1, -1, -1,
        0, 0, 0, 9, *"p.q/p.q.A".toByteArray(),
        0x10, 0, 0, 0,
        0, 0, 0, 1, 0, 0, 0, 1, 'c'.code.toByte(),
        0, 0, 0, 1, 0, 0, 0, 1, 'n'.code.toByte(), KompozBundleWire.INT.toByte(), 0, 0, 0, 2,
    )

    @Test
    fun anIntentIsReadAsRustWritesIt() {
        val i = KompozIntentWire.readIntent(sample)
        assertEquals("a.V", i.action)
        assertEquals("geo:0", i.data)
        assertEquals("t/p", i.type)
        assertNull(i.pkg)
        assertEquals("p.q/p.q.A", i.component)
        assertEquals(0x10000000, i.flags)
        assertEquals(listOf("c"), i.categories)
        assertEquals(mapOf<String, Any?>("n" to 2), i.extras)
    }

    @Test
    fun anIntentIsWrittenAsRustReadsIt() {
        val i = KompozIntentWire.IntentFields(
            "a.V", "geo:0", "t/p", null, "p.q/p.q.A", 0x10000000, listOf("c"), linkedMapOf("n" to 2),
        )
        assertArrayEquals(sample, KompozIntentWire.intent(i))
    }

    @Test
    fun aFilterComesBackWhole() {
        val f = KompozIntentWire.FilterFields(-3, listOf("a", "b"), listOf("c"), listOf("file"), listOf("image/*"))
        val back = KompozIntentWire.readFilter(KompozIntentWire.filter(f))
        assertEquals(f.priority, back.priority)
        assertEquals(f.actions, back.actions)
        assertEquals(f.categories, back.categories)
        assertEquals(f.schemes, back.schemes)
        assertEquals(f.types, back.types)
    }

    @Test
    fun aResolutionIsWrittenAsRustReadsIt() {
        val maps = "com.example.maps/com.example.maps.MapActivity"
        val bytes = KompozIntentWire.resolution(
            KompozIntentWire.PACKAGE, maps, listOf(KompozIntentWire.Activity(maps, "Maps", true)),
        )
        val (kind, component, count) = reading(bytes) { Triple(readUnsignedByte(), readString(this), readInt()) }
        assertEquals(KompozIntentWire.PACKAGE, kind)
        assertEquals(maps, component)
        assertEquals(1, count)
        // (its kind, the component (count, bytes), the activities' count; the activity's component, label, default)
        assertEquals(1 + 4 + maps.length + 4 + 4 + maps.length + 4 + "Maps".length + 1, bytes.size)
    }
}
