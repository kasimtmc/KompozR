//! The macOS platform's windows: each window's state as its view and delegate
//! keep it ([`WindowState`]: its sizes and scale, placement, focus, cursor, the field the input methods see, its
//! display link's beat, its menu bar, the drops coming in and its own drag going out, the events for its core), and
//! the handle each app core has on its window ([`MacWindow`], the `Platform`).
//!
//! Points are AppKit's (the view's, top down), dp as they are; px are the drawable's: points times the backing scale
//! (`KOMPOZ_SCALE` instead: the drawable that many px a point, the app's density with it — shots of a known size).

#![allow(unsafe_code)]

use super::accessibility::{self, Accessibility};
use super::app::{Shared, host_waker, wake_loop};
use super::clipboard::{self, Items};
use super::display_link::{DisplayLink, Tick};
use super::keyboard;
use super::layer;
use super::services;
use super::text_input::{Ime, NOT_FOUND};
use super::types;
use super::view::{KompozView, KompozWindow};
use super::{StepKind, now};
use crate::app::{Event, Metrics, MouseButton, Platform, TrayImage, TrayMenuItem, WindowAction, WindowSpec};
use crate::system::{log, preferred_language};
use crate::transfer::Payload;
use kompoz_gpu::device::{Backend, MetalSurface, SharedSize, Surface};
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_graphics::{IntRect, IntSize, Rect};
use kompoz_ui::KompozHost;
use kompoz_ui::MotionDurationScale;
use kompoz_ui::clipboard::ClipEntry;
use kompoz_ui::draganddrop::{DragAndDropTransferAction, PlatformDragAndDrop};
use kompoz_ui::input::KeyModifiers;
use kompoz_ui::media_query::{MediaInfo, PointerPrecision};
use kompoz_ui::platform::{ImeOptions, PlatformCallbacks, PointerIcon, TextEditState, ViewConfiguration};
use kompoz_ui::window::{WindowBackdrop, WindowId, WindowPlacement, WindowPopup};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, Message};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSDragOperation, NSDraggingInfo, NSDraggingItem, NSEvent, NSEventButtonMask,
    NSEventPhase, NSEventSubtype, NSFloatingWindowLevel, NSNormalWindowLevel, NSPointingDeviceType,
    NSPopUpMenuWindowLevel, NSScreen, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowButton, NSWindowCollectionBehavior, NSWindowOrderingMode,
    NSWindowSharingType, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// How long a window waits for its display link's tick before it draws anyway (a display that stopped ticking: a
/// virtual one, a link that lost its display).
const TICK_STALL_NS: i64 = 50_000_000;

/// A pen's pointer ids: its device's id above the mouse's and the fingers'.
const STYLUS_POINTER: i64 = 1 << 32;

#[cfg(feature = "picture-in-picture")]
/// (stage 19) A window in picture-in-picture: its style, frame, level, collection behaviour and zoom before.
#[derive(Clone, Debug)]
pub(super) struct MacPip {
    style: NSWindowStyleMask,
    frame: NSRect,
    level: isize,
    behavior: NSWindowCollectionBehavior,
    zoomed: bool,
}

/// What an event of the mouse's was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseKind {
    Down(MouseButton),
    Up(MouseButton),
    Move,
    /// Moved with a button held.
    Drag,
}

/// The input methods' output while a key is interpreted (`interpretKeyEvents:`), for the key's event to be told
/// with it in order: what they did, whether they composed, whether they passed the key on.
#[derive(Default)]
struct Interpreted {
    events: Vec<Event>,
    composed: bool,
    passed_on: bool,
}

/// A drag of the app's own out of the window, while AppKit runs it.
struct OwnDrag {
    payload: Rc<Payload>,
    /// (Kept: its provider serves the drop's target.)
    _items: Items,
}

/// A window's state: what the core reads through its handle, the events for its core.
pub struct WindowState {
    pub(super) id: WindowId,
    shared: Weak<Shared>,
    window: RefCell<Option<Retained<KompozWindow>>>,
    view: RefCell<Option<Retained<KompozView>>>,
    events: RefCell<VecDeque<Event>>,
    /// The drawable's size, px (kept as it was while minimized).
    size: SharedSize,
    /// The view's size, points.
    points: Cell<(f64, f64)>,
    /// px per point: the backing scale, or `KOMPOZ_SCALE`.
    px_per_point: Cell<f64>,
    scale_option: Option<f64>,
    refresh_rate: Cell<f32>,
    placement: Cell<WindowPlacement>,
    minimized: Cell<bool>,
    key: Cell<bool>,
    cursor: Cell<PointerIcon>,
    pointer_inside: Cell<bool>,
    /// The window a tray icon's panel (`WindowSpec::popup`): placed at its anchor, the key window on hover if it says.
    popup: Cell<Option<WindowPopup>>,
    /// The window a layer window (`WindowSpec::layer`): placed on the primary screen's visible part by its anchor.
    layer: Cell<Option<crate::app::LayerSpec>>,
    /// The pointer's last place (a drop's leaving is told there).
    last_point: Cell<(f32, f32)>,
    /// The mouse's buttons pressed on the view: what a release another tracking loop took (a menu's, a modal
    /// session's) leaves held, called off once AppKit shows they are up.
    held: Cell<crate::app::HeldButtons>,
    ime: RefCell<Ime>,
    interpreted: RefCell<Option<Interpreted>>,
    tick: Arc<Tick>,
    link: RefCell<Option<DisplayLink>>,
    /// When the window began waiting for its tick (its link asked to run), on the platform's clock.
    waiting_since: Cell<Option<i64>>,
    menus: RefCell<Option<Vec<TrayMenuItem>>>,
    title: RefCell<String>,
    keep_on: Cell<bool>,
    /// A pen near the tablet: its pointer id, whether it is its eraser end.
    stylus: Cell<Option<(i64, bool)>>,
    /// The trackpad's pinch, its turn: which of them is going on.
    magnifying: Cell<bool>,
    rotating: Cell<bool>,
    /// The last press or drag of the mouse: what a drag of the app's own out of the window starts from.
    last_mouse: RefCell<Option<Retained<NSEvent>>>,
    /// The primary button's last press: what a window drag (`WindowDraggableArea`) is handed to the Window Server
    /// with.
    last_press: RefCell<Option<Retained<NSEvent>>>,
    /// (stage 20) A transparent window's content view: the app's view over its backdrop's visual effect view (made
    /// as its backdrop asks for one), both as big as it; its backdrop as its `Window` asks for it.
    container: RefCell<Option<Retained<NSView>>>,
    effect: RefCell<Option<Retained<NSVisualEffectView>>>,
    backdrop: Cell<WindowBackdrop>,
    /// (stage 20) An undecorated transparent window's rounded corners' radius, points (`WindowSpec::corner_radius`,
    /// KompozR's dp): its backdrop's corners too.
    corner_radius: Cell<f32>,
    /// (stage 20) Whether the user maximizes (zooms) it (`WindowSpec::maximizable`): its zoom button enabled, AppKit's
    /// zooming let through (`windowShouldZoom:toFrame:`); the app's own zooming always (`zooming` while it does).
    pub(super) maximizable: Cell<bool>,
    pub(super) zooming: Cell<bool>,
    /// (stage 19) The activity's picture-in-picture: what the window was (to go back to); where it is to go once
    /// out of full screen (AppKit leaves it by an animation); a resize by the mouse from an edge under way (the edge,
    /// the frame and the pointer on the screen at its press).
    #[cfg(feature = "picture-in-picture")]
    pip: RefCell<Option<MacPip>>,
    #[cfg(feature = "picture-in-picture")]
    pip_pending: Cell<Option<crate::app::PipWindow>>,
    /// (stage 19) The least size its content needs (points; none: none of the app's): AppKit's `contentMinSize`.
    min_size: Cell<Option<(i32, i32)>>,
    resize_drag: Cell<Option<(crate::app::ResizeEdge, NSRect, NSPoint)>>,
    /// The drag coming over the window is the app's own.
    drop_own: Cell<bool>,
    /// What a drop from another app brought, read as it dropped (the core takes it: `take_drop_entry`).
    drop_entry: RefCell<Option<ClipEntry>>,
    own_drag: RefCell<Option<OwnDrag>>,
    /// What NSAccessibility reads of the window (its published semantics tree, its nodes' elements).
    pub(super) a11y: Accessibility,
}

impl WindowState {
    /// (stage 20) `window` zoomed or unzoomed by the app (its state, picture-in-picture), not the user: let through
    /// where the user can't zoom it (`windowShouldZoom:toFrame:`).
    fn zoom_by_app(&self, window: &NSWindow) {
        self.zooming.set(true);
        window.zoom(None);
        self.zooming.set(false);
    }

    /// (stage 20) Its zoom button enabled as the window is maximizable (`WindowSpec::maximizable`).
    fn apply_zoom_button(&self) {
        let Some(window) = self.window() else { return };
        if let Some(button) = window.standardWindowButton(NSWindowButton::ZoomButton) {
            button.setEnabled(self.maximizable.get());
        }
    }

