//! The popup, dialog and back tests: popups laid out against the window by their providers, drawn over the main
//! tree and hit first, dismissed by presses outside and by back; dialogs; focus, keys and accessibility scoped to
//! the window on top; back handlers (plain and predictive, in popups first). Without Material: a dialog and a
//! popup of the test Text for an AlertDialog and a DropdownMenu, tap detectors for buttons. Numbers in px.

#![allow(non_snake_case)]

mod common;

use common::*;
use kompoz_coroutines::{Flow, delay_ms};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::back::*;
use kompoz_ui::focus::FocusRequester;
use kompoz_ui::graphics_context::*;
use kompoz_ui::input::*;
use kompoz_ui::window::*;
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

fn tap(rule: &KompozTestRule, at: Offset) {
    rule.host().pointer_down(at, -1, 0, PointerType::Touch);
    rule.advance_frame();
    rule.host().pointer_up(at, -1, 0);
    rule.advance_frame();
}

fn escape(rule: &KompozTestRule) -> bool {
    let taken = rule.host().key_down(Key::Escape, KeyModifiers::None);
    rule.host().key_up(Key::Escape, KeyModifiers::None);
    taken
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).get_unclipped_bounds_in_root()
}

/// Something tapped logs `name` (a Material button's click, by foundation's tap detector).
#[kompozable(inline)]
fn Tappable(log: Log, name: &'static str, modifier: Modifier, content: impl FnOnce()) {
    Box(
        modifier.pointer_input(name, move |s: PointerInputScope| {
            let log = log.clone();
            async move { s.detect_tap_gestures().on_tap(move |_| push(&log, name)).await }
        }),
        content = content,
    );
}

/// Places a popup under its anchor, from its start (what a dropdown menu's provider does, without its margins).
struct Below;

impl PopupPositionProvider for Below {
    fn calculate_position(&self, anchor: IntRect, _: IntSize, _: LayoutDirection, _: IntSize) -> IntOffset {
        IntOffset::new(anchor.left, anchor.bottom)
    }
}

/// What a recording canvas needs: the texts drawn, in order.
#[derive(Default)]
struct Texts {
    texts: Vec<String>,
}

impl GraphicsContext for Texts {
    fn fill_round_rect(&mut self, _: Rect, _: CornerRadii, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: CornerRadii, _: f32, _: Color) {}
    fn draw_line(&mut self, _: Offset, _: Offset, _: f32, _: Color) {}
    fn draw_text(&mut self, text: &TextDraw, _: Color) {
        self.texts.push(text.text.to_string());
    }
    fn draw_arc(&mut self, _: Rect, _: f32, _: f32, _: f32, _: Color, _: bool) {}
    fn draw_image(&mut self, _: &ImageBitmap, _: Rect, _: Rect, _: f32, _: FilterQuality) {}
    fn push_layer(&mut self, _: Rect, _: CornerRadii, _: f32, _: LayerTransform) {}
    fn pop_layer(&mut self) {}
    fn push_clip(&mut self, _: Rect) {}
    fn push_clip_round_rect(&mut self, _: Rect, _: CornerRadii, _: ClipOp) {}
    fn push_clip_path(&mut self, _: &Path, _: Offset, _: ClipOp) {}
    fn pop_clip(&mut self) {}
    fn push_translation(&mut self, _: Offset) {}
    fn pop_translation(&mut self) {}
    fn push_transform(&mut self, _: &Matrix) {}
    fn pop_transform(&mut self) {}
    fn push_color_filter(&mut self, _: &ColorFilter) {}
    fn pop_color_filter(&mut self) {}
    fn draw_vertices(&mut self, _: &Vertices, _: Offset, _: BlendMode, _: &Brush, _: Rect, _: f32) {}
    fn draw_path(&mut self, _: &Path, _: Offset, _: &Brush, _: Rect, _: &PathStroke) {}
}

fn drawn_texts(rule: &KompozTestRule) -> Vec<String> {
    let mut canvas = Texts::default();
    rule.host().draw(&mut canvas);
    canvas.texts
}

// ---------------------------------------------------------------------------------------------------------------
// The basics

fn dialog_draws_on_top_takes_input_and_dismisses() {
    // A dialog of the test Text for its AlertDialog.
    let open = mutable_state_of(false);
    let log = new_log();
    let (o, l) = (open.clone(), log.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (o, l) = (o.clone(), l.clone());
        Column(
            content = move || {
                Tappable(l.clone(), "below", Modifier.test_tag("below"), || Text("Alttaki"));
                if o.get() {
                    let (o2, l2, l3) = (o.clone(), l.clone(), l.clone());
                    Dialog(
                        on_dismiss_request = move || {
                            push(&l2, "dismiss");
                            o2.set(false);
                        },
                        content = move || {
                            let l3 = l3.clone();
                            Column(
                                content = move || {
                                    Text("Başlık");
                                    Text("Gövde metni");
                                    Box(Modifier.height(60.dp())); // (clear of the minimum touch target of the button)
                                    Tappable(l3.clone(), "ok", Modifier, || Text("Tamam"));
                                },
                            );
                        },
                    );
                }
            },
        );
    }));
    open.set(true);
    rule.wait_for_idle();
    let texts = drawn_texts(&rule);
    assert!(texts.len() == 4 && texts[0] == "Alttaki" && texts[1] == "Başlık", "{texts:?}"); // the dialog after the window
    assert_eq!(rule.host().overlay_count(), 1);
    // Centered: its content (as wide as its longest line) in the window less the platform's margins.
    let title = rule.on_node_with_text("Başlık").get_unclipped_bounds_in_root();
    let body = rule.on_node_with_text("Gövde metni").get_unclipped_bounds_in_root();
    assert!(
        title.left == body.left && (body.left - (400.0 - body.width()) / 2.0).abs() <= 0.5 && title.top > 300.0,
        "{title:?} {body:?}"
    );
    rule.on_node_with_text("Gövde metni").perform_click(); // on the dialog: nothing happens
    assert!(taken(&log).is_empty());
    tap(&rule, bounds(&rule, "below").center()); // outside its content: it closes, nothing below is tapped
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["dismiss"]);
    rule.on_node_with_text("Başlık").assert_does_not_exist();
    assert_eq!(rule.host().overlay_count(), 0);
    open.set(true);
    rule.wait_for_idle();
    rule.on_node_with_text("Tamam").perform_click();
    assert_eq!(taken(&log), ["ok"]);
    assert!(escape(&rule)); // back closes it
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["dismiss"]);
    assert!(!open.peek());
    assert!(!escape(&rule)); // nothing left to go back from
}

