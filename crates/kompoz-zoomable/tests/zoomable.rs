//! telephoto's Modifier.zoomable: the C++ Kompoz's tests by name (kompoz_tests.cpp).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::focus::FocusRequester;
use kompoz_ui::input::{Key, KeyModifiers, PointerType};
use kompoz_ui::platform::{HapticFeedbackType, PlatformCallbacks};
use kompoz_ui::*;
use kompoz_zoomable::*;
use std::cell::RefCell;
use std::rc::Rc;

tests!(zoomable_zooms_pans_and_keeps_the_content_in_bounds, zoomable_content_location_and_saved_state);

fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

fn lerp_offset(a: Offset, b: Offset, t: f32) -> Offset {
    Offset::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn down(rule: &KompozTestRule, p: Offset, id: i64) {
    rule.host().pointer_down(p, -1, id, PointerType::Touch);
}

/// C++'s `pinch`: fingers 1 and 2 from their start to their end in `steps` frames, not lifted.
fn pinch(rule: &KompozTestRule, a0: Offset, a1: Offset, b0: Offset, b1: Offset, steps: i32) {
    down(rule, a0, 1);
    down(rule, b0, 2);
    for i in 1..=steps {
        rule.advance_frame();
        let t = i as f32 / steps as f32;
        rule.host().pointer_move(lerp_offset(a0, a1, t), -1, 1);
        rule.host().pointer_move(lerp_offset(b0, b1, t), -1, 2);
    }
}

/// Two fingers from a0, b0 to a1, b1, held still a moment before they are lifted (no fling).
fn pinch_and_hold(rule: &KompozTestRule, a0: Offset, a1: Offset, b0: Offset, b1: Offset) {
    pinch(rule, a0, a1, b0, b1, 10);
    rule.advance_time_by(200);
    rule.host().pointer_up(a1, -1, 1);
    rule.host().pointer_up(b1, -1, 2);
    rule.wait_for_idle();
}

fn tap_at(rule: &KompozTestRule, p: Offset) {
    down(rule, p, 0);
    rule.advance_frame();
    rule.host().pointer_up(p, -1, 0);
    rule.advance_frame();
}

/// C++'s `slowDrag`: a finger drag in 10 moves that holds still before lifting.
fn slow_drag(rule: &KompozTestRule, from: Offset, to: Offset) {
    down(rule, from, 0);
    for i in 1..=10 {
        rule.advance_frame();
        rule.host().pointer_move(lerp_offset(from, to, i as f32 / 10.0), -1, 0);
    }
    rule.main_clock().advance_time_by(200);
    rule.host().pointer_up(to, -1, 0);
    rule.advance_frame();
}

struct Haptics(Rc<RefCell<Vec<HapticFeedbackType>>>);

impl PlatformCallbacks for Haptics {
    fn haptic_feedback(&self, kind: HapticFeedbackType) {
        self.0.borrow_mut().push(kind);
    }
}

fn zoomable_zooms_pans_and_keeps_the_content_in_bounds() {
    let scroll: Rc<RefCell<Option<ScrollState>>> = Rc::new(RefCell::new(None));
    let state: Rc<RefCell<Option<ZoomableState>>> = Rc::new(RefCell::new(None));
    let scope: Rc<RefCell<Option<CoroutineScope>>> = Rc::new(RefCell::new(None));
    let clicks = Rc::new(RefCell::new(Vec::<Offset>::new()));
    let long_clicks = Rc::new(RefCell::new(0));
    let haptics = Rc::new(RefCell::new(Vec::new()));
    let focus = FocusRequester::new();
    let (sc, st, sp, cl, lc, f) =
        (scroll.clone(), state.clone(), scope.clone(), clicks.clone(), long_clicks.clone(), focus.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let s = remember_zoomable_state(zoom_spec = named_args!(ZoomSpec(max_zoom_factor = 4.0)));
            *st.borrow_mut() = Some(s.clone());
            *sp.borrow_mut() = Some(remember_coroutine_scope());
            let scroll = remember_scroll_state();
            *sc.borrow_mut() = Some(scroll.clone());
            let (cl, lc, f) = (cl.clone(), lc.clone(), f.clone());
            Column(
                modifier = Modifier.fill_max_size().vertical_scroll(&scroll),
                content = move || {
                    let (cl, lc) = (cl.clone(), lc.clone());
                    Box(modifier = named_args!(Modifier.size(Dp(400.0)).focus_requester(&f).zoomable(
                        s.clone(),
                        on_click = Some(Rc::new(move |at: Offset| cl.borrow_mut().push(at)) as Rc<dyn Fn(Offset)>),
                        on_long_click = Some(Rc::new(move |_: Offset| *lc.borrow_mut() += 1) as Rc<dyn Fn(Offset)>),
                    )));
                    Box(modifier = Modifier.height(Dp(2000.0)));
                },
            );
        }),
        IntSize::new(400, 800),
    );
    rule.host().set_callbacks(Rc::new(Haptics(haptics.clone())));
    let h = rule.host();
    let state = state.borrow().clone().unwrap();
    let scroll = scroll.borrow().clone().unwrap();
    let t = || state.content_transformation();
    let reset = || {
        let s = state.clone();
        scope
            .borrow()
            .as_ref()
            .unwrap()
            .launch(async move { s.reset_zoom_with(std::sync::Arc::new(kompoz_animation::snap::<f32>())).await });
        rule.wait_for_idle();
    };
    assert!(t().is_specified() && near(t().scale.scale_x, 1.0, 0.001) && t().offset == Offset::Zero);
    assert_eq!(state.zoom_fraction(), Some(0.0));

    // Not zoomed in: a finger's drag is the page's.
    slow_drag(&rule, Offset::new(200.0, 300.0), Offset::new(200.0, 200.0));
    rule.wait_for_idle();
    assert!(scroll.value() > 80 && near(t().scale.scale_x, 1.0, 0.001), "{}", scroll.value());
    let s2 = scroll.clone();
    scope.borrow().as_ref().unwrap().launch(async move {
        s2.scroll_to(0).await;
    });
    rule.wait_for_idle();

    // Two fingers 100 dp apart to 200 around (200, 200): twice the size, that point where it was.
    pinch_and_hold(
        &rule,
        Offset::new(150.0, 200.0),
        Offset::new(100.0, 200.0),
        Offset::new(250.0, 200.0),
        Offset::new(300.0, 200.0),
    );
    assert!(
        near(t().scale.scale_x, 2.0, 0.02) && near(t().offset.x, -200.0, 3.0) && near(t().offset.y, -200.0, 3.0),
        "{:?}",
        t()
    );
    assert_eq!(scroll.value(), 0);
    assert!(near(state.zoom_fraction().unwrap(), 1.0 / 3.0, 0.01)); // (1 to 4)
    // Zoomed in, a finger pans (the slop's first px aside), as far as the content's edge.
    slow_drag(&rule, Offset::new(200.0, 200.0), Offset::new(300.0, 200.0));
    rule.wait_for_idle();
    assert!(t().offset.x > -110.0 && t().offset.x < -100.0 && scroll.value() == 0, "{:?}", t());
    slow_drag(&rule, Offset::new(100.0, 200.0), Offset::new(390.0, 200.0));
    rule.wait_for_idle();
    assert!(near(t().offset.x, 0.0, 0.01), "{:?}", t());
    reset();
    assert!(near(t().scale.scale_x, 1.0, 0.001) && near(t().offset.x, 0.0, 0.01));

    // Past the maximum it stretches (rubber banding), then springs back to it with a buzz.
    pinch(
        &rule,
        Offset::new(175.0, 200.0),
        Offset::new(0.0, 200.0),
        Offset::new(225.0, 200.0),
        Offset::new(400.0, 200.0),
        10,
    );
    let stretched = t().scale.scale_x;
    rule.advance_time_by(200);
    h.pointer_up(Offset::new(0.0, 200.0), -1, 1);
    h.pointer_up(Offset::new(400.0, 200.0), -1, 2);
    rule.wait_for_idle();
    assert!(stretched > 4.01 && stretched < 5.61 && near(t().scale.scale_x, 4.0, 0.01), "{stretched} {:?}", t());
    assert_eq!(haptics.borrow().last(), Some(&HapticFeedbackType::Reject));
    reset();

    // A double tap zooms in to the maximum around it, another one back out; neither is a click.
    tap_at(&rule, Offset::new(100.0, 100.0));
    rule.advance_time_by(100);
    tap_at(&rule, Offset::new(100.0, 100.0));
    rule.wait_for_idle();
    assert!(
        near(t().scale.scale_x, 4.0, 0.01) && near(t().offset.x, -300.0, 0.5) && near(t().offset.y, -300.0, 0.5),
        "{:?}",
        t()
    );
    rule.advance_time_by(500);
    tap_at(&rule, Offset::new(100.0, 100.0));
    rule.advance_time_by(100);
    tap_at(&rule, Offset::new(100.0, 100.0));
    rule.wait_for_idle();
    assert!(near(t().scale.scale_x, 1.0, 0.01) && clicks.borrow().is_empty(), "{:?}", t());
    // A tap is a click (once no second one comes), a long press a long click.
    rule.advance_time_by(500);
    tap_at(&rule, Offset::new(50.0, 60.0));
    rule.advance_time_by(400);
    assert!(
        clicks.borrow().len() == 1 && near(clicks.borrow()[0].x, 50.0, 0.01) && near(clicks.borrow()[0].y, 60.0, 0.01)
    );
    down(&rule, Offset::new(50.0, 60.0), 0);
    rule.advance_time_by(600);
    h.pointer_up(Offset::new(50.0, 60.0), -1, 0);
    rule.wait_for_idle();
    assert!(*long_clicks.borrow() == 1 && clicks.borrow().len() == 1);

    // A double tap held and dragged down zooms in (quick zoom), no double tap's jump.
    rule.advance_time_by(500);
    tap_at(&rule, Offset::new(200.0, 200.0));
    rule.advance_time_by(100);
    down(&rule, Offset::new(200.0, 200.0), 0);
    for i in 1..=20 {
        rule.advance_frame();
        h.pointer_move(Offset::new(200.0, 200.0 + 5.0 * i as f32), -1, 0);
    }
    h.pointer_up(Offset::new(200.0, 300.0), -1, 0);
    rule.wait_for_idle();
    assert!(t().scale.scale_x > 1.3 && t().scale.scale_x < 1.6 && scroll.value() == 0, "{:?}", t());
    reset();

    // The keyboard, while it has the focus: Ctrl and = zooms in by a fifth, Ctrl and - out (not below the minimum),
    // an arrow pans 50 px (within the bounds).
    focus.request_focus();
    rule.wait_for_idle();
    assert!(h.key_down(Key::Equals, KeyModifiers::Ctrl));
    rule.wait_for_idle();
    assert!(near(t().scale.scale_x, 1.2, 0.001) && near(t().offset.x, -40.0, 0.01), "{:?}", t());
    assert!(h.key_down(Key::DirectionRight, KeyModifiers::None));
    rule.wait_for_idle();
    assert!(near(t().offset.x, -80.0, 0.01), "{:?}", t()); // (-90 asked: 80 is as far as it goes)
    assert!(h.key_down(Key::Minus, KeyModifiers::Ctrl));
    rule.wait_for_idle();
    assert!(near(t().scale.scale_x, 1.0, 0.001));
    assert!(!h.key_down(Key::Minus, KeyModifiers::None)); // (without Ctrl: not its)
    // The mouse: Alt and the wheel zoom in around the pointer (a notch up, Compose's negative scroll), a touchpad's
    // pinch (Ctrl and the wheel) too, as transformable here.
    h.set_keyboard_modifiers(KeyModifiers::Alt);
    h.scroll(Offset::new(200.0, 200.0), Offset::new(0.0, -1.0));
    h.set_keyboard_modifiers(KeyModifiers::None);
    rule.wait_for_idle();
    assert!(near(t().scale.scale_x, 1.1, 0.001) && scroll.value() == 0, "{:?}", t());
    assert!(h.zoom(Offset::new(200.0, 200.0), 1.5, 0.0));
    rule.wait_for_idle();
    assert!(near(t().scale.scale_x, 1.65, 0.001), "{:?}", t());
}

