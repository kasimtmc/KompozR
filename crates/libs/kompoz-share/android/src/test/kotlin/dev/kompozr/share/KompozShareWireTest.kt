package dev.kompozr.share

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The Kotlin half of what crosses JNI, against what kompoz-share's Rust tests check of theirs. */
class KompozShareWireTest {
    @Test
    fun textsAreNulEnded() {
        val bytes = "a\u0000ç b\u0000\u0000".toByteArray(Charsets.UTF_8)
        assertEquals(listOf("a", "ç b", ""), KompozShareWire.texts(bytes))
        assertEquals(emptyList<String>(), KompozShareWire.texts(ByteArray(0)))
    }

    @Test
    fun oneFileOrTextsAloneAreSentSeveralFilesMultiple() {
        assertEquals(KompozShareWire.SEND, KompozShareWire.action(0))
        assertEquals(KompozShareWire.SEND, KompozShareWire.action(1))
        assertEquals(KompozShareWire.SEND_MULTIPLE, KompozShareWire.action(3))
    }

    @Test
    fun theIntentsTypeIsTheFilesCommonOne() {
        assertEquals("text/plain", KompozShareWire.commonType(emptyList()))
        assertEquals("image/png", KompozShareWire.commonType(listOf("image/png", "image/png")))
        assertEquals("image/*", KompozShareWire.commonType(listOf("image/png", "image/jpeg", "image/png")))
        assertEquals("*/*", KompozShareWire.commonType(listOf("image/png", "video/mp4")))
        assertEquals("*/*", KompozShareWire.commonType(listOf("image/png", "")))
        assertEquals("*/*", KompozShareWire.commonType(listOf("")))
    }

    @Test
    fun textsAreOneExtraALineEach() {
        assertNull(KompozShareWire.extraText(emptyList()))
        assertEquals("a\nhttps://example.com", KompozShareWire.extraText(listOf("a", "https://example.com")))
    }
}
