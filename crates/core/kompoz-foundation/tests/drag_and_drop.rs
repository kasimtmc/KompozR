//! foundation.draganddrop: `drag_and_drop_source` and `drag_and_drop_target` with the host's drags within the app
//! (the pointer taken, the decoration drawn under it, the drop, Escape), drops from outside, and a drag handed to
//! the platform as it leaves the window, as Compose behaves. Numbers in
//! px (density 1).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use common::*;
use kompoz_coroutines::CoroutineScope;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::clipboard::ClipEntry;
use kompoz_ui::draganddrop::PlatformDragAndDrop;
use kompoz_ui::draw::DrawScope;
use kompoz_ui::focus::FocusRequester;
use kompoz_ui::input::*;
use kompoz_ui::platform::PlatformCallbacks;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

type Log = Rc<RefCell<Vec<String>>>;

/// A dropped file's path as the system writes paths.
#[cfg(not(windows))]
const FILE: &str = "/tmp/a b.png";
#[cfg(windows)]
const FILE: &str = "C:\\tmp\\a b.png";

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

/// A target logging what it is told: `drop <text or file> at x,y` (px in the window), and its ending's result.
struct Logging {
    log: Log,
    on_drop: Box<dyn Fn(&DragAndDropEvent) -> bool>,
}

impl DragAndDropTarget for Logging {
    fn on_drop(&self, event: &DragAndDropEvent) -> bool {
        (self.on_drop)(event)
    }
    fn on_started(&self, _: &DragAndDropEvent) {
        push(&self.log, "started");
    }
    fn on_entered(&self, _: &DragAndDropEvent) {
        push(&self.log, "entered");
    }
    fn on_exited(&self, _: &DragAndDropEvent) {
        push(&self.log, "exited");
    }
    fn on_ended(&self, event: &DragAndDropEvent) {
        push(&self.log, if event.result { "ended taken" } else { "ended" });
    }
}

/// A target that only says it never starts.
struct Never(Log);

impl DragAndDropTarget for Never {
    fn on_drop(&self, _: &DragAndDropEvent) -> bool {
        false
    }
    fn on_started(&self, _: &DragAndDropEvent) {
        push(&self.0, "never");
    }
}

fn fruit_data(name: &str) -> DragAndDropTransferData {
    DragAndDropTransferData {
        clip_entry: ClipEntry::with_plain_text(name),
        local_state: Some(Rc::new(name.to_string())),
        ..Default::default()
    }
}

/// Moves the pointer `id` (a finger's, or the mouse's) from `from` to `to` in 8 frames.
fn move_to(rule: &KompozTestRule, from: Offset, to: Offset, id: i64) {
    for i in 1..=8 {
        rule.advance_frame();
        rule.host().pointer_move(from + (to - from) * (i as f32 / 8.0), -1, id);
    }
}

