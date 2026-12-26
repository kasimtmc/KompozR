//! (stage 17 A1) What a video player asks of the activity's window, scoped to a layout as `keep_screen_on` is (each
//! counted by the host while it is in the tree, the platform told as the host's answer changes after each frame;
//! with several, the last one laid out wins; with none, the window is as it was):
//!
//! - [`screen_brightness`](Modifier::screen_brightness): the window's screen brightness (Android's
//!   `WindowManager.LayoutParams.screenBrightness`; [`WindowManagerLayoutParams::BRIGHTNESS_OVERRIDE_NONE`] the
//!   user's);
//! - [`screen_orientation`](Modifier::screen_orientation): the orientation the activity asks for (Android's
//!   `setRequestedOrientation`, an `ActivityInfo.SCREEN_ORIENTATION_*`), the activity's own again after it;
//! - [`hide_system_bars`](Modifier::hide_system_bars): the system bars hidden, immersive (androidx's
//!   `WindowInsetsControllerCompat.hide(systemBars())` with `BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE`: a swipe shows
//!   them for a while);
//! - [`window_color_mode`](Modifier::window_color_mode): the colors the window shows (Android's `Window.colorMode`, an
//!   `ActivityInfo.COLOR_MODE_*`): on macOS and the web too;
//! - [`picture_in_picture_source_rect_hint`](Modifier::picture_in_picture_source_rect_hint): the layout whose bounds
//!   are picture-in-picture's source rect hint, and its aspect ratio, where the activity's parameters set none
//!   (Android's Compose guidance's `onGloballyPositioned { setSourceRectHint(…) }`), kept up to date as it moves.
//!
//! And the activity's window side ([`HostWindow`], the host's activity's): picture-in-picture entered and its
//! parameters set through the platform, its requested orientation. Android's (KompozActivity): elsewhere these do
//! nothing — a desktop's window has no brightness of its own and isn't turned; its fullscreen is
//! `WindowState.placement` — see docs/limits.md.

use crate::configuration::Resources;
use crate::edge_to_edge::{EdgeToEdgeStyle, SystemBarStyle};
use crate::layout::LayoutCoordinates;
use crate::modifier::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle};
use crate::node::Owner;
use crate::platform::PlatformHandle;
use kompoz_graphics::IntRect;
use kompoz_lifecycle::{ActivityInfo, ActivityWindow, PictureInPictureParams};
use kompoz_runtime::named;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// `android.view.WindowManager.LayoutParams`'s screen brightness values.
///
/// Kotlin: `WindowManager.LayoutParams`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowManagerLayoutParams;

impl WindowManagerLayoutParams {
    /// The user's brightness (no override).
    pub const BRIGHTNESS_OVERRIDE_NONE: f32 = -1.0;
    /// The screen at its dimmest.
    pub const BRIGHTNESS_OVERRIDE_OFF: f32 = 0.0;
    /// The screen at its brightest.
    pub const BRIGHTNESS_OVERRIDE_FULL: f32 = 1.0;
}

/// Which system bars [`hide_system_bars`](Modifier::hide_system_bars) hides (androidx's `WindowInsetsCompat.Type`'s
/// `systemBars()`, `statusBars()`, `navigationBars()`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum SystemBarsType {
    /// The status bar, the navigation bar and the caption bar.
    #[default]
    SystemBars,
    StatusBars,
    NavigationBars,
}

/// How hidden system bars come back (androidx's `WindowInsetsControllerCompat.BEHAVIOR_*`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum SystemBarsBehavior {
    /// Shown for a while by a swipe from the edge, over the app (immersive: `BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE`).
    #[default]
    ShowTransientBarsBySwipe,
    /// Shown again for good by a touch or a swipe, as the system decides (`BEHAVIOR_DEFAULT`).
    Default,
}

/// The window's controls a layout asks for while it is in the tree.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum WindowControl {
    Brightness(f32),
    Orientation(i32),
    HideSystemBars(SystemBarsType, SystemBarsBehavior),
    /// Picture-in-picture's source: the layout's bounds in the window (none until it is placed).
    PipSource(Option<IntRect>),
    ColorMode(i32),
}

impl WindowControl {
    fn kind(&self) -> u8 {
        match self {
            WindowControl::Brightness(_) => 0,
            WindowControl::Orientation(_) => 1,
            WindowControl::HideSystemBars(..) => 2,
            WindowControl::PipSource(_) => 3,
            WindowControl::ColorMode(_) => 4,
        }
    }
}