fn dropdown_menu_opens_below_its_anchor_and_closes_outside() {
    // A focusable popup under its anchor for its
    // DropdownMenu (no menu margins), tap detectors for its buttons and items.
    let expanded = mutable_state_of(false);
    let log = new_log();
    let (e, l) = (expanded.clone(), log.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (e, l) = (e.clone(), l.clone());
        Column(
            Modifier.padding(20.dp()),
            content = move || {
                let (e1, l1) = (e.clone(), l.clone());
                Box(
                    Modifier.test_tag("anchor"),
                    content = move || {
                        let e2 = e1.clone();
                        Box(
                            Modifier.pointer_input(0, move |s: PointerInputScope| {
                                let e2 = e2.clone();
                                async move { s.detect_tap_gestures().on_tap(move |_| e2.set(true)).await }
                            }),
                            content = || Text("Menü"),
                        );
                        if e1.get() {
                            let (e3, e4, l2) = (e1.clone(), e1.clone(), l1.clone());
                            Popup(
                                popup_position_provider = Some(Rc::new(Below) as Rc<dyn PopupPositionProvider>),
                                on_dismiss_request = move || e3.set(false),
                                properties = PopupProperties { focusable: true, ..PopupProperties::default() },
                                content = move || {
                                    let (e4, l2) = (e4.clone(), l2.clone());
                                    Column(
                                        content = move || {
                                            let (e5, l3) = (e4.clone(), l2.clone());
                                            Box(
                                                Modifier.pointer_input(1, move |s: PointerInputScope| {
                                                    let (e5, l3) = (e5.clone(), l3.clone());
                                                    async move {
                                                        s.detect_tap_gestures()
                                                            .on_tap(move |_| {
                                                                push(&l3, "copy");
                                                                e5.set(false);
                                                            })
                                                            .await
                                                    }
                                                }),
                                                content = || Text("Kopyala"),
                                            );
                                            Tappable(l2.clone(), "paste", Modifier, || Text("Yapıştır"));
                                        },
                                    );
                                },
                            );
                        }
                    },
                );
                Tappable(
                    l.clone(),
                    "other",
                    Modifier.padding_sides_with(0.dp(), 300.dp(), 0.dp(), 0.dp()).test_tag("other"),
                    || Text("Diğer"),
                );
            },
        );
    }));
    rule.on_node_with_text("Kopyala").assert_does_not_exist();
    rule.on_node_with_text("Menü").perform_click();
    let anchor = bounds(&rule, "anchor");
    let copy = rule.on_node_with_text("Kopyala").get_unclipped_bounds_in_root();
    assert!(copy.left == anchor.left && copy.top >= anchor.bottom, "{anchor:?} {copy:?}");
    rule.on_node_with(is_popup(), false).assert_exists();
    tap(&rule, rule.on_node_with_text("Diğer").get_unclipped_bounds_in_root().center()); // outside: closes, nothing else
    rule.wait_for_idle();
    assert!(taken(&log).is_empty());
    rule.on_node_with_text("Diğer").perform_click(); // (it does once the menu is closed)
    assert_eq!(taken(&log), ["other"]);
    rule.on_node_with_text("Menü").perform_click();
    tap(&rule, Offset::new(380.0, 780.0)); // empty space closes it too
    rule.wait_for_idle();
    assert!(taken(&log).is_empty() && !expanded.peek());
    rule.on_node_with_text("Kopyala").assert_does_not_exist();
    rule.on_node_with_text("Menü").perform_click();
    rule.on_node_with_text("Kopyala").perform_click();
    assert_eq!(taken(&log), ["copy"]);
    rule.on_node_with_text("Kopyala").assert_does_not_exist();
}

fn back_handlers_most_recent_enabled_wins() {
    let log = new_log();
    let inner = mutable_state_of(true);
    let (l, i) = (log.clone(), inner.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l1, l2, i) = (l.clone(), l.clone(), i.clone());
        BackHandler(true, move || push(&l1, "outer"));
        Column(
            content = move || {
                let l2 = l2.clone();
                BackHandler(i.get(), move || push(&l2, "inner"));
            },
        );
    }));
    assert!(escape(&rule));
    inner.set(false);
    rule.wait_for_idle();
    assert!(escape(&rule));
    assert_eq!(taken(&log), ["inner", "outer"]);
    assert!(rule.host().back_invoked()); // the platform's back too
    assert_eq!(taken(&log), ["outer"]);
}

fn back(progress: f32, edge: SwipeEdge) -> BackEventCompat {
    BackEventCompat { touch_x: 0.0, touch_y: 0.0, progress, swipe_edge: edge, frame_time_millis: 0 }
}

fn predictive_back_handler_follows_the_gesture() {
    let log = new_log();
    let enabled = mutable_state_of(true);
    let (l, en) = (log.clone(), enabled.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l1, l2, en) = (l.clone(), l.clone(), en.clone());
        BackHandler(true, move || push(&l1, "outer"));
        PredictiveBackHandler(en.get(), move |progress: Flow<BackEventCompat>| {
            let log = l2.clone();
            async move {
                struct Called(Log);
                impl Drop for Called {
                    fn drop(&mut self) {
                        push(&self.0, "end"); // runs when the gesture is called off too
                    }
                }
                let _called = Called(log.clone());
                let l = log.clone();
                progress
                    .collect(move |e| {
                        let edge = if e.swipe_edge == SwipeEdge::Right { "R" } else { "L" };
                        push(&l, format!("{:.1}{edge}", e.progress));
                    })
                    .await;
                delay_ms(100).await; // closing, say
                push(&log, "done");
            }
        });
    }));
    let host = rule.host();
    assert!(host.wants_back());
    // A gesture: its steps (not the start) go to the flow; done, the code after it runs.
    host.back_started(BackEventCompat {
        touch_x: 10.0,
        touch_y: 300.0,
        progress: 0.0,
        swipe_edge: SwipeEdge::Right,
        frame_time_millis: 0,
    });
    host.back_progressed(BackEventCompat {
        touch_x: 20.0,
        touch_y: 300.0,
        progress: 0.2,
        swipe_edge: SwipeEdge::Right,
        frame_time_millis: 0,
    });
    rule.wait_for_idle();
    host.back_progressed(BackEventCompat {
        touch_x: 60.0,
        touch_y: 300.0,
        progress: 0.6,
        swipe_edge: SwipeEdge::Right,
        frame_time_millis: 0,
    });
    rule.wait_for_idle();
    assert_eq!(*log.borrow(), ["0.2R", "0.6R"]);
    assert!(host.back_invoked());
    rule.advance_time_by(100); // (the closing delay: the clock taken past it, as idling doesn't wait for delays)
    assert_eq!(taken(&log), ["0.2R", "0.6R", "done", "end"]);
    // A press: the flow ends at once.
    assert!(escape(&rule));
    rule.advance_time_by(100); // (the closing delay: the clock taken past it, as idling doesn't wait for delays)
    assert_eq!(taken(&log), ["done", "end"]);
    // Called off: the coroutine is cancelled, its guard runs, the rest doesn't.
    host.back_started(BackEventCompat::default());
    host.back_progressed(back(0.3, SwipeEdge::Left));
    rule.wait_for_idle();
    host.back_cancelled();
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["0.3L", "end"]);
    // A gesture while the run before is still closing: that one is cancelled. (Its coroutine is launched
    // dispatched, as androidx's OnBackInstance launches it: run what is current, so it is closing.)
    assert!(escape(&rule));
    rule.main_clock().run_current();
    host.back_started(BackEventCompat::default());
    host.back_progressed(back(0.4, SwipeEdge::Left));
    rule.wait_for_idle();
    host.back_cancelled();
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["end", "0.4L", "end"]);
    // Disabled during a gesture: the gesture stays its own to its end (Compose's: the dispatcher's handler in
    // progress gets the gesture's terminal event, enabled or not); the next back goes to the handler under it.
    host.back_started(BackEventCompat::default());
    rule.wait_for_idle();
    enabled.set(false);
    rule.wait_for_idle();
    assert!(host.back_invoked());
    rule.advance_time_by(100); // (the closing delay: the clock taken past it, as idling doesn't wait for delays)
    assert_eq!(taken(&log), ["done", "end"]);
    assert!(escape(&rule));
    assert_eq!(taken(&log), ["outer"]);
    // A plain BackHandler takes the gesture only once it is done.
    host.back_started(BackEventCompat::default());
    host.back_progressed(back(0.5, SwipeEdge::Left));
    host.back_cancelled();
    assert!(taken(&log).is_empty());
    host.back_started(BackEventCompat::default());
    assert!(host.back_invoked());
    assert_eq!(taken(&log), ["outer"]);
}

