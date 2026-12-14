//! KompozR's: how a mouse scrolls what scrolls, on the desktops and the web (and wherever a mouse is: Android's
//! too). Compose for desktop's scrollables take the mouse wheel and no mouse drag; a finger's and a pen's drags, a
//! trackpad's pans and the keys are the same everywhere and aren't changed by this.
//!
//! - [`DesktopScrollType`]: by the wheel, by a press-and-drag (a swipe, with its fling, as a finger's), or both;
//! - [`DesktopScrollConfig`]: one for each axis — by default a horizontal scrollable (`LazyRow`, a `Row` with
//!   `horizontal_scroll`, `HorizontalPager`, the carousels, horizontal lazy grids) both, a vertical one the wheel
//!   only (Compose for desktop's: a vertical page's drags are text selection's and drag and drop's);
//! - [`LocalDesktopScrollConfig`]: the app's (or a part of it's), as Compose's configuration locals are;
//! - [`DesktopScrollModifiers::desktop_scroll_type`]: one component's (and what is inside it), over the local.
//!
//! A horizontal scrollable taking the wheel also scrolls by a vertical wheel's turn where nothing around it scrolls
//! vertically (inside a vertical page that scrolls, the page keeps it: Shift and the wheel, a horizontal wheel, a
//! trackpad or a drag scroll it). A mouse's drag scrolls past the touch slop, as a finger's: a click without a move
//! still clicks what is inside, a drag cancels it; a text's selection, a text field and a drag-and-drop source
//! inside keep their drags (they take them first). Material's pull to refresh makes the vertical scrollables inside
//! it take a mouse's drags (a pull is a drag), and leaves the wheel's scrolls alone.

use super::Orientation;
use kompoz_runtime::{KompozitionLocal, named};
use kompoz_ui::modifier::TraversableNode;
use kompoz_ui::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, node_capabilities};
use std::any::Any;

/// KompozR's: how a mouse scrolls a scrollable.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DesktopScrollType {
    /// By the wheel (and a trackpad's scrolling where the system gives it as a wheel's: Windows, X11, the web);
    /// a press-and-drag doesn't scroll it (Compose for desktop's).
    Wheel,
    /// By a press-and-drag of the primary button, flinging when let go, as a finger's; the wheel doesn't scroll it
    /// (it goes to what is around).
    Swipe,
    /// Both.
    WheelAndSwipe,
}

impl DesktopScrollType {
    /// Whether the wheel scrolls it.
    pub fn scrolls_by_wheel(self) -> bool {
        matches!(self, DesktopScrollType::Wheel | DesktopScrollType::WheelAndSwipe)
    }

    /// Whether a mouse's press-and-drag scrolls it.
    pub fn scrolls_by_swipe(self) -> bool {
        matches!(self, DesktopScrollType::Swipe | DesktopScrollType::WheelAndSwipe)
    }
}

/// KompozR's: how a mouse scrolls horizontal and vertical scrollables ([`LocalDesktopScrollConfig`]'s value).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DesktopScrollConfig {
    /// The horizontal ones' (by default both: a mouse has no horizontal wheel, mostly).
    pub horizontal: DesktopScrollType,
    /// The vertical ones' (by default the wheel only, Compose for desktop's).
    pub vertical: DesktopScrollType,
}

impl DesktopScrollConfig {
    /// The default: horizontal scrollables by the wheel and a drag, vertical ones by the wheel.
    pub const Default: DesktopScrollConfig =
        DesktopScrollConfig { horizontal: DesktopScrollType::WheelAndSwipe, vertical: DesktopScrollType::Wheel };

    /// The type of a scrollable along `orientation`.
    pub fn scroll_type(&self, orientation: Orientation) -> DesktopScrollType {
        match orientation {
            Orientation::Horizontal => self.horizontal,
            Orientation::Vertical => self.vertical,
        }
    }
}

impl Default for DesktopScrollConfig {
    fn default() -> Self {
        DesktopScrollConfig::Default
    }
}

/// KompozR's `DesktopScrollConfig(horizontal, vertical)`.
#[named(type)]
pub fn DesktopScrollConfig(
    #[default(DesktopScrollType::WheelAndSwipe)] horizontal: DesktopScrollType,
    #[default(DesktopScrollType::Wheel)] vertical: DesktopScrollType,
) -> DesktopScrollConfig {
    DesktopScrollConfig { horizontal, vertical }
}

/// KompozR's: how a mouse scrolls the scrollables here ([`DesktopScrollConfig::Default`] unless provided); a
/// component's own [`DesktopScrollModifiers::desktop_scroll_type`] goes over it.
pub static LocalDesktopScrollConfig: KompozitionLocal<DesktopScrollConfig> =
    KompozitionLocal::new(|| DesktopScrollConfig::Default);

/// The desktop scroll type modifier.
#[named(trait DesktopScrollModifiers)]
impl Modifier {
    /// KompozR's: how a mouse scrolls the scrollables of this element and inside it (along `orientation`; none:
    /// both ways) — over [`LocalDesktopScrollConfig`], the nearest one's counting: `LazyRow(modifier =
    /// Modifier.desktop_scroll_type(DesktopScrollType::Wheel))` doesn't scroll by a mouse's drag.
    fn desktop_scroll_type(
        self,
        scroll_type: DesktopScrollType,
        #[default(None)] orientation: Option<Orientation>,
    ) -> Modifier {
        self.then_element(DesktopScrollTypeElement { scroll_type, orientation })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct DesktopScrollTypeElement {
    scroll_type: DesktopScrollType,
    orientation: Option<Orientation>,
}

impl ModifierNodeElement for DesktopScrollTypeElement {
    type Node = DesktopScrollTypeNode;
    fn create(&self) -> DesktopScrollTypeNode {
        DesktopScrollTypeNode { scroll_type: self.scroll_type, orientation: self.orientation }
    }
    fn update(&self, node: &mut DesktopScrollTypeNode) {
        node.scroll_type = self.scroll_type;
        node.orientation = self.orientation;
    }
    fn name(&self) -> &'static str {
        "desktopScrollType"
    }
}

/// What the scrollables under it find it by.
static DesktopScrollTypeTraverseKey: &str = "dev.kompozr.foundation.DesktopScrollType";

/// `desktop_scroll_type`'s node: found by the scrollables under it.
pub struct DesktopScrollTypeNode {
    scroll_type: DesktopScrollType,
    orientation: Option<Orientation>,
}

impl ModifierNode for DesktopScrollTypeNode {
    node_capabilities!(traversable);
}

impl TraversableNode for DesktopScrollTypeNode {
    fn traverse_key(&self) -> &dyn Any {
        &DesktopScrollTypeTraverseKey
    }
}

/// How a mouse scrolls a scrollable along `orientation` at `cx`: the nearest `desktop_scroll_type` for it above,
/// else the local's.
pub(crate) fn resolve_desktop_scroll_type(cx: &NodeCx, orientation: Orientation) -> DesktopScrollType {
    let mut found = None;
    cx.traverse_ancestors(&DesktopScrollTypeTraverseKey, &mut |node| {
        let own = node.with(|n: &mut DesktopScrollTypeNode| {
            (n.orientation.is_none_or(|o| o == orientation)).then_some(n.scroll_type)
        });
        found = own.flatten();
        found.is_none()
    });
    found.unwrap_or_else(|| cx.current_value_of(&LocalDesktopScrollConfig).scroll_type(orientation))
}
