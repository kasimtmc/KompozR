package com.plyg.kompozr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class KompozRPreviewsTest {
    private fun item(name: String, line: Int, error: String? = null) =
        PreviewItem("app::$name", name, line, "/w/target/kompoz-previews/app/lib/app.$name.png", 315, 210, error)

    @Test
    fun `a source's previews - drawing, drawn, drawn again after a save`() {
        val model = KompozRPreviewModel()
        val uri = "file:///w/src/lib.rs"
        assertNull(model.get(uri))
        assertTrue(KompozRPreviewModel.status(null)!!.startsWith("Save the file"))
        model.update(uri, "rendering", emptyList(), null)
        assertEquals(SourcePreviews(true, emptyList(), null, 0), model.get(uri))
        assertEquals("Drawing…", KompozRPreviewModel.status(model.get(uri)))
        model.update(uri, "done", listOf(item("Light", 10), item("Dark", 10)), null)
        assertEquals(1, model.get(uri)!!.version)
        assertNull(KompozRPreviewModel.status(model.get(uri)))
        // The next save: the last ones kept while it draws, then the new ones.
        model.update(uri, "rendering", emptyList(), null)
        assertEquals(listOf("Light", "Dark"), model.get(uri)!!.previews.map { it.name })
        assertTrue(model.get(uri)!!.rendering)
        model.update(uri, "done", listOf(item("Light", 12)), null)
        assertEquals(listOf(12), model.get(uri)!!.previews.map { it.line })
        assertEquals(2, model.get(uri)!!.version)
    }

    @Test
    fun `a provider's values (@PreviewParameter) are each a preview, on its function's line`() {
        val model = KompozRPreviewModel()
        val uri = "file:///w/src/users.rs"
        fun value(name: String, index: Int) = PreviewItem(
            "app::UserPreview[$index]", name, 20, "/w/target/kompoz-previews/app/users/app.UserPreview.0.$index.png",
            315, 210, null,
        )
        model.update(uri, "done", listOf(value("UserPreview (First)", 0), value("UserPreview (user 1)", 1)), null)
        val shown = model.get(uri)!!.previews
        assertEquals(listOf("UserPreview (First)", "UserPreview (user 1)"), shown.map { it.name })
        assertEquals(listOf("app::UserPreview[0]", "app::UserPreview[1]"), shown.map { it.id })
        assertEquals(listOf(20, 20), shown.map { it.line })
        assertNull(KompozRPreviewModel.status(model.get(uri)))
    }

    @Test
    fun `what went wrong, and no previews, are said`() {
        val model = KompozRPreviewModel()
        model.update("a", "done", emptyList(), "error[E0308]: mismatched types")
        assertEquals("error[E0308]: mismatched types", KompozRPreviewModel.status(model.get("a")))
        model.update("b", "done", emptyList(), null)
        assertTrue(KompozRPreviewModel.status(model.get("b"))!!.startsWith("No previews in this file"))
        model.update("c", "done", listOf(item("Broken", 3, "its content wasn't laid out")), null)
        assertNull(KompozRPreviewModel.status(model.get("c")))
        assertEquals("its content wasn't laid out", model.get("c")!!.previews[0].error)
    }

    @Test
    fun `a PNG drawn at a phone's density is shown a dp an IDE pixel`() {
        assertEquals(120 to 80, KompozRPreviewModel.shownSize(315, 210, 1f))
        assertEquals(240 to 160, KompozRPreviewModel.shownSize(315, 210, 2f))
        assertEquals(1 to 1, KompozRPreviewModel.shownSize(1, 1, 1f))
    }
}