fn back_gestures_wait_for_popups() {
    // With a focusable popup; the focus doesn't take back first (Compose's: back goes to the dispatcher).
    let log = new_log();
    let open = mutable_state_of(false);
    let handler = mutable_state_of(true);
    let field = FocusRequester::new();
    let (l, o, h, f) = (log.clone(), open.clone(), handler.clone(), field.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l, o, f) = (l.clone(), o.clone(), f.clone());
        if h.get() {
            let l1 = l.clone();
            PredictiveBackHandler(true, move |progress: Flow<BackEventCompat>| {
                let log = l1.clone();
                async move {
                    struct Called(Log);
                    impl Drop for Called {
                        fn drop(&mut self) {
                            push(&self.0, "end");
                        }
                    }
                    let _called = Called(log.clone());
                    let l = log.clone();
                    progress.collect(move |_| push(&l, "step")).await;
                    push(&log, "back");
                }
            });
        }
        Box(Modifier.size(40.dp()).focus_requester(&f).focusable().test_tag("field"));
        if o.get() {
            let (o2, l2) = (o.clone(), l.clone());
            Popup(
                on_dismiss_request = move || {
                    push(&l2, "dismiss");
                    o2.set(false);
                },
                properties = PopupProperties { focusable: true, ..PopupProperties::default() },
                content = || Text("menü"),
            );
        }
    }));
    let host = rule.host();
    open.set(true);
    rule.wait_for_idle();
    // A popup on top: it closes once the gesture is done; the handler hears nothing of it.
    host.back_started(BackEventCompat::default());
    host.back_progressed(back(0.5, SwipeEdge::Left));
    rule.wait_for_idle();
    assert!(log.borrow().is_empty() && host.wants_back());
    assert!(host.back_invoked());
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["dismiss"]);
    // With the focus somewhere: the handler takes the gesture (Compose's; the focus stays).
    field.request_focus();
    rule.wait_for_idle();
    host.back_started(BackEventCompat::default());
    host.back_progressed(back(0.5, SwipeEdge::Left));
    rule.wait_for_idle();
    assert!(host.back_invoked());
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["step", "back", "end"]);
    assert!(host.focused_node().is_some());
    // A popup that opens during a gesture: the next gesture is the popup's (the first one is called off).
    host.back_started(BackEventCompat::default());
    host.back_progressed(back(0.5, SwipeEdge::Left));
    rule.wait_for_idle();
    open.set(true);
    rule.wait_for_idle();
    host.back_started(BackEventCompat::default());
    rule.wait_for_idle();
    assert!(host.back_invoked());
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["step", "end", "dismiss"]);
    // Leaving the composition during a gesture calls it off; nothing then wants back, and the gesture's end goes
    // on to the platform (which leaves the app).
    host.back_started(BackEventCompat::default());
    host.back_progressed(back(0.5, SwipeEdge::Left));
    rule.wait_for_idle();
    handler.set(false);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["step", "end"]);
    assert!(!host.wants_back() && !host.back_invoked());
    // A popup alone: back is wanted.
    open.set(true);
    rule.wait_for_idle();
    assert!(host.wants_back());
}

fn back_stops_at_a_dialog_that_cannot_be_dismissed() {
    let backs = Rc::new(std::cell::Cell::new(0));
    let b = backs.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let b = b.clone();
        BackHandler(true, move || b.set(b.get() + 1));
        Dialog(
            on_dismiss_request = || {},
            properties = DialogProperties { dismiss_on_back_press: false, ..DialogProperties::default() },
            content = || Text("Kalıcı"),
        );
    }));
    assert!(escape(&rule));
    rule.wait_for_idle();
    assert_eq!(backs.get(), 0);
    rule.on_node_with_text("Kalıcı").assert_exists();
}

fn a_dialog_without_the_platform_width_gives_its_content_the_window() {
    // As Compose's Dialog without the platform's width:
    // its content gets the window (Compose's: within it, centered; a content filling it fills the window).
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(|| {
            Dialog(
                on_dismiss_request = || {},
                properties = DialogProperties { use_platform_default_width: false, ..DialogProperties::default() },
                content = || {
                    Box(
                        Modifier.fill_max_size().test_tag("icerik"),
                        content = || Box(Modifier.size_wh(60.dp(), 40.dp()).test_tag("küçük")),
                    )
                },
            );
        }),
        IntSize::new(400, 800),
    );
    assert_eq!(bounds(&rule, "icerik"), Rect::new(0.0, 0.0, 400.0, 800.0));
    assert_eq!(bounds(&rule, "küçük"), Rect::new(0.0, 0.0, 60.0, 40.0));
}

fn popups_come_and_go_with_their_anchors() {
    // A popup shown is an overlay of the host; hidden, or its node gone,
    // it no longer is.
    let shown = mutable_state_of(true);
    let s = shown.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let s = s.clone();
            Box(content = move || {
                if s.get() {
                    Popup(content = || Box(Modifier.size(10.dp()).test_tag("p")));
                }
            });
        }),
        IntSize::new(200, 200),
    );
    assert_eq!(rule.host().overlay_count(), 1);
    rule.on_node_with_tag("p").assert_exists();
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(rule.host().overlay_count(), 0);
    rule.on_node_with_tag("p").assert_does_not_exist();
    shown.set(true);
    rule.wait_for_idle();
    assert_eq!(rule.host().overlay_count(), 1);
    assert!(rule.on_node_with_tag("p").layout_node().window_root().anchor().is_some());
}

fn back_handlers_in_a_popup_come_before_it_closes() {
    let log = new_log();
    let open = mutable_state_of(true);
    let inner = mutable_state_of(true);
    let (l, o, i) = (log.clone(), open.clone(), inner.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l, o, i) = (l.clone(), o.clone(), i.clone());
        let l1 = l.clone();
        BackHandler(true, move || push(&l1, "pencere"));
        if o.get() {
            let (o2, l2, l3, i2) = (o.clone(), l.clone(), l.clone(), i.clone());
            Dialog(
                on_dismiss_request = move || {
                    push(&l2, "kapat");
                    o2.set(false);
                },
                content = move || {
                    let l3 = l3.clone();
                    BackHandler(i2.get(), move || push(&l3, "içeride"));
                    Text("diyalog");
                },
            );
        }
        let l4 = l.clone();
        BackHandler(true, move || push(&l4, "sonra")); // composed later, but the window's: not while the dialog is on top
    }));
    let host = rule.host();
    assert!(escape(&rule));
    host.back_started(BackEventCompat::default());
    assert!(host.back_invoked()); // a gesture's end too
    inner.set(false);
    rule.wait_for_idle();
    assert!(escape(&rule)); // none in it: the dialog closes
    rule.wait_for_idle();
    assert!(escape(&rule));
    assert_eq!(taken(&log), ["içeride", "içeride", "kapat", "sonra"]);
}

