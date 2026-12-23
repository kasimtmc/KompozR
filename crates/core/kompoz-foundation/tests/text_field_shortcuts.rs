//! A text field's shortcuts on each desktop platform's key mapping (Compose desktop's: Ctrl's on Linux and
//! Windows, Cmd's on macOS, where Ctrl+A goes to the line's start), the same in the three overloads — the state
//! one (TextFieldState) and the value ones (String, TextFieldValue), which take keys their own ways — and keys
//! and typing coming in one frame, before the field is composed again (a script's `click …; key ctrl+a; type
//! yeni.txt`, keys faster than frames), each starting from what the one before it did.
//!
//! The texts are 16 sp in the fake backend: 8 px a character, 20 px lines.

#![allow(non_snake_case)]

mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_text::input::TextFieldValue;
use kompoz_text::{TextRange, TextStyle};
use kompoz_ui::input::*;
use kompoz_ui::platform::PlatformCallbacks;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

// ---------------------------------------------------------------------------------------------------------------
// Helpers

fn style16() -> TextStyle {
    TextStyle { font_size: 16.sp(), ..TextStyle::Default }
}

/// A platform keeping its clipboard.
#[derive(Default)]
struct Clip(RefCell<Option<String>>);

impl PlatformCallbacks for Clip {
    fn get_clip_entry(&self) -> Option<kompoz_ui::clipboard::ClipEntry> {
        self.0.borrow().clone().map(kompoz_ui::clipboard::ClipEntry::with_plain_text)
    }
    fn set_clip_entry(&self, entry: Option<kompoz_ui::clipboard::ClipEntry>) {
        *self.0.borrow_mut() = entry.and_then(|e| e.read_plain_text());
    }
}

impl Clip {
    fn text(&self) -> String {
        self.0.borrow().clone().unwrap_or_default()
    }
}

/// The field overloads.
#[derive(Clone, Copy, Debug)]
enum Overload {
    State,
    Str,
    Value,
}

const OVERLOADS: [Overload; 3] = [Overload::State, Overload::Str, Overload::Value];

/// A field of `overload` showing `initial`, tagged "f": the rule, its text as it is now and the clipboard.
struct Field {
    rule: KompozTestRule,
    text: Rc<dyn Fn() -> String>,
    clip: Rc<Clip>,
}

#[kompozable]
fn StateField(state: TextFieldState) {
    BasicTextField(state, modifier = Modifier.width(300.dp()).test_tag("f"), text_style = style16());
}

#[kompozable]
fn StringField(value: MutableState<String>) {
    let v = value.clone();
    BasicTextFieldString(
        value.get(),
        move |it: String| v.set(it),
        modifier = Modifier.width(300.dp()).test_tag("f"),
        text_style = style16(),
    );
}

#[kompozable]
fn ValueField(value: MutableState<TextFieldValue>) {
    let v = value.clone();
    BasicTextFieldValue(
        value.get(),
        move |it: TextFieldValue| v.set(it),
        modifier = Modifier.width(300.dp()).test_tag("f"),
        text_style = style16(),
    );
}

fn field(overload: Overload, initial: &str) -> Field {
    let (rule, text): (KompozTestRule, Rc<dyn Fn() -> String>) = match overload {
        Overload::State => {
            let state = TextFieldState::new(initial);
            let s = state.clone();
            let rule = KompozTestRule::new(kompozable_lambda!(move || StateField(s.clone())));
            (rule, Rc::new(move || state.text()))
        }
        Overload::Str => {
            let value = mutable_state_of(initial.to_string());
            let v = value.clone();
            let rule = KompozTestRule::new(kompozable_lambda!(move || StringField(v.clone())));
            (rule, Rc::new(move || value.peek()))
        }
        Overload::Value => {
            let value = mutable_state_of(TextFieldValue::from_text(initial, TextRange::Zero, None));
            let v = value.clone();
            let rule = KompozTestRule::new(kompozable_lambda!(move || ValueField(v.clone())));
            (rule, Rc::new(move || value.peek().text().to_string()))
        }
    };
    let clip = Rc::new(Clip::default());
    rule.host().set_callbacks(clip.clone());
    rule.wait_for_idle();
    Field { rule, text, clip }
}

impl Field {
    fn text(&self) -> String {
        (self.text)()
    }

    /// A press of `key` with `modifiers`, then a frame.
    fn key(&self, key: Key, modifiers: KeyModifiers) {
        self.press(key, modifiers);
        self.rule.wait_for_idle();
    }

