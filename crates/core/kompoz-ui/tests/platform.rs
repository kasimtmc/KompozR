//! What a platform tells the host and asks of it besides input and frames (the host's setters and entry points
//! the app core calls): input methods' text through a text input session, trackpad pinches and Ctrl+wheel zooms as
//! scale events, drags from outside the app reaching drag and drop targets, the framework's texts and right-to-left
//! languages, the system's and the wallpaper's palettes, the media scope, idle work between frames, deep links, and
//! what tells the platform a frame is wanted. Numbers in px.

#![allow(non_snake_case)]

mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_text::TextRange;
use kompoz_ui::clipboard::ClipEntry;
use kompoz_ui::draganddrop::{DragAndDropEvent, DragAndDropTarget, DragAndDropTransferData};
use kompoz_ui::input::*;
use kompoz_ui::media_query::{MediaInfo, PointerPrecision, derived_media_query, media_query};
use kompoz_ui::platform::{
    ImeAction, ImeOptions, LocalDeepLinks, LocalDynamicTonalPalette, LocalUriHandler, LocalWallpaperTonalPalette,
    PlatformCallbacks, TextEditState,
};
use kompoz_ui::strings::{LocalStrings, Strings, is_rtl_language};
use kompoz_ui::text_input::{EditCommand, TextFieldValue};
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

type Log = Rc<RefCell<Vec<String>>>;

fn new_log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

fn push(log: &Log, s: impl Into<String>) {
    log.borrow_mut().push(s.into());
}

fn taken(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

fn at(x: f32, y: f32) -> Offset {
    Offset::new(x, y)
}

/// A platform recording what the host tells it of text input and links.
struct Recorder(Log);

impl PlatformCallbacks for Recorder {
    fn text_input(&self, active: bool, area: Rect, state: &TextEditState, _: &ImeOptions) {
        push(&self.0, format!("text_input {active} {:?} {}", state.text, area.left));
    }
    fn text_input_changed(&self, state: &TextEditState) {
        push(&self.0, format!("changed {:?}", state.text));
    }
    fn open_uri(&self, uri: &str) {
        push(&self.0, format!("open {uri}"));
    }
    fn start_stylus_handwriting(&self) {
        push(&self.0, "handwriting");
    }
}

fn state(text: &str, selection: (usize, usize), composition: Option<(usize, usize)>) -> TextEditState {
    TextEditState { text: text.into(), selection_start: selection.0, selection_end: selection.1, composition }
}

fn applied(mut s: TextEditState, command: EditCommand) -> TextEditState {
    s.apply(&command);
    s
}

fn edit_commands_apply_as_composes_editing_buffer() {
    let commit = |text: &str, p| EditCommand::CommitText { text: text.into(), new_cursor_position: p };
    let compose = |text: &str, p| EditCommand::SetComposingText { text: text.into(), new_cursor_position: p };
    // Committed text replaces the selection (no composition), the caret after it (1) or before it (0).
    assert_eq!(applied(state("abc", (1, 2), None), commit("XY", 1)), state("aXYc", (3, 3), None));
    assert_eq!(applied(state("abc", (1, 2), None), commit("XY", 0)), state("aXYc", (1, 1), None));
    assert_eq!(applied(state("abc", (1, 1), None), commit("X", 3)), state("aXbc", (4, 4), None));
    // A composition: replaced by what composes, then by what is committed (the composition finished).
    let s = applied(state("ab", (2, 2), None), compose("ş", 1));
    assert_eq!(s, state("abş", (4, 4), Some((2, 4))));
    let s = applied(s, compose("şe", 1));
    assert_eq!(s, state("abşe", (5, 5), Some((2, 5))));
    assert_eq!(applied(s.clone(), commit("şey", 1)), state("abşey", (6, 6), None));
    // Composing nothing takes the composition away; finishing keeps its text.
    assert_eq!(applied(s.clone(), compose("", 1)), state("ab", (2, 2), None));
    assert_eq!(applied(s, EditCommand::FinishComposingText), state("abşe", (5, 5), None));
    // The region set (in order, whole characters), none if empty.
    let r = |start, end| EditCommand::SetComposingRegion { start, end };
    assert_eq!(applied(state("çay", (0, 0), None), r(3, 0)), state("çay", (0, 0), Some((0, 3))));
    assert_eq!(applied(state("çay", (0, 0), None), r(1, 4)), state("çay", (0, 0), Some((0, 4))));
    assert_eq!(applied(state("çay", (0, 0), Some((0, 2))), r(2, 2)), state("çay", (0, 0), None));
    // Text around the selection deleted, whole characters (a byte into "ğ" takes all of it).
    let d = |before, after| EditCommand::DeleteSurroundingText { before, after };
    assert_eq!(applied(state("ağaç", (3, 3), None), d(1, 1)), state("aç", (1, 1), None));
    assert_eq!(applied(state("abcdef", (2, 4), Some((3, 5))), d(1, 1)), state("acdf", (1, 3), Some((2, 3))));
    assert_eq!(applied(state("ab", (1, 1), None), d(9, 9)), state("", (0, 0), None));
    let sel = |start, end| EditCommand::SetSelection { start, end };
    assert_eq!(applied(state("ağ", (0, 0), None), sel(2, 99)), state("ağ", (1, 3), None));
    // A caret inside the composing text (an input method's): the composition set, then the selection moved into
    // it; the composition stays, and the next composing text or commit still replaces all of it.
    let s = applied(applied(state("ab", (2, 2), None), compose("şey", 1)), sel(4, 4));
    assert_eq!(s, state("abşey", (4, 4), Some((2, 6))));
    let s = applied(s, sel(3, 5));
    assert_eq!(s, state("abşey", (2, 5), Some((2, 6))), "(a byte into ş: its start)");
    assert_eq!(applied(s.clone(), compose("şu", 1)), state("abşu", (5, 5), Some((2, 5))));
    assert_eq!(applied(s, commit("şu", 1)), state("abşu", (5, 5), None));
}

fn input_methods_place_the_caret_inside_their_composing_text() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    let host = rule.host();
    // Nothing editing: nowhere to compose.
    assert!(!host.set_composing_text_with_selection("x", 0, 0));
    let edits = new_log();
    let e = edits.clone();
    let service = host.text_input_service();
    let session = service.start_input(
        TextEditState { text: "abXc".into(), selection_start: 2, selection_end: 3, composition: None },
        ImeOptions::default(),
        move |commands: &[EditCommand]| push(&e, format!("{commands:?}")),
        |_| {},
    );
    // Composing in place of the selection, the caret after its first character (bytes, whole characters).
    assert!(host.set_composing_text_with_selection("şey", 2, 2));
    assert_eq!(service.session_state(), Some(state("abşeyc", (4, 4), Some((2, 6)))));
    // Again (the composition replaced), part of it selected (in order); a byte into a character: its start.
    assert!(host.set_composing_text_with_selection("çay", 3, 1));
    assert_eq!(service.session_state(), Some(state("abçayc", (2, 5), Some((2, 6)))));
    // Past its end: at its end.
    assert!(host.set_composing_text_with_selection("ka", 9, 9));
    assert_eq!(service.session_state(), Some(state("abkac", (4, 4), Some((2, 4)))));
    assert_eq!(
        taken(&edits),
        [
            "[SetComposingText { text: \"şey\", new_cursor_position: 1 }, SetSelection { start: 4, end: 4 }]",
            "[SetComposingText { text: \"çay\", new_cursor_position: 1 }, SetSelection { start: 2, end: 5 }]",
            "[SetComposingText { text: \"ka\", new_cursor_position: 1 }, SetSelection { start: 4, end: 4 }]",
        ]
    );
    session.dispose();
}