// ---------------------------------------------------------------------------------------------------------------
// Compose's behaviour

fn popups_are_placed_by_their_providers_and_follow_their_anchors() {
    let x = mutable_state_of(10);
    let rtl = mutable_state_of(false);
    let (xx, r) = (x.clone(), rtl.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (xx, r) = (xx.clone(), r.clone());
        let direction = if r.get() { LayoutDirection::Rtl } else { LayoutDirection::Ltr };
        let values = [kompoz_ui::platform::LocalLayoutDirection.provides(direction)];
        KompozitionLocalProvider(&values, move || {
            let xx = xx.clone();
            Box(
                Modifier.fill_max_size(),
                content = move || {
                    Box(
                        Modifier.offset_with(xx.get().dp(), 20.dp()).size_wh(100.dp(), 40.dp()).test_tag("çapa"),
                        content = || {
                            // At the anchor's bottom end, its own bottom end there, moved 5 towards the end and 3 down.
                            Popup(
                                alignment = Alignment::BottomEnd,
                                offset = IntOffset::new(5, 3),
                                content = || Box(Modifier.size_wh(30.dp(), 10.dp()).test_tag("pop")),
                            );
                            Popup(
                                alignment = Alignment::TopStart,
                                content = || Box(Modifier.size_wh(500.dp(), 10.dp()).test_tag("geniş")),
                            );
                        },
                    );
                },
            );
        });
    }));
    // Compose's AlignmentOffsetPositionProvider: the anchor's BottomEnd point, less the popup's own BottomEnd; the
    // anchor's bounds its content's (where its offset put it: Compose's parent layout coordinates).
    assert_eq!(bounds(&rule, "pop"), Rect::new(10.0 + 100.0 - 30.0 + 5.0, 20.0 + 40.0 - 10.0 + 3.0, 115.0, 63.0));
    // Kept in the window (clipping enabled): moved back to its left edge... and as wide as the window lets it be.
    assert_eq!(bounds(&rule, "geniş").left, 0.0);
    assert_eq!(bounds(&rule, "geniş").width(), 400.0);
    x.set(50); // its anchor moves: it follows
    rule.wait_for_idle();
    assert_eq!(bounds(&rule, "pop").left, 50.0 + 100.0 - 30.0 + 5.0);
    rtl.set(true); // right to left: the end is the left, the offset goes left
    rule.wait_for_idle();
    let anchor = bounds(&rule, "çapa");
    assert_eq!(bounds(&rule, "pop").left, anchor.left - 5.0, "{anchor:?}");
}

fn input_outside_a_non_focusable_popup_passes_through_and_dismisses_it() {
    let log = new_log();
    let open = mutable_state_of(true);
    let (l, o) = (log.clone(), open.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l, o) = (l.clone(), o.clone());
        Column(
            content = move || {
                let (l1, o1) = (l.clone(), o.clone());
                Tappable(l.clone(), "alttaki", Modifier.size(100.dp()).test_tag("alttaki"), move || {
                    if o1.get() {
                        let (o2, l2, l3) = (o1.clone(), l1.clone(), l1.clone());
                        Popup(
                            alignment = Alignment::TopStart,
                            offset = IntOffset::new(0, 200),
                            on_dismiss_request = move || {
                                push(&l2, "kapan");
                                o2.set(false);
                            },
                            content =
                                move || Tappable(l3.clone(), "popup", Modifier.size(50.dp()).test_tag("popup"), || {}),
                        );
                    }
                });
            },
        );
    }));
    // On the popup: it takes it (hit first).
    rule.on_node_with_tag("popup").perform_click();
    assert_eq!(taken(&log), ["popup"]);
    // Outside it, on what is below: that is tapped, and the popup is dismissed (Compose's non-focusable popup).
    tap(&rule, Offset::new(50.0, 50.0));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["kapan", "alttaki"]);
    rule.on_node_with_tag("popup").assert_does_not_exist();
    // A non-focusable popup takes neither keys nor back.
    open.set(true);
    rule.wait_for_idle();
    assert!(!escape(&rule));
    assert!(!rule.host().wants_back());
    // A mouse press outside dismisses it too.
    rule.host().mouse_button(Offset::new(300.0, 700.0), -1, PointerButton::Primary, true);
    rule.host().mouse_button(Offset::new(300.0, 700.0), -1, PointerButton::Primary, false);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["kapan"]);
}

/// A finger's press just outside a small popup goes to what is under it (Compose's popup is a window of its own:
/// the minimum touch target of what is in it doesn't reach past it into the window below).
fn a_touch_just_outside_a_small_popup_goes_to_the_window_under_it() {
    let log = new_log();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let l = l.clone();
        Tappable(l.clone(), "alttaki", Modifier.size(100.dp()).test_tag("alttaki"), move || {
            let l2 = l.clone();
            Popup(
                alignment = Alignment::TopStart,
                offset = IntOffset::new(20, 40),
                properties = PopupProperties { dismiss_on_click_outside: false, ..PopupProperties::default() },
                content = move || Tappable(l2.clone(), "popup", Modifier.size(20.dp()).test_tag("popup"), || {}),
            );
        });
    }));
    rule.wait_for_idle();
    // 4 px above the popup (20 by 20 at 20, 40): within its 48 dp touch target, outside it.
    tap(&rule, Offset::new(30.0, 36.0));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["alttaki"]);
    tap(&rule, Offset::new(30.0, 50.0));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["popup"]);
}

