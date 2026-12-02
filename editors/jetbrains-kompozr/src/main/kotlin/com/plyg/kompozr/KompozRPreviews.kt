// The preview pane's model: kompoz-lsp tells a source's previews with the notification `kompoz/previews` —
// `{ uri, state: "rendering" }` as it starts drawing them after a save, then `{ uri, state: "done", previews: [{ id,
// name, line, png, width, height, error? }], error? }` —; the model keeps the last of each source. Plain Kotlin (no
// IntelliJ classes), for the unit tests; KompozRPreviewWindow.kt shows it.
package com.plyg.kompozr

/** A preview as drawn: its PNG (`png`, a path), its size in pixels; why it wasn't drawn where it wasn't. */
data class PreviewItem(
    val id: String,
    val name: String,
    val line: Int,
    val png: String,
    val width: Int,
    val height: Int,
    val error: String? = null,
)

/** A source's previews as last told: being drawn (the last drawing's still shown meanwhile), why there are none. */
data class SourcePreviews(val rendering: Boolean, val previews: List<PreviewItem>, val error: String?, val version: Int)

class KompozRPreviewModel {
    private val sources = HashMap<String, SourcePreviews>()
    private var drawings = 0

    /** A notification taken in; the source (its URI) it is about. */
    @Synchronized
    fun update(uri: String, state: String, previews: List<PreviewItem>, error: String?): String {
        val before = sources[uri]
        sources[uri] = if (state == "rendering") {
            SourcePreviews(true, before?.previews ?: emptyList(), before?.error, before?.version ?: 0)
        } else {
            drawings += 1
            SourcePreviews(false, previews, error, drawings)
        }
        return uri
    }

    @Synchronized
    fun get(uri: String): SourcePreviews? = sources[uri]

    companion object {
        /** The density a preview is drawn at by default (a phone's, 420 dpi): its PNG's pixels a dp. */
        const val DEFAULT_DENSITY = 2.625f

        /**
         * A PNG `width` × `height` pixels shown at `scale` (the IDE's pixels a dp: its UI scale): its size in the
         * pane, a dp a `scale`.
         */
        fun shownSize(width: Int, height: Int, scale: Float): Pair<Int, Int> =
            Math.round(width / DEFAULT_DENSITY * scale).coerceAtLeast(1) to Math.round(height / DEFAULT_DENSITY * scale).coerceAtLeast(1)

        /** What the pane says about a source: drawing, no previews, its error; null: nothing but its previews. */
        fun status(source: SourcePreviews?): String? = when {
            source == null -> "Save the file to draw its previews (#[preview], @Preview)."
            source.rendering -> "Drawing…"
            source.error != null -> source.error
            source.previews.isEmpty() -> "No previews in this file (#[preview] on a #[kompozable] function, Kotlin's @Preview on a @Kompozable one)."
            else -> null
        }
    }
}