fn text_input_sessions_take_what_the_input_method_does() {
    let platform = new_log();
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    let host = rule.host();
    host.set_callbacks(Rc::new(Recorder(platform.clone())));
    // Nothing editing: typed text goes nowhere.
    assert!(!host.text_input("x"));
    let edits = new_log();
    let actions = new_log();
    let (e, a) = (edits.clone(), actions.clone());
    let service = host.text_input_service();
    let session = service.start_input(
        TextEditState::caret_at_end("ab"),
        ImeOptions::default(),
        move |commands: &[EditCommand]| push(&e, format!("{commands:?}")),
        move |action| push(&a, format!("{action:?}")),
    );
    assert_eq!(taken(&platform), ["text_input true \"ab\" 0"]);
    // Typed text, an input method's preedit and commit, its action key: to the editor, and kept as the input
    // method sees the text.
    assert!(host.text_input("c"));
    assert!(host.set_composing_text("ş", 1));
    assert_eq!(service.session_state().map(|s| (s.text, s.composition)), Some(("abcş".into(), Some((3, 5)))));
    assert!(host.send_edit_commands(&[EditCommand::CommitText { text: "şu".into(), new_cursor_position: 1 }]));
    assert!(host.ime_action(ImeAction::Done));
    assert_eq!(
        taken(&edits),
        [
            "[CommitText { text: \"c\", new_cursor_position: 1 }]",
            "[SetComposingText { text: \"ş\", new_cursor_position: 1 }]",
            "[CommitText { text: \"şu\", new_cursor_position: 1 }]",
        ]
    );
    assert_eq!(taken(&actions), ["Done"]);
    assert_eq!(service.session_state().map(|s| s.text), Some("abcşu".into()));
    // The editor's own changes: the input method synced where they differ; where it is shown.
    session.update_state(&TextEditState::caret_at_end("abcşu"));
    session.update_state(&TextEditState::caret_at_end("x"));
    session.notify_focused_rect(Rect::new(30.0, 40.0, 50.0, 60.0));
    assert_eq!(taken(&platform), ["changed \"x\"", "text_input true \"x\" 30"]);
    // Another session closes this one (the platform told so first: another field's typing begins); disposing it
    // closes the input method.
    let other = service.start_input(TextEditState::default(), ImeOptions::default(), |_: &[EditCommand]| {}, |_| {});
    assert!(!session.is_open() && other.is_open());
    session.dispose();
    other.dispose();
    assert_eq!(taken(&platform), ["text_input false \"x\" 30", "text_input true \"\" 0", "text_input false \"\" 0"]);
    assert!(!host.text_input("y") && !host.ime_action(ImeAction::Go));
}

/// A service made over a PlatformTextInputService of its own (Compose's `TextInputService(platformTextInputService)`):
/// its sessions are that service's input — started, updated (the old and new values), told where the editor is
/// and how it is laid out, the keyboard shown and hidden, stopped — one current at a time; the host's platform
/// isn't told.
fn a_service_over_its_own_platform_text_input_service() {
    struct Recording(Log);
    impl kompoz_ui::text_input::PlatformTextInputService for Recording {
        fn start_input(
            &self,
            value: &TextFieldValue,
            _ime_options: &ImeOptions,
            on_edit_command: Rc<dyn Fn(&[EditCommand])>,
            _on_ime_action_performed: Rc<dyn Fn(ImeAction)>,
        ) {
            push(&self.0, format!("start {:?}", value.text()));
            on_edit_command(&[EditCommand::CommitText { text: "!".into(), new_cursor_position: 1 }]);
        }
        fn stop_input(&self) {
            push(&self.0, "stop");
        }
        fn show_software_keyboard(&self) {
            push(&self.0, "show");
        }
        fn hide_software_keyboard(&self) {
            push(&self.0, "hide");
        }
        fn update_state(&self, old_value: Option<&TextFieldValue>, new_value: &TextFieldValue) {
            push(&self.0, format!("update {:?} {:?}", old_value.map(|v| v.text().to_string()), new_value.text()));
        }
        fn notify_focused_rect(&self, rect: Rect) {
            push(&self.0, format!("rect {}", rect.left));
        }
        fn update_text_layout_result(
            &self,
            text_field_value: &TextFieldValue,
            _offset_mapping: &kompoz_text::input::OffsetMapping,
            _text_layout_result: &kompoz_text::TextLayoutResult,
            _text_field_to_root_transform: &dyn Fn(&mut kompoz_graphics::Matrix),
            _inner_text_field_bounds: Rect,
            _decoration_box_bounds: Rect,
        ) {
            push(&self.0, format!("layout {:?}", text_field_value.text()));
        }
    }
    let platform = new_log();
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    rule.host().set_callbacks(Rc::new(Recorder(platform.clone())));
    let log = new_log();
    let edits = new_log();
    let service = kompoz_ui::text_input::TextInputService::with_platform_service(Rc::new(Recording(log.clone())));
    let e = edits.clone();
    let session = service.start_input(
        TextEditState::caret_at_end("ab"),
        ImeOptions::default(),
        move |commands: &[EditCommand]| push(&e, format!("{commands:?}")),
        |_| {},
    );
    assert!(session.is_open() && service.has_session());
    assert_eq!(taken(&edits), ["[CommitText { text: \"!\", new_cursor_position: 1 }]"]);
    let old = TextFieldValue::from_text("ab", TextRange::at(2), None);
    assert!(session.update_state_from(Some(&old), &TextFieldValue::from_text("ab!", TextRange::at(3), None)));
    session.notify_focused_rect(Rect::new(5.0, 0.0, 6.0, 20.0));
    assert!(session.show_software_keyboard() && session.hide_software_keyboard());
    // Another session is the current one: this one is closed, its updates not told.
    let other = service.start_input(TextEditState::default(), ImeOptions::default(), |_: &[EditCommand]| {}, |_| {});
    assert!(!session.is_open() && !session.update_state_from(None, &old));
    session.dispose(); // (not the current one: nothing stopped)
    other.dispose();
    assert_eq!(
        taken(&log),
        ["start \"ab\"", "update Some(\"ab\") \"ab!\"", "rect 5", "show", "hide", "start \"\"", "stop"]
    );
    assert!(!service.has_session() && taken(&platform).is_empty());
}

