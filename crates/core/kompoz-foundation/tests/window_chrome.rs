//! (stage 20) A window's own title bar and frame from the foundation: `WindowDraggableArea`'s gestures as a system
//! title bar's (a drag moves the window, a double click is the title bar's double click — what the desktop says it
//! does —, the secondary button's press opens the window manager's menu there), and KompozR's own
//! `Modifier.window_resize_handle` / `Modifier.window_caption_button` (where each is told to the platform, removed as
//! it leaves; a handle's press resizing the window from its edge). A fake platform records what it is asked.
//!
//! Numbers in px at density 1.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::input::PointerButton;
use kompoz_ui::platform::PlatformCallbacks;
use kompoz_ui::window::{
    FrameWindowScope, KompozWindow, WindowAction, WindowHitArea, WindowProperties, WindowRequest, WindowState,
};
use kompoz_ui::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// A platform recording the window actions it is asked and the chrome's parts as they are told.
#[derive(Default)]
struct WindowPlatform {
    actions: RefCell<Vec<(WindowAction, Offset)>>,
    areas: RefCell<BTreeMap<u64, (WindowHitArea, Rect)>>,
}

impl PlatformCallbacks for WindowPlatform {
    fn window_action(&self, action: WindowAction, at: Offset) {
        self.actions.borrow_mut().push((action, at));
    }
    fn set_window_hit_area(&self, owner: u64, area: Option<(WindowHitArea, Rect)>) {
        match area {
            Some(a) => self.areas.borrow_mut().insert(owner, a),
            None => self.areas.borrow_mut().remove(&owner),
        };
    }
}

impl WindowPlatform {
    fn taken(&self) -> Vec<(WindowAction, Offset)> {
        std::mem::take(&mut *self.actions.borrow_mut())
    }
    fn areas(&self) -> Vec<(WindowHitArea, Rect)> {
        let mut areas: Vec<_> = self.areas.borrow().values().copied().collect();
        areas.sort_by(|a, b| a.1.left.total_cmp(&b.1.left));
        areas
    }
}

/// The platform the rule's content is shown with (the content shown after it is set: `shown`, what it tells as
/// it is placed is the platform's).
fn platform(rule: &KompozTestRule, shown: &MutableState<bool>) -> Rc<WindowPlatform> {
    let p = Rc::new(WindowPlatform::default());
    rule.host().set_callbacks(p.clone());
    shown.set(true);
    rule.wait_for_idle();
    p
}

/// A window's scope whose request went (its moves the platform's, as an undecorated window's of a platform window).
fn scope_without_request() -> FrameWindowScope {
    let request = Rc::new(WindowRequest::new(
        WindowProperties::default(),
        WindowState::default(),
        Rc::new(|| {}),
        Rc::new(|_: &FrameWindowScope| {}),
        Default::default(),
    ));
    FrameWindowScope::new(KompozWindow::new(&request))
}

/// A title bar 400 by 40 at (0, 20): its draggable area, a button at its right end taking its own clicks.
fn title_bar(clicks: Rc<RefCell<u32>>, shown: MutableState<bool>) -> KompozTestRule {
    KompozTestRule::new(kompozable_lambda!(move || {
        if !shown.get() {
            return;
        }
        let scope = scope_without_request();
        let clicks = clicks.clone();
        Column(
            content = move || {
                Spacer(modifier = Modifier.size_wh(Dp(400.0), Dp(20.0)));
                let clicks = clicks.clone();
                scope.WindowDraggableArea(
                    modifier = Modifier.size_wh(Dp(400.0), Dp(40.0)).test_tag("bar"),
                    content = move || {
                        let clicks = clicks.clone();
                        Box(modifier = Modifier
                            .offset(Dp(360.0), Dp(0.0))
                            .size_wh(Dp(40.0), Dp(40.0))
                            .window_caption_button(WindowButton::Close)
                            .clickable(on_click = move || *clicks.borrow_mut() += 1));
                    },
                );
            },
        );
    }))
}