fn drag_and_drop_carries_data_from_a_source_to_a_target() {
    // As Compose does it: the event's position is the window's (Compose's `positionInRoot`, not the target's); no
    // haptic feedback as a drag starts (Compose's source doesn't ask for one); a clickable inside a source takes a
    // finger's press for itself (it consumes the down a long press would start from: Compose's detectors want it
    // unconsumed), so its taps click and the mouse drags it.
    let log = new_log();
    let fruits = mutable_state_of(vec!["elma".to_string(), "armut".to_string()]);
    let basket = mutable_state_of(Vec::<String>::new());
    let (l, f, b) = (log.clone(), fruits.clone(), basket.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (l, f, b) = (l.clone(), f.clone(), b.clone());
            Column(move || {
                let (l, f, b) = (l.clone(), f.clone(), b.clone());
                let names = f.get();
                Row(move || {
                    for name in names.clone() {
                        let n = name.clone();
                        Box(
                            modifier =
                                Modifier.size_wh(80.dp(), 40.dp()).drag_and_drop_source(move |_| Some(fruit_data(&n))),
                            content = move || Text(name.clone()),
                        );
                    }
                });
                let lc = l.clone();
                Box(modifier = Modifier
                    .size_wh(80.dp(), 40.dp())
                    .drag_and_drop_source(|_| Some(fruit_data("tık")))
                    .clickable(move || push(&lc, "click"))
                    .test_tag("tıkla"));
                Box(modifier = Modifier.fill_max_width().height(60.dp()));
                let should = l.clone();
                let target: Rc<dyn DragAndDropTarget> = remember(|| {
                    let (l, f, b) = (l.clone(), f.clone(), b.clone());
                    Rc::new(Logging {
                        log: l.clone(),
                        on_drop: Box::new(move |e: &DragAndDropEvent| {
                            let name = e.local_state::<String>().cloned().unwrap_or_default();
                            let p = e.position_in_root;
                            push(&l, format!("drop {name} at {},{}", p.x as i32, p.y as i32));
                            if name == "tık" {
                                return true;
                            }
                            let mut left = f.peek();
                            left.retain(|n| *n != e.text());
                            f.set(left);
                            let mut inn = b.peek();
                            inn.push(e.text().to_string());
                            b.set(inn);
                            true
                        }),
                    }) as Rc<dyn DragAndDropTarget>
                });
                Box(modifier = Modifier.fill_max_width().height(150.dp()).drag_and_drop_target(
                    move |e: &DragAndDropEvent| {
                        push(&should, format!("should {}", e.text()));
                        e.has_mime_type("text/plain")
                    },
                    target,
                ));
                let never: Rc<dyn DragAndDropTarget> =
                    remember(|| Rc::new(Never(l.clone())) as Rc<dyn DragAndDropTarget>);
                Box(modifier = Modifier
                    .fill_max_width()
                    .height(100.dp())
                    .drag_and_drop_target(|_: &DragAndDropEvent| false, never));
            });
        }),
        IntSize::new(400, 800),
    );
    let h = rule.host();
    // (the fruits 0..40 down, the clickable source 40..80, the basket 140..290)
    // A tap on the source with a clickable inside clicks.
    h.pointer_down(at(40.0, 60.0), -1, 0, PointerType::Touch);
    h.pointer_up(at(40.0, 60.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["click"]);
    // A finger holds the apple, then takes it to the basket.
    h.pointer_down(at(40.0, 20.0), -1, 0, PointerType::Touch);
    rule.advance_time_by(500);
    assert_eq!(taken(&log), ["should elma", "started"]);
    assert!(h.is_dragging_and_dropping());
    move_to(&rule, at(40.0, 20.0), at(200.0, 215.0), 0);
    assert_eq!(taken(&log), ["entered"]);
    let canvas = rule.draw();
    // (the apple, and its faded copy under the finger)
    assert_eq!(canvas.texts.iter().filter(|t| t.as_str() == "elma").count(), 2, "{:?}", canvas.texts);
    assert!(canvas.layer_alphas.contains(&0.75), "{:?}", canvas.layer_alphas);
    h.pointer_up(at(200.0, 215.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["drop elma at 200,215", "ended taken"]);
    assert!(basket.peek() == ["elma"] && fruits.peek() == ["armut"] && !h.is_dragging_and_dropping());
    // Taken out again and let go elsewhere: no drop.
    h.pointer_down(at(40.0, 20.0), -1, 0, PointerType::Touch); // (the pear is first now)
    rule.advance_time_by(500);
    move_to(&rule, at(40.0, 20.0), at(200.0, 215.0), 0);
    move_to(&rule, at(200.0, 215.0), at(200.0, 100.0), 0);
    h.pointer_up(at(200.0, 100.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["should armut", "started", "entered", "exited", "ended"]);
    // The mouse just drags (past the touch slop); Escape calls it off.
    h.pointer_down(at(40.0, 20.0), -1, 0, PointerType::Mouse);
    move_to(&rule, at(40.0, 20.0), at(200.0, 215.0), 0);
    assert_eq!(taken(&log), ["should armut", "started", "entered"]);
    h.key_down(Key::Escape, KeyModifiers::None);
    h.pointer_up(at(200.0, 215.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["exited", "ended"]);
    assert_eq!(fruits.peek().len(), 1);
    // The mouse drags the source with a clickable inside, dropped on the basket: no click.
    h.pointer_down(at(40.0, 60.0), -1, 0, PointerType::Mouse);
    move_to(&rule, at(40.0, 60.0), at(200.0, 215.0), 0);
    h.pointer_up(at(200.0, 215.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["should tık", "started", "entered", "drop tık at 200,215", "ended taken"]);
    // A finger that moves off before holding long enough doesn't drag.
    h.pointer_down(at(40.0, 20.0), -1, 0, PointerType::Touch);
    move_to(&rule, at(40.0, 20.0), at(40.0, 120.0), 0);
    rule.advance_time_by(500);
    h.pointer_up(at(40.0, 120.0), -1, 0);
    rule.wait_for_idle();
    assert!(taken(&log).is_empty());
}

fn drops_from_outside_the_app_reach_the_targets() {
    // The host's path since stage 8, here through foundation's modifier: told what it may be as it comes, what it is at
    // the drop; a target for drags within the app only (they carry a local state) takes no part.
    let log = new_log();
    let l = log.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let l = l.clone();
            Column(move || {
                let should = l.clone();
                let target: Rc<dyn DragAndDropTarget> = remember(|| {
                    let l = l.clone();
                    Rc::new(Logging {
                        log: l.clone(),
                        on_drop: Box::new(move |e: &DragAndDropEvent| {
                            let data = e.transfer_data.clone().unwrap_or_default();
                            let what = data.files().first().cloned().unwrap_or(data.text());
                            let p = e.position_in_root;
                            push(&l, format!("drop {what} at {},{}", p.x as i32, p.y as i32));
                            !data.files().is_empty()
                        }),
                    }) as Rc<dyn DragAndDropTarget>
                });
                Box(modifier = Modifier.fill_max_width().height(200.dp()).drag_and_drop_target(
                    move |e: &DragAndDropEvent| {
                        push(&should, format!("should {}", e.has_mime_type("text/uri-list")));
                        e.has_mime_type("text/uri-list")
                    },
                    target,
                ));
                let never: Rc<dyn DragAndDropTarget> =
                    remember(|| Rc::new(Never(l.clone())) as Rc<dyn DragAndDropTarget>);
                Box(modifier = Modifier
                    .fill_max_width()
                    .height(200.dp())
                    .drag_and_drop_target(|e: &DragAndDropEvent| e.local_state::<String>().is_some(), never));
            });
        }),
        IntSize::new(400, 800),
    );
    let h = rule.host();
    h.external_drag_entered(vec!["text/uri-list".into(), "text/plain".into()]);
    h.external_drag_moved(at(100.0, 300.0));
    h.external_drag_moved(at(100.0, 50.0));
    let data = DragAndDropTransferData {
        // (A path as the system writes it: a drive's on Windows.)
        clip_entry: ClipEntry::with_files(vec![FILE.into()]),
        ..Default::default()
    };
    assert!(h.external_drop(data, at(100.0, 60.0)));
    rule.wait_for_idle();
    let dropped = format!("drop {FILE} at 100,60");
    assert_eq!(taken(&log), ["should true", "started", "entered", dropped.as_str(), "ended taken"]);
    // Brought over and taken away again.
    h.external_drag_entered(vec!["text/uri-list".into(), "text/plain".into()]);
    h.external_drag_moved(at(100.0, 50.0));
    h.external_drag_left();
    assert_eq!(taken(&log), ["should true", "started", "entered", "exited", "ended"]);
    // Text dropped where nothing said where it was: the target asks again, by what it is.
    let text = DragAndDropTransferData { clip_entry: ClipEntry::with_plain_text("merhaba"), ..Default::default() };
    assert!(!h.external_drop(text, at(100.0, 50.0)));
    assert_eq!(taken(&log), ["should false"]);
}

fn a_dragged_item_of_a_scrolled_list_is_drawn_from_where_it_is() {
    // An item nested in a list that scrolls, dragged while the list scrolls under it (from code): what
    // is kept of the frames stays right (the keep check), and the item is drawn where it is and as the decoration
    // under the finger (Compose's shadow: its content recorded as it drew).
    let scroll = ScrollState::new(0);
    let green = Color::from_argb(0xFF00A000);
    let sc = scroll.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            Column(
                modifier = Modifier.fill_max_size().vertical_scroll(&sc),
                content = move || {
                    Box(modifier = Modifier.height(200.dp()));
                    Box(
                        modifier = Modifier.padding(2.dp()),
                        content = move || {
                            Box(
                                modifier = Modifier.padding(2.dp()),
                                content = move || {
                                    // (the source before the background: its shadow is what is drawn after it, Compose's)
                                    Box(modifier = Modifier
                                        .size_wh(80.dp(), 40.dp())
                                        .drag_and_drop_source(|_| Some(fruit_data("elma")))
                                        .background(green));
                                },
                            );
                        },
                    );
                    Box(modifier = Modifier.height(2000.dp()));
                },
            );
        }),
        IntSize::new(400, 800),
    );
    rule.set_keep_check(true);
    let scroll_to = |value: i32| {
        let s = scroll.clone();
        CoroutineScope::new(rule.host().dispatcher()).launch(async move {
            s.scroll_to(value).await;
        });
    };
    scroll_to(50);
    rule.wait_for_idle();
    let h = rule.host();
    h.pointer_down(at(40.0, 174.0), -1, 0, PointerType::Touch); // (204 - 50 + 20)
    rule.advance_time_by(500);
    assert!(h.is_dragging_and_dropping());
    for i in 1..=8 {
        rule.advance_frame();
        h.pointer_move(at(40.0 + 25.0 * i as f32, 174.0 + 25.0 * i as f32), -1, 0);
    }
    scroll_to(80); // (and the list scrolls under it meanwhile)
    rule.advance_frame();
    rule.advance_frame();
    assert!(h.take_keep_check_mismatches().is_empty());
    let canvas = rule.draw();
    let greens = canvas.rect_colors.iter().filter(|c| **c == green).count();
    assert_eq!(greens, 2, "the item where it is and its copy under the finger");
    h.pointer_up(at(240.0, 374.0), -1, 0);
    rule.wait_for_idle();
    assert!(!h.is_dragging_and_dropping());
}