/// Stylus handwriting (Compose's `startStylusHandwriting`): started for the session open; asked for before one
/// opens (the field the stylus wrote over only taking the focus), started as the next one does.
fn stylus_handwriting_starts_for_the_open_session_or_the_next() {
    let platform = new_log();
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    let host = rule.host();
    host.set_callbacks(Rc::new(Recorder(platform.clone())));
    let service = host.text_input_service();
    service.start_stylus_handwriting();
    assert!(taken(&platform).is_empty());
    let session = service.start_input(TextEditState::default(), ImeOptions::default(), |_: &[EditCommand]| {}, |_| {});
    assert_eq!(taken(&platform), ["text_input true \"\" 0", "handwriting"]);
    service.start_stylus_handwriting();
    assert_eq!(taken(&platform), ["handwriting"]);
    session.dispose();
    // (Once: the next session starts without it.)
    let next = service.start_input(TextEditState::default(), ImeOptions::default(), |_: &[EditCommand]| {}, |_| {});
    assert_eq!(taken(&platform), ["text_input false \"\" 0", "text_input true \"\" 0"]);
    next.dispose();
}

/// The positions a platform batched between two events of a pointer (Android's historical samples) reach that
/// pointer's next change as its history, oldest first, each at its time; the change after starts afresh.
fn batched_samples_are_a_pointers_history() {
    let log = new_log();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let l = l.clone();
        Box(modifier = Modifier.size(100.dp()).on_pointer_event(
            PointerEventType::Move,
            on_event = move |_: &AwaitPointerEventScope, e: &PointerEvent| {
                for c in &e.changes {
                    let history: Vec<String> = c
                        .historical()
                        .iter()
                        .map(|h| format!("{},{}@{}", h.position.x, h.position.y, h.uptime_millis))
                        .collect();
                    push(&l, format!("{} {},{} [{}]", c.id.0, c.position.x, c.position.y, history.join(" ")));
                }
            },
        ));
    }));
    let h = rule.host();
    let ms = 1_000_000;
    h.pointer_down(at(10.0, 10.0), 100 * ms, 7, PointerType::Touch);
    h.pointer_down(at(50.0, 10.0), 100 * ms, 8, PointerType::Touch);
    taken(&log);
    h.pointer_historical(7, &[(at(11.0, 10.0), 104 * ms), (at(12.0, 10.0), 108 * ms)]);
    h.pointer_historical(8, &[(at(51.0, 10.0), 104 * ms)]);
    assert!(h.pointer_moves(&[(7, at(13.0, 10.0)), (8, at(52.0, 10.0))], 112 * ms));
    let moved = taken(&log);
    assert_eq!(moved.len(), 2);
    assert!(moved[0].ends_with("13,10 [11,10@104 12,10@108]"), "{moved:?}");
    assert!(moved[1].ends_with("52,10 [51,10@104]"), "{moved:?}");
    h.pointer_moves(&[(7, at(14.0, 10.0)), (8, at(53.0, 10.0))], 116 * ms);
    assert!(taken(&log).iter().all(|m| m.ends_with("[]")));
}

fn zooms_and_pinches_are_scale_events() {
    let log = new_log();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let l = l.clone();
        let record = move |label: &'static str| {
            let l = l.clone();
            move |_: &AwaitPointerEventScope, e: &PointerEvent| {
                let c = &e.changes[0];
                push(&l, format!("{label} {} {} {},{}", c.scale_factor, c.rotation, c.position.x, c.position.y));
                c.consume();
            }
        };
        Box(modifier = Modifier
            .size(100.dp())
            .on_pointer_event(PointerEventType::ScaleStart, on_event = record("start"))
            .on_pointer_event(PointerEventType::ScaleChange, on_event = record("change"))
            .on_pointer_event(PointerEventType::ScaleEnd, on_event = record("end")));
    }));
    let h = rule.host();
    // Ctrl+wheel's zoom: a pinch of its own.
    assert!(h.zoom(at(40.0, 50.0), 1.5, 15.0));
    assert_eq!(taken(&log), ["start 1 0 40,50", "change 1.5 15 40,50", "end 1 0 40,50"]);
    // A trackpad's pinch: its steps within it.
    h.scale(at(10.0, 10.0), PointerEventType::ScaleStart, 1.0, 0.0);
    assert!(h.zoom(at(10.0, 10.0), 0.5, 0.0));
    h.scale(at(10.0, 10.0), PointerEventType::ScaleEnd, 1.0, 0.0);
    assert_eq!(taken(&log), ["start 1 0 10,10", "change 0.5 0 10,10", "end 1 0 10,10"]);
    // Nothing there to take it (the mouse moved there first, as it does: what it left is told so); nothing to zoom.
    h.pointer_move(at(300.0, 300.0), -1, 0);
    assert!(!h.zoom(at(300.0, 300.0), 2.0, 0.0));
    assert!(!h.zoom(at(40.0, 50.0), 1.0, 0.0) && !h.zoom(at(40.0, 50.0), 0.0, 0.0));
    let log = taken(&log);
    assert!(log.is_empty(), "{log:?}");
}

/// A target recording what it is told, taking drops as told.
struct Recording {
    name: &'static str,
    log: Log,
    takes: bool,
}

impl DragAndDropTarget for Recording {
    fn on_drop(&self, event: &DragAndDropEvent) -> bool {
        let data = event.transfer_data.as_ref().map(|d| d.text()).unwrap_or_default();
        push(&self.log, format!("{} drop {data}", self.name));
        self.takes
    }
    fn on_started(&self, _: &DragAndDropEvent) {
        push(&self.log, format!("{} started", self.name));
    }
    fn on_entered(&self, _: &DragAndDropEvent) {
        push(&self.log, format!("{} entered", self.name));
    }
    fn on_moved(&self, e: &DragAndDropEvent) {
        push(&self.log, format!("{} moved {},{}", self.name, e.position_in_root.x, e.position_in_root.y));
    }
    fn on_exited(&self, _: &DragAndDropEvent) {
        push(&self.log, format!("{} exited", self.name));
    }
    fn on_ended(&self, _: &DragAndDropEvent) {
        push(&self.log, format!("{} ended", self.name));
    }
}