    fn new(shared: &Rc<Shared>, id: WindowId) -> WindowState {
        let scale_option = kompoz_runtime::environment::var("KOMPOZ_SCALE")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|&s| s > 0.0);
        WindowState {
            id,
            shared: Rc::downgrade(shared),
            window: RefCell::new(None),
            view: RefCell::new(None),
            events: RefCell::new(VecDeque::new()),
            size: SharedSize::new((1, 1)),
            points: Cell::new((1.0, 1.0)),
            px_per_point: Cell::new(scale_option.unwrap_or(1.0)),
            scale_option,
            refresh_rate: Cell::new(60.0),
            placement: Cell::new(WindowPlacement::Floating),
            minimized: Cell::new(false),
            key: Cell::new(false),
            cursor: Cell::new(PointerIcon::Default),
            pointer_inside: Cell::new(false),
            popup: Cell::new(None),
            layer: Cell::new(None),
            last_point: Cell::new((0.0, 0.0)),
            held: Cell::new(crate::app::HeldButtons::default()),
            ime: RefCell::new(Ime::default()),
            interpreted: RefCell::new(None),
            tick: Arc::new(Tick::default()),
            link: RefCell::new(None),
            waiting_since: Cell::new(None),
            menus: RefCell::new(None),
            title: RefCell::new("KompozR".into()),
            keep_on: Cell::new(false),
            stylus: Cell::new(None),
            magnifying: Cell::new(false),
            rotating: Cell::new(false),
            last_mouse: RefCell::new(None),
            last_press: RefCell::new(None),
            container: RefCell::new(None),
            effect: RefCell::new(None),
            backdrop: Cell::new(WindowBackdrop::None),
            corner_radius: Cell::new(0.0),
            maximizable: Cell::new(true),
            zooming: Cell::new(false),
            #[cfg(feature = "picture-in-picture")]
            pip: RefCell::new(None),
            #[cfg(feature = "picture-in-picture")]
            pip_pending: Cell::new(None),
            min_size: Cell::new(None),
            resize_drag: Cell::new(None),
            drop_own: Cell::new(false),
            drop_entry: RefCell::new(None),
            own_drag: RefCell::new(None),
            a11y: Accessibility::new(),
        }
    }

    /// An event for the window's core, the loop woken for it: AppKit tells many of them on its own time, not while
    /// handling an event of the queue — a window's miniaturize: or full screen when its animation ends, its key
    /// state as another app comes forward —, and the loop, waiting for the next event with no frame due (a minimized
    /// window has none), would leave them unhandled until something else came (on CI's Macs nothing does). Once per
    /// batch: the first event since the loop took the last ones.
    pub(super) fn push(&self, event: Event) {
        let mut events = self.events.borrow_mut();
        let first = events.is_empty();
        events.push_back(event);
        drop(events);
        if first {
            wake_loop();
        }
    }

    pub(super) fn take_events(&self) -> Vec<Event> {
        self.events.borrow_mut().drain(..).collect()
    }

    pub(super) fn shared(&self) -> Option<Rc<Shared>> {
        self.shared.upgrade()
    }

    pub(super) fn window(&self) -> Option<Retained<KompozWindow>> {
        self.window.borrow().clone()
    }

    /// A layer window (`WindowSpec::layer`) put where its layer says on the primary screen's visible part (below the
    /// menu bar, beside the Dock; the screen with the menu bar, the first of `NSScreen.screens`), at the size it has
    /// (along the edge it is attached to, the whole length). Called as it opens and whenever the screens change (a
    /// resolution, the Dock's size or hiding, a screen coming or going), and by whatever changes the layer's place
    /// (its size, a later layout direction). `reserve_space` reserves nothing here: macOS has no way to tell the
    /// other apps to keep off a window's edge.
    pub(super) fn place_layer_window(&self, mtm: MainThreadMarker) {
        let Some(layer) = self.layer.get() else { return };
        let Some(window) = self.window() else { return };
        let screens = NSScreen::screens(mtm);
        let Some(screen) = screens.firstObject().or_else(|| NSScreen::mainScreen(mtm)) else { return };
        let top = screen.frame().size.height;
        let visible = screen.visibleFrame();
        let visible =
            layer::points_down((visible.origin.x, visible.origin.y), (visible.size.width, visible.size.height), top);
        let size = window.frame().size;
        let size = IntSize::new(size.width.round() as i32, size.height.round() as i32);
        let frame = layer::layer_frame(&layer, visible, size);
        let (x, y) = layer::appkit_origin(frame, top);
        let rect = NSRect::new(NSPoint::new(x, y), NSSize::new(frame.width() as f64, frame.height() as f64));
        if window.frame() != rect {
            window.setFrame_display(rect, true);
        }
    }

    pub(super) fn view(&self) -> Option<Retained<KompozView>> {
        self.view.borrow().clone()
    }

    /// px per point (the backing scale, or `KOMPOZ_SCALE`).
    pub(super) fn px_per_point(&self) -> f64 {
        self.px_per_point.get()
    }

    /// The view's size, points.
    pub(super) fn points(&self) -> (f64, f64) {
        self.points.get()
    }

    pub(super) fn title(&self) -> String {
        self.title.borrow().clone()
    }

    /// The focused field's selection as the input methods see it (UTF-16 location, length), and where its caret is
    /// (px in the window); none without a field.
    pub(super) fn field_selection(&self) -> Option<((usize, usize), Rect)> {
        let ime = self.ime.borrow();
        ime.active.then(|| (ime.selected_range(), ime.area))
    }

    pub fn is_key(&self) -> bool {
        self.key.get()
    }

    pub fn menus(&self) -> Option<Vec<TrayMenuItem>> {
        self.menus.borrow().clone()
    }

    pub fn keeps_display_on(&self) -> bool {
        self.keep_on.get()
    }

    // ---- Frames ----

    /// Whether the window may draw its next frame: its display ticked since its last (its link asked to run while
    /// it waits); one without a link (not shown) at once; a minimized one not until it is restored; one whose link
    /// hasn't ticked for a while ([`TICK_STALL_NS`]) anyway.
    pub fn frame_ready(&self) -> bool {
        let link = self.link.borrow();
        let Some(link) = link.as_ref() else { return true };
        if self.minimized.get() {
            return false;
        }
        if self.tick.take() {
            self.waiting_since.set(None);
            return true;
        }
        link.set_running(true);
        let at = now();
        match self.waiting_since.get() {
            None => {
                self.waiting_since.set(Some(at));
                false
            }
            Some(since) if at - since >= TICK_STALL_NS => {
                self.waiting_since.set(None);
                true
            }
            Some(_) => false,
        }
    }

    /// When a window waiting for its tick draws anyway (the loop's wait ends by then); none if it isn't waiting.
    pub fn stall_ends(&self) -> Option<i64> {
        self.waiting_since.get().map(|since| since + TICK_STALL_NS)
    }

    /// No frame wanted: the display link stopped until one is.
    pub fn frames_unwanted(&self) {
        if let Some(link) = self.link.borrow().as_ref() {
            link.set_running(false);
        }
        self.waiting_since.set(None);
        self.tick.take();
    }

    /// The display link ticked (the view's, on the main thread).
    pub fn ticked(&self) {
        self.tick.ticked();
    }

    // ---- The view's size and scale ----

    /// The view's size or the window's backing scale changed: the drawable's size and the layer's scale with them;
    /// Resized if the size did, MetricsChanged if the scale did.
    pub fn frame_changed(&self, view: &NSView) {
        let bounds = view.bounds();
        let backing = view.window().map_or(1.0, |w| w.backingScaleFactor());
        let scale = self.scale_option.unwrap_or(backing);
        if let Some(layer) = view.layer() {
            layer.setContentsScale(scale);
        }
        // (stage 17 V7) The Metal layer (the view's layer's sublayer) as big as the view, at its scale, at once.
        if let Some(view) = self.view() {
            let metal = view.metal_layer();
            objc2_quartz_core::CATransaction::begin();
            objc2_quartz_core::CATransaction::setDisableActions(true);
            metal.setFrame(bounds);
            metal.setContentsScale(scale);
            objc2_quartz_core::CATransaction::commit();
        }
        let points = (bounds.size.width, bounds.size.height);
        let px = (((points.0 * scale).round() as i32).max(1), ((points.1 * scale).round() as i32).max(1));
        let scale_changed = scale != self.px_per_point.replace(scale);
        let resized = px != self.size.get() || points != self.points.get();
        if points.0 >= 1.0 && points.1 >= 1.0 {
            self.points.set(points);
            self.size.set(px);
        }
        if resized {
            self.push(Event::Resized);
        }
        if scale_changed {
            self.push(Event::MetricsChanged);
        }
    }

    pub fn exposed(&self) {
        self.push(Event::Exposed);
    }

    /// (stage 19 WP-N) The app stepped now, a frame drawn for what was just pushed (a live resize's new size).
    pub fn step_frame(&self) {
        if let Some(shared) = self.shared() {
            shared.step(StepKind::Frame);
        }
    }

    pub fn appearance_changed(&self) {
        if let Some(shared) = self.shared() {
            shared.appearance_changed();
        }
    }

    // ---- The mouse, the trackpad, the tablet ----

    /// A mouse's event (a pen's as the mouse: the tablet's).
    pub fn mouse(&self, event: &NSEvent, (x, y): (f64, f64), kind: MouseKind) {
        // (stage 19) A picture-in-picture window resized from its edge: the mouse's alone until its release.
        if self.resize_drag.get().is_some() {
            match kind {
                MouseKind::Drag => self.follow_resize(),
                MouseKind::Up(MouseButton::Left) => self.resize_drag.set(None),
                _ => {}
            }
            return;
        }
        if event.subtype() == NSEventSubtype::TabletPoint {
            let down = match kind {
                MouseKind::Down(MouseButton::Left) | MouseKind::Drag => Some(true),
                MouseKind::Up(MouseButton::Left) | MouseKind::Move => Some(false),
                _ => None,
            };
            if down.is_some() {
                self.tablet_point(event, (x, y), down);
                return;
            }
        }
        let (x, y) = (x as f32, y as f32);
        self.last_point.set((x, y));
        let modifiers = modifiers_of(event);
        let time = time_of(event);
        if matches!(kind, MouseKind::Down(_) | MouseKind::Drag) {
            *self.last_mouse.borrow_mut() = Some(event.retain());
        }
        if matches!(kind, MouseKind::Down(MouseButton::Left)) {
            *self.last_press.borrow_mut() = Some(event.retain());
        }
        let mut held = self.held.get();
        let event = match kind {
            MouseKind::Down(button) => {
                held.pressed(button);
                Some(Event::MouseDown { x, y, button, modifiers, time })
            }
            // (The release of a press called off, or let go for a window drag or the app's drag: nothing to end.)
            MouseKind::Up(button) => held.released(button).then_some(Event::MouseUp { x, y, button, modifiers, time }),
            MouseKind::Move => {
                // A move with no button held (AppKit's mouseMoved:) while a press is: its release went to another
                // tracking loop (a menu's, a modal session's), never to come here — the press called off.
                if let Some(cancel) = held.lost() {
                    self.push(cancel);
                }
                Some(Event::MouseMove { x, y, modifiers, time })
            }
            MouseKind::Drag => Some(Event::MouseMove { x, y, modifiers, time }),
        };
        self.held.set(held);
        if let Some(e) = event {
            self.push(e);
        }
    }

    /// A press of the view's whose buttons AppKit says are all up now (`pressedMouseButtons`): its release went to
    /// another tracking loop; called off (Compose's pointer input cancellation) rather than left held. Asked as the
    /// window becomes key or stops being key — what a menu or a modal session that took the release changes.
    fn release_lost(&self) {
        let mut held = self.held.get();
        if held.any() && NSEvent::pressedMouseButtons() == 0 {
            if let Some(cancel) = held.lost() {
                self.push(cancel);
            }
            self.held.set(held);
        }
    }

    pub fn pointer_entered(&self) {
        self.pointer_inside.set(true);
        self.show_cursor();
        // A popup with `focus_on_hover`: the key window, the app activated, as the pointer comes over it (its
        // shortcuts without a click).
        if self.popup.get().is_some_and(|p| p.focus_on_hover)
            && let Some(window) = self.window.borrow().clone()
            && !window.isKeyWindow()
            && let Some(shared) = self.shared.upgrade()
        {
            #[allow(deprecated)]
            // (macOS 14's `activate` asks rather than takes; the pointer's coming is the user's own doing here)
            shared.app.activateIgnoringOtherApps(true);
            window.makeKeyWindow();
        }
    }

    pub fn pointer_exited(&self) {
        self.pointer_inside.set(false);
        self.push(Event::PointerLeft);
    }

    /// The app's cursor shown.
    pub fn show_cursor(&self) {
        services::cursor(self.cursor.get()).set();
    }

    /// The wheel (as SDL tells it): a trackpad's precise scrolling (its momentum after the fingers left too)
    /// a tenth of its points a notch, a wheel's notches whole, away from zero; flipped back where the system scrolls
    /// naturally (the app's own scrolling turns it as the content goes).
    pub fn scroll(&self, event: &NSEvent, (x, y): (f64, f64)) {
        let (dx, dy) = if event.hasPreciseScrollingDeltas() {
            (-event.scrollingDeltaX() * 0.1, event.scrollingDeltaY() * 0.1)
        } else {
            let away = |v: f64| if v > 0.0 { v.ceil() } else { v.floor() };
            (away(-event.deltaX()), away(event.deltaY()))
        };
        let flip = if event.isDirectionInvertedFromDevice() { -1.0 } else { 1.0 };
        let (x, y) = (x as f32, y as f32);
        let (modifiers, time) = (modifiers_of(event), time_of(event));
        self.push(Event::Wheel { x, y, dx: (dx * flip) as f32, dy: (dy * flip) as f32, modifiers, time });
    }

    /// A trackpad's pinch: begun, by each step's magnification, ended (with its turn: one pinch while either goes on).
    pub fn magnify(&self, event: &NSEvent, (x, y): (f64, f64)) {
        let phase = event.phase();
        let (x, y) = (x as f32, y as f32);
        if phase.contains(NSEventPhase::Began) {
            self.gesture(&self.magnifying, true, x, y);
        }
        if phase.intersects(NSEventPhase::Began | NSEventPhase::Changed) {
            self.push(Event::Pinch { x, y, scale: (1.0 + event.magnification()) as f32, rotation: 0.0 });
        }
        if phase.intersects(NSEventPhase::Ended | NSEventPhase::Cancelled) {
            self.gesture(&self.magnifying, false, x, y);
        }
    }

    /// A trackpad's two fingers turning (AppKit's degrees counterclockwise; the app's clockwise).
    pub fn rotate(&self, event: &NSEvent, (x, y): (f64, f64)) {
        let phase = event.phase();
        let (x, y) = (x as f32, y as f32);
        if phase.contains(NSEventPhase::Began) {
            self.gesture(&self.rotating, true, x, y);
        }
        if phase.intersects(NSEventPhase::Began | NSEventPhase::Changed) {
            self.push(Event::Pinch { x, y, scale: 1.0, rotation: -event.rotation() });
        }
        if phase.intersects(NSEventPhase::Ended | NSEventPhase::Cancelled) {
            self.gesture(&self.rotating, false, x, y);
        }
    }

    /// One of the gestures began or ended: the pinch begun as the first begins, ended as the last ends.
    fn gesture(&self, which: &Cell<bool>, on: bool, x: f32, y: f32) {
        let before = self.magnifying.get() || self.rotating.get();
        which.set(on);
        let after = self.magnifying.get() || self.rotating.get();
        if !before && after {
            self.push(Event::PinchBegin { x, y });
        } else if before && !after {
            self.push(Event::PinchEnd { x, y });
        }
    }

    /// A pen's report (its own, or as the mouse: `down` then says whether it touches): where, how hard, its barrel
    /// buttons (the lower one first). Its tilt AppKit tells too, but the app's pointer events carry none (as Linux's).
    pub fn tablet_point(&self, event: &NSEvent, (x, y): (f64, f64), down: Option<bool>) {
        let (pointer, eraser) = self.stylus.get().unwrap_or((STYLUS_POINTER | event.deviceID() as i64, false));
        let mask = event.buttonMask();
        let pressure = event.pressure().clamp(0.0, 1.0);
        let down = down.unwrap_or(mask.contains(NSEventButtonMask::PenTip) || pressure > 0.0);
        let mut buttons = 0;
        if mask.contains(NSEventButtonMask::PenLowerSide) {
            buttons |= 1;
        }
        if mask.contains(NSEventButtonMask::PenUpperSide) {
            buttons |= 2;
        }
        let (x, y) = (x as f32, y as f32);
        self.last_point.set((x, y));
        self.push(Event::Stylus { pointer, eraser, x, y, down, pressure, buttons, time: time_of(event) });
    }

    /// A pen coming near the tablet (its tip or its eraser) or going away.
    pub fn tablet_proximity(&self, event: &NSEvent) {
        let pointer = STYLUS_POINTER | event.deviceID() as i64;
        if event.isEnteringProximity() {
            self.stylus.set(Some((pointer, event.pointingDeviceType() == NSPointingDeviceType::Eraser)));
        } else {
            let (pointer, _) = self.stylus.take().unwrap_or((pointer, false));
            self.push(Event::StylusLeft { pointer });
        }
    }

    // ---- The keyboard and the input methods ----

    /// A key pressed (the input methods' order kept): with a field focused and neither Command nor
    /// Control held, the key interpreted by the input methods first (`interpretKeyEvents:`); the key's own event
    /// told unless they composed with it (a key an input method takes isn't the app's), then what they did.
    pub fn key_down(&self, view: &KompozView, event: &NSEvent) {
        let flags = event.modifierFlags().0 as u64;
        let modifiers = keyboard::modifiers(flags);
        let characters = event.characters().map(|c| c.to_string()).unwrap_or_default();
        let unmodified = event.charactersIgnoringModifiers().map(|c| c.to_string()).unwrap_or_default();
        let key = keyboard::key_of(event.keyCode(), &unmodified);
        let code_point = keyboard::code_point(&characters);
        let down = Event::KeyDown { key, code_point, modifiers, time: time_of(event), from_soft_keyboard: false };
        let shortcut = modifiers.contains(KeyModifiers::Meta) || modifiers.contains(KeyModifiers::Ctrl);
        let (active, composing) = {
            let ime = self.ime.borrow();
            (ime.active, ime.has_marked_text())
        };
        if !active || shortcut {
            self.push(down);
            return;
        }
        *self.interpreted.borrow_mut() = Some(Interpreted::default());
        view.interpretKeyEvents(&NSArray::from_retained_slice(&[event.retain()]));
        let interpreted = self.interpreted.borrow_mut().take().unwrap_or_default();
        if !(composing || interpreted.composed) || interpreted.passed_on {
            self.push(down);
        }
        for e in interpreted.events {
            self.push(e);
        }
    }

    pub fn key_up(&self, event: &NSEvent) {
        let flags = event.modifierFlags().0 as u64;
        let unmodified = event.charactersIgnoringModifiers().map(|c| c.to_string()).unwrap_or_default();
        let characters = event.characters().map(|c| c.to_string()).unwrap_or_default();
        self.push(Event::KeyUp {
            key: keyboard::key_of(event.keyCode(), &unmodified),
            code_point: keyboard::code_point(&characters),
            modifiers: keyboard::modifiers(flags),
            time: time_of(event),
            from_soft_keyboard: false,
        });
    }

    /// A modifier key pressed or let go.
    pub fn flags_changed(&self, event: &NSEvent) {
        let flags = event.modifierFlags().0 as u64;
        let Some((key, down)) = keyboard::modifier_change(event.keyCode(), flags) else { return };
        let (modifiers, time) = (keyboard::modifiers(flags), time_of(event));
        self.push(if down {
            Event::KeyDown { key, code_point: 0, modifiers, time, from_soft_keyboard: false }
        } else {
            Event::KeyUp { key, code_point: 0, modifiers, time, from_soft_keyboard: false }
        });
    }

    /// The input methods' events: with the key being interpreted, else at once (the character palette's, the
    /// press-and-hold menu's).
    fn ime_events(&self, events: Vec<Event>, composed: bool) {
        let mut interpreted = self.interpreted.borrow_mut();
        match interpreted.as_mut() {
            Some(i) => {
                i.events.extend(events);
                i.composed |= composed;
            }
            None => {
                drop(interpreted);
                for e in events {
                    self.push(e);
                }
                wake_loop();
            }
        }
    }

    pub fn ime_insert(&self, text: &str, replacement: Option<(usize, usize)>) {
        let active = self.ime.borrow().active;
        if !active {
            // (No field: what a key types is its key event's.)
            return;
        }
        let events = self.ime.borrow_mut().insert(text, replacement);
        self.ime_events(events, false);
    }

    pub fn ime_set_marked(&self, text: &str, selected: (usize, usize), replacement: Option<(usize, usize)>) {
        if !self.ime.borrow().active {
            return;
        }
        let events = self.ime.borrow_mut().set_marked(text, selected, replacement);
        self.ime_events(events, true);
    }

    pub fn ime_unmark(&self) {
        let events = self.ime.borrow_mut().unmark();
        self.ime_events(events, false);
    }

    /// The input method passed the key on (`doCommandBySelector:`).
    pub fn ime_command(&self) {
        if let Some(i) = self.interpreted.borrow_mut().as_mut() {
            i.passed_on = true;
        }
    }

    pub fn ime_selected_range(&self) -> (usize, usize) {
        let ime = self.ime.borrow();
        if ime.active { ime.selected_range() } else { (NOT_FOUND, 0) }
    }

    pub fn ime_marked_range(&self) -> Option<(usize, usize)> {
        let ime = self.ime.borrow();
        if ime.active { ime.marked_range() } else { None }
    }

    pub fn ime_substring(&self, location: usize, length: usize) -> Option<(String, (usize, usize))> {
        let ime = self.ime.borrow();
        if ime.active { ime.substring(location, length) } else { None }
    }

    /// The field's area in the view's points (where the input method's candidates go: below it).
    /// Where the part of UTF-16 range `range` on its first line is, points in the view, and the range that part is
    /// (`firstRectForCharacterRange:actualRange:`).
    pub fn ime_first_rect_points(&self, range: (usize, usize)) -> (NSRect, (usize, usize)) {
        let (rect, actual) = self.ime.borrow().first_rect(range.0, range.1);
        let k = 1.0 / self.px_per_point.get();
        let rect = NSRect::new(
            NSPoint::new(rect.left as f64 * k, rect.top as f64 * k),
            NSSize::new(rect.width() as f64 * k, rect.height() as f64 * k),
        );
        (rect, actual)
    }

    /// The character (UTF-16) at a point of the view (points), as the field is laid out; none elsewhere.
    pub fn ime_index_at(&self, x: f64, y: f64) -> usize {
        let ppp = self.px_per_point.get() as f32;
        self.ime.borrow().index_at(kompoz_graphics::Offset::new(x as f32 * ppp, y as f32 * ppp))
    }

    /// The focused field was laid out again or moved: where its characters are, the input context told they moved.
    pub fn set_text_layout(&self, layout: &kompoz_ui::platform_text_layout::PlatformTextLayout) {
        {
            let mut ime = self.ime.borrow_mut();
            if !ime.active || ime.layout.as_ref() == Some(layout) {
                return;
            }
            ime.layout = Some(layout.clone());
        }
        if let Some(view) = self.view()
            && let Some(context) = view.inputContext()
        {
            context.invalidateCharacterCoordinates();
        }
    }

    /// The field as the host tells it (focused or not, where, its text): the input methods' marked text dropped
    /// where the app dropped the composition (or the field went), the input context told its characters moved.
    fn set_text_input(&self, active: bool, area: Rect, state: &TextEditState) {
        let discard = {
            let mut ime = self.ime.borrow_mut();
            let had = ime.has_marked_text();
            ime.active = active;
            ime.area = area;
            ime.state = state.clone();
            if !active {
                ime.layout = None; // (the session closed: its layout goes with it)
            }
            had && (!active || state.composition.is_none())
        };
        if let Some(view) = self.view()
            && let Some(context) = view.inputContext()
        {
            if discard {
                context.discardMarkedText();
            }
            context.invalidateCharacterCoordinates();
        }
    }

    /// The field's state as the app core left it after handling what was typed (the session's state).
    pub fn set_ime_state(&self, state: TextEditState) {
        let mut ime = self.ime.borrow_mut();
        if ime.active {
            ime.state = state;
        }
    }

    // ---- The window ----

    pub fn close_requested(&self) {
        self.push(Event::CloseRequest);
    }

    /// (stage 20) A transparent window's backdrop (KompozR's `Window(backdrop = …)`) as AppKit shows it: an
    /// NSVisualEffectView under the app's view (behind-window blending, always active: a blur of what is behind the
    /// window, tinted by its material, as the system's own sidebars and HUDs are): all of a titled window's content,
    /// an undecorated one's corners rounded by the window's own radius (`Window(cornerRadius)`, points: KompozR's dp)
    /// while it floats, square while it is zoomed or full screen; the window's shadow fitted to it. None asked: the view taken away, the window just transparent.
    pub fn apply_backdrop(&self) {
        let (Some(container), Some(view)) = (self.container.borrow().clone(), self.view()) else { return };
        let backdrop = self.backdrop.get();
        let Some(material) = backdrop.material else {
            if let Some(effect) = self.effect.borrow_mut().take() {
                effect.removeFromSuperview();
            }
            if let Some(window) = self.window() {
                window.invalidateShadow();
            }
            return;
        };
        let mtm = objc2::MainThreadOnly::mtm(&*view);
        let effect = self
            .effect
            .borrow_mut()
            .get_or_insert_with(|| {
                let effect = NSVisualEffectView::initWithFrame(mtm.alloc(), container.bounds());
                effect.setAutoresizingMask(
                    NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
                );
                effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
                effect.setState(NSVisualEffectState::Active);
                effect.setWantsLayer(true);
                container.addSubview_positioned_relativeTo(&effect, NSWindowOrderingMode::Below, Some(&view));
                effect
            })
            .clone();
        effect.setMaterial(NSVisualEffectMaterial(crate::app::backdrop::ns_visual_effect_material(material)));
        let radius = if self.placement.get() == WindowPlacement::Floating { self.corner_radius.get() } else { 0.0 };
        if let Some(layer) = effect.layer() {
            layer.setCornerRadius(radius as f64);
            layer.setMasksToBounds(radius > 0.0);
        }
        if let Some(window) = self.window() {
            window.invalidateShadow();
        }
    }

    /// (stage 20) Whether AppKit blurs behind the window: its visual effect view there, Reduce transparency off.
    pub fn backdrop_shown(&self) -> bool {
        self.effect.borrow().is_some() && self.window().is_some() && !services::reduce_transparency()
    }

    /// The window resized: zoomed (AppKit's maximized) or not any more.
    pub fn placement_changed(&self) {
        let Some(window) = self.window() else { return };
        if self.placement.get() == WindowPlacement::Fullscreen || self.minimized.get() {
            return;
        }
        let zoomed = window.isZoomed();
        match (zoomed, self.placement.get()) {
            (true, WindowPlacement::Floating) => {
                self.placement.set(WindowPlacement::Maximized);
                self.push(Event::Maximized);
                self.apply_backdrop(); // (stage 20: its corners square while zoomed)
            }
            (false, WindowPlacement::Maximized) => {
                self.placement.set(WindowPlacement::Floating);
                self.push(Event::Restored);
                self.apply_backdrop();
            }
            _ => {}
        }
    }

    /// Minimized (in the Dock): no frames until it is restored.
    pub fn is_minimized(&self) -> bool {
        self.minimized.get()
    }

    pub fn minimized_changed(&self, minimized: bool) {
        if self.minimized.replace(minimized) != minimized {
            self.push(if minimized { Event::Minimized } else { Event::Restored });
        }
    }

    /// Key or not: the app's focus, and the menu bar the key window's.
    pub fn focus_changed(&self, key: bool) {
        self.release_lost();
        self.key.set(key);
        self.push(if key { Event::FocusGained } else { Event::FocusLost });
        if let Some(shared) = self.shared() {
            shared.menus_changed();
        }
    }

    /// On another display: its refresh rate and scale read again.
    pub fn screen_changed(&self) {
        let rate = services::refresh_rate(self.window().and_then(|w| w.screen()).as_deref());
        if rate != self.refresh_rate.replace(rate) {
            self.push(Event::MetricsChanged);
        }
        if let Some(view) = self.view() {
            self.frame_changed(&view);
        }
    }

    pub fn full_screen_changed(&self, full: bool) {
        self.placement.set(if full { WindowPlacement::Fullscreen } else { WindowPlacement::Floating });
        self.push(Event::MetricsChanged);
        self.apply_backdrop(); // (stage 20: its corners square while full screen)
        self.placement_changed();
        // (stage 19) Picture-in-picture asked while full screen: now, out of it.
        #[cfg(feature = "picture-in-picture")]
        if !full && let Some(pip) = self.pip_pending.take() {
            self.picture_in_picture(Some(&pip));
        }
    }

    #[cfg(feature = "picture-in-picture")]
    /// (stage 19) The window as the activity's picture-in-picture: borderless and resizable (its edges AppKit's,
    /// KompozR's controls' edge bands too), above the other windows (the floating level), on every space and over
    /// full screen apps, out of the window cycling; its content's aspect ratio kept as the user resizes it; at
    /// `pip`'s place and size (points, from the first screen's top left, down). Full screen: out of it first (the
    /// rest as AppKit says it is out). `None`: back as it was.
    pub(super) fn picture_in_picture(&self, pip: Option<&crate::app::PipWindow>) {
        let Some(window) = self.window() else { return };
        let Some(pip) = pip else {
            self.pip_pending.set(None);
            let Some(saved) = self.pip.borrow_mut().take() else { return };
            window.setStyleMask(saved.style);
            window.setLevel(saved.level);
            window.setCollectionBehavior(saved.behavior);
            window.setContentResizeIncrements(NSSize::new(1.0, 1.0));
            // (stage 19) the least size its content needs, back
            let (mw, mh) = self.min_size.get().unwrap_or((0, 0));
            window.setContentMinSize(NSSize::new(mw as f64, mh as f64));
            window.setFrame_display(saved.frame, true);
            if saved.zoomed && !window.isZoomed() {
                self.zoom_by_app(&window);
            }
            self.push(Event::MetricsChanged);
            return;
        };
        if self.pip.borrow().is_none() {
            if self.placement.get() == WindowPlacement::Fullscreen {
                self.pip_pending.set(Some(*pip));
                window.toggleFullScreen(None);
                return;
            }
            if window.isMiniaturized() {
                window.deminiaturize(None);
            }
            let zoomed = window.isZoomed();
            if zoomed {
                self.zoom_by_app(&window);
            }
            *self.pip.borrow_mut() = Some(MacPip {
                style: window.styleMask(),
                frame: window.frame(),
                level: window.level(),
                behavior: window.collectionBehavior(),
                zoomed,
            });
            window.setStyleMask(NSWindowStyleMask::Borderless | NSWindowStyleMask::Resizable);
            window.setContentMinSize(NSSize::new(0.0, 0.0)); // (its own small size: stage 19)
            window.setLevel(NSFloatingWindowLevel);
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
        }
        match pip.aspect.filter(|(n, d)| *n > 0 && *d > 0) {
            Some((n, d)) => window.setContentAspectRatio(NSSize::new(n as f64, d as f64)),
            None => window.setContentResizeIncrements(NSSize::new(1.0, 1.0)),
        }
        let (w, h) = (pip.width.max(1) as f64, pip.height.max(1) as f64);
        let frame = window.frame();
        let top_screen = self.shared().map_or(0.0, |s| services::primary_screen_height(s.mtm));
        let origin = match pip.position {
            Some((x, y)) => NSPoint::new(x as f64, top_screen - y as f64 - h),
            // (its top left kept)
            None => NSPoint::new(frame.origin.x, frame.origin.y + frame.size.height - h),
        };
        window.setFrame_display(NSRect::new(origin, NSSize::new(w, h)), true);
        window.orderFrontRegardless();
        self.push(Event::MetricsChanged);
    }

    /// (stage 19) The window resized from `edge` by the mouse whose primary button is down (picture-in-picture's
    /// edge bands): followed from here until its release.
    pub(super) fn start_resize(&self, edge: crate::app::ResizeEdge) {
        let Some(window) = self.window() else { return };
        let mut held = self.held.get();
        held.let_go();
        self.held.set(held);
        self.resize_drag.set(Some((edge, window.frame(), NSEvent::mouseLocation())));
    }

    /// Whether the window is the activity's picture-in-picture (never without kompoz-pip).
    fn in_pip(&self) -> bool {
        #[cfg(feature = "picture-in-picture")]
        return self.pip.borrow().is_some();
        #[cfg(not(feature = "picture-in-picture"))]
        false
    }

    /// The window's frame as the mouse has moved since the resize's press (its aspect ratio kept, the edge across
    /// from the one dragged held).
    fn follow_resize(&self) {
        let (Some(window), Some((edge, start, from))) = (self.window(), self.resize_drag.get()) else { return };
        let at = NSEvent::mouseLocation();
        // (the screen's y goes up; `resized`'s down)
        let delta = ((at.x - from.x).round() as i32, (from.y - at.y).round() as i32);
        let size = (start.size.width.round() as i32, start.size.height.round() as i32);
        let aspect = self.in_pip().then(|| window.contentAspectRatio());
        let aspect = aspect
            .filter(|a| a.width > 0.0 && a.height > 0.0)
            .map(|a| (a.width.round() as i32, a.height.round() as i32));
        let ((w, h), (dx, dy)) = crate::app::resized(size, edge, delta, aspect, 96);
        let top = start.origin.y + start.size.height - dy as f64;
        let frame =
            NSRect::new(NSPoint::new(start.origin.x + dx as f64, top - h as f64), NSSize::new(w as f64, h as f64));
        window.setFrame_display(frame, true);
    }

    // ---- Drops ----

    /// A drag came over the window (another app's, or the app's own back from outside): its types as the app
    /// reads them (the app's own: the core has them).
    pub fn drag_entered(&self, info: &ProtocolObject<dyn NSDraggingInfo>, (x, y): (f64, f64)) -> NSDragOperation {
        let own = info.draggingSource().is_some_and(|s| s.downcast_ref::<KompozView>().is_some());
        self.drop_own.set(own);
        let mime_types = if own {
            Vec::new()
        } else {
            let kinds: Vec<String> = info
                .draggingPasteboard()
                .types()
                .map(|t| t.iter().map(|k| k.to_string()).collect())
                .unwrap_or_default();
            types::mime_types(&kinds)
        };
        let (x, y) = (x as f32, y as f32);
        self.last_point.set((x, y));
        self.push(Event::DropBegin { x, y, mime_types });
        wake_loop();
        drop_operation(info)
    }

    pub fn drag_moved(&self, info: &ProtocolObject<dyn NSDraggingInfo>, (x, y): (f64, f64)) -> NSDragOperation {
        let (x, y) = (x as f32, y as f32);
        self.last_point.set((x, y));
        self.push(Event::DropMove { x, y });
        wake_loop();
        drop_operation(info)
    }

    /// The drag left without dropping: the drop told complete with nothing (the targets see it leave).
    pub fn drag_left(&self) {
        let (x, y) = self.last_point.get();
        self.push(Event::DropComplete { x, y });
        wake_loop();
    }

    /// Dropped: another app's data read now (the source's pasteboard is its own only while it drops), or the app's
    /// own told as such; the app core handles it at once (the loop stepped), what it answers the source's answer.
    pub fn dropped(&self, info: &ProtocolObject<dyn NSDraggingInfo>, (x, y): (f64, f64)) -> bool {
        let (x, y) = (x as f32, y as f32);
        if self.drop_own.get() {
            self.push(Event::DropOwn { x, y });
        } else {
            let entry = clipboard::entry_of(&info.draggingPasteboard()).map(|e| e.materialized());
            *self.drop_entry.borrow_mut() = entry;
            self.push(Event::DropData { x, y });
        }
        self.push(Event::DropComplete { x, y });
        let Some(shared) = self.shared() else { return false };
        shared.drop_taken.set(None);
        shared.step(StepKind::Frame);
        shared.drop_taken.take().unwrap_or(true)
    }

    // ---- The app's own drag out ----

    /// A drag within the app that left the window, handed to AppKit (from the mouse's last press or drag): what it
    /// carries as pasteboard items (promised: made as the target asks), its decoration as the dragged image where it
    /// was under the pointer. Whether AppKit took it.
    fn start_drag(&self, drag: &PlatformDragAndDrop) -> bool {
        let (Some(view), Some(event)) = (self.view(), self.last_mouse.borrow().clone()) else { return false };
        let payload = Rc::new(Payload::new(&drag.transfer_data));
        if payload.actions.is_empty() {
            return false;
        }
        let items = clipboard::items(&payload, true);
        let k = 1.0 / self.px_per_point.get();
        let frame = NSRect::new(
            NSPoint::new(
                (drag.pointer.x - drag.decoration_offset.x) as f64 * k,
                (drag.pointer.y - drag.decoration_offset.y) as f64 * k,
            ),
            NSSize::new(
                (drag.decoration_size.width as f64 * k).max(1.0),
                (drag.decoration_size.height as f64 * k).max(1.0),
            ),
        );
        let image = drag
            .render_icon(1.0)
            .and_then(|icon| services::image_of_rgba(icon.width(), icon.height(), &icon.pixels(), frame.size.width));
        let mut dragging = Vec::new();
        for (i, item) in items.items.iter().enumerate() {
            let writer = ProtocolObject::from_ref(&**item);
            let made = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
            let contents: Option<&AnyObject> = if i == 0 { image.as_deref().map(|i| i as &AnyObject) } else { None };
            // SAFETY: the contents are an NSImage (or none), what a dragging item's image may be.
            unsafe { made.setDraggingFrame_contents(frame, contents) };
            dragging.push(made);
        }
        let source = ProtocolObject::from_ref(&*view);
        view.beginDraggingSessionWithItems_event_source(&NSArray::from_retained_slice(&dragging), &event, source);
        *self.own_drag.borrow_mut() = Some(OwnDrag { payload, _items: items });
        true
    }

    /// What the app's own drag allows (Copy, Move, Link as the app said).
    pub fn own_drag_operations(&self) -> NSDragOperation {
        let mut mask = NSDragOperation::None;
        if let Some(own) = self.own_drag.borrow().as_ref() {
            for a in &own.payload.actions {
                mask |= if *a == DragAndDropTransferAction::Copy {
                    NSDragOperation::Copy
                } else if *a == DragAndDropTransferAction::Move {
                    NSDragOperation::Move
                } else if *a == DragAndDropTransferAction::Link {
                    NSDragOperation::Link
                } else {
                    NSDragOperation::None
                };
            }
        }
        mask
    }

    /// The app's own drag ended: taken with the operation the target chose (a Trash's delete as a move), or not.
    pub fn own_drag_ended(&self, operation: NSDragOperation) {
        self.own_drag.borrow_mut().take();
        // The press the drag began with let go as it ended (AppKit's dragging session took its release: the view
        // never hears it), as Windows' OLE loop's end tells it: the app's mouse no longer held.
        let mut held = self.held.get();
        if held.let_go() {
            let (x, y) = self.last_point.get();
            let time = now();
            self.push(Event::MouseUp { x, y, button: MouseButton::Left, modifiers: KeyModifiers::None, time });
        }
        self.held.set(held);
        let action = if operation.intersects(NSDragOperation::Move | NSDragOperation::Delete) {
            Some(DragAndDropTransferAction::Move)
        } else if operation.contains(NSDragOperation::Copy) {
            Some(DragAndDropTransferAction::Copy)
        } else if operation.contains(NSDragOperation::Link) {
            Some(DragAndDropTransferAction::Link)
        } else {
            None
        };
        self.push(Event::OwnDragEnded { action });
        wake_loop();
    }
}