    /// A press of `key` with `modifiers`, no frame after.
    fn press(&self, key: Key, modifiers: KeyModifiers) {
        self.rule.host().key_down(key, modifiers);
        self.rule.host().key_up(key, modifiers);
    }

    fn type_text(&self, text: &str) {
        self.rule.host().text_input(text);
        self.rule.wait_for_idle();
    }

    /// The field focused by a tap on it, right of its text (as a script's `click`), then a frame.
    fn tap(&self) {
        self.tap_in_frame();
        self.rule.wait_for_idle();
    }

    /// The same, no frame after.
    fn tap_in_frame(&self) {
        let b = self.rule.on_node_with_tag("f").fetch_semantics_node().bounds_in_root();
        let p = Offset::new(b.right - 4.0, b.top + b.height() / 2.0);
        self.rule.host().pointer_move(p, -1, 0);
        self.rule.host().pointer_down(p, -1, 0, PointerType::Touch);
        self.rule.host().pointer_up(p, -1, 0);
    }

    /// Time going by: what comes next is an undo step of its own.
    fn pause(&self) {
        self.rule.advance_time_by(5_000);
        self.rule.wait_for_idle();
    }
}

const NONE: KeyModifiers = KeyModifiers::None;
const SHIFT: KeyModifiers = KeyModifiers::Shift;
const CTRL: KeyModifiers = KeyModifiers::Ctrl;
const ALT: KeyModifiers = KeyModifiers::Alt;
const META: KeyModifiers = KeyModifiers::Meta;

/// A platform's keys for the shortcuts tried.
struct Keys {
    /// The shortcuts' modifier (Ctrl, Cmd on macOS).
    shortcut: KeyModifiers,
    /// Moving by words (Ctrl, Option on macOS).
    word: KeyModifiers,
    /// To the line's start and end: Home and End, Cmd+Left and Cmd+Right on macOS.
    line_start: (Key, KeyModifiers),
    line_end: (Key, KeyModifiers),
}

fn keys_of(platform: DesktopPlatform) -> Keys {
    match platform {
        DesktopPlatform::MacOS => Keys {
            shortcut: META,
            word: ALT,
            line_start: (Key::DirectionLeft, META),
            line_end: (Key::DirectionRight, META),
        },
        _ => Keys { shortcut: CTRL, word: CTRL, line_start: (Key::MoveHome, NONE), line_end: (Key::MoveEnd, NONE) },
    }
}

/// `test` on each platform's mapping, the platforms' own put back after.
fn on_each_platform(test: impl Fn(DesktopPlatform)) {
    for platform in [DesktopPlatform::Linux, DesktopPlatform::Windows, DesktopPlatform::MacOS] {
        set_key_mapping_override(Some(create_platform_default_key_mapping(platform)));
        test(platform);
    }
    use_the_default_key_mapping();
}

// ---------------------------------------------------------------------------------------------------------------
// Tests

/// Select all (Ctrl+A on Linux and Windows, Cmd+A on macOS), then typing: the text replaced, in every overload.
/// On macOS Ctrl+A goes to the line's start (Emacs' key, as Compose desktop has it): the typing goes in front.
fn select_all_then_typing_replaces_the_text() {
    on_each_platform(|platform| {
        let k = keys_of(platform);
        for overload in OVERLOADS {
            let f = field(overload, "deneme.txt");
            f.tap();
            f.key(Key::A, k.shortcut);
            f.type_text("yeni.txt");
            assert_eq!(f.text(), "yeni.txt", "{platform:?} {overload:?}");
            if platform == DesktopPlatform::MacOS {
                f.key(Key::A, CTRL);
                f.type_text("x");
                assert_eq!(f.text(), "xyeni.txt", "{platform:?} {overload:?}: Ctrl+A to the line's start");
                f.key(Key::E, CTRL);
                f.type_text("y");
                assert_eq!(f.text(), "xyeni.txty", "{platform:?} {overload:?}: Ctrl+E to the line's end");
            }
        }
    });
}