/// Each window has its focus (Compose's owner per window: Android's popup window, Compose for desktop's scene
/// layer): the keys go to the focusable popup on top, Tab going round in it, while the main window keeps its focused
/// node, told nothing (no focus lost as the popup opens or its content takes the focus, none gained as it closes:
/// FocusOwnerImpl's states don't follow the window's focus). Once it closes the keys go back to the main window,
/// whose node is still focused: Tab goes on from it.
fn a_focusable_popup_scopes_the_focus_keys_and_accessibility() {
    let log = new_log();
    let main_events = new_log();
    let open = mutable_state_of(false);
    let (l, o, m) = (log.clone(), open.clone(), main_events.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l, o, m) = (l.clone(), o.clone(), m.clone());
        Column(
            content = move || {
                let m = m.clone();
                Box(Modifier
                    .size(20.dp())
                    .on_focus_changed(move |s| push(&m, format!("{:?}", s)))
                    .focus_target()
                    .test_tag("ana1"));
                Box(Modifier.size(20.dp()).focus_target().test_tag("ana2"));
                if o.get() {
                    let l = l.clone();
                    Popup(
                        properties = PopupProperties { focusable: true, ..PopupProperties::default() },
                        content = move || {
                            let l = l.clone();
                            Column(
                                Modifier.on_key_event(move |e| {
                                    if e.r#type == KeyEventType::KeyDown {
                                        push(&l, format!("popup {}", e.key.native_key_code()));
                                    }
                                    false
                                }),
                                content = || {
                                    Box(Modifier.size(20.dp()).focus_target().test_tag("p1"));
                                    Box(Modifier.size(20.dp()).focus_target().test_tag("p2"));
                                    Text("menü");
                                },
                            );
                        },
                    );
                }
            },
        );
    }));
    let at = |tag: &str| {
        let node = rule.on_node_with_tag(tag).layout_node();
        rule.host().focused_node().is_some_and(|f| Rc::ptr_eq(&f, &node))
    };
    rule.host().key_down(Key::Tab, KeyModifiers::None);
    assert!(at("ana1"));
    rule.wait_for_idle();
    assert_eq!(taken(&main_events), ["Inactive", "Active"]);
    open.set(true);
    rule.wait_for_idle();
    // Tab goes in the popup's window, round and round in it; the main window keeps its own focus.
    for expected in ["p1", "p2", "p1"] {
        rule.host().key_down(Key::Tab, KeyModifiers::None);
        assert!(at(expected), "{expected}");
        let main = rule.host().focus.focused_layout_node();
        assert!(main.is_some_and(|f| Rc::ptr_eq(&f, &rule.on_node_with_tag("ana1").layout_node())));
    }
    // Its key nodes see the keys once the focus is in it (before, they go to its root's).
    assert_eq!(taken(&log).len(), 2);
    // Accessibility sees the popup's window only.
    let tree = rule.host().accessibility_tree();
    assert!(tree.iter().any(|n| n.label == "menü") && !tree.iter().any(|n| n.test_tag.as_deref() == Some("ana1")));
    // Two roots now: the host's window's and the popup's.
    rule.on_all_nodes(is_root()).assert_count_equals(2);
    open.set(false); // closed with its focus in it: the main window's focus is where it was
    rule.wait_for_idle();
    assert!(at("ana1"));
    assert!(taken(&main_events).is_empty(), "the main window's node told nothing over the popup's life");
    rule.host().key_down(Key::Tab, KeyModifiers::None);
    assert!(at("ana2"));
}

fn a_dialog_dismissed_only_as_it_says() {
    let log = new_log();
    let (l1, l2) = (log.clone(), log.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l1, l2) = (l1.clone(), l2.clone());
        Tappable(l1.clone(), "altta", Modifier.fill_max_size(), || {});
        Dialog(
            on_dismiss_request = move || push(&l2, "kapat"),
            properties = DialogProperties { dismiss_on_click_outside: false, ..DialogProperties::default() },
            content = || Box(Modifier.size(50.dp()).test_tag("içerik")),
        );
    }));
    tap(&rule, Offset::new(10.0, 10.0)); // outside its content: not dismissed, nor through
    rule.wait_for_idle();
    assert!(taken(&log).is_empty());
    rule.on_node_with_tag("içerik").assert_is_displayed();
    rule.on_node_with(is_dialog(), false).assert_exists();
    assert!(escape(&rule)); // back still does
    assert_eq!(taken(&log), ["kapat"]);
}

fn popups_nest_above_the_one_they_were_opened_from() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        Box(
            Modifier.size(50.dp()),
            content = || {
                Popup(
                    content = || {
                        Box(
                            Modifier.size(80.dp()).test_tag("ilk"),
                            content = || {
                                Popup(
                                    offset = IntOffset::new(10, 10),
                                    content = || Box(Modifier.size(20.dp()).test_tag("iç")),
                                );
                            },
                        );
                    },
                );
            },
        );
    }));
    let roots = rule.host().overlays.roots();
    assert_eq!(roots.len(), 2);
    // The inner one above (drawn after, hit first); its anchor the outer's content, its place from there.
    assert!(roots[1].anchor().is_some_and(|a| a.window_root().is_popup_root()));
    assert_eq!(bounds(&rule, "iç").top_left(), Offset::new(10.0, 10.0));
    rule.on_all_nodes(is_popup()).assert_count_equals(2);
}

/// A focusable popup (Compose's PopupLayout on Android: a touch-modal window whose outside touch it eats; Compose
/// for desktop: the focused scene layer, past which `processPress` sends nothing): a press outside it — any mouse
/// button (desktop's "any mouse buttons should be accepted") — dismisses it and reaches nothing under it, nor do
/// the rest of that press and its release; one with `dismiss_on_click_outside = false` stays, the press still
/// eaten. Its keys go to its content first: an Escape the content takes leaves it open, one it leaves unused goes
/// back, which dismisses it.
fn a_focusable_popup_eats_the_press_outside_and_closes_on_an_unused_escape() {
    let log = new_log();
    let open = mutable_state_of(true);
    let dismissible = mutable_state_of(true);
    let content_takes_escape = mutable_state_of(false);
    let (l, o, d, t) = (log.clone(), open.clone(), dismissible.clone(), content_takes_escape.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l, o, d, t) = (l.clone(), o.clone(), d.clone(), t.clone());
        Tappable(l.clone(), "alttaki", Modifier.fill_max_size(), move || {
            if o.get() {
                let (o2, l2, t2) = (o.clone(), l.clone(), t.clone());
                Popup(
                    offset = IntOffset::new(0, 200),
                    on_dismiss_request = move || {
                        push(&l2, "kapan");
                        o2.set(false);
                    },
                    properties = PopupProperties {
                        focusable: true,
                        dismiss_on_click_outside: d.get(),
                        ..PopupProperties::default()
                    },
                    content = move || {
                        let t3 = t2.clone();
                        Box(
                            Modifier
                                .size(50.dp())
                                .on_key_event(move |e| t3.get() && e.key == Key::Escape)
                                .focusable()
                                .test_tag("içerik"),
                            content = || {},
                        );
                    },
                );
            }
        });
    }));
    let press = |button: PointerButton| {
        let at = Offset::new(300.0, 50.0);
        rule.host().mouse_button(at, -1, button, true);
        rule.advance_frame();
        rule.host().pointer_move(Offset::new(310.0, 60.0), -1, 0);
        rule.host().mouse_button(Offset::new(310.0, 60.0), -1, button, false);
        rule.wait_for_idle();
    };
    press(PointerButton::Secondary);
    assert_eq!(taken(&log), ["kapan"]);
    open.set(true);
    rule.wait_for_idle();
    tap(&rule, Offset::new(300.0, 50.0));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["kapan"]);
    // Not dismissed by a press outside: it stays, and the press still goes nowhere.
    dismissible.set(false);
    open.set(true);
    rule.wait_for_idle();
    press(PointerButton::Primary);
    tap(&rule, Offset::new(300.0, 50.0));
    assert!(taken(&log).is_empty() && open.peek());
    // Escape: the content's first (the focus in it).
    content_takes_escape.set(true);
    rule.wait_for_idle();
    rule.on_node_with_tag("içerik").request_focus();
    rule.wait_for_idle();
    assert!(escape(&rule));
    rule.wait_for_idle();
    assert!(taken(&log).is_empty() && open.peek());
    content_takes_escape.set(false);
    rule.wait_for_idle();
    assert!(escape(&rule));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["kapan"]);
    assert!(!open.peek());
}

// ---------------------------------------------------------------------------------------------------------------
// The host