/// A platform taking the app's drags as they leave the window (WP5b's outgoing drags): what it was given.
#[derive(Default)]
struct Outgoing {
    drags: RefCell<Vec<(String, Size, Offset)>>,
    decorations: RefCell<Vec<RecordingCanvas>>,
}

impl PlatformCallbacks for Outgoing {
    fn start_drag_and_drop(&self, drag: &PlatformDragAndDrop) -> bool {
        self.drags.borrow_mut().push((drag.transfer_data.text(), drag.decoration_size, drag.decoration_offset));
        let mut canvas = RecordingCanvas::new();
        drag.draw(&mut canvas);
        self.decorations.borrow_mut().push(canvas);
        true
    }
}

fn a_drag_leaving_the_window_goes_to_the_platform() {
    // The hook WP5b's outgoing drags plug into (Compose's drags are the platform's: AWT's or Android's): a drag
    // within the app that leaves the window is handed to the platform with what it carries and its decoration (its
    // targets told it left and ended); back over the window it carries its local state again; its end tells the
    // source the action it was taken with (the desktop's onTransferCompleted). Within the app, a drop tells it too:
    // Move, Ctrl Copy (AWT's user action). A source drawing its own decoration.
    let log = new_log();
    let completed = Rc::new(RefCell::new(Vec::<Option<DragAndDropTransferAction>>::new()));
    let (l, c) = (log.clone(), completed.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (l, c) = (l.clone(), c.clone());
            Column(move || {
                let c = c.clone();
                Box(modifier = Modifier.size_wh(80.dp(), 40.dp()).drag_and_drop_source_with_decoration(
                    |scope: &mut DrawScope<'_>| scope.draw_rect(Color::Red, Offset::Zero, Size::new(20.0, 10.0)),
                    move |_| {
                        let c = c.clone();
                        Some(DragAndDropTransferData {
                            on_transfer_completed: Some(Rc::new(move |a: Option<DragAndDropTransferAction>| {
                                c.borrow_mut().push(a)
                            })
                                as Rc<dyn Fn(Option<DragAndDropTransferAction>)>),
                            ..fruit_data("elma")
                        })
                    },
                ));
                let l2 = l.clone();
                let target: Rc<dyn DragAndDropTarget> = remember(|| {
                    let l = l.clone();
                    Rc::new(Logging {
                        log: l.clone(),
                        on_drop: Box::new(move |e: &DragAndDropEvent| {
                            push(&l, format!("drop {:?} {:?}", e.local_state::<String>(), e.action));
                            true
                        }),
                    }) as Rc<dyn DragAndDropTarget>
                });
                Box(modifier = Modifier.fill_max_width().height(200.dp()).drag_and_drop_target(
                    move |_: &DragAndDropEvent| {
                        push(&l2, "should");
                        true
                    },
                    target,
                ));
            });
        }),
        IntSize::new(400, 800),
    );
    let h = rule.host();
    // (the mouse comes over it first, an event of its own: Compose for desktop's matcher-taking detectors launch their
    // coroutines (plain `launch`, dispatched) from the first event their pointer input sees, so a press that is that
    // first event comes before they wait for it — as it would in Compose)
    h.pointer_move(at(40.0, 20.0), -1, 0);
    rule.main_clock().run_current();
    // Within the app, Ctrl held: copied.
    h.pointer_down(at(40.0, 20.0), -1, 0, PointerType::Mouse);
    move_to(&rule, at(40.0, 20.0), at(100.0, 100.0), 0);
    h.key_down(Key::CtrlLeft, KeyModifiers::Ctrl);
    h.pointer_up(at(100.0, 100.0), -1, 0);
    h.key_up(Key::CtrlLeft, KeyModifiers::None);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["should", "started", "entered", "drop Some(\"elma\") Some(Copy)", "ended taken"]);
    assert_eq!(*completed.borrow(), [Some(DragAndDropTransferAction::Copy)]);
    // Without a platform that takes it, out of the window it stays the app's.
    h.pointer_down(at(40.0, 20.0), -1, 0, PointerType::Mouse);
    move_to(&rule, at(40.0, 20.0), at(100.0, 900.0), 0);
    assert!(h.is_dragging_and_dropping());
    h.key_down(Key::Escape, KeyModifiers::None);
    rule.wait_for_idle();
    completed.borrow_mut().clear();
    taken(&log);
    // With one, it is handed over as it leaves.
    let platform = Rc::new(Outgoing::default());
    h.set_callbacks(platform.clone());
    h.pointer_down(at(40.0, 20.0), -1, 0, PointerType::Mouse);
    move_to(&rule, at(40.0, 20.0), at(100.0, 100.0), 0);
    move_to(&rule, at(100.0, 100.0), at(100.0, 900.0), 0);
    assert!(!h.is_dragging_and_dropping());
    assert_eq!(*platform.drags.borrow(), [("elma".to_string(), Size::new(80.0, 40.0), at(40.0, 20.0))]);
    assert_eq!(platform.decorations.borrow()[0].rect_colors, [Color::Red]);
    assert_eq!(taken(&log), ["should", "started", "entered", "exited", "ended"]);
    // The platform brings it back over the window and it is dropped there: with its local state.
    h.external_drag_entered(vec!["text/plain".into()]);
    h.external_drag_moved(at(100.0, 100.0));
    let platform_data =
        DragAndDropTransferData { clip_entry: ClipEntry::with_plain_text("elma"), ..Default::default() };
    assert!(h.external_drop(platform_data, at(100.0, 100.0)));
    h.platform_drag_ended(Some(DragAndDropTransferAction::Move));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["should", "started", "entered", "drop Some(\"elma\") None", "ended taken"]);
    assert_eq!(*completed.borrow(), [Some(DragAndDropTransferAction::Move)]);
}