fn drags_from_outside_reach_the_targets_under_them() {
    let log = new_log();
    let l = log.clone();
    let files: Rc<dyn DragAndDropTarget> = Rc::new(Recording { name: "files", log: log.clone(), takes: true });
    let text: Rc<dyn DragAndDropTarget> = Rc::new(Recording { name: "text", log: log.clone(), takes: false });
    let outer: Rc<dyn DragAndDropTarget> = Rc::new(Recording { name: "outer", log: l, takes: true });
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (files, text, outer) = (files.clone(), text.clone(), outer.clone());
        let wants = |mime: &'static str| move |e: &DragAndDropEvent| e.mime_types().iter().any(|m| m == mime);
        Column(
            modifier = Modifier.size_wh(300.dp(), 400.dp()).drag_and_drop_target(|_: &DragAndDropEvent| true, outer),
            content = move || {
                Box(modifier = Modifier.size(100.dp()).drag_and_drop_target(wants("text/uri-list"), files.clone()));
                Box(modifier = Modifier.size(100.dp()).drag_and_drop_target(wants("text/plain"), text.clone()));
            },
        );
    }));
    let h = rule.host();
    // Files come: the targets that want them are told; over the files' box, then the window's, then off it.
    assert!(h.external_drag_entered(vec!["text/uri-list".into()]));
    assert_eq!(taken(&log), ["outer started", "files started"]);
    // (Over a target that wants them: what a platform's source is told.)
    assert!(h.external_drag_moved(at(50.0, 50.0)));
    // (Into the window's target, and at once into its child's, as Compose's nodes go.)
    assert_eq!(taken(&log), ["outer entered", "files entered", "files moved 50,50", "outer exited"]);
    h.external_drag_moved(at(60.0, 50.0));
    assert_eq!(taken(&log), ["files moved 60,50"]);
    assert!(h.external_drag_moved(at(50.0, 150.0))); // (the text box doesn't want files: the window's target does)
    assert_eq!(taken(&log), ["outer entered", "outer moved 50,150", "files exited"]);
    h.external_drag_moved(at(50.0, 40.0));
    taken(&log);
    // (A path as the system writes it: a drive's on Windows.)
    let (file, uri) =
        if cfg!(windows) { ("C:\\tmp\\a.png", "file:///C:/tmp/a.png") } else { ("/tmp/a.png", "file:///tmp/a.png") };
    let data = DragAndDropTransferData { clip_entry: ClipEntry::with_files(vec![file.into()]), ..Default::default() };
    assert!(h.external_drop(data, at(50.0, 40.0)));
    let drop = format!("files drop {uri}");
    assert_eq!(taken(&log), ["files moved 50,40", drop.as_str(), "outer ended", "files ended"]);
    // Text comes and leaves without a drop.
    assert!(h.external_drag_entered(vec!["text/plain".into()]));
    h.external_drag_moved(at(20.0, 120.0));
    h.external_drag_left();
    assert_eq!(
        taken(&log),
        [
            "outer started",
            "text started",
            "outer entered",
            "text entered",
            "text moved 20,120",
            "outer exited",
            "outer exited",
            "text exited",
            "outer ended",
            "text ended"
        ]
    );
    // Dropped on a target that doesn't take it: not taken.
    let data = DragAndDropTransferData { clip_entry: ClipEntry::with_plain_text("merhaba"), ..Default::default() };
    assert!(!h.external_drop(data, at(20.0, 120.0)));
    let log = taken(&log);
    assert!(
        log.contains(&"text drop merhaba".to_string()) && log.ends_with(&["outer ended".into(), "text ended".into()])
    );
    // Past the window's target no target wants it: nothing would take it there.
    assert!(h.external_drag_entered(vec!["text/plain".into()]));
    assert!(h.external_drag_moved(at(50.0, 150.0)));
    assert!(!h.external_drag_moved(at(350.0, 450.0)));
    h.external_drag_left();
}

fn strings_and_right_to_left_languages() {
    assert_eq!(Strings::for_language("tr_TR.UTF-8").copy, "Kopyala");
    assert_eq!(Strings::for_language("TR").language, "tr");
    assert_eq!(Strings::for_language("tra").language, "en");
    assert_eq!(Strings::for_language("").copy, "Copy");
    // (the platform's language kept as a BCP 47 tag, for libraries with translations of their own)
    assert_eq!(Strings::for_language("pt_BR.UTF-8").locale, "pt-BR");
    assert_eq!(Strings::for_language("sr_RS@latin").locale, "sr-RS");
    assert_eq!(Strings::for_language("zh_Hant_TW").locale, "zh-Hant-TW");
    assert_eq!(
        (Strings::for_language("zh_Hant_TW").locale_language(), Strings::for_language("zh-Hant-TW").locale_region()),
        ("zh", "TW")
    );
    assert_eq!(
        (Strings::for_language("de").language.as_str(), Strings::for_language("de").locale.as_str()),
        ("en", "de")
    );
    // (what Compose's ui translates is its translation where KompozR has none of its own: the region's, the
    // language's, the language and region's without the script)
    let de = Strings::for_language("de_DE.UTF-8");
    assert_eq!(
        (de.selected.as_str(), de.partially_checked.as_str(), de.copy.as_str()),
        ("Ausgewählt", "Teilweise aktiviert", "Copy")
    );
    assert_eq!(Strings::for_language("zh_Hant_TW").selected, "已選取");
    assert_eq!(Strings::for_language("pt-BR").selected, Strings::for_language("pt_BR").selected);
    assert_eq!(Strings::for_language("en_GB").selected, "Selected");
    assert_eq!(Strings::for_language("tr").selected, "Seçili");
    assert_eq!(Strings::for_language("C").locale, "en");
    assert_eq!(Strings::for_language("").locale, "en");
    for rtl in ["ar", "fa-IR", "he_IL.UTF-8", "ckb", "UR"] {
        assert!(is_rtl_language(rtl), "{rtl}");
    }
    for ltr in ["tr", "en_US", "arn", ""] {
        assert!(!is_rtl_language(ltr), "{ltr}");
    }
    let log = new_log();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || push(&l, LocalStrings.current().select_all)));
    rule.host().set_strings(Strings::for_language("tr"));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["Select all", "Tümünü seç"]);
    assert_eq!(rule.host().strings(), Strings::turkish());
}