fn frame_times_fall_on_the_displays_beat() {
    use kompoz_ui::host::frame_time_on_beat;
    assert_eq!(frame_time_on_beat(None, 1000, 100), 1000); // the first: now
    assert_eq!(frame_time_on_beat(Some(1000), 1090, 100), 1100); // started a little early in its period
    assert_eq!(frame_time_on_beat(Some(1100), 1149, 100), 1100); // within half a period: the same frame time
    assert_eq!(frame_time_on_beat(Some(1100), 1240, 100), 1200); // late in its period
    assert_eq!(frame_time_on_beat(Some(1200), 1460, 100), 1500); // two refreshes missed: three periods on
    assert_eq!(frame_time_on_beat(Some(1500), 1300, 100), 1500); // (a clock behind it: never back)
    assert_eq!(frame_time_on_beat(Some(1500), 1600, 0), 1600); // no period known: now
}

fn run_on_ui_thread_from_background() {
    // Through the host's handle.
    let value = mutable_state_of(0);
    let v = value.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || Text(format!("v={}", v.get()))));
    let handle = rule.host().handle();
    let worker = std::thread::spawn(move || handle.post(move || value.set(42)));
    worker.join().unwrap();
    rule.wait_for_idle();
    rule.on_node_with_text("v=42").assert_exists();
}

// ---------------------------------------------------------------------------------------------------------------
// Android's windows against the desktop's (LocalWindowBehavior)

/// A key logged as it goes down (a content's key node that takes nothing).
fn key_name(e: &KeyEvent) -> &'static str {
    match e.key {
        Key::Escape => "esc",
        Key::Back => "geri",
        _ => "tuş",
    }
}

/// A focusable popup and its content's back handler and key node, following `behavior`; the window's own back
/// handler under it.
fn popup_back_rule(behavior: WindowBehavior, log: &Log, open: &MutableState<bool>) -> KompozTestRule {
    let (l, o) = (log.clone(), open.clone());
    KompozTestRule::new(kompozable_lambda!(move || {
        let (l, o) = (l.clone(), o.clone());
        KompozitionLocalProvider(&[LocalWindowBehavior.provides(behavior)], move || {
            let l1 = l.clone();
            BackHandler(true, move || push(&l1, "pencere"));
            if o.get() {
                let (o2, l2, l3) = (o.clone(), l.clone(), l.clone());
                Popup(
                    on_dismiss_request = move || {
                        push(&l2, "kapan");
                        o2.set(false);
                    },
                    properties = PopupProperties { focusable: true, ..PopupProperties::default() },
                    content = move || {
                        let (l3, l4) = (l3.clone(), l3.clone());
                        BackHandler(true, move || push(&l3, "içeride"));
                        Box(
                            Modifier
                                .size(50.dp())
                                .on_key_event(move |e| {
                                    if e.r#type == KeyEventType::KeyDown {
                                        push(&l4, key_name(e));
                                    }
                                    false
                                })
                                .focusable()
                                .test_tag("içerik"),
                            content = || {},
                        );
                    },
                );
            }
        });
    }))
}

/// AndroidPopup's PopupLayout against Compose for desktop's popup: on Android a focusable popup takes Back and
/// Escape before its content (`dispatchKeyEvent`: the press tracked, a repeat going on to the content, dismissed as
/// the key comes up) and the platform's back goes straight to its dismissal (its window's overlay callback), its
/// content's back handlers being the window's below (never reached while it is on top); on the desktop its content
/// sees them first, its back handlers before its dismissal.
fn android_popups_take_back_before_their_content() {
    let log = new_log();
    let open = mutable_state_of(true);
    let rule = popup_back_rule(WindowBehavior::Android, &log, &open);
    let focus = |rule: &KompozTestRule| {
        rule.on_node_with_tag("içerik").request_focus();
        rule.wait_for_idle();
    };
    focus(&rule);
    let host = rule.host();
    assert!(host.key_down(Key::Escape, KeyModifiers::None));
    assert!(!host.key_down(Key::Escape, KeyModifiers::None)); // a repeat: the content's, which leaves it
    assert!(open.peek());
    assert!(host.key_up(Key::Escape, KeyModifiers::None));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["esc", "kapan"]);
    open.set(true);
    rule.wait_for_idle();
    focus(&rule);
    assert!(host.key_down(Key::Back, KeyModifiers::None) && host.key_up(Key::Back, KeyModifiers::None));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["kapan"]);
    open.set(true);
    rule.wait_for_idle();
    host.back_started(BackEventCompat::default());
    assert!(host.back_invoked());
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["kapan"]);
    // Gone: back is the window's again.
    assert!(host.back_invoked());
    assert_eq!(taken(&log), ["pencere"]);

    // The desktop: the content first, its back handler before the popup's dismissal.
    let log = new_log();
    let open = mutable_state_of(true);
    let rule = popup_back_rule(WindowBehavior::Desktop, &log, &open);
    focus(&rule);
    assert!(escape(&rule));
    assert!(rule.host().back_invoked());
    rule.wait_for_idle();
    assert!(open.peek());
    assert_eq!(taken(&log), ["esc", "içeride", "içeride"]);
}

/// (stage 19) Following Android, each popup and dialog is a window with its own LocalWindowInfo: the topmost
/// focusable one is focused while the host's window is, the content under it isn't, a non-focusable popup never is;
/// on the desktop each reads its window's focus.
fn popups_and_dialogs_have_their_own_window_focus_on_android() {
    for behavior in [WindowBehavior::Android, WindowBehavior::Desktop] {
        let seen: Rc<RefCell<std::collections::BTreeMap<&'static str, bool>>> = Rc::default();
        let (menu, dialog) = (mutable_state_of(false), mutable_state_of(false));
        let (s, m, d) = (seen.clone(), menu.clone(), dialog.clone());
        let rule = KompozTestRule::new(kompozable_lambda!(move || {
            let (s, m, d) = (s.clone(), m.clone(), d.clone());
            KompozitionLocalProvider(&[LocalWindowBehavior.provides(behavior)], move || {
                let s0 = s.clone();
                s0.borrow_mut().insert("main", kompoz_ui::platform::LocalWindowInfo.current().is_window_focused());
                if m.get() {
                    let s1 = s.clone();
                    Popup(
                        content = move || {
                            s1.borrow_mut()
                                .insert("tooltip", kompoz_ui::platform::LocalWindowInfo.current().is_window_focused());
                        },
                    );
                }
                if d.get() {
                    let s2 = s.clone();
                    Dialog(
                        on_dismiss_request = || {},
                        content = move || {
                            s2.borrow_mut()
                                .insert("dialog", kompoz_ui::platform::LocalWindowInfo.current().is_window_focused());
                        },
                    );
                }
            });
        }));
        let now = |name| seen.borrow().get(name).copied();
        assert_eq!(now("main"), Some(true));
        menu.set(true);
        rule.wait_for_idle();
        let android = behavior == WindowBehavior::Android;
        assert_eq!((now("main"), now("tooltip")), (Some(true), Some(!android)), "{behavior:?}: a non-focusable popup");
        dialog.set(true);
        rule.wait_for_idle();
        assert_eq!((now("main"), now("dialog")), (Some(!android), Some(true)), "{behavior:?}: under a dialog");
        rule.host().set_window_focused(false);
        rule.wait_for_idle();
        assert_eq!((now("main"), now("dialog")), (Some(false), Some(false)), "{behavior:?}: the window unfocused");
        rule.host().set_window_focused(true);
        dialog.set(false);
        rule.wait_for_idle();
        assert_eq!(now("main"), Some(true), "{behavior:?}: the dialog gone");
    }
}