fn zoomable_content_location_and_saved_state() {
    // An image 200 x 100 (Inside, centered) in 400 x 400, fit to it: twice its size, in the middle.
    let state: Rc<RefCell<Option<ZoomableState>>> = Rc::new(RefCell::new(None));
    let shown = mutable_state_of(true);
    let height = mutable_state_of(400.0f32);
    let location = mutable_confined_state_of(named_args!(
        ZoomableContentLocation.scaled_inside_and_center_aligned(Some(Size::new(200.0, 100.0)))
    ));
    let app = || {
        let (st, sh, he, lo) = (state.clone(), shown.clone(), height.clone(), location.clone());
        kompozable_lambda!(move || {
            if !sh.get() {
                return;
            }
            let s = remember_zoomable_state(zoom_spec = named_args!(ZoomSpec(max_zoom_factor = 4.0)));
            *st.borrow_mut() = Some(s.clone());
            s.set_content_location(lo.get());
            Box(modifier = named_args!(Modifier.width(Dp(400.0)).height(Dp(he.get())).zoomable(s.clone())));
        })
    };
    let rule = KompozTestRule::with_viewport(app(), IntSize::new(400, 800));
    let st = || state.borrow().clone().unwrap();
    let t = st().content_transformation();
    assert!(
        t.is_specified()
            && near(t.scale.scale_x, 2.0, 0.001)
            && near(t.offset.x, -200.0, 0.01)
            && near(t.offset.y, -200.0, 0.01),
        "{t:?}"
    );
    assert!(near(t.initial_scale.scale_x, 2.0, 0.001) && near(t.user_zoom, 1.0, 0.001));
    // Not known yet: hidden (scale 0) and no zoom fraction.
    location.set(ZoomableContentLocation::Unspecified);
    rule.wait_for_idle();
    assert!(!st().content_transformation().is_specified() && st().zoom_fraction().is_none());
    location.set(ZoomableContentLocation::SameAsLayoutBounds);
    rule.wait_for_idle();
    // Zoomed in twice around the middle, then saved.
    pinch_and_hold(
        &rule,
        Offset::new(150.0, 200.0),
        Offset::new(100.0, 200.0),
        Offset::new(250.0, 200.0),
        Offset::new(300.0, 200.0),
    );
    let t = st().content_transformation();
    assert!(near(t.scale.scale_x, 2.0, 0.02) && near(t.offset.x, -200.0, 3.0), "{t:?}");
    let bytes = rule.host().save_state();
    let (scale, offset) = (t.scale.scale_x, t.offset);
    shown.set(false);
    rule.wait_for_idle();
    // Restored in the same viewport: as it was.
    {
        let again = KompozTestRule::with_viewport(app(), IntSize::new(400, 800));
        again.host().restore_state(&bytes);
        shown.set(true);
        again.wait_for_idle();
        let r = st().content_transformation();
        assert!(
            near(r.scale.scale_x, scale, 0.001) && near(r.offset.x, offset.x, 0.01) && near(r.offset.y, offset.y, 0.01),
            "{r:?}"
        );
    }
    // In a shorter one: the same zoom, the point that was in the middle in the middle again.
    shown.set(false);
    height.set(300.0);
    let shorter = KompozTestRule::with_viewport(app(), IntSize::new(400, 800));
    shorter.host().restore_state(&bytes);
    shown.set(true);
    shorter.wait_for_idle();
    let r = st().content_transformation();
    let anchor_y = (200.0 - offset.y) / scale; // (the content's point that was at the middle)
    assert!(
        near(r.scale.scale_y, scale, 0.001)
            && near(r.offset.y, 150.0 - anchor_y * scale, 0.05)
            && near(r.offset.x, offset.x, 0.01),
        "{r:?}"
    );
}