/// The operation a drop over the window takes of those its source allows: a copy, else a move, a link, AppKit's
/// generic one.
fn drop_operation(info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
    let allowed = info.draggingSourceOperationMask();
    for op in [NSDragOperation::Copy, NSDragOperation::Move, NSDragOperation::Link, NSDragOperation::Generic] {
        if allowed.contains(op) {
            return op;
        }
    }
    NSDragOperation::None
}

/// An event's time on the platform's clock (seconds since the system started, as `now`'s).
fn time_of(event: &NSEvent) -> i64 {
    (event.timestamp() * 1e9) as i64
}

fn modifiers_of(event: &NSEvent) -> KeyModifiers {
    keyboard::modifiers(event.modifierFlags().0 as u64)
}

// ---- The handle each core has ----------------------------------------------------------------------------------

/// A window of the app's (the root core's, or a `Window`'s): its state, the platform it shares.
pub struct MacWindow {
    shared: Rc<Shared>,
    state: Rc<WindowState>,
}

impl MacWindow {
    /// A handle on window `id` (opened by the core: `open_window`).
    pub fn new(shared: &Rc<Shared>, id: WindowId) -> MacWindow {
        let state = Rc::new(WindowState::new(shared, id));
        shared.windows.borrow_mut().push(state.clone());
        MacWindow { shared: shared.clone(), state }
    }

