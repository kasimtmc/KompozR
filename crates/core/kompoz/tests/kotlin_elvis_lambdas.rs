//! (stage 20) `a ?: b` whose other side tells no type of its own — an empty collection (`listOf()`, `emptyList()`,
//! `mutableListOf()`, `mapOf()`, `setOf()`), a text, a number — as a function's result and as the value of a lambda
//! kept in a local, called later (what Konrul met: `val copiedFiles = { system.getClipEntryNow()?.files() ?:
//! listOf() }`, called as a state's first value, from an effect and from a key handler; what it gave was of no type
//! the front end knew, so `files.size` given to a `vararg Any?` wasn't made an `Any`). With `?.` chains whose members
//! give values and lend them. The clipboard is the test's own: nothing of the system's is read or written.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::runtime::kt::object::KtObject;
use kompoz::runtime::kt::{KtMap, KtSet, MutableList, mutable_list_of};
use kompoz::test::KompozTestRule;
use std::cell::RefCell;
use std::rc::Rc;

/// What another app copied (the shape of the framework's `ClipEntry`).
#[derive(Clone, Debug, Default)]
pub struct FakeClipEntry {
    pub files: Vec<String>,
    pub label: String,
    pub text: Option<String>,
    pub editable: MutableList<String>,
}

impl FakeClipEntry {
    pub fn files(&self) -> Vec<String> {
        self.files.clone()
    }
    /// (lent: a slice of what it holds)
    pub fn names(&self) -> &[String] {
        &self.files
    }
    /// (lent)
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn text(&self) -> Option<String> {
        self.text.clone()
    }
    /// (lent if it has one)
    pub fn first_file(&self) -> Option<&String> {
        self.files.first()
    }
    pub fn count(&self) -> i32 {
        self.files.len() as i32
    }
    pub fn total(&self) -> u64 {
        (1 << 40) + self.files.len() as u64
    }
    pub fn editable(&self) -> MutableList<String> {
        self.editable.clone()
    }
    pub fn sizes(&self) -> KtMap<String, i32> {
        self.files.iter().map(|f| (f.clone(), f.len() as i32)).collect()
    }
    pub fn kinds(&self) -> KtSet<String> {
        self.files.iter().map(|f| f.rsplit('.').next().unwrap_or("").to_string()).collect()
    }
}

/// A clipboard of the test's own (the shape of the framework's `Clipboard`): nothing of the system's is read.
#[derive(Clone, Debug, Default)]
pub struct FakeClipboard {
    pub entry: Rc<RefCell<Option<FakeClipEntry>>>,
}

impl FakeClipboard {
    pub fn get_clip_entry_now(&self) -> Option<FakeClipEntry> {
        self.entry.borrow().clone()
    }
}

#[derive(Clone, Debug)]
pub struct ClipApp {
    pub clipboard: FakeClipboard,
    pub round: MutableState<i32>,
    pub sent: Rc<RefCell<Vec<(String, Vec<String>)>>>,
    pub said: Rc<RefCell<Vec<String>>>,
}

impl ClipApp {
    pub fn clipboard(&self) -> FakeClipboard {
        self.clipboard.clone()
    }
    pub fn round(&self) -> i32 {
        self.round.value()
    }
    pub fn send_files(&self, to: &str, files: Vec<String>) {
        self.sent.borrow_mut().push((to.to_string(), files));
    }
    pub fn say(&self, text: &str) {
        self.said.borrow_mut().push(text.to_string());
    }
}

/// A text with its `{}` filled in (Konrul's `trf`): Kotlin's `vararg values: Any?`.
/// Kotlin: `filled(text: String, vararg values: Any?): String`
pub fn filled(text: &str, values: Vec<Option<Rc<dyn KtObject>>>) -> String {
    let mut out = text.to_string();
    for v in values {
        let shown = match v.as_ref().map(|v| KtObject::as_any(&**v)) {
            Some(a) => {
                if let Some(n) = a.downcast_ref::<i32>() {
                    n.to_string()
                } else if let Some(n) = a.downcast_ref::<u64>() {
                    n.to_string()
                } else if let Some(s) = a.downcast_ref::<String>() {
                    s.clone()
                } else if let Some(s) = a.downcast_ref::<&'static str>() {
                    s.to_string()
                } else {
                    "?".to_string()
                }
            }
            None => "null".to_string(),
        };
        out = out.replacen("{}", &shown, 1);
    }
    out
}

kompoz_file!("tests/kr/elvis_lambdas.kr");

fn app() -> ClipApp {
    ClipApp {
        clipboard: FakeClipboard::default(),
        round: mutable_state_of(0),
        sent: Default::default(),
        said: Default::default(),
    }
}

fn strings(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|x| x.to_string()).collect()
}

/// What another app copied: two files.
fn two_files() -> FakeClipEntry {
    FakeClipEntry {
        files: strings(&["/a/one.txt", "/a/two.png"]),
        label: "two".into(),
        text: Some("text".into()),
        editable: mutable_list_of(strings(&["x", "y", "z"])),
    }
}

