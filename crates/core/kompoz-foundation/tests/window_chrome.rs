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
use kompoz_ui::semantics::Role;
use kompoz_ui::window::{
    FrameWindowScope, KompozWindow, LocalWindowFrame, WindowAction, WindowFrameInfo, WindowHitArea, WindowPlacement,
    WindowProperties, WindowRequest, WindowState,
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

// ---- (stage 20) A window's own title bar (`WindowTitleBar`) ----

/// A window's own frame as the app core has it: drawn, floating, both buttons the window manager's.
fn own_frame() -> WindowFrameInfo {
    let frame = WindowFrameInfo::new();
    frame.update(true, WindowPlacement::Floating, (true, true));
    frame
}

/// A window 400 by 300 whose content places the own frame's bar (`slot` in its middle) at its top.
fn own_bar(frame: WindowFrameInfo, shown: MutableState<bool>, slot: Option<Rc<dyn Fn()>>) -> KompozTestRule {
    KompozTestRule::new(kompozable_lambda!(move || {
        if !shown.get() {
            return;
        }
        let slot = slot.clone();
        KompozitionLocalProvider(&[LocalWindowFrame.provides(frame.clone())], move || {
            let slot = slot.clone();
            Box(
                modifier = Modifier.size_wh(Dp(400.0), Dp(300.0)),
                content = move || WindowTitleBar(modifier = Modifier.test_tag("bar"), content = slot.clone()),
            );
        });
    }))
}

fn the_own_title_bar_lays_its_buttons_out_at_its_end() {
    let shown = mutable_state_of(false);
    let frame = own_frame();
    let rule = own_bar(frame.clone(), shown.clone(), None);
    let p = platform(&rule, &shown);
    // 40 dp across the window, no name; counted as the content's own (KompozR's not drawn above it), its content
    // color the window's edge's (unspecified here).
    assert_eq!(rule.on_node_with_tag("bar").get_bounds_in_root(), Rect::new(0.0, 0.0, 400.0, 40.0));
    rule.on_node_with_text("Tını").assert_does_not_exist();
    assert!(frame.is_title_bar_placed_by_content());
    assert_eq!(frame.title_bar_content_color(), Color::Unspecified);
    // Minimize, Maximize, Close: 36 by 28, 4 apart, 6 from the end, centered in the bar; Windows told what each is.
    assert_eq!(
        p.areas(),
        [
            (WindowHitArea::Button(WindowButton::Minimize), Rect::new(278.0, 6.0, 314.0, 34.0)),
            (WindowHitArea::Button(WindowButton::Maximize), Rect::new(318.0, 6.0, 354.0, 34.0)),
            (WindowHitArea::Button(WindowButton::Close), Rect::new(358.0, 6.0, 394.0, 34.0)),
        ]
    );
    // To screen readers buttons with their names, none of them taking the keyboard's focus.
    for name in ["Minimize", "Maximize", "Close"] {
        rule.on_node_with_content_description(name).assert_exists();
    }
    for tag in ["windowTitleBar.minimize", "windowTitleBar.maximize", "windowTitleBar.close"] {
        let button = rule.on_node_with_tag(tag);
        button.assert(has_role(Role::Button)).assert_has_click_action();
        button.request_focus();
        rule.wait_for_idle();
        rule.on_node_with_tag(tag).assert_is_not_focused();
    }
    // Gone: no longer the content's, nor told.
    shown.set(false);
    rule.wait_for_idle();
    assert!(!frame.is_title_bar_placed_by_content());
    assert!(p.areas().is_empty());
}

fn the_own_title_bar_moves_maximizes_and_closes_the_window() {
    let shown = mutable_state_of(false);
    let rule = own_bar(own_frame(), shown.clone(), None);
    let p = platform(&rule, &shown);
    let bar = || rule.on_node_with_tag("bar");
    // Its buttons: what each asks of the window (Close the window's `on_close_request`, through the platform).
    for (tag, action) in [
        ("windowTitleBar.close", WindowAction::Close),
        ("windowTitleBar.maximize", WindowAction::ToggleMaximize),
        ("windowTitleBar.minimize", WindowAction::Minimize),
    ] {
        rule.on_node_with_tag(tag).perform_click();
        rule.main_clock().advance_time_by(500);
        rule.wait_for_idle();
        let asked: Vec<WindowAction> = p.taken().into_iter().map(|(a, _)| a).collect();
        assert_eq!(asked, [action], "{tag}");
    }
    // Its empty part: double-clicked, the title bar's double click there; the secondary button, the menu.
    bar().perform_mouse_input(|m| m.double_click_with(Offset::new(200.0, 20.0), PointerButton::Primary));
    rule.wait_for_idle();
    assert_eq!(p.taken(), [(WindowAction::CaptionDoubleClick, Offset::new(200.0, 20.0))]);
    rule.main_clock().advance_time_by(500);
    bar().perform_mouse_input(|m| m.click_with(Offset::new(150.0, 15.0), PointerButton::Secondary));
    rule.wait_for_idle();
    assert_eq!(p.taken(), [(WindowAction::Menu, Offset::new(150.0, 15.0))]);
    rule.main_clock().advance_time_by(500);
    // Dragged: moved.
    bar().perform_mouse_input(|m| {
        m.move_to(Offset::new(100.0, 20.0));
        m.press_button(PointerButton::Primary);
        m.move_to(Offset::new(160.0, 20.0));
        m.release_button(PointerButton::Primary);
    });
    rule.wait_for_idle();
    let moved = p.taken();
    assert!(matches!(moved.as_slice(), [(WindowAction::Move, _)]), "{moved:?}");
}

fn the_own_title_bar_follows_the_window() {
    let shown = mutable_state_of(false);
    let frame = own_frame();
    let rule = own_bar(frame.clone(), shown.clone(), None);
    let p = platform(&rule, &shown);
    let buttons = |p: &WindowPlatform| p.areas().into_iter().map(|(a, _)| a).collect::<Vec<_>>();
    // No Minimize where the window manager has none (xdg_toplevel.wm_capabilities), nor Maximize.
    frame.update(true, WindowPlacement::Floating, (false, true));
    rule.wait_for_idle();
    rule.on_node_with_tag("windowTitleBar.minimize").assert_does_not_exist();
    assert_eq!(
        buttons(&p),
        [WindowHitArea::Button(WindowButton::Maximize), WindowHitArea::Button(WindowButton::Close)]
    );
    frame.update(true, WindowPlacement::Floating, (false, false));
    rule.wait_for_idle();
    assert_eq!(buttons(&p), [WindowHitArea::Button(WindowButton::Close)]);
    // Maximized: Maximize restores.
    frame.update(true, WindowPlacement::Maximized, (true, true));
    rule.wait_for_idle();
    rule.on_node_with_content_description("Restore").assert_exists();
    rule.on_node_with_content_description("Maximize").assert_does_not_exist();
    // Full screen: no bar; the frame not drawn: none either.
    frame.update(true, WindowPlacement::Fullscreen, (true, true));
    rule.wait_for_idle();
    rule.on_node_with_tag("bar").assert_does_not_exist();
    assert!(p.areas().is_empty());
    frame.update(false, WindowPlacement::Floating, (true, true));
    rule.wait_for_idle();
    rule.on_node_with_tag("bar").assert_does_not_exist();
    frame.update(true, WindowPlacement::Floating, (true, true));
    rule.wait_for_idle();
    rule.on_node_with_tag("bar").assert_exists();
}

/// The bar is the window's glass, a faint shade over it (the theme's, or the app's `tint`), no divider; its content
/// color is told to the frame (the window's edge drawn in a light tint of it), and taken back as it goes.
fn the_own_title_bar_is_a_shade_of_the_glass() {
    let frame = own_frame();
    let tint = mutable_state_of(Color::Unspecified);
    let (f, t) = (frame.clone(), tint.clone());
    let text = Color::from_argb(0xFF1D1B20);
    let shown = mutable_state_of(true);
    let s = shown.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if !s.get() {
            return;
        }
        let tint = t.get();
        KompozitionLocalProvider(&[LocalWindowFrame.provides(f.clone())], move || {
            Box(
                modifier = Modifier.size_wh(Dp(100.0), Dp(60.0)).background(Color::White),
                content = move || {
                    WindowTitleBar(modifier = Modifier.test_tag("bar"), content_color = text, tint = tint);
                },
            );
        });
    }));
    rule.wait_for_idle();
    assert_eq!(frame.title_bar_content_color(), text);
    // (over the glass: black at 4% across the bar, nothing else filled in it; no line drawn at its bottom)
    let filled = |rule: &KompozTestRule| {
        let mut canvas = RecordingCanvas::new();
        rule.host().draw(&mut canvas);
        let found: Vec<(Rect, Color)> = canvas
            .rects
            .iter()
            .zip(&canvas.rect_colors)
            .map(|(r, c)| (*r, *c))
            .filter(|(r, c)| *c != Color::White && c.alpha() > 0.0 && r.height() > 0.0 && r.top < 41.0)
            .collect();
        assert!(canvas.strokes.is_empty(), "{:?}", canvas.strokes);
        found
    };
    assert_eq!(filled(&rule), [(Rect::new(0.0, 0.0, 100.0, 40.0), WindowTitleBarDefaults::LightTint)]);
    tint.set(Color::from_argb(0x80FF0000));
    rule.wait_for_idle();
    assert_eq!(filled(&rule), [(Rect::new(0.0, 0.0, 100.0, 40.0), Color::from_argb(0x80FF0000))]);
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(frame.title_bar_content_color(), Color::Unspecified);
}