/// The shortcuts' commands on each platform and overload: the line's ends, words (moves and Backspace), Shift's
/// selections, the clipboard (copy, cut, paste), undo and both redos (Shift+Z and Y with the shortcut modifier).
fn the_common_shortcuts_on_each_platform() {
    on_each_platform(|platform| {
        let k = keys_of(platform);
        for overload in OVERLOADS {
            let at = format!("{platform:?} {overload:?}");
            let f = field(overload, "bir iki üç");
            f.tap();
            // The line's end, a word left, typing.
            f.key(k.line_end.0, k.line_end.1);
            f.key(Key::DirectionLeft, k.word);
            f.type_text("X");
            assert_eq!(f.text(), "bir iki Xüç", "{at}: a word left from the end");
            // The line's start, a word right.
            f.key(k.line_start.0, k.line_start.1);
            f.key(Key::DirectionRight, k.word);
            f.type_text("Y");
            assert_eq!(f.text(), "birY iki Xüç", "{at}: a word right from the start");
            // A word deleted back.
            f.key(Key::Backspace, k.word);
            assert_eq!(f.text(), " iki Xüç", "{at}: a word deleted");
            // Shift to the line's end selects; cut, paste back.
            f.key(k.line_start.0, k.line_start.1);
            f.key(k.line_end.0, k.line_end.1 | SHIFT);
            f.key(Key::X, k.shortcut);
            assert_eq!((f.text().as_str(), f.clip.text().as_str()), ("", " iki Xüç"), "{at}: cut");
            f.key(Key::V, k.shortcut);
            assert_eq!(f.text(), " iki Xüç", "{at}: pasted");
            // Shift+arrows select; copy, paste at the end.
            f.key(k.line_start.0, k.line_start.1);
            f.key(Key::DirectionRight, SHIFT);
            f.key(Key::DirectionRight, SHIFT);
            f.key(Key::C, k.shortcut);
            assert_eq!(f.clip.text(), " i", "{at}: copied");
            f.key(k.line_end.0, k.line_end.1);
            f.pause();
            f.key(Key::V, k.shortcut);
            assert_eq!(f.text(), " iki Xüç i", "{at}: pasted at the end");
            // Undo, then redo both ways.
            f.pause();
            f.key(Key::Z, k.shortcut);
            assert_eq!(f.text(), " iki Xüç", "{at}: undone");
            f.key(Key::Z, k.shortcut | SHIFT);
            assert_eq!(f.text(), " iki Xüç i", "{at}: redone by Shift+Z");
            f.key(Key::Z, k.shortcut);
            assert_eq!(f.text(), " iki Xüç", "{at}: undone again");
            f.key(Key::Y, k.shortcut);
            assert_eq!(f.text(), " iki Xüç i", "{at}: redone by Y");
        }
    });
}

/// Keys and typing in one frame, before the field is composed again, each from what the one before did: a tap,
/// select all and typing (the report: the typing went in front of the text, at the cursor the field was composed
/// with); moves and Shift's selections, then typing; select all, then copy.
fn keys_and_typing_in_one_frame_follow_each_other() {
    on_each_platform(|platform| {
        let k = keys_of(platform);
        for overload in OVERLOADS {
            let at = format!("{platform:?} {overload:?}");
            let f = field(overload, "deneme.txt");
            f.tap_in_frame();
            f.press(Key::A, k.shortcut);
            f.rule.host().text_input("yeni.txt");
            f.rule.wait_for_idle();
            assert_eq!(f.text(), "yeni.txt", "{at}: tap, select all, typing");

            let f = field(overload, "abcdef");
            f.tap();
            f.press(k.line_start.0, k.line_start.1);
            f.press(Key::DirectionRight, NONE);
            f.press(Key::DirectionRight, SHIFT);
            f.press(Key::DirectionRight, SHIFT);
            f.rule.host().text_input("X");
            f.rule.wait_for_idle();
            assert_eq!(f.text(), "aXdef", "{at}: moves and a selection, typing");

            f.press(Key::A, k.shortcut);
            f.press(Key::C, k.shortcut);
            f.rule.wait_for_idle();
            assert_eq!(f.clip.text(), "aXdef", "{at}: select all, copy");
        }
    });
}

/// The test framework's key injection (Compose's `performKeyInput`): Ctrl (Cmd on macOS) held across A selects
/// all, the typing after replaces it.
fn injected_keys_select_all() {
    on_each_platform(|platform| {
        let modifier = if platform == DesktopPlatform::MacOS { Key::MetaLeft } else { Key::CtrlLeft };
        for overload in OVERLOADS {
            let f = field(overload, "deneme.txt");
            f.tap();
            f.rule.on_node_with_tag("f").perform_key_input(|s| s.with_key_down(modifier, |s| s.press_key(Key::A)));
            f.rule.on_node_with_tag("f").perform_text_input("yeni.txt");
            assert_eq!(f.text(), "yeni.txt", "{platform:?} {overload:?}");
        }
    });
}

tests!(
    default_key_mapping;
    select_all_then_typing_replaces_the_text,
    the_common_shortcuts_on_each_platform,
    keys_and_typing_in_one_frame_follow_each_other,
    injected_keys_select_all,
);