/// The window's controls in the tree, in the order they were laid out (an owner's).
#[derive(Default)]
pub(crate) struct WindowControls {
    controls: Vec<(usize, WindowControl)>,
}

impl WindowControls {
    /// `key`'s control, now `control` (kept where it was: the order is the one they came in).
    pub(crate) fn set(&mut self, key: usize, control: Option<WindowControl>) {
        match control {
            Some(c) => match self.controls.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = c,
                None => self.controls.push((key, c)),
            },
            None => self.controls.retain(|(k, _)| *k != key),
        }
    }

    /// The last one of a kind.
    fn last(&self, kind: u8) -> Option<WindowControl> {
        self.controls.iter().rev().map(|(_, c)| *c).find(|c| c.kind() == kind)
    }

    pub(crate) fn brightness(&self) -> Option<f32> {
        match self.last(0) {
            Some(WindowControl::Brightness(b)) => Some(b),
            _ => None,
        }
    }

    pub(crate) fn orientation(&self) -> Option<i32> {
        match self.last(1) {
            Some(WindowControl::Orientation(o)) => Some(o),
            _ => None,
        }
    }

    pub(crate) fn hidden_system_bars(&self) -> Option<(SystemBarsType, SystemBarsBehavior)> {
        match self.last(2) {
            Some(WindowControl::HideSystemBars(t, b)) => Some((t, b)),
            _ => None,
        }
    }

    pub(crate) fn color_mode(&self) -> Option<i32> {
        match self.last(4) {
            Some(WindowControl::ColorMode(m)) => Some(m),
            _ => None,
        }
    }

    /// The last placed source's bounds.
    pub(crate) fn pip_source(&self) -> Option<IntRect> {
        self.controls.iter().rev().find_map(|(_, c)| match c {
            WindowControl::PipSource(Some(r)) => Some(*r),
            _ => None,
        })
    }
}

/// The window's controls a layout asks for while it is in the tree (see the module).
#[named]
impl Modifier {
    /// The window's screen brightness while the layout is in the tree: 0 (dimmest) to 1 (brightest), or
    /// [`WindowManagerLayoutParams::BRIGHTNESS_OVERRIDE_NONE`] (the user's); the user's again after it (Android's
    /// `WindowManager.LayoutParams.screenBrightness`: a video player's brightness gesture).
    pub fn screen_brightness(self, brightness: f32) -> Modifier {
        let b =
            if brightness < 0.0 { WindowManagerLayoutParams::BRIGHTNESS_OVERRIDE_NONE } else { brightness.min(1.0) };
        self.then_element(WindowControlElement { control: WindowControl::Brightness(b) })
    }

    /// The orientation the activity asks for while the layout is in the tree (an `ActivityInfo`
    /// `SCREEN_ORIENTATION_*`: a video's `SENSOR_LANDSCAPE`); the activity's own again after it (Android's
    /// `setRequestedOrientation`).
    pub fn screen_orientation(self, orientation: i32) -> Modifier {
        self.then_element(WindowControlElement { control: WindowControl::Orientation(orientation) })
    }

    /// The system bars hidden while the layout is in the tree (immersive: `types` hidden, shown again as
    /// `behavior` says), shown again after it (androidx's `WindowInsetsControllerCompat.hide`).
    pub fn hide_system_bars(
        self,
        #[default(SystemBarsType::SystemBars)] types: SystemBarsType,
        #[default(SystemBarsBehavior::ShowTransientBarsBySwipe)] behavior: SystemBarsBehavior,
    ) -> Modifier {
        self.then_element(WindowControlElement { control: WindowControl::HideSystemBars(types, behavior) })
    }

    /// The colors the window shows while the layout is in the tree (Android's `Window.colorMode`):
    /// `ActivityInfo::COLOR_MODE_WIDE_COLOR_GAMUT` for Display P3, where the display and the platform show it (a photo
    /// viewer's: a Display P3 photo's colors past sRGB's are clipped otherwise); sRGB content looks the same. sRGB
    /// again after it. Its frames are drawn in half floats and encoded whole, so a screen that shows no photos
    /// does without it.
    pub fn window_color_mode(self, color_mode: i32) -> Modifier {
        self.then_element(WindowControlElement { control: WindowControl::ColorMode(color_mode) })
    }

