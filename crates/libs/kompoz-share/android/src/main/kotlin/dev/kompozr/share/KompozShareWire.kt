package dev.kompozr.share

/**
 * What crosses JNI for KompozR's kompoz-share (its Rust `android` module the other half), plain Kotlin: texts as
 * UTF-8, a list of them each ended by a NUL; the intent's action and its one type for the files and texts shared.
 * Tested on the host (KompozShareWireTest), as the Rust half is.
 */
internal object KompozShareWire {
    const val SEND = "android.intent.action.SEND"
    const val SEND_MULTIPLE = "android.intent.action.SEND_MULTIPLE"

    fun text(bytes: ByteArray): String = bytes.toString(Charsets.UTF_8)

    fun texts(bytes: ByteArray): List<String> = text(bytes).split('\u0000').dropLast(1)

    /** One file, or texts alone: `ACTION_SEND`; several files: `ACTION_SEND_MULTIPLE`. */
    fun action(files: Int): String = if (files > 1) SEND_MULTIPLE else SEND

    /**
     * The one type the intent says (kompoz-share's `common_mime_type`'s rule): the files' where they all have it,
     * their family's where they share one (`image/ *`), any (`* / *`) otherwise; `text/plain` for texts alone. A file of
     * no known type (empty) is any.
     */
    fun commonType(types: List<String>): String {
        if (types.isEmpty()) return "text/plain"
        fun family(t: String) = t.substringBefore('/')
        var common = types[0]
        for (t in types.drop(1)) {
            if (t != common) {
                common = if (t.isNotEmpty() && common.isNotEmpty() && family(t) == family(common)) "${family(t)}/*" else "*/*"
            }
        }
        return if (common.isEmpty() || '/' !in common) "*/*" else common
    }

    /** The texts as the intent's `EXTRA_TEXT`: one after the other, a line each; null for none. */
    fun extraText(texts: List<String>): String? = if (texts.isEmpty()) null else texts.joinToString("\n")
}