fn the_own_title_bar_s_middle_is_the_app_s() {
    let shown = mutable_state_of(false);
    let clicks = Rc::new(RefCell::new(0));
    let tabs = clicks.clone();
    let slot: Rc<dyn Fn()> = Rc::new(move || {
        let tabs = tabs.clone();
        kompozable_block!({
            let tabs = tabs.clone();
            Row(content = move || {
                let tabs = tabs.clone();
                Box(modifier = Modifier
                    .size_wh(Dp(80.0), Dp(28.0))
                    .test_tag("tab")
                    .clickable(on_click = move || *tabs.borrow_mut() += 1));
                Spacer(modifier = Modifier.width(Dp(40.0)));
                Box(modifier = Modifier.size_wh(Dp(80.0), Dp(28.0)).test_tag("tab2"));
            });
        });
    });
    let rule = own_bar(own_frame(), shown.clone(), Some(slot));
    let p = platform(&rule, &shown);
    // The items from the bar's start (the app's own padding says where they start), centered in it.
    assert_eq!(rule.on_node_with_tag("tab").get_bounds_in_root(), Rect::new(0.0, 6.0, 80.0, 34.0));
    // An item's click its own; the gap between items still the bar's.
    rule.on_node_with_tag("tab").perform_click();
    rule.main_clock().advance_time_by(500);
    rule.wait_for_idle();
    assert_eq!(*clicks.borrow(), 1);
    assert!(p.taken().is_empty());
    rule.on_node_with_tag("bar")
        .perform_mouse_input(|m| m.double_click_with(Offset::new(110.0, 20.0), PointerButton::Primary));
    rule.wait_for_idle();
    assert_eq!(p.taken(), [(WindowAction::CaptionDoubleClick, Offset::new(110.0, 20.0))]);
}

tests!(
    the_draggable_area_is_a_title_bar,
    resize_handles_resize_from_their_edge,
    the_own_title_bar_lays_its_buttons_out_at_its_end,
    the_own_title_bar_moves_maximizes_and_closes_the_window,
    the_own_title_bar_follows_the_window,
    the_own_title_bar_s_middle_is_the_app_s,
    the_own_title_bar_is_a_shade_of_the_glass,
);