fn date_formats_follow_the_apps_language_and_the_users_clock() {
    // rememberDateFormat: the app's language's patterns, made again as it or the system's clock changes.
    use kompoz_runtime::kt::DateFormat;
    use kompoz_ui::text_format::remember_date_format;
    let log = new_log();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        push(&l, remember_date_format(Some(DateFormat::SHORT), Some(DateFormat::SHORT)).to_pattern())
    }));
    // (where the platform says nothing, the system's own word, if it has one: Windows' user's time format; else
    // Turkish's own clock)
    let (h24, h12) = ("d.MM.y HH:mm", "d.MM.y h:mm\u{202f}a");
    let system = || match kompoz_runtime::environment::system_24_hour_format() {
        Some(false) => h12,
        _ => h24,
    };
    rule.host().set_strings(Strings::for_language("tr"));
    rule.wait_for_idle();
    let first = system();
    kompoz_runtime::environment::set_system_24_hour_format(Some(false));
    rule.wait_for_idle();
    kompoz_runtime::environment::set_system_24_hour_format(Some(true));
    rule.wait_for_idle();
    kompoz_runtime::environment::set_system_24_hour_format(None);
    rule.wait_for_idle();
    let patterns = taken(&log);
    assert_eq!(patterns.len(), 5, "{patterns:?}");
    assert_eq!(&patterns[1..], [first, h12, h24, system()]);
}

fn accessibility_inspection_and_the_screen() {
    // Compose's LocalAccessibilityManager (the desktop's: timeouts as they are), LocalInspectionMode (off unless
    // provided), a layout's position on the screen (the window's position added), a node's required density and
    // direction.
    let log = new_log();
    let l = log.clone();
    let coordinates: Rc<RefCell<Option<LayoutCoordinates>>> = Rc::default();
    let c = coordinates.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let manager = kompoz_ui::platform::LocalAccessibilityManager.current();
        let timeout = manager.map(|m| m.calculate_recommended_timeout_millis(4000, true, true, false));
        push(&l, format!("{timeout:?} {}", kompoz_ui::platform::LocalInspectionMode.current()));
        let c = c.clone();
        Box(modifier = Modifier.offset(10.dp(), 20.dp()).size(5.dp()).on_globally_positioned(move |co| {
            *c.borrow_mut() = Some(co.clone());
        }));
    }));
    assert_eq!(taken(&log), ["Some(4000) false"]);
    assert!(kompoz_ui::platform::LocalAccessibilityManager.current().is_none());
    let at = coordinates.borrow().clone().unwrap();
    assert_eq!(at.position_on_screen(), Offset::new(10.0, 20.0));
    rule.host().set_window_position_on_screen(Offset::new(100.0, 50.0));
    rule.wait_for_idle();
    assert_eq!(at.position_on_screen(), Offset::new(110.0, 70.0));
    assert_eq!(at.local_to_screen(Offset::new(1.0, 2.0)), Offset::new(111.0, 72.0));
    assert_eq!(at.screen_to_local(Offset::new(111.0, 72.0)), Offset::new(1.0, 2.0));
    // (a node in a layout has its layout's density and direction; one taken out of it has none, and asking panics)
    #[derive(PartialEq)]
    struct Asks(Rc<RefCell<Vec<String>>>);
    struct AskingNode(Rc<RefCell<Vec<String>>>);
    impl ModifierNodeElement for Asks {
        type Node = AskingNode;
        fn create(&self) -> AskingNode {
            AskingNode(self.0.clone())
        }
        fn update(&self, _: &mut AskingNode) {}
    }
    impl ModifierNode for AskingNode {
        fn on_attach(&mut self, cx: &NodeCx) {
            self.0.borrow_mut().push(format!("{} {:?}", cx.require_density().density, cx.require_layout_direction()));
        }
    }
    let asked: Rc<RefCell<Vec<String>>> = Rc::default();
    let a = asked.clone();
    let _rule = KompozTestRule::new(kompozable_lambda!(move || {
        KompozitionLocalProvider(&[kompoz_ui::platform::LocalLayoutDirection.provides(LayoutDirection::Rtl)], || {
            Box(modifier = Modifier.then_element(Asks(a.clone())));
        });
    }));
    assert_eq!(*asked.borrow(), ["1 Rtl"]);
}

fn palettes_reach_their_locals() {
    let log = new_log();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let dynamic = LocalDynamicTonalPalette.current().map(|p| p.accent1[8]);
        let wallpaper = LocalWallpaperTonalPalette.current().map(|p| p.accent1[8]);
        push(&l, format!("{} {}", dynamic.is_some(), wallpaper.is_some()));
    }));
    let palette = DynamicTonalPalette::from_seed(Color::from_argb(0xff3366cc));
    rule.host().set_dynamic_tonal_palette(Some(palette));
    rule.wait_for_idle();
    kompoz_ui::platform::set_wallpaper_tonal_palette(Some(palette));
    rule.wait_for_idle();
    rule.host().set_dynamic_tonal_palette(Some(palette)); // (the same: nothing composed)
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["false false", "true false", "true true"]);
}

fn the_media_scope_follows_the_window_and_the_device() {
    let log = new_log();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let fine = media_query(|m| m.pointer_precision() == PointerPrecision::Fine);
        let wide = derived_media_query(|m| m.window_width() >= Dp(600.0));
        push(&l, format!("fine {fine} wide {}", wide.get()));
    }));
    let h = rule.host();
    h.set_media_info(MediaInfo { pointer_precision: PointerPrecision::Fine, ..MediaInfo::default() });
    rule.wait_for_idle();
    // Resized in steps: composed again only when the answer changes (at 2 px a dp, 1200 px are 600 dp).
    h.set_density(Density::new(2.0, 1.0));
    for width in [900, 1000, 1100] {
        h.set_viewport_size(IntSize::new(width, 800));
        rule.wait_for_idle();
    }
    h.set_viewport_size(IntSize::new(1200, 800));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["fine false wide false", "fine true wide false", "fine true wide true"]);
    assert_eq!(h.media_info().pointer_precision, PointerPrecision::Fine);
}

