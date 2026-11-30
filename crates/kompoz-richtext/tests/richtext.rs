//! The C++ Kompoz's rich text tests by name: a state's styles, lists, history, HTML and Markdown, its saver and the
//! text shown with its links (rich_text_state_styles_lists_history_and_formats); the editor's keys and typing
//! shortcuts (rich_text_editor_keys_and_typing_shortcuts).

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_richtext::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_text::*;
use kompoz_ui::input::{Key, KeyModifiers, PointerType};
use kompoz_ui::platform::PlatformCallbacks;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

/// A platform writing down the URIs it is asked to open.
#[derive(Default)]
struct Platform {
    opened: RefCell<Vec<String>>,
}

impl PlatformCallbacks for Platform {
    fn open_uri(&self, uri: &str) {
        self.opened.borrow_mut().push(uri.to_string());
    }
}

/// C++'s `tap`: down, a frame, up, a frame.
fn tap(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
    rule.advance_frame();
    rule.host().pointer_up(p, -1, 0);
    rule.advance_frame();
}

fn bold() -> SpanStyle {
    SpanStyle { font_weight: Some(FontWeight::Bold), ..SpanStyle::Default }
}

fn italic() -> SpanStyle {
    SpanStyle { font_style: Some(FontStyle::Italic), ..SpanStyle::Default }
}

fn typed(rule: &KompozTestRule, text: &str) {
    rule.host().text_input(text);
    rule.wait_for_idle();
}

fn key(rule: &KompozTestRule, k: Key, modifiers: KeyModifiers) {
    rule.host().key_down(k, modifiers);
    rule.host().key_up(k, modifiers);
    rule.wait_for_idle();
}

fn rich_text_state_styles_lists_history_and_formats() {
    let state = RichTextState::new();
    let shown = state.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        RichTextEditor(shown.clone(), modifier = Modifier.test_tag("ed").fill_max_width());
    }));
    state.set_text("Merhaba dünya");
    rule.wait_for_idle();
    // A style on a range; the selection's style; HTML of it.
    state.set_selection(TextRange::new(0, 7));
    state.toggle_span_style(bold());
    assert_eq!(state.current_span_style().font_weight, Some(FontWeight::Bold));
    assert_eq!(state.to_html(), "<p><b>Merhaba</b> dünya</p>");
    assert_eq!(state.to_markdown(), "**Merhaba** dünya");
    state.toggle_span_style(bold());
    assert!(state.current_span_style().font_weight.is_none());
    assert_eq!(state.to_html(), "<p>Merhaba dünya</p>");
    state.history().undo();
    assert_eq!(state.to_html(), "<p><b>Merhaba</b> dünya</p>");
    state.history().redo();
    state.history().undo();
    // Typed at the bold word's end, bold; with no selection a toggle is for what is typed next.
    rule.on_node_with_tag("ed").perform_click();
    state.set_selection(TextRange::at(7));
    rule.wait_for_idle();
    typed(&rule, "!");
    assert_eq!(state.to_text(), "Merhaba! dünya");
    assert_eq!(state.to_html(), "<p><b>Merhaba!</b> dünya</p>");
    let end = state.to_text().len();
    state.set_selection(TextRange::at(end));
    state.toggle_span_style(italic());
    assert_eq!(state.current_span_style().font_style, Some(FontStyle::Italic));
    rule.wait_for_idle();
    typed(&rule, " yeni");
    assert_eq!(state.to_html(), "<p><b>Merhaba!</b> dünya<i> yeni</i></p>");
    // A list: its marker shown, Enter continues it, Enter on an empty item leaves it.
    state.toggle_unordered_list();
    assert!(state.is_unordered_list() && state.annotated_string().text().starts_with("• "));
    rule.wait_for_idle();
    typed(&rule, "\n");
    typed(&rule, "iki");
    assert_eq!(state.to_markdown(), "- **Merhaba!** dünya *yeni*\n- *iki*");
    typed(&rule, "\n");
    typed(&rule, "\n"); // (an empty item: out of the list, no new line)
    assert!(!state.is_list());
    assert_eq!(state.to_text().matches('\n').count(), 2);
    // "1. " at a paragraph's start makes an ordered list; Backspace at its start leaves it.
    let end = state.to_text().len();
    state.set_selection(TextRange::at(end));
    state.toggle_span_style(italic());
    rule.wait_for_idle();
    for s in ["1", ".", " ", "sıra"] {
        typed(&rule, s);
    }
    assert!(state.is_ordered_list() && state.to_text().ends_with("\nsıra"), "{:?}", state.to_text());
    assert!(state.annotated_string().text().ends_with("\n1. sıra"));
    let item_start = state.to_text().len() - "sıra".len();
    state.set_selection(TextRange::at(item_start));
    rule.wait_for_idle();
    key(&rule, Key::Backspace, KeyModifiers::None);
    assert!(!state.is_list() && state.to_text().ends_with("\nsıra"), "{:?}", state.to_text());
    // Nested items with Tab; HTML and Markdown of them.
    state.set_markdown("- bir\n- iki\n\n1. a\n2. b");
    assert_eq!(state.to_markdown(), "- bir\n- iki\n\n1. a\n2. b");
    state.set_selection(TextRange::at(6)); // in "iki"
    assert!(state.can_increase_list_level());
    state.increase_list_level();
    assert_eq!(state.to_html(), "<ul><li>bir</li><ul><li>iki</li></ul></ul><ol><li>a</li><li>b</li></ol>");
    assert_eq!(state.to_markdown(), "- bir\n    - iki\n\n1. a\n2. b");
    assert_eq!(state.annotated_string().text(), "• bir\n◦ iki\n1. a\n2. b");
    // Headings, links, code, alignment through HTML.
    state.set_html(
        "<h2>Başlık</h2><p style=\"text-align: center\">Bir <a href=\"https://kompoz.dev\">bağ</a> ve <code>kod</code> \
         <span style=\"color: #ff0000\">kırmızı</span><br></p><p><br></p><p><u><s>ikisi</s></u> &amp; son</p>",
    );
    assert_eq!(state.to_text(), "Başlık\nBir bağ ve kod kırmızı\n\nikisi & son");
    state.set_selection(TextRange::at(0));
    assert_eq!(state.current_heading_style(), HeadingStyle::H2);
    state.set_selection(TextRange::at(14)); // in "bağ" ("Başlık\nBir " is 13 bytes)
    assert!(state.is_link());
    assert_eq!(state.selected_link_url().as_deref(), Some("https://kompoz.dev"));
    assert_eq!(state.selected_link_text().as_deref(), Some("bağ"));
    assert_eq!(state.current_paragraph_style().text_align, TextAlign::Center);
    state.update_link("https://example.com".into());
    assert_eq!(state.selected_link_url().as_deref(), Some("https://example.com"));
    assert_eq!(
        state.to_markdown(),
        "## Başlık\n\nBir [bağ](https://example.com) ve `kod` kırmızı\n\n<br>\n\n<u>~~ikisi~~</u> & son"
    );
    let html = state.to_html();
    assert!(html.starts_with("<h2>Başlık</h2>"), "{html}");
    assert!(html.contains("<span style=\"color: #ff0000\">kırmızı</span>"), "{html}");
    assert!(html.contains("<code>kod</code>") && html.contains("text-align: center"), "{html}");
    state.remove_link();
    assert!(!state.is_link());
    // Bold inside a word next to punctuation: ** can't say it there, the HTML tag does (and reads back).
    let word = RichTextState::new();
    word.set_html("<p>Ucuncu<b>_kalin</b> son</p>");
    assert_eq!(word.to_markdown(), "Ucuncu<strong>\\_kalin</strong> son");
    word.set_markdown(&word.to_markdown());
    assert_eq!(word.to_html(), "<p>Ucuncu<b>_kalin</b> son</p>");
    // The saver keeps it.
    let saver = RichTextState::saver();
    let saved = saver.restore(&saver.save(&state)).expect("restored");
    assert_eq!(saved.to_html(), state.to_html());
    // Shown as a Text: the link opened by the platform.
    let linked = RichTextState::new();
    linked.set_markdown("Bak: [buraya](https://kompoz.dev)");
    let shown = linked.clone();
    let rule2 = KompozTestRule::new(kompozable_lambda!(move || {
        RichText(shown.clone(), modifier = Modifier.test_tag("rt"));
    }));
    let platform = Rc::new(Platform::default());
    rule2.host().set_callbacks(platform.clone());
    assert_eq!(rule2.drawn_texts().iter().filter(|t| *t == "buraya").count(), 1, "{:?}", rule2.drawn_texts());
    let r = rule2.on_node_with_tag("rt").fetch_semantics_node().bounds_in_root();
    tap(&rule2, Offset::new(r.left + 8.0 * 7.0, r.top + r.height() / 2.0));
    rule2.wait_for_idle();
    assert_eq!(*platform.opened.borrow(), ["https://kompoz.dev"]);
}

