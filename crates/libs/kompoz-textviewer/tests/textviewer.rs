//! KompozR's text viewer: its tests (a document's rows in a lazy list, line numbers, search, scrolling to a match).

#![allow(non_snake_case)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_textviewer::*;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

tests!(
    text_viewer_shows_the_rows_in_view_with_their_numbers,
    text_viewer_searches_and_scrolls_to_matches,
    text_viewer_opens_a_file_and_says_why_it_cant
);

fn exists(rule: &KompozTestRule, text: &str) -> bool {
    named_args!(rule.on_node_with_text(text, use_unmerged_tree = true)).exists()
}

/// Waits until the viewer's background work (its rows, its search) is done.
fn settle_all(rule: &KompozTestRule, state: &Rc<RefCell<Option<TextViewerState>>>) {
    for _ in 0..500 {
        settle(rule);
        let s = state.borrow().clone().unwrap();
        if !s.is_loading() && !s.is_searching() {
            settle(rule);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the viewer's work never ended");
}

type Scope = Rc<RefCell<Option<kompoz_coroutines::CoroutineScope>>>;

/// Runs `f` in a coroutine of the composition's scope.
fn launch(scope: &Scope, f: impl std::future::Future<Output = ()> + 'static) {
    scope.borrow().as_ref().unwrap().launch(f);
}

fn viewer(
    document: Arc<TextDocument>,
    soft_wrap: bool,
) -> (KompozTestRule, Rc<RefCell<Option<TextViewerState>>>, Scope) {
    let state: Rc<RefCell<Option<TextViewerState>>> = Rc::new(RefCell::new(None));
    let scope: Scope = Rc::new(RefCell::new(None));
    let (s, sc) = (state.clone(), scope.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            *sc.borrow_mut() = Some(kompoz_coroutines::remember_coroutine_scope());
            let st = remember_text_viewer_state_of(document.clone());
            *s.borrow_mut() = Some(st.clone());
            TextViewer(st, modifier = Modifier.fill_max_size(), soft_wrap = soft_wrap);
        }),
        IntSize::new(600, 400),
    );
    settle_all(&rule, &state);
    (rule, state, scope)
}

fn text_viewer_shows_the_rows_in_view_with_their_numbers() {
    let text: String = (1..=5000).map(|i| format!("let value_{i} = {i}; // row {i}\n")).collect();
    let document = Arc::new(TextDocument::from_bytes(text.into_bytes(), "rows.rs"));
    let (rule, state, scope) = viewer(document, false);
    let s = state.borrow().clone().unwrap();
    assert_eq!((s.row_count(), s.line_count()), (5000, 5000));
    assert_eq!(s.language().map(|l| l.name).as_deref(), Some("Rust"));
    assert!(s.error().is_none());
    // The first rows and their numbers are shown; a row far down isn't composed.
    assert!(exists(&rule, "let value_1 = 1; // row 1"));
    assert!(exists(&rule, "1") && exists(&rule, "2"));
    assert!(!exists(&rule, "let value_4000 = 4000; // row 4000"));
    // Scrolled to a line, it is shown.
    let (s2, done) = (s.clone(), Rc::new(std::cell::Cell::new(false)));
    let d = done.clone();
    launch(&scope, async move {
        s2.scroll_to_line(4000).await;
        d.set(true);
    });
    settle_all(&rule, &state);
    assert!(done.get());
    assert!(exists(&rule, "let value_4000 = 4000; // row 4000"));
    assert!(!exists(&rule, "let value_1 = 1; // row 1"));
    // Its text, for a copy.
    assert_eq!(s.text(0, 2), "let value_1 = 1; // row 1\nlet value_2 = 2; // row 2\n");
    // Another language set: plain text has no tokens (the rows still shown).
    s.set_language(Some(SyntaxLanguage::plain_text()));
    settle_all(&rule, &state);
    assert_eq!(s.language().map(|l| l.name).as_deref(), Some("Text"));
    assert!(exists(&rule, "let value_4000 = 4000; // row 4000"));
}

fn text_viewer_searches_and_scrolls_to_matches() {
    let text: String =
        (0..3000).map(|i| if i % 1000 == 999 { format!("the Needle {i}\n") } else { format!("hay {i}\n") }).collect();
    let document = Arc::new(TextDocument::from_bytes(text.into_bytes(), "hay.txt"));
    let (rule, state, scope) = viewer(document, true);
    let s = state.borrow().clone().unwrap();
    assert!(s.language().is_none());
    s.search("needle", true);
    settle_all(&rule, &state);
    assert_eq!(s.match_count(), 3);
    assert_eq!(s.matches()[0], TextMatch { row: 999, start: 4, end: 10 });
    // The first match is selected and scrolled to.
    assert_eq!(s.current_match_index(), Some(0));
    assert!(exists(&rule, "the Needle 999"));
    let step = |forward: bool| {
        let s2 = s.clone();
        launch(&scope, async move { if forward { s2.next_match().await } else { s2.previous_match().await } });
        settle_all(&rule, &state);
    };
    step(true);
    assert_eq!(s.current_match().map(|m| m.row), Some(1999));
    assert!(exists(&rule, "the Needle 1999") && !exists(&rule, "the Needle 999"));
    step(true);
    step(true);
    assert_eq!(s.current_match_index(), Some(0));
    step(false);
    assert_eq!(s.current_match_index(), Some(2));
    assert!(exists(&rule, "the Needle 2999"));
    // Case matters when asked; an empty query clears it.
    s.search("needle", false);
    settle_all(&rule, &state);
    assert_eq!((s.match_count(), s.current_match_index()), (0, None));
    s.clear_search();
    settle_all(&rule, &state);
    assert_eq!(s.search_query(), "");
}

fn text_viewer_opens_a_file_and_says_why_it_cant() {
    let path = std::env::temp_dir().join(format!("kompoz-textviewer-ui-{}.kt", std::process::id()));
    std::fs::write(&path, "fun main() {\n    println(\"hi\")\n}\n").unwrap();
    let state: Rc<RefCell<Option<TextViewerState>>> = Rc::new(RefCell::new(None));
    let file = mutable_state_of(path.to_string_lossy().into_owned());
    let (s, f) = (state.clone(), file.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let st = remember_text_viewer_state(f.get());
            *s.borrow_mut() = Some(st.clone());
            TextViewer(st, modifier = Modifier.fill_max_size());
        }),
        IntSize::new(600, 400),
    );
    settle_all(&rule, &state);
    let st = state.borrow().clone().unwrap();
    assert_eq!(st.row_count(), 3);
    assert_eq!(st.language().map(|l| l.name).as_deref(), Some("Kotlin"));
    assert!(exists(&rule, "    println(\"hi\")"));
    std::fs::remove_file(&path).unwrap();
    file.set(path.to_string_lossy().into_owned() + ".missing");
    settle_all(&rule, &state);
    let st = state.borrow().clone().unwrap();
    assert!(st.error().is_some());
    assert_eq!(st.row_count(), 0);
    assert!(!exists(&rule, "    println(\"hi\")"));
}