fn the_reported_panel() {
    let app = app();
    let shown = app.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || ClipPanel(shown.clone())));
    rule.on_node_with_text("copied 0").assert_exists();
    rule.on_node_with_text("send").assert_does_not_exist();
    // (nothing copied: Ctrl+V sends nothing)
    rule.on_root().perform_key_input(|k| k.with_key_down(Key::CtrlLeft, |k| k.press_key(Key::V)));
    rule.wait_for_idle();
    assert!(app.sent.borrow().is_empty());
    // (another app copies two files: the effect reads them when its key changes, the key handler when asked)
    *app.clipboard.entry.borrow_mut() = Some(two_files());
    app.round.set_value(1);
    rule.wait_for_idle();
    rule.on_node_with_text("copied 2").assert_exists();
    rule.on_root().perform_key_input(|k| k.with_key_down(Key::CtrlLeft, |k| k.press_key(Key::V)));
    rule.wait_for_idle();
    assert_eq!(*app.sent.borrow(), [("phone".to_string(), two_files().files)]);
    assert_eq!(*app.said.borrow(), ["2 files to phone"]);
    rule.on_node_with_text("send").perform_click();
    rule.wait_for_idle();
    assert_eq!(app.sent.borrow().last(), Some(&("device".to_string(), two_files().files)));
    // (one file)
    *app.clipboard.entry.borrow_mut() = Some(FakeClipEntry { files: strings(&["/b"]), ..Default::default() });
    rule.on_root().perform_key_input(|k| k.with_key_down(Key::CtrlLeft, |k| k.press_key(Key::V)));
    rule.wait_for_idle();
    assert_eq!(app.said.borrow().last().map(String::as_str), Some("1 file to phone"));
}

fn function_results() {
    let none = FakeClipboard::default();
    let some = FakeClipboard { entry: Rc::new(RefCell::new(Some(two_files()))) };
    let files = two_files().files;
    for (c, expected) in [(&none, Vec::new()), (&some, files.clone())] {
        assert_eq!(files_or(c.clone()), expected);
        assert_eq!(files_or_empty(c.clone()), expected);
        assert_eq!(files_or_mutable(c.clone()), expected);
        assert_eq!(files_inferred(c.clone()), expected);
        assert_eq!(names_or(c.clone()), expected);
        assert_eq!(names_inferred(c.clone()), expected);
    }
    assert_eq!(editable_or(none.clone()).size(), 0);
    assert_eq!(editable_or(some.clone()).size(), 3);
    assert_eq!((sizes_or(none.clone()).size(), sizes_or(some.clone()).size()), (0, 2));
    assert_eq!((sizes_or_empty(none.clone()).size(), sizes_or_empty(some.clone()).size()), (0, 2));
    assert_eq!((kinds_or(none.clone()).size(), kinds_or(some.clone()).size()), (0, 2));
    assert_eq!((kinds_or_empty(none.clone()).size(), kinds_or_empty(some.clone()).size()), (0, 2));
    assert_eq!((label_or(none.clone()), label_or(some.clone())), (String::new(), "two".to_string()));
    assert_eq!((label_inferred(none.clone()), label_inferred(some.clone())), (String::new(), "two".to_string()));
    assert_eq!((text_or(none.clone()), text_or(some.clone())), (String::new(), "text".to_string()));
    assert_eq!((first_or(none.clone()), first_or(some.clone())), (String::new(), "/a/one.txt".to_string()));
    assert_eq!((count_or(none.clone()), count_or(some.clone())), (0, 2));
    assert_eq!((count_inferred(none.clone()), count_inferred(some.clone())), (0, 2));
    assert_eq!((total_or(none.clone()), total_or(some.clone())), (0, (1 << 40) + 2));
    assert_eq!(text_or_other(none.clone(), None), None);
    assert_eq!(text_or_other(none.clone(), Some("other".into())), Some("other".to_string()));
    assert_eq!(text_or_other(some.clone(), None), Some("text".to_string()));
}

fn lambdas_kept_in_locals() {
    // (nothing copied)
    let app = app();
    expression_lambdas(app.clipboard(), app.clone());
    assert_eq!(*app.said.borrow(), ["0 0 0 0", "0 0", "|||null", "1 0", "3"]);
    let nothing: Vec<String> = Vec::new();
    assert_eq!(
        *app.sent.borrow(),
        [("files".to_string(), nothing.clone()), ("names".to_string(), nothing.clone()), ("each".to_string(), nothing)]
    );
    // (two files copied)
    let app = self::app();
    *app.clipboard.entry.borrow_mut() = Some(two_files());
    expression_lambdas(app.clipboard(), app.clone());
    let total = (1u64 << 40) + 2;
    assert_eq!(
        *app.said.borrow(),
        ["2 2 2 3".to_string(), "2 2".into(), "two|text|/a/one.txt|text".into(), format!("3 {total}"), "11".into()]
    );
    let files = two_files().files;
    assert_eq!(
        *app.sent.borrow(),
        [("files".to_string(), files.clone()), ("names".to_string(), files.clone()), ("each".to_string(), files)]
    );
}

fn block_bodied_lambdas() {
    let app = app();
    block_lambdas(app.clipboard(), app.clone());
    assert_eq!(*app.said.borrow(), ["0 1 0 -1 0", "1"]);
    assert_eq!(*app.sent.borrow(), [("picked".to_string(), strings(&["nothing"]))]);
    let app = self::app();
    *app.clipboard.entry.borrow_mut() = Some(two_files());
    block_lambdas(app.clipboard(), app.clone());
    assert_eq!(*app.said.borrow(), ["2 2 3 1 2", "4"]);
    assert_eq!(*app.sent.borrow(), [("picked".to_string(), two_files().files)]);
}

tests!(the_reported_panel, function_results, lambdas_kept_in_locals, block_bodied_lambdas);