fn idle_work_runs_between_frames_in_order_as_it_fits() {
    let log = new_log();
    let shown = mutable_state_of(0);
    let (l, s) = (log.clone(), shown.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || push(&l, format!("composed {}", s.get()))));
    taken(&log);
    let h = rule.host();
    let (l1, l2, l3) = (log.clone(), log.clone(), log.clone());
    let s = shown.clone();
    h.request_idle_work(
        1,
        0,
        move || {
            s.set(1);
            true
        },
        move |_| push(&l1, "took 1"),
    );
    h.request_idle_work(2, i64::MAX, || true, move |_| push(&l2, "took 2"));
    h.request_idle_work(3, 0, || false, move |_| push(&l3, "took 3"));
    assert!(h.has_idle_work());
    // The first composes what it changed; the second doesn't fit (the third waits behind it).
    h.idle(50_000_000);
    assert_eq!(taken(&log), ["composed 1", "took 1"]);
    assert!(h.has_idle_work());
    // A later request of the same owner replaces it.
    let l4 = log.clone();
    h.request_idle_work(2, 0, || false, move |_| push(&l4, "took 2 again"));
    h.idle(50_000_000);
    assert!(taken(&log).is_empty() && !h.has_idle_work());
}

fn deep_links_wait_until_taken_and_the_apps_own_open_in_it() {
    let platform = new_log();
    let log = new_log();
    let (l, opened) = (log.clone(), mutable_state_of(false));
    let o = opened.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        // (a navigation controller's handler: the app's own item links)
        let links = LocalDeepLinks.current();
        let l2 = l.clone();
        links.add_handler(1, move |uri: &str| {
            let mine = uri.starts_with("kompoz://item/");
            if mine {
                push(&l2, format!("handled {uri}"));
            }
            mine
        });
        let opener = LocalUriHandler.current();
        if o.get() {
            opener.open_uri("kompoz://item/7");
            opener.open_uri("https://example.org");
        }
    }));
    let h = rule.host();
    h.set_callbacks(Rc::new(Recorder(platform.clone())));
    h.open_deep_link("other://x"); // (none takes it: it waits)
    rule.wait_for_idle();
    assert_eq!(h.deep_links().pending().as_deref(), Some("other://x"));
    h.open_deep_link("kompoz://item/42"); // (sent while it runs: handled as it comes)
    assert_eq!(taken(&log), ["handled kompoz://item/42"]);
    // The app's own link goes to it, the other one to the platform.
    opened.set(true);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["handled kompoz://item/7"]);
    assert_eq!(taken(&platform), ["open https://example.org"]);
    // The one waiting is taken by what accepts it.
    assert_eq!(h.deep_links().take(|link| link.starts_with("kompoz://")), None);
    assert_eq!(h.deep_links().take(|link| link.starts_with("other://")).as_deref(), Some("other://x"));
    assert_eq!(h.deep_links().pending(), None);
}

fn frames_are_wanted_for_what_shows() {
    let count = mutable_state_of(0);
    let c = count.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        Text(format!("{}", c.get()));
    }));
    let h = rule.host();
    assert!(!h.wants_frame());
    count.set(1);
    assert!(h.wants_frame());
    rule.wait_for_idle();
    assert!(!h.wants_frame());
    h.request_redraw();
    assert!(h.wants_frame() && h.frame(rule.main_clock().current_time()));
    // The keys held: what pointer events carry.
    h.set_keyboard_modifiers(KeyModifiers::Ctrl | KeyModifiers::Shift);
    assert_eq!(h.keyboard_modifiers(), KeyModifiers::Ctrl | KeyModifiers::Shift);
}

/// A platform with picture-in-picture (Android's): what it is asked to enter with, the actions it shows, the
/// orientation the activity has (its manifest's).
struct PipPlatform(Rc<RefCell<Vec<kompoz_lifecycle::PictureInPictureParams>>>);

impl PlatformCallbacks for PipPlatform {
    fn enter_picture_in_picture(&self, params: &kompoz_lifecycle::PictureInPictureParams) -> bool {
        self.0.borrow_mut().push(params.clone());
        true
    }
    fn max_picture_in_picture_actions(&self) -> i32 {
        3
    }
    fn requested_orientation(&self) -> i32 {
        kompoz_lifecycle::ActivityInfo::SCREEN_ORIENTATION_PORTRAIT
    }
}

fn a_video_players_window_controls_hold_while_laid_out() {
    // Brightness, orientation and the system bars: the last laid out of a kind wins, the one before again after
    // it, none (the window as it was) after the last.
    use kompoz_lifecycle::ActivityInfo;
    use kompoz_ui::activity_window::{SystemBarsBehavior, SystemBarsType};
    let player = mutable_state_of(false);
    let dimmed = mutable_state_of(0.3_f32);
    let (p, d) = (player.clone(), dimmed.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        Column(
            modifier = Modifier.screen_brightness(0.8),
            content = || {
                Text("Galeri");
                if p.get() {
                    Box(modifier = Modifier
                        .size(10.dp())
                        .screen_brightness(d.get())
                        .screen_orientation(ActivityInfo::SCREEN_ORIENTATION_SENSOR_LANDSCAPE)
                        .window_color_mode(ActivityInfo::COLOR_MODE_WIDE_COLOR_GAMUT)
                        .hide_system_bars());
                }
            },
        );
    }));
    let h = rule.host();
    assert_eq!(h.screen_brightness(), Some(0.8));
    assert_eq!(h.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_UNSET);
    assert_eq!(h.hidden_system_bars(), None);
    player.set(true);
    rule.wait_for_idle();
    assert_eq!(h.screen_brightness(), Some(0.3));
    assert!(h.wide_color_gamut());
    assert_eq!(h.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
    assert_eq!(
        h.hidden_system_bars(),
        Some((SystemBarsType::SystemBars, SystemBarsBehavior::ShowTransientBarsBySwipe))
    );
    // (a brightness gesture: the value follows)
    dimmed.set(0.55);
    rule.wait_for_idle();
    assert_eq!(h.screen_brightness(), Some(0.55));
    player.set(false);
    rule.wait_for_idle();
    assert_eq!(h.screen_brightness(), Some(0.8));
    assert!(!h.wide_color_gamut());
    assert_eq!(h.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_UNSET);
    assert_eq!(h.hidden_system_bars(), None);
}