/// A file manager's row (Raf's): its presses told, clicks, double clicks and long clicks, and a drag source on the
/// same node, the source `first` in the chain (the clickable inside it) or last (inside the clickable); a target
/// below it (40..240 down).
fn row_with_a_source(log: &Log, first: bool) -> KompozTestRule {
    let l = log.clone();
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let l = l.clone();
            Column(move || {
                let (lp, lc, ld, ll) = (l.clone(), l.clone(), l.clone(), l.clone());
                let source = |m: Modifier| m.drag_and_drop_source(|_| Some(fruit_data("satır")));
                let mut row = Modifier.size_wh(200.dp(), 40.dp());
                if first {
                    row = source(row);
                }
                row = row
                    .on_pointer_event(PointerEventType::Press, move |_, _| push(&lp, "press"))
                    .combined_clickable_with(
                        true,
                        None,
                        None,
                        None,
                        Some(Rc::new(move || push(&ll, "long click"))),
                        Some(Rc::new(move || push(&ld, "double click"))),
                        true,
                        None,
                        move || push(&lc, "click"),
                    );
                if !first {
                    row = source(row);
                }
                Box(modifier = row);
                let target: Rc<dyn DragAndDropTarget> = remember(|| {
                    let ld = l.clone();
                    Rc::new(Logging {
                        log: l.clone(),
                        on_drop: Box::new(move |e: &DragAndDropEvent| {
                            push(&ld, format!("drop {}", e.text()));
                            true
                        }),
                    }) as Rc<dyn DragAndDropTarget>
                });
                Box(modifier = Modifier.fill_max_width().height(200.dp()).drag_and_drop_target(|_| true, target));
            });
        }),
        IntSize::new(400, 400),
    )
}