    fn window(&self) -> Option<Retained<KompozWindow>> {
        self.state.window()
    }

    /// The screen the window is on (the main one before it is open).
    /// A popup at its anchor (`WindowPopup`): on the screen the anchor is on, at its top or bottom (whichever the
    /// anchor is nearer: the menu bar's, the Dock's) inside its visible frame, along it at the anchor, kept on it.
    fn place_popup(&self) {
        let Some(anchor) = self.state.popup.get().and_then(|p| p.anchor) else { return };
        let Some(window) = self.window() else { return };
        let mtm = self.shared.mtm;
        // (the desktop's space as the anchor is: points down from the first screen's top; AppKit's y goes up from
        // its bottom)
        let top = services::primary_screen_height(mtm);
        let down = |r: NSRect| {
            let y = (top - (r.origin.y + r.size.height)).round() as i32;
            let x = r.origin.x.round() as i32;
            IntRect::new(x, y, x + r.size.width.round() as i32, y + r.size.height.round() as i32)
        };
        let screens = NSScreen::screens(mtm);
        let on = screens.iter().find(|s| down(s.frame()).contains(anchor));
        let Some(screen) = on.or_else(|| NSScreen::mainScreen(mtm)) else { return };
        let size = window.frame().size;
        let size = IntSize::new(size.width.round() as i32, size.height.round() as i32);
        let to = crate::app::popup_position(anchor, down(screen.frame()), down(screen.visibleFrame()), size);
        window.setFrameTopLeftPoint(NSPoint::new(to.x as f64, top - to.y as f64));
    }