    /// The layout's bounds in the window are picture-in-picture's source rect hint — what entering it animates
    /// from — and its aspect ratio, where the activity's parameters set none; followed as it moves.
    pub fn picture_in_picture_source_rect_hint(self) -> Modifier {
        self.then_element(WindowControlElement { control: WindowControl::PipSource(None) })
    }
}

#[derive(PartialEq)]
struct WindowControlElement {
    control: WindowControl,
}

impl ModifierNodeElement for WindowControlElement {
    type Node = WindowControlNode;
    fn create(&self) -> WindowControlNode {
        WindowControlNode { control: self.control, handle: None, owner: Weak::new() }
    }
    fn update(&self, node: &mut WindowControlNode) {
        // (a source keeps its bounds until it is placed again)
        if !matches!((node.control, self.control), (WindowControl::PipSource(_), WindowControl::PipSource(_))) {
            node.control = self.control;
        }
        node.publish();
    }
    fn name(&self) -> &'static str {
        match self.control {
            WindowControl::Brightness(_) => "screenBrightness",
            WindowControl::Orientation(_) => "screenOrientation",
            WindowControl::HideSystemBars(..) => "hideSystemBars",
            WindowControl::PipSource(_) => "pictureInPictureSourceRectHint",
            WindowControl::ColorMode(_) => "windowColorMode",
        }
    }
}

/// The node of the window's controls: its control known to the host while it is attached.
pub struct WindowControlNode {
    control: WindowControl,
    handle: Option<NodeHandle>,
    owner: Weak<Owner>,
}

impl WindowControlNode {
    fn key(&self) -> usize {
        self as *const WindowControlNode as usize
    }

    fn publish(&self) {
        if self.handle.as_ref().is_some_and(NodeHandle::is_attached)
            && let Some(owner) = self.owner.upgrade()
        {
            owner.window_controls.borrow_mut().set(self.key(), Some(self.control));
        }
    }
}

impl ModifierNode for WindowControlNode {
    crate::node_capabilities!(global_position_aware);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
        self.owner = cx.layout_node().and_then(|n| n.owner()).map(|o| Rc::downgrade(&o)).unwrap_or_default();
        self.publish();
    }

    fn on_detach(&mut self, _: &NodeCx) {
        if let Some(owner) = self.owner.upgrade() {
            owner.window_controls.borrow_mut().set(self.key(), None);
        }
        self.handle = None;
        self.owner = Weak::new();
    }
}

impl crate::layout::GlobalPositionAwareModifierNode for WindowControlNode {
    fn on_globally_positioned(&mut self, coordinates: &LayoutCoordinates) {
        if !matches!(self.control, WindowControl::PipSource(_)) {
            return;
        }
        let b = coordinates.bounds_in_window();
        let rect =
            IntRect::new(b.left.round() as i32, b.top.round() as i32, b.right.round() as i32, b.bottom.round() as i32);
        let placed = (rect.right > rect.left && rect.bottom > rect.top).then_some(rect);
        if self.control != WindowControl::PipSource(placed) {
            self.control = WindowControl::PipSource(placed);
            self.publish();
        }
    }
}

/// The host's activity's window (its [`ActivityWindow`]): picture-in-picture entered through the platform with the
/// activity's parameters and the tree's source, the orientation the activity asks for kept for the platform.
pub(crate) struct HostWindow {
    pub(crate) platform: PlatformHandle,
    pub(crate) owner: Weak<Owner>,
    /// The orientation the activity asked for (`SCREEN_ORIENTATION_UNSET`: none, its own).
    pub(crate) orientation: Cell<i32>,
    /// The activity's parameters, as last set.
    pub(crate) params: RefCell<Option<PictureInPictureParams>>,
    /// The system bars' styles the app enabled edge to edge with (none: the activity's own, the defaults), and
    /// what they made of the resources last (told the platform as it changes).
    pub(crate) edge_to_edge: RefCell<Option<(SystemBarStyle, SystemBarStyle)>>,
    pub(crate) edge_to_edge_told: Cell<Option<EdgeToEdgeStyle>>,
    /// The host's resources now (its configuration and display metrics), for the styles' `detect_dark_mode`.
    pub(crate) resources: Box<dyn Fn() -> Resources>,
}