/// A dialog and its content's back handler and key node, following `behavior`.
fn dialog_back_rule(behavior: WindowBehavior, log: &Log, open: &MutableState<bool>) -> KompozTestRule {
    let (l, o) = (log.clone(), open.clone());
    KompozTestRule::new(kompozable_lambda!(move || {
        let (l, o) = (l.clone(), o.clone());
        KompozitionLocalProvider(&[LocalWindowBehavior.provides(behavior)], move || {
            if o.get() {
                let (o2, l2, l3) = (o.clone(), l.clone(), l.clone());
                Dialog(
                    on_dismiss_request = move || {
                        push(&l2, "kapan");
                        o2.set(false);
                    },
                    content = move || {
                        let (l3, l4) = (l3.clone(), l3.clone());
                        BackHandler(true, move || push(&l3, "içeride"));
                        Box(
                            Modifier
                                .size(50.dp())
                                .on_key_event(move |e| {
                                    if e.r#type == KeyEventType::KeyDown {
                                        push(&l4, key_name(e));
                                    }
                                    false
                                })
                                .focusable()
                                .test_tag("içerik"),
                            content = || {},
                        );
                    },
                );
            }
        });
    }))
}

/// AndroidDialog's DialogWrapper against Compose for desktop's dialog: on both an Escape goes to the content first;
/// one it leaves dismisses an Android dialog directly as it comes up (`onKeyUp`), its back handlers left out, while
/// on the desktop it goes back (its back handlers first). Back goes back on both (Android's `onBackPressed`: the
/// dialog's own dispatcher, its content's handlers first).
fn android_dialogs_close_on_an_unused_escape_without_their_back_handlers() {
    let log = new_log();
    let open = mutable_state_of(true);
    let rule = dialog_back_rule(WindowBehavior::Android, &log, &open);
    rule.on_node_with_tag("içerik").request_focus();
    rule.wait_for_idle();
    let host = rule.host();
    assert!(host.key_down(Key::Back, KeyModifiers::None));
    assert!(host.back_invoked());
    assert_eq!(taken(&log), ["geri", "içeride", "içeride"]);
    assert!(host.key_down(Key::Escape, KeyModifiers::None));
    assert!(open.peek());
    assert!(host.key_up(Key::Escape, KeyModifiers::None));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["esc", "kapan"]);

    let log = new_log();
    let open = mutable_state_of(true);
    let rule = dialog_back_rule(WindowBehavior::Desktop, &log, &open);
    rule.on_node_with_tag("içerik").request_focus();
    rule.wait_for_idle();
    assert!(escape(&rule));
    rule.wait_for_idle();
    assert!(open.peek());
    assert_eq!(taken(&log), ["esc", "içeride"]);
}

/// A focusable popup that isn't touch modal (Android's FLAG_NOT_TOUCH_MODAL, what material3's exposed menu sets on
/// Android with no accessibility service on): it takes the keys, but a press outside it — dismissing it, as
/// PopupLayout's `onTouchEvent` hears the outside touch — reaches what is under it, its release too.
fn a_focusable_popup_not_touch_modal_lets_the_press_outside_through() {
    let log = new_log();
    let open = mutable_state_of(true);
    let (l, o) = (log.clone(), open.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l, o) = (l.clone(), o.clone());
        Tappable(l.clone(), "alttaki", Modifier.fill_max_size(), move || {
            if o.get() {
                let (o2, l2) = (o.clone(), l.clone());
                Popup(
                    offset = IntOffset::new(0, 200),
                    on_dismiss_request = move || {
                        push(&l2, "kapan");
                        o2.set(false);
                    },
                    properties = PopupProperties { focusable: true, touch_modal: false, ..PopupProperties::default() },
                    content = || Box(Modifier.size(50.dp()).focusable().test_tag("içerik"), content = || {}),
                );
            }
        });
    }));
    rule.on_node_with_tag("içerik").request_focus();
    rule.wait_for_idle();
    assert!(rule.host().focused_node().is_some(), "the popup takes the keys");
    tap(&rule, Offset::new(300.0, 50.0));
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["kapan", "alttaki"]);
}

/// A press inside a non-focusable popup above a focusable one is the upper popup's: the focusable one below, though
/// the press is outside it, hears nothing (Compose for desktop's `processPress` stops at the first layer that
/// contains the press; Android sends ACTION_OUTSIDE only to the windows above the one touched). A press outside
/// both tells both, from the top: the non-focusable one is dismissed and lets it on, the focusable one is
/// dismissed and eats it.
fn a_press_in_a_popup_above_a_focusable_one_is_the_upper_ones() {
    let log = new_log();
    let open = mutable_state_of(true);
    let (l, o) = (log.clone(), open.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l, o) = (l.clone(), o.clone());
        Tappable(l.clone(), "alttaki", Modifier.fill_max_size(), move || {
            if o.get() {
                let (o2, l2, l3) = (o.clone(), l.clone(), l.clone());
                Popup(
                    offset = IntOffset::new(0, 200),
                    on_dismiss_request = move || {
                        push(&l2, "menü kapan");
                        o2.set(false);
                    },
                    properties = PopupProperties { focusable: true, ..PopupProperties::default() },
                    content = move || {
                        let l3 = l3.clone();
                        Box(
                            Modifier.size(50.dp()).test_tag("menü"),
                            content = move || {
                                let (l4, l5) = (l3.clone(), l3.clone());
                                Popup(
                                    offset = IntOffset::new(200, 0),
                                    on_dismiss_request = move || push(&l4, "ipucu kapan"),
                                    content = move || {
                                        Tappable(l5.clone(), "ipucu", Modifier.size(40.dp()).test_tag("ipucu"), || {})
                                    },
                                );
                            },
                        );
                    },
                );
            }
        });
    }));
    rule.wait_for_idle();
    let upper = bounds(&rule, "ipucu");
    assert!(!bounds(&rule, "menü").contains(upper.center()), "{upper:?}");
    tap(&rule, upper.center());
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["ipucu"]);
    rule.on_node_with_tag("menü").assert_exists();
    let below = Offset::new(upper.right + 100.0, upper.bottom + 100.0);
    tap(&rule, below);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["ipucu kapan", "menü kapan"]);
    assert!(!open.get());
}

/// What a press logs (`name` and the pointers down, if one of them just went down on it), and the mouse coming over
/// it (`name` entered).
fn pressed_and_entered(log: Log, name: &'static str) -> Modifier {
    let l = log.clone();
    Modifier
        .on_pointer_event(PointerEventType::Press, move |_: &AwaitPointerEventScope, e: &PointerEvent| {
            if e.changes.iter().any(|c| c.pressed && !c.previous_pressed) {
                push(&l, format!("{name} {}", e.changes.iter().filter(|c| c.pressed).count()))
            }
        })
        .on_pointer_event(PointerEventType::Enter, move |_: &AwaitPointerEventScope, _: &PointerEvent| {
            push(&log, format!("{name} entered"))
        })
}