fn picture_in_picture_through_the_activity() {
    // The activity's parameters (as set so far) with the tree's source where they set none, entering through the
    // platform, an action pressed, the state read by the UI (its controls hidden there), the listeners told; the
    // orientation the activity asks for, the tree's over it.
    use kompoz_lifecycle::{
        ActivityInfo, ComponentActivity, LocalActivity, PictureInPictureParamsBuilder, Rational, RemoteAction,
        RemoteActionIcon, remember_is_in_pip_mode,
    };
    let activity: Rc<RefCell<Option<Rc<dyn ComponentActivity>>>> = Rc::new(RefCell::new(None));
    let locked = mutable_state_of(false);
    let (a, l) = (activity.clone(), locked.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        *a.borrow_mut() = LocalActivity.current();
        let in_pip = remember_is_in_pip_mode();
        let lock = l.get();
        Column(
            content = || {
                Box(modifier =
                    Modifier.padding(10.dp()).size_wh(160.dp(), 90.dp()).picture_in_picture_source_rect_hint());
                Text(if in_pip { "pip" } else { "full" });
                if !in_pip {
                    Text("Controls");
                }
                if lock {
                    Box(modifier =
                        Modifier.size(1.dp()).screen_orientation(ActivityInfo::SCREEN_ORIENTATION_REVERSE_LANDSCAPE));
                }
            },
        );
    }));
    let entered = Rc::new(RefCell::new(Vec::new()));
    let h = rule.host();
    h.set_callbacks(Rc::new(PipPlatform(entered.clone())));
    rule.wait_for_idle();
    let activity = activity.borrow().clone().expect("the host's activity");
    // The source alone: its bounds and aspect ratio.
    let source = IntRect::new(10, 10, 170, 100);
    let params = h.picture_in_picture_params().expect("the source's");
    assert_eq!((params.source_rect_hint(), params.aspect_ratio()), (Some(source), Some(Rational(16, 9))));
    // The app's over it, kept as it updates them.
    let clicks = Rc::new(RefCell::new(0));
    let c = clicks.clone();
    let play =
        RemoteAction(RemoteActionIcon::create_with_resource("android", "ic_media_play"), "Oynat", "Oynat", move || {
            *c.borrow_mut() += 1;
        });
    let auto = PictureInPictureParamsBuilder().set_auto_enter_enabled(true).set_actions(vec![play.clone()]).build();
    activity.set_picture_in_picture_params(&auto);
    let params = h.picture_in_picture_params().expect("the app's");
    assert!(params.is_auto_enter_enabled() && params.actions().len() == 1);
    assert_eq!((params.source_rect_hint(), params.aspect_ratio()), (Some(source), Some(Rational(16, 9))));
    assert!(activity.enter_picture_in_picture_mode(
        &PictureInPictureParamsBuilder().set_aspect_ratio(Some(Rational(4, 3))).build()
    ));
    let asked = entered.borrow().last().cloned().expect("entered");
    assert_eq!((asked.aspect_ratio(), asked.source_rect_hint()), (Some(Rational(4, 3)), Some(source)));
    assert!(asked.is_auto_enter_enabled() && asked.actions().len() == 1);
    assert_eq!(activity.max_num_picture_in_picture_actions(), 3);
    // An action pressed in the window.
    assert!(h.picture_in_picture_action(play.id()));
    assert!(!h.picture_in_picture_action(play.id() + 1000));
    assert_eq!(*clicks.borrow(), 1);
    // In it: the UI shows the content alone; its listeners told.
    let told = Rc::new(RefCell::new(Vec::new()));
    let t = told.clone();
    let listener: Rc<dyn Fn(kompoz_lifecycle::PictureInPictureModeChangedInfo)> =
        Rc::new(move |info| t.borrow_mut().push(info.is_in_picture_in_picture_mode()));
    activity.add_on_picture_in_picture_mode_changed_listener(listener.clone());
    rule.on_node_with_text("Controls").assert_exists();
    h.set_in_picture_in_picture_mode(true);
    rule.wait_for_idle();
    assert!(activity.is_in_picture_in_picture_mode());
    rule.on_node_with_text("pip").assert_exists();
    rule.on_node_with_text("Controls").assert_does_not_exist();
    h.set_in_picture_in_picture_mode(false);
    rule.wait_for_idle();
    rule.on_node_with_text("Controls").assert_exists();
    activity.remove_on_picture_in_picture_mode_changed_listener(&listener);
    h.set_in_picture_in_picture_mode(true);
    assert_eq!(*told.borrow(), [true, false]);
    // The orientation: the platform's (the manifest's), the app's, the tree's over it.
    assert_eq!(activity.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_PORTRAIT);
    activity.set_requested_orientation(ActivityInfo::SCREEN_ORIENTATION_LANDSCAPE);
    assert_eq!(h.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_LANDSCAPE);
    assert_eq!(activity.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_LANDSCAPE);
    locked.set(true);
    rule.wait_for_idle();
    assert_eq!(h.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_REVERSE_LANDSCAPE);
    assert_eq!(activity.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_REVERSE_LANDSCAPE);
    locked.set(false);
    rule.wait_for_idle();
    assert_eq!(h.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_LANDSCAPE);
}

/// A platform with system bars (Android's): the edge to edge looks it is told.
struct BarsPlatform(Rc<RefCell<Vec<kompoz_ui::edge_to_edge::EdgeToEdgeStyle>>>);

impl PlatformCallbacks for BarsPlatform {
    fn enable_edge_to_edge(&self, style: kompoz_ui::edge_to_edge::EdgeToEdgeStyle) {
        self.0.borrow_mut().push(style);
    }
}

fn system_bars_follow_the_apps_theme_edge_to_edge() {
    // As Compose's apps (NowInAndroid): `enableEdgeToEdge` in an effect keyed on the app's dark theme, its styles
    // detecting the theme; the platform told each look, again when the system's night mode changes for a style that
    // follows it, not told what it was told already.
    use kompoz_lifecycle::LocalActivity;
    use kompoz_ui::edge_to_edge::EdgeToEdgeStyle;
    use kompoz_ui::{DefaultDarkScrim, DefaultLightScrim, EnableEdgeToEdge, SystemBarStyle};
    let dark_theme = mutable_state_of(false);
    let follow_system = mutable_state_of(false);
    let (d, f) = (dark_theme.clone(), follow_system.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let activity = LocalActivity.current();
        let dark = d.get();
        let follow = f.get();
        DisposableEffect((dark, follow), move || {
            if let Some(activity) = &activity {
                if follow {
                    // (androidx's default styles: the night mode's)
                    named_args!(activity.enable_edge_to_edge());
                } else {
                    named_args!(activity.enable_edge_to_edge(
                        status_bar_style = SystemBarStyle::auto_with(0, 0, move |_| dark),
                        navigation_bar_style =
                            SystemBarStyle::auto_with(DefaultLightScrim, DefaultDarkScrim, move |_| dark),
                    ));
                }
            }
            on_dispose(|| {})
        });
        Text("App");
    }));
    let told = Rc::new(RefCell::new(Vec::new()));
    let h = rule.host();
    h.set_callbacks(Rc::new(BarsPlatform(told.clone())));
    let look = |light| EdgeToEdgeStyle {
        status_bar_scrim: 0,
        navigation_bar_scrim: 0,
        navigation_bar_contrast_enforced: true,
        light_status_bars: light,
        light_navigation_bars: light,
    };
    // (the effect ran before the platform was set: enabled again, as an app's first frame with its platform)
    dark_theme.set(true);
    rule.wait_for_idle();
    assert_eq!(told.borrow().last(), Some(&look(false)));
    dark_theme.set(false);
    rule.wait_for_idle();
    assert_eq!(told.borrow().last(), Some(&look(true)));
    // The app's theme, not the system's: the night mode changes nothing.
    let count = told.borrow().len();
    h.set_system_dark_theme(true);
    rule.wait_for_idle();
    assert_eq!(told.borrow().len(), count);
    // Styles following the night mode: dark now, light again with the system.
    follow_system.set(true);
    rule.wait_for_idle();
    assert_eq!(told.borrow().last(), Some(&look(false)));
    h.set_system_dark_theme(false);
    rule.wait_for_idle();
    assert_eq!(told.borrow().last(), Some(&look(true)));
    let count = told.borrow().len();
    h.set_system_dark_theme(false);
    rule.wait_for_idle();
    assert_eq!(told.borrow().len(), count);
}