fn rich_text_editor_keys_and_typing_shortcuts() {
    let state = RichTextState::new();
    state.config().set_heading_typing_shortcuts_enabled(true);
    state.config().set_inline_typing_shortcuts_enabled(true);
    let shown = state.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        RichTextEditor(shown.clone(), modifier = Modifier.test_tag("ed").fill_max_width());
    }));
    rule.on_node_with_tag("ed").perform_click();
    rule.wait_for_idle();
    for s in ["#", "#", " ", "B", "a", "ş"] {
        typed(&rule, s);
    }
    assert_eq!(state.to_text(), "Baş");
    assert_eq!(state.current_heading_style(), HeadingStyle::H2);
    typed(&rule, "\n");
    for s in ["a", " ", "*", "*", "k", "a", "l", "*", "*"] {
        typed(&rule, s);
    }
    assert_eq!(state.to_text(), "Baş\na kal");
    assert_eq!(state.to_markdown(), "## Baş\n\na **kal**");
    assert_eq!(state.current_heading_style(), HeadingStyle::Normal);
    // Ctrl+B / Ctrl+I over a selection; Ctrl+Z undoes it.
    state.set_selection(TextRange::new(5, 6)); // "a" ("Baş\n" is 5 bytes)
    rule.wait_for_idle();
    key(&rule, Key::I, KeyModifiers::Ctrl);
    assert_eq!(state.to_markdown(), "## Baş\n\n*a* **kal**");
    key(&rule, Key::Z, KeyModifiers::Ctrl);
    assert_eq!(state.to_markdown(), "## Baş\n\na **kal**");
    key(&rule, Key::Z, KeyModifiers::Shift | KeyModifiers::Ctrl);
    assert_eq!(state.to_markdown(), "## Baş\n\n*a* **kal**");
    assert!(state.history().can_undo());
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("rich_text_state_styles_lists_history_and_formats", rich_text_state_styles_lists_history_and_formats),
        ("rich_text_editor_keys_and_typing_shortcuts", rich_text_editor_keys_and_typing_shortcuts),
    ];
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = Vec::new();
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        if std::panic::catch_unwind(test).is_err() {
            failed.push(*name);
            println!("FAILED {name}");
        } else {
            println!("ok     {name}");
        }
    }
    println!("\n{} failed", failed.len());
    if !failed.is_empty() {
        std::process::exit(1);
    }
}