    /// A layer window put where its layer says (see [`WindowState::place_layer_window`]).
    fn place_layer_window(&self) {
        self.state.place_layer_window(self.shared.mtm);
    }

    fn screen(&self) -> Option<Retained<NSScreen>> {
        self.window().and_then(|w| w.screen()).or_else(|| NSScreen::mainScreen(self.shared.mtm))
    }
}

impl Drop for MacWindow {
    fn drop(&mut self) {
        self.close_window();
        self.shared.windows.borrow_mut().retain(|w| !Rc::ptr_eq(w, &self.state));
        self.shared.set_window_icon(self.state.id, None);
        self.shared.keep_display_awake();
        self.shared.menus_changed();
    }
}

/// The callbacks the macOS platform gives a window's host: waking the loop, the field for the
/// input methods, the cursor, the pasteboard, links, drags out.
struct MacCallbacks {
    shared: Rc<Shared>,
    state: Rc<WindowState>,
}

impl PlatformCallbacks for MacCallbacks {
    fn waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        Some(host_waker())
    }

    /// (stage 20) The app's night mode: the app's appearance (`NSApp.appearance`), so every window, menu and panel
    /// follows it (the views telling the theme changed: the hosts' metrics).
    fn night_mode_changed(&self, mode: kompoz_ui::night_mode::NightMode) {
        super::services::set_night_mode(&self.shared.app, mode);
    }

    /// The window's content view, KompozR's (a WebView's WKWebView is laid over it as its subview), while it is
    /// made.
    /// (stage 17 V7) A layer under the view's Metal layer ([`super::native_layer`]).
    fn native_layer(&self) -> Option<Rc<dyn kompoz_ui::platform::NativeLayer>> {
        let view = self.state.view.borrow();
        let view = view.as_ref()?;
        let scale = view.window().map_or(1.0, |w| w.backingScaleFactor());
        Some(Rc::new(super::native_layer::MacLayer::new(view, scale)))
    }

    fn native_window(&self) -> Option<kompoz_ui::platform::NativeWindow> {
        let view = self.state.view.borrow();
        view.as_ref().map(|v| kompoz_ui::platform::NativeWindow::AppKit { ns_view: Retained::as_ptr(v) as usize })
    }

    fn text_input(&self, active: bool, area: Rect, state: &TextEditState, options: &ImeOptions) {
        self.state.a11y.set_field_multi_line(active && !options.single_line);
        self.state.set_text_input(active, area, state);
    }

    fn update_text_layout_result(&self, layout: &kompoz_ui::platform_text_layout::PlatformTextLayout) {
        self.state.set_text_layout(layout);
    }

    fn text_input_changed(&self, state: &TextEditState) {
        let active = self.state.ime.borrow().active;
        let area = self.state.ime.borrow().area;
        self.state.set_text_input(active, area, state);
    }

    /// Shown at once where the mouse is over the window, else as it comes in (`cursorUpdate:`).
    fn cursor(&self, icon: PointerIcon) {
        self.state.cursor.set(icon);
        if self.state.pointer_inside.get() {
            services::cursor(icon).set();
        }
    }

    fn get_clip_entry(&self) -> Option<ClipEntry> {
        self.shared.clipboard.entry()
    }

    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        self.shared.clipboard.set(entry);
    }

    /// (stage 19) The pasteboard's change count read at a modest interval while the app follows it.
    fn watch_clipboard(&self, watching: bool) {
        self.shared.watch_clipboard(watching);
    }

    fn clipboard_watch_support(&self) -> kompoz_ui::clipboard_watch::ClipboardWatchSupport {
        kompoz_ui::clipboard_watch::ClipboardWatchSupport::InBackground
    }

    /// Opened by the workspace.
    fn open_uri(&self, uri: &str) {
        if !services::open_uri(uri) {
            log(&format!("kompoz: can't open {uri}"));
        }
    }

    fn start_drag_and_drop(&self, drag: &PlatformDragAndDrop) -> bool {
        self.state.start_drag(drag)
    }
}

