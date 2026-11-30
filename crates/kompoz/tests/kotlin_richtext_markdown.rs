//! (stage 16 C1) Compose Rich Editor and mikepenz's Markdown renderer in Kotlin's syntax, as their users write them:
//! the C++ Kompoz's kompozable tests (`rich_text_as_compose_rich_editor_writes_it`: a toolbar of toggles, the
//! editors, the text shown, its Markdown; `markdown_as_the_renderer_writes_it`: the content with its colors,
//! typography, padding and a component of one's own) and the libraries' README samples. The same behaviour
//! crates/kompoz-richtext/tests/richtext.rs and crates/kompoz-markdown/tests/markdown.rs check in Rust.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

kompoz! {
    // A rich text as Compose Rich Editor writes it: a toolbar of toggles, the editors, the text shown.
    @Composable
    fun Notebook() {
        val state = rememberRichTextState { setHtml("<p>Merhaba <b>dünya</b></p>") }
        val bold = state.currentSpanStyle.fontWeight == FontWeight.Bold
        Column {
            Row {
                Button(onClick = { state.toggleSpanStyle(SpanStyle(fontWeight = FontWeight.Bold)) }) {
                    Text(if (bold) "Kalın ✓" else "Kalın")
                }
                Button(onClick = { state.toggleUnorderedList() }) { Text("Liste") }
                Button(onClick = {
                    state.config.linkColor = Color.Red
                    state.addLink(text = " bağ", url = "https://kompoz.dev")
                }) { Text("Bağ") }
                Button(onClick = { state.history.undo() }, enabled = state.history.canUndo) { Text("Geri") }
            }
            RichTextEditor(state = state, modifier = Modifier.fillMaxWidth().testTag("editör"))
            OutlinedRichTextEditor(state = state, label = { Text("Not") }, maxLines = 4)
            RichText(state = state, modifier = Modifier.testTag("görünüm"))
            Text(state.toMarkdown(), modifier = Modifier.testTag("md"))
        }
    }

    // Compose Rich Editor's README: a state remembered, its HTML and Markdown set and read, headings, code spans,
    // lists' levels, links, the editor's colors.
    @Composable
    fun RichEditorReadme() {
        val state = rememberRichTextState()
        LaunchedEffect(Unit) {
            state.setMarkdown("# Başlık\n\n- bir\n- iki")
            state.selection = TextRange(state.toText().length)
            state.increaseListLevel()
            state.addLinkToTextRange(url = "https://kompoz.dev", textRange = TextRange(0, 4))
        }
        Column {
            RichTextEditor(
                state = state,
                colors = RichTextEditorDefaults.richTextEditorColors(focusedTextColor = Color.Blue),
                modifier = Modifier.fillMaxWidth(),
            )
            Text(state.toHtml(), modifier = Modifier.testTag("html"))
            Text(if (state.isUnorderedList) "liste" else "düz", modifier = Modifier.testTag("tür"))
        }
    }

    // Markdown as multiplatform-markdown-renderer writes it: the content, its colors, typography, padding and a
    // component of one's own.
    @Composable
    fun Readme() {
        Markdown(
            content = """
                # Kompoz
                Bir **kalın** söz ve `kod`.

                - [x] bitti

                ```kotlin
                val x = 1
                ```
            """.trimIndent(),
            colors = markdownColor(linkText = Color.Red),
            typography = markdownTypography(h1 = MaterialTheme.typography.displaySmall),
            padding = markdownPadding(block = 4.dp),
            components = markdownComponents(codeFence = { model -> Text("KOD ${model.content.length}") }),
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

fn rich_text_as_compose_rich_editor_writes_it() {
    let rule = KompozTestRule::with_viewport(Notebook, IntSize::new(600, 900));
    // (the caret after the bold word: what is typed there is bold, the toggle on)
    rule.on_node_with_text("Merhaba **dünya**").assert_exists();
    rule.on_node_with_text("Kalın ✓").assert_exists();
    rule.on_node_with_text("Liste").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("- Merhaba **dünya**").assert_exists();
    rule.on_node_with_text("Bağ").perform_click();
    rule.wait_for_idle();
    // (bold as typed there)
    rule.on_node_with_text("- Merhaba **dünya** [**bağ**](https://kompoz.dev)").assert_exists();
    rule.on_node_with_text("Geri").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("- Merhaba **dünya**").assert_exists();
}

fn rich_editor_readme_as_its_users_write_it() {
    let rule = KompozTestRule::with_viewport(RichEditorReadme, IntSize::new(600, 900));
    rule.wait_for_idle();
    rule.on_node_with_text(
        "<h1><a href=\"https://kompoz.dev\">Baş</a>lık</h1><ul><li>bir</li><ul><li>iki</li></ul></ul>",
    )
    .assert_exists();
    rule.on_node_with_text("liste").assert_exists();
}

fn markdown_as_the_renderer_writes_it() {
    let rule = KompozTestRule::with_viewport(Readme, IntSize::new(500, 800));
    let drawn = rule.drawn_texts();
    assert_eq!(drawn.iter().filter(|t| *t == "Kompoz").count(), 1, "{drawn:?}");
    assert_eq!(drawn.iter().filter(|t| *t == "bitti").count(), 1, "{drawn:?}");
    assert!(drawn.iter().any(|t| t.starts_with("KOD ")), "{drawn:?}");
}

fn main() {
    common::run(&[
        ("rich_text_as_compose_rich_editor_writes_it", rich_text_as_compose_rich_editor_writes_it),
        ("rich_editor_readme_as_its_users_write_it", rich_editor_readme_as_its_users_write_it),
        ("markdown_as_the_renderer_writes_it", markdown_as_the_renderer_writes_it),
    ]);
}
