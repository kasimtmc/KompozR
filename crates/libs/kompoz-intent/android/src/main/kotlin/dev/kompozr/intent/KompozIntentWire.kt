package dev.kompozr.intent

import dev.kompozr.KompozBundleWire.bytes
import dev.kompozr.KompozBundleWire.readBundle
import dev.kompozr.KompozBundleWire.readString
import dev.kompozr.KompozBundleWire.readStrings
import dev.kompozr.KompozBundleWire.reading
import dev.kompozr.KompozBundleWire.writeBundle
import dev.kompozr.KompozBundleWire.writeString
import dev.kompozr.KompozBundleWire.writeStrings
import java.io.DataInputStream
import java.io.DataOutputStream

/**
 * The records of an intent, a filter and a resolution that cross JNI between KompozR's Android modules and their
 * Rust (kompoz-intent's `wire` module has the Rust half; both are tested against the same bytes), built on the
 * core's KompozBundleWire. Plain Kotlin over plain values — a bundle is a `Map<String, Any?>` here, KompozBundles
 * turns it into an android.os.Bundle and back — so that it runs on the JVM's tests. kompoz-broadcast's
 * KompozBroadcastWire builds its deliveries on these intents and filters.
 */
object KompozIntentWire {
    /** An intent's parts (its component as `package/class`). */
    class IntentFields(
        val action: String?,
        val data: String?,
        val type: String?,
        val pkg: String?,
        val component: String?,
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
        val types: List<String>,
    )

    /** An activity that takes an intent: its component (`package/class`), its label, whether it is the default. */
    class Activity(val component: String, val label: String, val isDefault: Boolean)

    const val NONE = 0
    const val PACKAGE = 1
    const val CHOOSER = 2

    // ---- Writing ----

    /** The intent [i] written to [out]. */
    @JvmStatic
    fun writeIntent(out: DataOutputStream, i: IntentFields) {
        writeString(out, i.action)
        writeString(out, i.data)
        writeString(out, i.type)
        writeString(out, i.pkg)
        writeString(out, i.component)
        out.writeInt(i.flags)
        writeStrings(out, i.categories)
        writeBundle(out, i.extras)
    }

    /** An intent's bytes. */
    @JvmStatic
    fun intent(i: IntentFields): ByteArray = bytes { writeIntent(this, i) }

    /** A filter's bytes (the tests'; Rust writes them). */
    @JvmStatic
    fun filter(f: FilterFields): ByteArray = bytes {
        writeInt(f.priority)
        writeStrings(this, f.actions)
        writeStrings(this, f.categories)
        writeStrings(this, f.schemes)
        writeStrings(this, f.types)
    }

    /** A resolution's bytes: its kind ([NONE], [PACKAGE], [CHOOSER]), the activity's component, the activities. */
    @JvmStatic
    fun resolution(kind: Int, component: String?, activities: List<Activity>): ByteArray = bytes {
        writeByte(kind)
        writeString(this, component)
        writeInt(activities.size)
        for (a in activities) {
            writeString(this, a.component)
            writeString(this, a.label)
            writeBoolean(a.isDefault)
        }
    }

    // ---- Reading ----

    /** An intent read from [input]. */
    @JvmStatic
    fun readIntent(input: DataInputStream): IntentFields = IntentFields(
        readString(input), readString(input), readString(input), readString(input), readString(input),
        input.readInt(), readStrings(input).filterNotNull(), readBundle(input),
    )

    /** An intent as Rust wrote it. */
    @JvmStatic
    fun readIntent(bytes: ByteArray): IntentFields = reading(bytes) { readIntent(this) }

    /** A filter read from [input]. */
    @JvmStatic
    fun readFilter(input: DataInputStream): FilterFields = FilterFields(
        input.readInt(),
        readStrings(input).filterNotNull(),
        readStrings(input).filterNotNull(),
        readStrings(input).filterNotNull(),
        readStrings(input).filterNotNull(),
    )

    /** A filter as Rust wrote it. */
    @JvmStatic
    fun readFilter(bytes: ByteArray): FilterFields = reading(bytes) { readFilter(this) }
}