/// (stage 20) A title bar's double click's action from `AppleActionOnDoubleClick`'s value (none: never set, Zoom).
fn caption_double_click_of(value: Option<&str>) -> Option<WindowAction> {
    match value {
        Some("Minimize") => Some(WindowAction::Minimize),
        Some("None") => None,
        _ => Some(WindowAction::ToggleMaximize), // ("Maximize", "Fill", or none)
    }
}

impl Platform for MacWindow {
    fn option(&self, name: &str) -> Option<String> {
        kompoz_runtime::environment::var(name)
    }

    fn log(&self, message: &str) {
        log(message);
    }

    fn now(&self) -> i64 {
        now()
    }

    fn backends(&self) -> Vec<Backend> {
        vec![Backend::Metal]
    }

    /// The window: an NSWindow (titled, closable, minimizable, resizable as asked; borderless
    /// when undecorated), its view the content, the first responder and the delegate, at its place (the screen's
    /// center, or where it is asked to be), see-through where transparent, above the others where asked; shown as it
    /// is to be (maximized, full screen, minimized, without taking the focus); its display link made. A tray icon's
    /// panel (`WindowSpec::popup`): borderless at the pop-up menus' level, on every space, at its anchor (below its
    /// status item, in the screen's visible part), the key window as the pointer comes with `focus_on_hover`.
    fn open_window(&mut self, spec: &WindowSpec, backend: Backend) -> Result<Surface, String> {
        if backend != Backend::Metal {
            return Err(format!("no {} on macOS", backend.name()));
        }
        let mtm = self.shared.mtm;
        let state = &self.state.clone();
        *state.title.borrow_mut() = spec.title.clone();
        if state.id == WindowId::MAIN || state.id == WindowId::APPLICATION {
            *self.shared.app_title.borrow_mut() = spec.app_title.clone();
        }
        state.popup.set(spec.popup);
        state.layer.set(spec.layer_shown()); // (stage 21: no keyboard where it isn't focusable)
        let mut style = if spec.popup.is_some() || spec.layer.is_some() {
            NSWindowStyleMask::Borderless // (a panel: no frame, nothing to minimize it to)
        } else if spec.undecorated {
            NSWindowStyleMask::Borderless | NSWindowStyleMask::Miniaturizable
        } else {
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable
        };
        if spec.resizable && spec.popup.is_none() && spec.layer.is_none() {
            style |= NSWindowStyleMask::Resizable;
        }
        // (stage 20) A dialog's Close alone: not miniaturizable (its button disabled, ⌘M doing nothing); its zoom
        // button disabled below.
        if !spec.minimizable {
            style.remove(NSWindowStyleMask::Miniaturizable);
        }
        let (width, height) = (spec.width.0.max(1.0) as f64, spec.height.0.max(1.0) as f64);
        let window =
            KompozWindow::new(mtm, style, width, height, layer::takes_keys(spec.layer.as_ref(), spec.focusable));
        let view = KompozView::new(mtm, state, width, height);
        if spec.transparent {
            // (stage 20) Its view in a container of its own: what its backdrop's visual effect view goes under.
            let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height));
            let container = NSView::initWithFrame(mtm.alloc(), frame);
            container.setAutoresizesSubviews(true);
            view.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            container.addSubview(&view);
            window.setContentView(Some(&container));
            *state.container.borrow_mut() = Some(container);
        } else {
            state.container.borrow_mut().take();
            window.setContentView(Some(&view));
        }
        window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
        window.makeFirstResponder(Some(&view));
        state.maximizable.set(spec.maximizable);
        window.setTitle(&NSString::from_str(&spec.title));
        window.setAcceptsMouseMovedEvents(true);
        window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);
        if spec.transparent {
            window.setOpaque(false);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
        }
        // (stage 20) An undecorated transparent window's shadow is macOS's own, of what the window paints (its
        // rounded corners too): there with `shadow`, none without it. (stage 21) A layer window's too: outside its
        // frame, which stays where its layer says.
        if spec.undecorated && spec.transparent && spec.popup.is_none() {
            window.setHasShadow(spec.shadow.is_some());
        }
        if spec.always_on_top {
            window.setLevel(NSFloatingWindowLevel);
        }
        // A tray icon's panel: above the other windows as a menu is, on every space, out of the Window menu and
        // the window cycling.
        if spec.popup.is_some() {
            window.setLevel(NSPopUpMenuWindowLevel);
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Transient
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
        }
        // A layer window: at its level, on every space and kept there (not moved by Mission Control), out of the
        // window cycling.
        if let Some(l) = &spec.layer {
            window.setLevel(layer::layer_window_level(l.level));
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
        }
        let dragged: Vec<Retained<NSString>> = [
            types::FILE_URL,
            types::URL,
            types::STRING,
            types::LEGACY_STRING,
            types::HTML,
            types::PNG,
            types::TIFF,
            kompoz_ui::clipboard::MIMETYPE_TEXT_URILIST,
        ]
        .iter()
        .map(|t| NSString::from_str(t))
        .collect();
        view.registerForDraggedTypes(&NSArray::from_retained_slice(&dragged));
        *state.window.borrow_mut() = Some(window.clone());
        *state.view.borrow_mut() = Some(view.clone());
        state.apply_zoom_button();
        match spec.position {
            _ if spec.popup.is_some_and(|p| p.anchor.is_some()) => self.place_popup(),
            _ if spec.layer.is_some() => self.place_layer_window(),
            Some((x, y)) => self.set_position(x.0.round() as i32, y.0.round() as i32),
            None => window.center(),
        }
        state.frame_changed(&view);
        state.backdrop.set(spec.backdrop);
        state.corner_radius.set(if spec.undecorated && spec.transparent { spec.corner_radius.0.max(0.0) } else { 0.0 });
        state.effect.borrow_mut().take();
        state.apply_backdrop();
        state.refresh_rate.set(services::refresh_rate(window.screen().as_deref()));
        *state.link.borrow_mut() = DisplayLink::new(&view, &state.tick);
        if state.link.borrow().is_none() {
            log("kompoz: macOS: no display link: frames paced by the app's clock alone");
        }
        if spec.minimized {
            window.orderFront(None);
            window.miniaturize(None);
        } else if spec.focusable && layer::keys_on_open(spec.layer.as_ref()) {
            window.makeKeyAndOrderFront(None);
            #[allow(deprecated)]
            // (macOS 14's `activate` asks rather than takes; a program started from a shell needs this)
            self.shared.app.activateIgnoringOtherApps(true);
        } else {
            window.orderFront(None);
        }
        match spec.placement {
            WindowPlacement::Maximized if !window.isZoomed() => state.zoom_by_app(&window),
            WindowPlacement::Fullscreen => window.toggleFullScreen(None),
            _ => {}
        }
        state.push(Event::Shown);
        accessibility::opened(state);
        let layer: &objc2_quartz_core::CAMetalLayer = view.metal_layer();
        let size = state.size.clone();
        Ok(Surface {
            metal: Some(MetalSurface { layer: NonNull::new(layer as *const _ as *mut c_void).ok_or("no layer")? }),
            drawable_size: Some(Box::new(move || size.get())),
            pipeline_cache: None,
            transparent: false,
            gpu_only: false,
        })
    }

    /// The window gone: its display link stopped, its delegate taken away, closed (the view and the window let go;
    /// the device presenting to its layer went before).
    fn close_window(&mut self) {
        self.state.link.borrow_mut().take();
        self.state.waiting_since.set(None);
        accessibility::closed(&self.state);
        let window = self.state.window.borrow_mut().take();
        let view = self.state.view.borrow_mut().take();
        self.state.last_mouse.borrow_mut().take();
        self.state.last_press.borrow_mut().take();
        self.state.effect.borrow_mut().take();
        self.state.container.borrow_mut().take();
        if let Some(window) = window {
            window.setDelegate(None);
            window.orderOut(None);
            window.close();
        }
        drop(view);
    }

    /// An alert.
    fn show_error(&mut self, message: &str) {
        services::show_error(self.shared.mtm, &self.state.title.borrow(), message);
    }

    /// Whether the window's screen shows Display P3.
    fn wide_color_gamut(&self) -> bool {
        const DISPLAY_GAMUT_P3: isize = 2; // (NSDisplayGamutP3)
        let screen = self.window().and_then(|w| w.screen()).or_else(|| NSScreen::mainScreen(self.shared.mtm));
        // SAFETY: NSScreen's canRepresentDisplayGamut: (macOS 10.12), an NSInteger in, a BOOL out.
        screen.is_some_and(|s| unsafe { objc2::msg_send![&*s, canRepresentDisplayGamut: DISPLAY_GAMUT_P3] })
    }

    /// (stage 17 V7) The window's screen's EDR: HDR where its potential headroom passes 1 (an XDR or HDR display;
    /// Apple's EDR maps SDR white to 1.0, the peak to the headroom), SDR white taken as BT.2408's 203 cd/m².
    fn hdr_capabilities(&self) -> kompoz_ui::platform::HdrCapabilities {
        let mtm = self.shared.mtm;
        let screen = self.window().and_then(|w| w.screen()).or_else(|| NSScreen::mainScreen(mtm));
        // SAFETY: NSScreen's EDR getter (macOS 10.15), a plain CGFloat.
        let headroom: f64 = screen
            .as_ref()
            .map_or(1.0, |s| unsafe { objc2::msg_send![s, maximumPotentialExtendedDynamicRangeColorComponentValue] });
        if headroom > 1.0 || self.option("KOMPOZ_HDR").as_deref() == Some("1") {
            let peak = if headroom > 1.0 { 203.0 * headroom as f32 } else { 1000.0 };
            // SAFETY: the same for what it shows now (told by the screen parameters' notification as it changes).
            let now: f64 = screen
                .map_or(0.0, |s| unsafe { objc2::msg_send![&*s, maximumExtendedDynamicRangeColorComponentValue] });
            kompoz_ui::platform::HdrCapabilities {
                hdr_sdr_ratio: if headroom > 1.0 { now as f32 } else { 0.0 },
                ..kompoz_ui::platform::HdrCapabilities::hdr(peak, 203.0)
            }
        } else {
            kompoz_ui::platform::HdrCapabilities::default()
        }
    }

    /// Points are the view's; the scale (px per dp, px per point) the backing scale or `KOMPOZ_SCALE`; the safe area
    /// what a full-screen window leaves around a camera housing.
    fn metrics(&self) -> Metrics {
        let (w, h) = self.state.size.get();
        let (pw, ph) = self.state.points.get();
        let scale = self.state.px_per_point.get() as f32;
        // (macOS 11's: before it, none but the window.)
        let view = self.state.view().filter(|v| v.respondsToSelector(objc2::sel!(safeAreaInsets)));
        let safe_area = view.map(|v| {
            let insets = v.safeAreaInsets();
            Rect::new(insets.left as f32, insets.top as f32, (pw - insets.right) as f32, (ph - insets.bottom) as f32)
        });
        Metrics {
            pixel_width: w,
            pixel_height: h,
            point_width: pw.round() as i32,
            point_height: ph.round() as i32,
            scale,
            point_to_px: scale,
            font_scale: self
                .option("KOMPOZ_FONT_SCALE")
                .and_then(|v| v.trim().parse::<f32>().ok())
                .map(|s| s.max(0.5))
                .unwrap_or(1.0),
            refresh_rate: self.state.refresh_rate.get(),
            safe_area: safe_area.or(Some(Rect::new(0.0, 0.0, pw as f32, ph as f32))),
            dark_theme: self.shared.dark.get(),
            language: preferred_language().unwrap_or_default(),
            // (The system's title bar: AppKit draws it.)
            title_bar: None,
            shadow_margin: [0; 4], // (the system draws the shadow: `WindowSpec::shadow`)
        }
    }

    fn pixel_size(&self) -> (i32, i32) {
        self.state.size.get()
    }

    /// The content resized to `width` × `height` points.
    fn set_window_size(&mut self, width: i32, height: i32) {
        if let Some(window) = self.window() {
            window.setContentSize(NSSize::new(width.max(1) as f64, height.max(1) as f64));
            self.place_popup(); // (a panel at the bottom grows upwards; at the top it stays under the menu bar)
            self.place_layer_window();
        }
    }

    /// A trackpad or a mouse is a fine pointer, and a Mac has a keyboard; a microphone and a camera as AVFoundation
    /// finds them.
    fn media(&mut self, probe: bool) -> MediaInfo {
        if probe && self.shared.probed.get().is_none() {
            self.shared.probed.set(Some(services::probe_media()));
        }
        let (microphone, camera) = self.shared.probed.get().unwrap_or((false, false));
        MediaInfo {
            pointer_precision: PointerPrecision::Fine,
            physical_keyboard: true,
            has_microphone: microphone,
            has_camera: camera,
            ..MediaInfo::default()
        }
    }

    fn attach(&mut self, _: &KompozHost) -> Rc<dyn PlatformCallbacks> {
        Rc::new(MacCallbacks { shared: self.shared.clone(), state: self.state.clone() })
    }

    /// (stage 20) The system's double click time (`NSEvent.doubleClickInterval`: System Settings > Accessibility >
    /// Pointer Control's double-click speed) as the double tap's timeout, read with each metrics update (AppKit
    /// tells no change of it); the rest Compose's at the host's density.
    fn metrics_updated(&mut self, host: &KompozHost) {
        let base = ViewConfiguration::for_density(host.density());
        let seconds = NSEvent::doubleClickInterval();
        let ms = if seconds.is_finite() && seconds > 0.0 {
            (seconds * 1000.0).round().clamp(1.0, 5000.0) as u64
        } else {
            500
        };
        let double_tap = std::time::Duration::from_millis(ms);
        host.set_view_configuration(ViewConfiguration {
            double_tap_timeout: double_tap,
            double_tap_min_time: base.double_tap_min_time.min(double_tap),
            ..base
        });
    }

    /// The accent's palette (the dynamic colors' seed) from the start.
    fn started(&mut self, host: &KompozHost) {
        host.set_dynamic_tonal_palette(self.shared.accent.get().map(DynamicTonalPalette::from_seed));
    }

    /// The accent changed: its palette; assistive technologies asked: their actions performed on the host's nodes.
    fn handled(&mut self, host: &KompozHost, event: &Event) {
        match event {
            Event::AccentChanged => {
                host.set_dynamic_tonal_palette(self.shared.accent.get().map(DynamicTonalPalette::from_seed));
            }
            Event::AccessibilityRequest => {
                for (id, action) in self.state.a11y.take_requests() {
                    host.perform_semantics_action(id, action);
                }
            }
            _ => {}
        }
    }

    /// The display kept awake while the host asks (any window's: an IOKit assertion); the semantics tree published
    /// to NSAccessibility as it changed.
    fn composed(&mut self, host: &KompozHost, redraw: bool, frame_time: i64) {
        let on = host.keep_screen_on() && self.window().is_some();
        if self.state.keep_on.replace(on) != on {
            self.shared.keep_display_awake();
        }
        accessibility::publish(&self.state, host, redraw, frame_time);
    }

    /// A frame more while NSAccessibility has a tree still to publish.
    fn wants_frames(&self) -> bool {
        self.state.a11y.dirty()
    }

    fn take_drop_entry(&mut self) -> Option<ClipEntry> {
        self.state.drop_entry.borrow_mut().take()
    }

    fn drop_done(&mut self, taken: bool) {
        self.shared.drop_taken.set(Some(taken));
    }

    /// Reduce motion (Accessibility > Display): the app's animations end at once while it is on.
    fn motion_duration_scale(&self) -> Option<MotionDurationScale> {
        let reduce = self.shared.reduce_motion.clone();
        Some(MotionDurationScale::from_fn(move || if reduce.get() { 0.0 } else { 1.0 }))
    }

    fn set_title(&mut self, title: &str) {
        *self.state.title.borrow_mut() = title.to_string();
        if let Some(window) = self.window() {
            window.setTitle(&NSString::from_str(title));
        }
    }

    fn set_window_secure(&mut self, on: bool) {
        if let Some(window) = self.window() {
            window.setSharingType(if on { NSWindowSharingType::None } else { NSWindowSharingType::ReadOnly });
        }
    }

    /// Zoomed (AppKit's maximized), full screen (its own space), or neither.
    fn set_placement(&mut self, placement: WindowPlacement) {
        let Some(window) = self.window() else { return };
        let full = self.state.placement.get() == WindowPlacement::Fullscreen;
        match placement {
            WindowPlacement::Fullscreen if !full => window.toggleFullScreen(None),
            WindowPlacement::Fullscreen => {}
            _ if full => window.toggleFullScreen(None), // (then zoomed or not as it was before)
            WindowPlacement::Maximized if !window.isZoomed() => self.state.zoom_by_app(&window),
            WindowPlacement::Floating if window.isZoomed() => self.state.zoom_by_app(&window),
            _ => {}
        }
    }

    fn set_minimized(&mut self, minimized: bool) {
        if let Some(window) = self.window() {
            if minimized {
                window.miniaturize(None);
            } else {
                window.deminiaturize(None);
            }
        }
    }

    /// What the app asks of its window from its content (`WindowDraggableArea`'s move): dragged by the Window Server
    /// from the primary button's press that started it (`performWindowDragWithEvent:`: it returns at once and the
    /// release may never reach the view, so the press is let go here), minimized, zoomed or unzoomed, closed (the
    /// app's close request, as the close button's); macOS has no window manager's menu: nothing then.
    fn window_action(&mut self, action: WindowAction, _x: f32, _y: f32) {
        let Some(window) = self.window() else { return };
        match action {
            WindowAction::Move => {
                let Some(event) = self.state.last_press.borrow().clone() else { return };
                let mut held = self.state.held.get();
                held.let_go(); // (the release, if it comes after the Window Server's drag, is left out)
                self.state.held.set(held);
                window.performWindowDragWithEvent(&event);
                let (x, y) = self.state.last_point.get();
                let (modifiers, time) = (modifiers_of(&event), time_of(&event));
                self.state.push(Event::MouseUp { x, y, button: MouseButton::Left, modifiers, time });
            }
            WindowAction::Resize(edge) => {
                self.state.start_resize(edge);
                let (x, y) = self.state.last_point.get();
                let Some(event) = self.state.last_press.borrow().clone() else { return };
                let (modifiers, time) = (modifiers_of(&event), time_of(&event));
                self.state.push(Event::MouseUp { x, y, button: MouseButton::Left, modifiers, time });
            }
            WindowAction::Minimize => window.miniaturize(None),
            WindowAction::ToggleMaximize => window.zoom(None),
            WindowAction::Close => self.state.push(Event::CloseRequest),
            WindowAction::Menu => {}
            WindowAction::CaptionDoubleClick => {} // (the core's: what the system's settings say)
        }
    }

    /// (stage 20) What a double click on a title bar does as System Settings say (Desktop & Dock's "Double-click a
    /// window's title bar to": `AppleActionOnDoubleClick`, Zoom by default; "Do Nothing" none).
    fn caption_double_click(&self) -> Option<WindowAction> {
        let defaults = objc2_foundation::NSUserDefaults::standardUserDefaults();
        let action = defaults.stringForKey(&NSString::from_str("AppleActionOnDoubleClick")).map(|s| s.to_string());
        caption_double_click_of(action.as_deref())
    }

    /// Its frame's top left to `x`, `y` points of the desktop's space (from the first screen's top left, down: AWT's
    /// and X11's; AppKit's y goes up from that screen's bottom).
    fn set_position(&mut self, x: i32, y: i32) {
        let Some(window) = self.window() else { return };
        let top = services::primary_screen_height(self.shared.mtm);
        window.setFrameTopLeftPoint(NSPoint::new(x as f64, top - y as f64));
    }

    /// Restored if minimized, ordered to the front and made key, the app activated.
    fn to_front(&mut self) {
        let Some(window) = self.window() else { return };
        if window.isMiniaturized() {
            window.deminiaturize(None);
        }
        window.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        self.shared.app.activateIgnoringOtherApps(true);
    }

    fn set_resizable(&mut self, resizable: bool) {
        let Some(window) = self.window() else { return };
        let mut style = window.styleMask();
        style.set(NSWindowStyleMask::Resizable, resizable);
        window.setStyleMask(style);
    }

    /// (stage 20) Miniaturizable or not (a panel or a layer never is), its zoom button enabled or not (while it is
    /// picture-in-picture, the style it goes back to).
    fn set_window_buttons(&mut self, minimizable: bool, maximizable: bool) {
        self.state.maximizable.set(maximizable);
        let Some(window) = self.window() else { return };
        if self.state.popup.get().is_none() && self.state.layer.get().is_none() {
            #[cfg(feature = "picture-in-picture")]
            if let Some(pip) = self.state.pip.borrow_mut().as_mut() {
                pip.style.set(NSWindowStyleMask::Miniaturizable, minimizable);
                return;
            }
            let mut style = window.styleMask();
            style.set(NSWindowStyleMask::Miniaturizable, minimizable);
            window.setStyleMask(style);
        }
        self.state.apply_zoom_button();
    }

    /// (stage 19) AppKit's `contentMinSize` (points), kept for a window made again and while picture-in-picture is
    /// left.
    fn set_min_size(&mut self, size: Option<(i32, i32)>) {
        self.state.min_size.set(size);
        if let Some(window) = self.window()
            && !self.state.in_pip()
        {
            let (w, h) = size.unwrap_or((0, 0));
            window.setContentMinSize(NSSize::new(w as f64, h as f64));
        }
    }

    fn grows_to_min_size(&self) -> bool {
        true
    }

    fn set_always_on_top(&mut self, on_top: bool) {
        if let Some(window) = self.window() {
            window.setLevel(if on_top { NSFloatingWindowLevel } else { NSNormalWindowLevel });
        }
    }

    /// A layer window put where its layer now says (its content's layout direction changed), the window kept.
    fn place_layer(&mut self, layer: &crate::app::LayerSpec) {
        if self.state.layer.get().is_some() {
            self.state.layer.set(Some(*layer));
            self.place_layer_window();
        }
    }

    /// (stage 20) An NSVisualEffectView behind the app's view of a transparent window, its material the backdrop's.
    fn set_backdrop(&mut self, backdrop: &WindowBackdrop) {
        self.state.backdrop.set(*backdrop);
        self.state.apply_backdrop();
    }

    fn backdrop_shown(&self) -> bool {
        self.state.backdrop_shown()
    }

    #[cfg(feature = "picture-in-picture")]
    fn picture_in_picture_support(&self) -> crate::app::PipChange {
        crate::app::PipChange::InPlace
    }

    #[cfg(feature = "picture-in-picture")]
    fn set_picture_in_picture(&mut self, pip: Option<&crate::app::PipWindow>) {
        self.state.picture_in_picture(pip);
    }

    /// The app's icon in the Dock (a Mac's windows show none of their own): the root window's, else the first
    /// window's that has one, else the bundle's (`Shared::dock_icon`).
    fn set_icon(&mut self, icon: Option<&TrayImage>) {
        self.shared.set_window_icon(self.state.id, icon.cloned());
    }

    /// The window's menus in the menu bar while it is key (AppKit's: between the app menu and the Window menu); their
    /// clicks come back as `MenuBarItem`, their shortcuts AppKit's key equivalents.
    fn set_menu_bar(&mut self, menus: Option<&[TrayMenuItem]>) -> crate::app::MenuBarShown {
        *self.state.menus.borrow_mut() = menus.map(|m| m.to_vec());
        self.shared.menus_changed();
        crate::app::MenuBarShown::Native
    }

    /// (stage 20) AppKit's menus (`NSMenu`); no floating toolbar.
    fn shows_context_menus(&self, style: kompoz_ui::context_menu::PlatformContextMenuStyle) -> bool {
        style == kompoz_ui::context_menu::PlatformContextMenuStyle::Menu
    }

    /// (stage 20) 16 points at the window's backing scale (what AppKit's menus show).
    fn context_menu_icon_size(&self) -> i32 {
        (16.0 * self.state.px_per_point()).round() as i32
    }

    /// (stage 20) Shown on the main queue's next turn (`Shared::show_context_menu`).
    fn show_context_menu(
        &mut self,
        id: u64,
        anchor: Rect,
        _style: kompoz_ui::context_menu::PlatformContextMenuStyle,
        dark: bool,
        items: &[TrayMenuItem],
    ) {
        self.shared.show_context_menu(self.state.id, id, anchor, dark, items.to_vec());
    }

    fn dismiss_context_menu(&mut self, id: u64) {
        self.shared.dismiss_context_menu(id);
    }

    /// Its frame's top left, points of the desktop's space (from the first screen's top left, down).
    fn window_position(&self) -> Option<(i32, i32)> {
        let window = self.window()?;
        let f = window.frame();
        let top = services::primary_screen_height(self.shared.mtm) - (f.origin.y + f.size.height);
        Some((f.origin.x.round() as i32, top.round() as i32))
    }

    fn window_placement(&self) -> Option<WindowPlacement> {
        self.window().map(|_| self.state.placement.get())
    }

    /// The screen it is on (the main one before it is open), its size in points.
    fn screen_size(&self) -> Option<(i32, i32)> {
        let f = self.screen()?.frame();
        Some((f.size.width.round() as i32, f.size.height.round() as i32))
    }

    /// The screen's visible frame (the menu bar and the Dock left out), in the desktop's space.
    fn screen_area(&self) -> Option<(i32, i32, i32, i32)> {
        let v = self.screen()?.visibleFrame();
        let top = services::primary_screen_height(self.shared.mtm) - (v.origin.y + v.size.height);
        Some((v.origin.x.round() as i32, top.round() as i32, v.size.width.round() as i32, v.size.height.round() as i32))
    }
}

#[cfg(test)]
mod caption_double_click_tests {
    use super::*;

    #[test]
    fn a_title_bars_double_click_does_what_system_settings_say() {
        assert_eq!(caption_double_click_of(None), Some(WindowAction::ToggleMaximize));
        assert_eq!(caption_double_click_of(Some("Maximize")), Some(WindowAction::ToggleMaximize));
        assert_eq!(caption_double_click_of(Some("Fill")), Some(WindowAction::ToggleMaximize));
        assert_eq!(caption_double_click_of(Some("Minimize")), Some(WindowAction::Minimize));
        assert_eq!(caption_double_click_of(Some("None")), None);
    }
}