fn the_draggable_area_is_a_title_bar() {
    let clicks = Rc::new(RefCell::new(0));
    let shown = mutable_state_of(false);
    let rule = title_bar(clicks.clone(), shown.clone());
    let p = platform(&rule, &shown);
    let bar = || rule.on_node_with_tag("bar");
    // A double click (the mouse's, a finger's): the title bar's, at where it was in the window.
    bar().perform_mouse_input(|m| m.double_click_with(Offset::new(100.0, 10.0), PointerButton::Primary));
    rule.wait_for_idle();
    assert_eq!(p.taken(), [(WindowAction::CaptionDoubleClick, Offset::new(100.0, 30.0))]);
    rule.main_clock().advance_time_by(500);
    bar().perform_touch_input(|t| t.double_click_with(Offset::new(50.0, 20.0), 100));
    rule.wait_for_idle();
    assert_eq!(p.taken(), [(WindowAction::CaptionDoubleClick, Offset::new(50.0, 40.0))]);
    rule.main_clock().advance_time_by(500);
    // A click alone: nothing.
    bar().perform_mouse_input(|m| m.click_with(Offset::new(100.0, 10.0), PointerButton::Primary));
    rule.main_clock().advance_time_by(500);
    rule.wait_for_idle();
    assert!(p.taken().is_empty());
    // The secondary button's press: the window manager's menu there.
    bar().perform_mouse_input(|m| m.click_with(Offset::new(200.0, 15.0), PointerButton::Secondary));
    rule.wait_for_idle();
    assert_eq!(p.taken(), [(WindowAction::Menu, Offset::new(200.0, 35.0))]);
    rule.main_clock().advance_time_by(500);
    // A drag past the slop: moved (the request went: the platform's).
    bar().perform_mouse_input(|m| {
        m.move_to(Offset::new(100.0, 20.0));
        m.press_button(PointerButton::Primary);
        m.move_to(Offset::new(160.0, 20.0));
        m.release_button(PointerButton::Primary);
    });
    rule.wait_for_idle();
    let moved = p.taken();
    assert!(matches!(moved.as_slice(), [(WindowAction::Move, at)] if at.y == 40.0), "{moved:?}");
    // The button: its clicks its own, nothing of the window's; told to the platform as the title bar's close.
    bar().perform_mouse_input(|m| m.click_with(Offset::new(380.0, 20.0), PointerButton::Primary));
    rule.main_clock().advance_time_by(500);
    rule.wait_for_idle();
    assert_eq!(*clicks.borrow(), 1);
    assert!(p.taken().is_empty());
    assert_eq!(p.areas(), [(WindowHitArea::Button(WindowButton::Close), Rect::new(360.0, 20.0, 400.0, 60.0))]);
}

fn resize_handles_resize_from_their_edge() {
    let shown = mutable_state_of(false);
    let show = shown.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if show.get() {
            Box(
                modifier = Modifier.size_wh(Dp(300.0), Dp(200.0)),
                content = || {
                    Box(modifier = Modifier
                        .offset(Dp(280.0), Dp(180.0))
                        .size_wh(Dp(20.0), Dp(20.0))
                        .test_tag("grip")
                        .window_resize_handle(ResizeEdge::BottomRight));
                    Box(modifier =
                        Modifier.size_wh(Dp(8.0), Dp(200.0)).test_tag("left").window_resize_handle(ResizeEdge::Left));
                },
            );
        }
    }));
    let p = platform(&rule, &shown);
    assert_eq!(
        p.areas(),
        [
            (WindowHitArea::Resize(ResizeEdge::Left), Rect::new(0.0, 0.0, 8.0, 200.0)),
            (WindowHitArea::Resize(ResizeEdge::BottomRight), Rect::new(280.0, 180.0, 300.0, 200.0)),
        ]
    );
    // The primary button's press (a finger's): resized from that edge; the secondary button's: nothing.
    rule.on_node_with_tag("grip").perform_mouse_input(|m| {
        m.move_to(Offset::new(10.0, 10.0));
        m.press_button(PointerButton::Primary);
    });
    rule.wait_for_idle();
    assert_eq!(p.taken(), [(WindowAction::Resize(ResizeEdge::BottomRight), Offset::Zero)]);
    rule.on_node_with_tag("grip").perform_mouse_input(|m| m.release_button(PointerButton::Primary));
    rule.on_node_with_tag("left").perform_touch_input(|t| t.click_with(Offset::new(4.0, 100.0)));
    rule.wait_for_idle();
    assert_eq!(p.taken(), [(WindowAction::Resize(ResizeEdge::Left), Offset::Zero)]);
    rule.on_node_with_tag("left")
        .perform_mouse_input(|m| m.click_with(Offset::new(4.0, 100.0), PointerButton::Secondary));
    rule.wait_for_idle();
    assert!(p.taken().is_empty());
    // Gone: no longer told.
    shown.set(false);
    rule.wait_for_idle();
    assert!(p.areas().is_empty());
}

tests!(the_draggable_area_is_a_title_bar, resize_handles_resize_from_their_edge,);