/// A platform that shows context menus: the night modes it is told, whether each menu was asked dark, the text
/// color of the form asked.
#[derive(Default)]
struct NightPlatform {
    modes: RefCell<Vec<kompoz_ui::night_mode::NightMode>>,
    menus: RefCell<Vec<bool>>,
}

impl PlatformCallbacks for NightPlatform {
    fn night_mode_changed(&self, mode: kompoz_ui::night_mode::NightMode) {
        self.modes.borrow_mut().push(mode);
    }
    fn show_context_menu(&self, menu: &kompoz_ui::context_menu::PlatformContextMenuRequest<'_>) -> bool {
        self.menus.borrow_mut().push(menu.dark);
        true
    }
    fn context_menu_content_color(
        &self,
        _: kompoz_ui::context_menu::PlatformContextMenuStyle,
        dark: bool,
    ) -> Option<Color> {
        Some(if dark { Color::White } else { Color::Black })
    }
}

fn the_apps_night_mode_decides_the_theme_and_reaches_the_platform() {
    // (stage 20) Raf's case: the system dark, the app light by its own choice — `is_system_in_dark_theme`,
    // LocalConfiguration's night bits, the platform's context menus (asked light, their text color the light
    // form's) and the platform itself (told each mode set) follow the app; following the system again, the system.
    use kompoz_ui::configuration::{Configuration, LocalConfiguration};
    use kompoz_ui::context_menu::{LocalPlatformContextMenu, PlatformContextMenuStyle};
    use kompoz_ui::night_mode::{NightMode, default_night_mode, set_default_night_mode};
    use kompoz_ui::platform::{SystemTheme, current_system_theme, is_system_in_dark_theme};
    let seen = Rc::new(RefCell::new((false, 0, None)));
    let s = seen.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let menu = LocalPlatformContextMenu.current();
        let night = LocalConfiguration.current().ui_mode() & Configuration::UI_MODE_NIGHT_MASK;
        *s.borrow_mut() = (is_system_in_dark_theme(), night, menu.content_color(PlatformContextMenuStyle::Menu));
        Text("App");
    }));
    let platform = Rc::new(NightPlatform::default());
    let h = rule.host();
    h.set_callbacks(platform.clone());
    h.set_system_dark_theme(true);
    rule.wait_for_idle();
    assert_eq!(*seen.borrow(), (true, Configuration::UI_MODE_NIGHT_YES, Some(Color::White)));
    assert!(platform.modes.borrow().is_empty(), "not set: nothing told");
    set_default_night_mode(NightMode::No);
    rule.wait_for_idle();
    assert_eq!(default_night_mode(), NightMode::No);
    assert_eq!(*seen.borrow(), (false, Configuration::UI_MODE_NIGHT_NO, Some(Color::Black)));
    assert_eq!(current_system_theme(), SystemTheme::Light);
    let open = || vec![kompoz_ui::window::MenuItem::item("Open", || {})];
    h.platform_context_menu().show(Rect::Zero, open(), || {});
    // The system changing its theme changes nothing while the app decides.
    h.set_system_dark_theme(false);
    h.set_system_dark_theme(true);
    rule.wait_for_idle();
    assert!(!seen.borrow().0);
    set_default_night_mode(NightMode::Yes);
    h.set_system_dark_theme(false);
    rule.wait_for_idle();
    assert_eq!(*seen.borrow(), (true, Configuration::UI_MODE_NIGHT_YES, Some(Color::White)));
    h.platform_context_menu().show(Rect::Zero, open(), || {});
    set_default_night_mode(NightMode::FollowSystem);
    rule.wait_for_idle();
    assert_eq!(*seen.borrow(), (false, Configuration::UI_MODE_NIGHT_NO, Some(Color::Black)));
    assert_eq!(*platform.modes.borrow(), [NightMode::No, NightMode::Yes, NightMode::FollowSystem]);
    assert_eq!(*platform.menus.borrow(), [false, true]);
    // A platform given to a host after the app set its night mode is told it at once.
    let late = Rc::new(NightPlatform::default());
    h.set_callbacks(late.clone());
    assert_eq!(*late.modes.borrow(), [NightMode::FollowSystem]);
}

tests!(
    the_apps_night_mode_decides_the_theme_and_reaches_the_platform,
    edit_commands_apply_as_composes_editing_buffer,
    input_methods_place_the_caret_inside_their_composing_text,
    text_input_sessions_take_what_the_input_method_does,
    a_service_over_its_own_platform_text_input_service,
    stylus_handwriting_starts_for_the_open_session_or_the_next,
    batched_samples_are_a_pointers_history,
    zooms_and_pinches_are_scale_events,
    drags_from_outside_reach_the_targets_under_them,
    strings_and_right_to_left_languages,
    date_formats_follow_the_apps_language_and_the_users_clock,
    accessibility_inspection_and_the_screen,
    palettes_reach_their_locals,
    the_media_scope_follows_the_window_and_the_device,
    idle_work_runs_between_frames_in_order_as_it_fits,
    deep_links_wait_until_taken_and_the_apps_own_open_in_it,
    frames_are_wanted_for_what_shows,
    a_video_players_window_controls_hold_while_laid_out,
    picture_in_picture_through_the_activity,
    system_bars_follow_the_apps_theme_edge_to_edge,
);