/// A non-focusable popup that a press outside doesn't dismiss, over a window-sized node, following `behavior`;
/// `focusable` makes it a focusable one.
fn joining_rule(behavior: WindowBehavior, focusable: bool, log: &Log) -> KompozTestRule {
    let l = log.clone();
    KompozTestRule::new(kompozable_lambda!(move || {
        let l = l.clone();
        KompozitionLocalProvider(&[LocalWindowBehavior.provides(behavior)], move || {
            let l = l.clone();
            Box(
                modifier = Modifier.fill_max_size().then(pressed_and_entered(l.clone(), "alttaki")),
                content = move || {
                    let l = l.clone();
                    Popup(
                        offset = IntOffset::new(0, 200),
                        on_dismiss_request = {
                            let l = l.clone();
                            move || push(&l, "kapan")
                        },
                        properties = PopupProperties {
                            focusable,
                            dismiss_on_click_outside: false,
                            ..PopupProperties::default()
                        },
                        content = move || {
                            Box(modifier = Modifier.size(50.dp()).then(pressed_and_entered(l.clone(), "popup")))
                        },
                    );
                },
            );
        });
    }))
}

/// A press outside a non-focusable popup that isn't dismissed by one goes on below, the popup staying. Fingers
/// joining a gesture go, on the desktop, to the window it began in (Compose for desktop's `gestureOwner`: one scene
/// layer has the whole gesture), the popup above or not; following Android, each to the window under it (split
/// touch). The mouse over what is under a focusable popup hovers nothing there (Compose for desktop's
/// `isInteractive`); under a non-focusable one it does.
fn fingers_joining_a_gesture_and_hovers_under_popups() {
    let (on_main, on_popup) = (Offset::new(300.0, 50.0), Offset::new(20.0, 220.0));
    for behavior in [WindowBehavior::Desktop, WindowBehavior::Android] {
        let log = new_log();
        let rule = joining_rule(behavior, false, &log);
        rule.wait_for_idle();
        // On what is below, a finger on the popup joining: the main window's on the desktop, the popup's on Android.
        rule.host().pointer_down(on_main, -1, 1, PointerType::Touch);
        rule.host().pointer_down(on_popup, -1, 2, PointerType::Touch);
        rule.host().pointer_up(on_popup, -1, 2);
        rule.host().pointer_up(on_main, -1, 1);
        rule.wait_for_idle();
        let joined = if behavior == WindowBehavior::Desktop { "alttaki 2" } else { "popup 1" };
        assert_eq!(taken(&log), ["alttaki 1", joined], "{behavior:?}");
        // Begun on the popup, a finger on what is below joining: the popup's on the desktop (outside its content:
        // it hits nothing there), the window's below on Android.
        rule.host().pointer_down(on_popup, -1, 3, PointerType::Touch);
        rule.host().pointer_down(on_main, -1, 4, PointerType::Touch);
        rule.host().pointer_up(on_main, -1, 4);
        rule.host().pointer_up(on_popup, -1, 3);
        rule.wait_for_idle();
        let joined: &[&str] = if behavior == WindowBehavior::Desktop { &[] } else { &["alttaki 1"] };
        assert_eq!(taken(&log), [&["popup 1"], joined].concat(), "{behavior:?}");
        // The mouse over what is under it: hovered.
        rule.host().pointer_move(on_main, -1, 0);
        rule.wait_for_idle();
        assert_eq!(taken(&log), ["alttaki entered"], "{behavior:?}");
    }
    // Under a focusable popup (touch modal): the mouse hovers nothing, its press goes nowhere (and doesn't dismiss
    // it: it says so).
    let log = new_log();
    let rule = joining_rule(WindowBehavior::Desktop, true, &log);
    rule.wait_for_idle();
    rule.host().pointer_move(on_main, -1, 0);
    rule.host().pointer_move(on_popup, -1, 0);
    tap(&rule, on_main);
    rule.wait_for_idle();
    assert_eq!(taken(&log), ["popup entered"]);
}

// (This file's own harness has no `#[should_panic]`: the panic is caught and its message checked.)
fn a_window_cant_be_both_a_popup_and_a_layer() {
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _rule = KompozTestRule::new(kompozable_lambda!(|| {
            Window(
                on_close_request = || {},
                popup = Some(WindowPopup::default()),
                layer = Some(WindowLayer()),
                content = |_: &FrameWindowScope| {},
            );
        }));
    }))
    .expect_err("a popup and a layer together panic");
    let message =
        panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
    assert_eq!(message.as_deref(), Some("kompoz: a Window can't be both a popup and a layer"));
}

// The control for the panic: a popup alone and a layer alone compose, neither panics. (That each opens as the role it
// asks, a popup with no layer and a layer with no popup, is the platform's: kompoz-platform's tests/app_core.rs,
// `a_popup_alone_and_a_layer_alone_open_as_they_ask`.)
fn a_popup_alone_and_a_layer_alone_are_each_taken() {
    let composed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _popup = KompozTestRule::new(kompozable_lambda!(|| {
            Window(on_close_request = || {}, popup = Some(WindowPopup::default()), content = |_: &FrameWindowScope| {});
        }));
        let _layer = KompozTestRule::new(kompozable_lambda!(|| {
            Window(on_close_request = || {}, layer = Some(WindowLayer()), content = |_: &FrameWindowScope| {});
        }));
    }));
    assert!(composed.is_ok(), "a popup alone, and a layer alone, compose without a panic");
}

tests!(
    fingers_joining_a_gesture_and_hovers_under_popups,
    a_press_in_a_popup_above_a_focusable_one_is_the_upper_ones,
    dialog_draws_on_top_takes_input_and_dismisses,
    dropdown_menu_opens_below_its_anchor_and_closes_outside,
    back_handlers_most_recent_enabled_wins,
    predictive_back_handler_follows_the_gesture,
    back_gestures_wait_for_popups,
    back_stops_at_a_dialog_that_cannot_be_dismissed,
    a_dialog_without_the_platform_width_gives_its_content_the_window,
    popups_come_and_go_with_their_anchors,
    back_handlers_in_a_popup_come_before_it_closes,
    popups_are_placed_by_their_providers_and_follow_their_anchors,
    input_outside_a_non_focusable_popup_passes_through_and_dismisses_it,
    a_touch_just_outside_a_small_popup_goes_to_the_window_under_it,
    a_focusable_popup_scopes_the_focus_keys_and_accessibility,
    a_focusable_popup_eats_the_press_outside_and_closes_on_an_unused_escape,
    a_dialog_dismissed_only_as_it_says,
    popups_nest_above_the_one_they_were_opened_from,
    android_popups_take_back_before_their_content,
    popups_and_dialogs_have_their_own_window_focus_on_android,
    android_dialogs_close_on_an_unused_escape_without_their_back_handlers,
    a_focusable_popup_not_touch_modal_lets_the_press_outside_through,
    frame_times_fall_on_the_displays_beat,
    run_on_ui_thread_from_background,
    a_window_cant_be_both_a_popup_and_a_layer,
    a_popup_alone_and_a_layer_alone_are_each_taken,
);
