package dev.kompozr.broadcast

import dev.kompozr.KompozBundleWire
import dev.kompozr.KompozBundleWire.bytes
import dev.kompozr.KompozBundleWire.readBundle
import dev.kompozr.KompozBundleWire.readString
import dev.kompozr.KompozBundleWire.readStrings
import dev.kompozr.KompozBundleWire.reading
import dev.kompozr.KompozBundleWire.writeBundle
import dev.kompozr.KompozBundleWire.writeString
import dev.kompozr.KompozBundleWire.writeStrings
import java.io.DataOutputStream

/**
 * The records that cross JNI between KompozBroadcasts and kompoz-broadcast's Rust (its `android` module has their
 * Rust half; both are tested against the same bytes), built on the core's KompozBundleWire (kompoz-platform-sys's
 * `bundle_wire`: numbers, strings and bundles). Plain Kotlin over plain values — a bundle is a `Map<String, Any?>`
 * here, KompozBundles turns it into an android.os.Bundle and back — so that it runs on the JVM's tests.
 */
internal object KompozBroadcastWire {
    const val NULL = KompozBundleWire.NULL
    const val BOOL = KompozBundleWire.BOOL
    const val INT = KompozBundleWire.INT
    const val STRING_LIST = KompozBundleWire.STRING_LIST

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

    private fun DataOutputStream.intent(i: IntentFields) {
        writeString(this, i.action)
        writeString(this, i.data)
        writeString(this, i.pkg)
        writeInt(i.flags)
        writeStrings(this, i.categories)
        writeBundle(this, i.extras)
    }

    /** An intent's bytes (a sticky intent, given back as a receiver is registered). */
    fun intent(i: IntentFields): ByteArray = bytes { intent(i) }

    /** A delivery's bytes: whether the broadcast is ordered and the initial sticky one, its result so far, the intent. */
    fun delivery(ordered: Boolean, sticky: Boolean, code: Int, data: String?, extras: Map<String, Any?>?,
                 intent: IntentFields): ByteArray = bytes {
        writeBoolean(ordered)
        writeBoolean(sticky)
        writeInt(code)
        writeString(this, data)
        writeBundle(this, extras)
        intent(intent)
    }

    /** A result's bytes (the tests'; the Rust receiver writes them). */
    fun result(r: Result): ByteArray = bytes {
        writeInt(r.code)
        writeString(this, r.data)
        writeBundle(this, r.extras)
        writeBoolean(r.aborted)
    }

    /** A filter's bytes (the tests'; Rust writes them). */
    fun filter(f: FilterFields): ByteArray = bytes {
        writeInt(f.priority)
        writeStrings(this, f.actions)
        writeStrings(this, f.categories)
        writeStrings(this, f.schemes)
    }

    // ---- Reading ----

    /** A result as the Rust receiver wrote it. */
    fun readResult(bytes: ByteArray): Result = reading(bytes) {
        Result(readInt(), readString(this), readBundle(this), readBoolean())
    }

    /** A filter as Rust wrote it. */
    fun readFilter(bytes: ByteArray): FilterFields = reading(bytes) {
        FilterFields(
            readInt(),
            readStrings(this).filterNotNull(),
            readStrings(this).filterNotNull(),
            readStrings(this).filterNotNull(),
        )
    }

    /** An intent as [intent] wrote it (the tests'). */
    fun readIntent(bytes: ByteArray): IntentFields = reading(bytes) {
        IntentFields(
            readString(this), readString(this), readString(this), readInt(), readStrings(this).filterNotNull(),
            readBundle(this),
        )
    }
}