impl HostWindow {
    /// Edge to edge with these styles from now on (androidx's `enableEdgeToEdge`): the platform told their look now
    /// and again as the configuration changes ([`configuration_changed`](Self::configuration_changed)).
    pub(crate) fn enable_edge_to_edge(&self, status_bar_style: SystemBarStyle, navigation_bar_style: SystemBarStyle) {
        *self.edge_to_edge.borrow_mut() = Some((status_bar_style, navigation_bar_style));
        self.edge_to_edge_told.set(None);
        self.configuration_changed();
    }

    /// The host's configuration may have changed: the styles' look worked out again (androidx's view listening to
    /// configuration changes), the platform told if it changed.
    pub(crate) fn configuration_changed(&self) {
        let style = match &*self.edge_to_edge.borrow() {
            Some((status, navigation)) => EdgeToEdgeStyle::of(status, navigation, &(self.resources)()),
            None => return,
        };
        if self.edge_to_edge_told.get() != Some(style) {
            self.edge_to_edge_told.set(Some(style));
            self.platform.get().enable_edge_to_edge(style);
        }
    }

    /// A frame asked for (the platform is told after it).
    fn wake(&self) {
        if let Some(waker) = self.platform.get().waker() {
            waker();
        }
    }

    pub(crate) fn source(&self) -> Option<IntRect> {
        self.owner.upgrade().and_then(|o| o.window_controls.borrow().pip_source())
    }
}

impl ActivityWindow for HostWindow {
    fn enter_picture_in_picture_mode(&self, params: &PictureInPictureParams) -> bool {
        *self.params.borrow_mut() = Some(params.clone());
        self.platform.get().enter_picture_in_picture(&params.with_source(self.source()))
    }

    fn set_picture_in_picture_params(&self, params: &PictureInPictureParams) {
        // (told the platform after the frame, with the tree's source: `KompozHost::picture_in_picture_params`)
        *self.params.borrow_mut() = Some(params.clone());
        self.wake();
    }

    fn max_num_picture_in_picture_actions(&self) -> i32 {
        self.platform.get().max_picture_in_picture_actions()
    }

    fn set_recents_screenshot_enabled(&self, enabled: bool) {
        self.platform.get().set_recents_screenshot_enabled(enabled);
    }

    fn requested_orientation(&self) -> i32 {
        let asked = self.owner.upgrade().and_then(|o| o.window_controls.borrow().orientation());
        match asked {
            Some(o) => o,
            None if self.orientation.get() != ActivityInfo::SCREEN_ORIENTATION_UNSET => self.orientation.get(),
            None => self.platform.get().requested_orientation(),
        }
    }

    fn set_requested_orientation(&self, orientation: i32) {
        self.orientation.set(orientation);
        self.wake();
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_lifecycle::ActivityInfo;

    #[test]
    fn the_last_laid_out_of_a_kind_wins() {
        let mut c = WindowControls::default();
        assert_eq!((c.brightness(), c.orientation(), c.hidden_system_bars(), c.pip_source()), (None, None, None, None));
        c.set(1, Some(WindowControl::Brightness(0.2)));
        c.set(2, Some(WindowControl::Orientation(ActivityInfo::SCREEN_ORIENTATION_SENSOR_LANDSCAPE)));
        c.set(3, Some(WindowControl::Brightness(0.9)));
        assert_eq!(c.brightness(), Some(0.9));
        // (an update keeps its place)
        c.set(1, Some(WindowControl::Brightness(0.5)));
        assert_eq!(c.brightness(), Some(0.9));
        c.set(3, None);
        assert_eq!(c.brightness(), Some(0.5));
        assert_eq!(c.orientation(), Some(ActivityInfo::SCREEN_ORIENTATION_SENSOR_LANDSCAPE));
        c.set(4, Some(WindowControl::PipSource(None)));
        assert_eq!(c.pip_source(), None);
        c.set(4, Some(WindowControl::PipSource(Some(IntRect::new(0, 0, 16, 9)))));
        assert_eq!(c.pip_source(), Some(IntRect::new(0, 0, 16, 9)));
        c.set(5, Some(WindowControl::HideSystemBars(SystemBarsType::StatusBars, SystemBarsBehavior::Default)));
        assert_eq!(c.hidden_system_bars(), Some((SystemBarsType::StatusBars, SystemBarsBehavior::Default)));
    }
}