/// A press of the pointer `r#type` on the row held `ms`, then let go; what follows settled (a click waits for the
/// double tap timeout).
fn press_for(rule: &KompozTestRule, r#type: PointerType, ms: i64) {
    rule.host().pointer_down(at(40.0, 20.0), -1, 0, r#type);
    rule.advance_time_by(ms);
    rule.host().pointer_up(at(40.0, 20.0), -1, 0);
}

fn settle(rule: &KompozTestRule) {
    rule.advance_time_by(1000);
    rule.wait_for_idle();
}

fn clicks_and_drags_of_a_drag_source_with_a_clickable() {
    // As Compose's: a drag source and a clickable share a node. The mouse's drag detector
    // (`detectDragGestures(matcher = PointerMatcher.mouse(Primary))`) consumes nothing before the touch slop, so
    // the mouse's clicks, double clicks and long clicks are the clickable's whatever the order, and only a drag
    // past the slop starts a drag (the clickable then cancelled). A finger's press goes to whichever takes it
    // first in the main pass — the inner one — and is consumed there (Compose's clickable and the source's
    // long-press detector both want it unconsumed): with the clickable inside the source a finger clicks, double
    // clicks and long clicks; with the source inside the clickable a finger's long press drags, and its taps are
    // the source's (no click), as Compose for desktop's and Android's DragAndDropSource do.
    for first in [true, false] {
        let log = new_log();
        let rule = row_with_a_source(&log, first);
        let h = rule.host();
        let order = if first { "source first" } else { "source last" };
        // The mouse, either order.
        press_for(&rule, PointerType::Mouse, 50);
        settle(&rule);
        assert_eq!(taken(&log), ["press", "click"], "mouse click, {order}");
        press_for(&rule, PointerType::Mouse, 50);
        rule.advance_time_by(100);
        press_for(&rule, PointerType::Mouse, 50);
        settle(&rule);
        assert_eq!(taken(&log), ["press", "press", "double click"], "mouse double click, {order}");
        press_for(&rule, PointerType::Mouse, 1000);
        settle(&rule);
        assert_eq!(taken(&log), ["press", "long click"], "mouse long click, {order}");
        // (a Ctrl+click as the headless script's `click ctrl x y`: moved there, pressed and let go at once)
        h.set_keyboard_modifiers(KeyModifiers::Ctrl);
        h.pointer_move(at(40.0, 20.0), -1, 0);
        h.mouse_button(at(40.0, 20.0), -1, PointerButton::Primary, true);
        h.mouse_button(at(40.0, 20.0), -1, PointerButton::Primary, false);
        h.set_keyboard_modifiers(KeyModifiers::None);
        settle(&rule);
        assert_eq!(taken(&log), ["press", "click"], "mouse Ctrl+click, {order}");
        h.pointer_down(at(40.0, 20.0), -1, 0, PointerType::Mouse);
        move_to(&rule, at(40.0, 20.0), at(100.0, 150.0), 0);
        h.pointer_up(at(100.0, 150.0), -1, 0);
        settle(&rule);
        assert_eq!(taken(&log), ["press", "started", "entered", "drop satır", "ended taken"], "mouse drag, {order}");
        assert!(!h.is_dragging_and_dropping());
        // A finger.
        press_for(&rule, PointerType::Touch, 50);
        settle(&rule);
        let tap: &[&str] = if first { &["press", "click"] } else { &["press"] };
        assert_eq!(taken(&log), tap, "touch click, {order}");
        press_for(&rule, PointerType::Touch, 50);
        rule.advance_time_by(100);
        press_for(&rule, PointerType::Touch, 50);
        settle(&rule);
        let double: &[&str] = if first { &["press", "press", "double click"] } else { &["press", "press"] };
        assert_eq!(taken(&log), double, "touch double click, {order}");
        h.pointer_down(at(40.0, 20.0), -1, 0, PointerType::Touch);
        rule.advance_time_by(1000);
        if first {
            assert_eq!(taken(&log), ["press", "long click"], "touch long click, {order}");
            assert!(!h.is_dragging_and_dropping());
            h.pointer_up(at(40.0, 20.0), -1, 0);
        } else {
            assert_eq!(taken(&log), ["press", "started"], "touch long press, {order}");
            assert!(h.is_dragging_and_dropping());
            move_to(&rule, at(40.0, 20.0), at(100.0, 150.0), 0);
            h.pointer_up(at(100.0, 150.0), -1, 0);
        }
        settle(&rule);
        let after: &[&str] = if first { &[] } else { &["entered", "drop satır", "ended taken"] };
        assert_eq!(taken(&log), after, "after the long press, {order}");
    }
}

/// A target logging `<name> entered|exited|ended|drop <text>`, `over` while a drag is over it.
struct Named {
    name: &'static str,
    log: Log,
    over: MutableState<bool>,
}

impl DragAndDropTarget for Named {
    fn on_drop(&self, event: &DragAndDropEvent) -> bool {
        push(&self.log, format!("{} drop {}", self.name, event.text()));
        true
    }
    fn on_entered(&self, _: &DragAndDropEvent) {
        push(&self.log, format!("{} entered", self.name));
        self.over.set(true);
    }
    fn on_exited(&self, _: &DragAndDropEvent) {
        push(&self.log, format!("{} exited", self.name));
        self.over.set(false);
    }
    fn on_ended(&self, _: &DragAndDropEvent) {
        push(&self.log, format!("{} ended", self.name));
        self.over.set(false);
    }
}

/// A file manager's list (Raf's, its modifiers as they are): a focusable lazy list taking drops into its folder, its
/// rows a folder (taking drops too, shown green while a drag is over it; a right click, a long click and a double
/// click) and two files; each row's press told, clicked (selected — blue —, the list focused), a drag source after
/// its clickable, its background after the source. Rows 36 tall from the top: the folder, a.txt, b.txt.
fn file_list(log: &Log, selected: &MutableState<Vec<String>>) -> KompozTestRule {
    let (l, s) = (log.clone(), selected.clone());
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (l, s) = (l.clone(), s.clone());
            let focus = remember(FocusRequester::new);
            let list_target: Rc<dyn DragAndDropTarget> = remember(|| {
                Rc::new(Named { name: "list", log: l.clone(), over: mutable_state_of(false) })
                    as Rc<dyn DragAndDropTarget>
            });
            let entries = vec!["klasor".to_string(), "a.txt".to_string(), "b.txt".to_string()];
            let f = focus.clone();
            LazyColumn(
                modifier = Modifier
                    .fill_max_size()
                    .drag_and_drop_target(|e: &DragAndDropEvent| e.has_mime_type("text/plain"), list_target)
                    .focus_requester(&focus)
                    .focusable()
                    .on_key_event(|_| false),
                content = move |this: &mut LazyListScope| {
                    let (l, s, f) = (l.clone(), s.clone(), f.clone());
                    this.items_list(
                        entries.clone(),
                        key = Some(Rc::new(|e: &String| LazyKey::new(e.clone()))),
                        item_content = move |name: &String| {
                            FileRow(name.clone(), l.clone(), s.clone(), f.clone());
                        },
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    )
}

#[kompozable]
fn FileRow(name: String, log: Log, selected: MutableState<Vec<String>>, focus: FocusRequester) {
    let folder = !name.contains('.');
    let is_selected = selected.get().contains(&name);
    let over = remember(|| mutable_state_of(false));
    let mut row = Modifier.fill_max_width();
    if folder {
        let (l, o) = (log.clone(), over.clone());
        let target: Rc<dyn DragAndDropTarget> = remember(|| {
            Rc::new(Named { name: "folder", log: l.clone(), over: o.clone() }) as Rc<dyn DragAndDropTarget>
        });
        row = row.drag_and_drop_target(|e: &DragAndDropEvent| e.has_mime_type("text/plain"), target);
    }
    let lp = log.clone();
    row = row.on_pointer_event(PointerEventType::Press, move |_, _| push(&lp, "press"));
    if folder {
        let lr = log.clone();
        row = row.on_click_with(
            true,
            None,
            PointerMatcher::mouse(PointerButton::Secondary),
            None,
            None,
            None,
            move || push(&lr, "menu"),
        );
    }
    let (ll, ld) = (log.clone(), log.clone());
    let long: Option<Callback> = folder.then(|| Rc::new(move || push(&ll, "long click")) as Callback);
    let double: Option<Callback> = folder.then(|| Rc::new(move || push(&ld, "enter")) as Callback);
    let (lc, n, s) = (log.clone(), name.clone(), selected.clone());
    row = row.combined_clickable_with(true, None, None, None, long, double, true, None, move || {
        push(&lc, format!("click {n}"));
        s.set(vec![n.clone()]);
        focus.request_focus();
    });
    let carried = name.clone();
    row = row.drag_and_drop_source(move |_| Some(fruit_data(&carried)));
    let color = if over.get() {
        Color::Green
    } else if is_selected {
        Color::Blue
    } else {
        Color::Transparent
    };
    Box(modifier = row.background(color).padding_hv(16.dp(), 0.dp()).height(36.dp()));
}

/// The mouse's drag from b.txt onto the folder a frame at a time, as a script's `mdown`, `mmove`, `mup` give it:
/// moved there and pressed at once, then moves frames apart.
fn drag_b_onto_the_folder(rule: &KompozTestRule) -> (bool, bool) {
    let h = rule.host();
    h.pointer_move(at(200.0, 90.0), -1, 0);
    h.pointer_down(at(200.0, 90.0), -1, 0, PointerType::Mouse);
    for p in [at(210.0, 80.0), at(200.0, 40.0), at(200.0, 18.0)] {
        rule.advance_frame();
        rule.advance_frame();
        h.pointer_move(p, -1, 0);
    }
    rule.advance_frame();
    let green_mid_drag = rule.draw().rect_colors.contains(&Color::Green);
    h.pointer_up(at(200.0, 18.0), -1, 0);
    settle(rule);
    (green_mid_drag, rule.draw().rect_colors.contains(&Color::Green))
}

fn a_file_managers_rows_click_and_drag() {
    // Raf's rows. A first gesture that is a mouse's drag (no click before it): the source's detectors, launched
    // by the block as the first event came, wait for the press after the move (the dispatched work runs between
    // two events, as Compose for desktop's EDT runs it) — the drag starts. The folder under it shows it and takes
    // it; the list's target, the folder's parent, is left as the drag goes into the folder.
    let log = new_log();
    let selected = mutable_state_of(Vec::<String>::new());
    let rule = file_list(&log, &selected);
    let h = rule.host();
    let (green_mid_drag, green_after) = drag_b_onto_the_folder(&rule);
    assert_eq!(
        taken(&log),
        ["press", "list entered", "folder entered", "list exited", "folder drop b.txt", "list ended", "folder ended"]
    );
    assert!(green_mid_drag && !green_after, "the folder shows the drag over it, then no longer");
    assert!(!h.is_dragging_and_dropping());
    // A mouse's Ctrl+click selects a.txt, and the row shows it: the source records what is drawn inside it (its
    // background after it) each time it draws, not once.
    h.set_keyboard_modifiers(KeyModifiers::Ctrl);
    h.pointer_move(at(200.0, 54.0), -1, 0);
    h.mouse_button(at(200.0, 54.0), -1, PointerButton::Primary, true);
    h.mouse_button(at(200.0, 54.0), -1, PointerButton::Primary, false);
    h.set_keyboard_modifiers(KeyModifiers::None);
    settle(&rule);
    assert_eq!(taken(&log), ["press", "click a.txt"], "a mouse's Ctrl+click");
    assert!(rule.draw().rect_colors.contains(&Color::Blue), "{:?}", rule.draw().rect_colors);
    // A plain click on b.txt moves the selection.
    h.pointer_move(at(200.0, 90.0), -1, 0);
    h.mouse_button(at(200.0, 90.0), -1, PointerButton::Primary, true);
    h.mouse_button(at(200.0, 90.0), -1, PointerButton::Primary, false);
    settle(&rule);
    assert_eq!(taken(&log), ["press", "click b.txt"]);
    assert_eq!(selected.peek(), ["b.txt"]);
    // The drag again, after the clicks: the same.
    let (green_mid_drag, green_after) = drag_b_onto_the_folder(&rule);
    assert_eq!(
        taken(&log),
        ["press", "list entered", "folder entered", "list exited", "folder drop b.txt", "list ended", "folder ended"]
    );
    assert!(green_mid_drag && !green_after);
    // A finger's tap: the source after the clickable takes it (Compose's: its long-press detector consumes the
    // press the clickable wants unconsumed), so no click.
    h.pointer_down(at(200.0, 54.0), -1, 0, PointerType::Touch);
    h.pointer_up(at(200.0, 54.0), -1, 0);
    settle(&rule);
    assert_eq!(taken(&log), ["press"]);
}

tests!(
    a_file_managers_rows_click_and_drag,
    clicks_and_drags_of_a_drag_source_with_a_clickable,
    drag_and_drop_carries_data_from_a_source_to_a_target,
    drops_from_outside_the_app_reach_the_targets,
    a_dragged_item_of_a_scrolled_list_is_drawn_from_where_it_is,
    a_drag_leaving_the_window_goes_to_the_platform,
);
