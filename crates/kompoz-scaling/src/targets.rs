//! What keeps a smoothly scaling UI usable at any width: lines no longer than can be read
//! ([`readable_width`](TargetModifiers::readable_width)), targets never smaller than the input in use can hit
//! ([`minimum_target_size`](TargetModifiers::minimum_target_size)), and which items of an `AdaptiveRow` go first when
//! it runs out of room ([`overflow_priority`](TargetModifiers::overflow_priority)).

use crate::policy::{SmoothScalingDefaults, TargetInput};
use crate::scaling::{LocalSmoothScaling, SmoothScalingInfo};
use kompoz_graphics::{Density, Dp, LayoutDirection};
use kompoz_runtime::named;
use kompoz_text::{TextMeasurer, TextStyle};
use kompoz_ui::layout::{LayoutModifierNode, Measurable, MeasureResult, MeasureScope, ParentDataModifierNode};
use kompoz_ui::platform::LocalFontFamilyResolver;
use kompoz_ui::{Constraints, Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
use std::any::Any;

/// The least target size of `info`'s input (outside a `SmoothScaling`: the standard profile's, a finger's on
/// Android and iOS, a mouse's elsewhere).
pub(crate) fn target_size_of(info: Option<&SmoothScalingInfo>) -> Dp {
    match info {
        Some(info) => info.min_target_size(),
        None => {
            let standard = SmoothScalingDefaults::standard();
            let touch = cfg!(any(target_os = "android", target_os = "ios"));
            if touch || standard.input == TargetInput::Touch { standard.touch_target } else { standard.pointer_target }
        }
    }
}

/// An `AdaptiveRow` item's priority, its parent data (0 unless given).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OverflowPriority(pub i32);

/// An item's priority as its parent data says (0 without).
pub(crate) fn priority_of(parent_data: Option<std::rc::Rc<dyn Any>>) -> i32 {
    parent_data.and_then(|d| d.downcast_ref::<OverflowPriority>().copied()).map_or(0, |p| p.0)
}

/// The modifiers keeping a smoothly scaling UI readable and usable (KompozR's own).
#[named(trait TargetModifiers)]
impl Modifier {
    /// The item's priority in an `AdaptiveRow` that runs out of room (KompozR's own): with `Overflow.Menu` or
    /// `Overflow.HideByPriority`, items of lower priority go first (the last of equal ones first); 0 unless given.
    /// Its parent data: the last of these on an item says.
    ///
    /// Kotlin: `overflowPriority(priority: Int)`
    fn overflow_priority(self, priority: i32) -> Modifier {
        self.then_element(OverflowPriorityElement { priority })
    }

    /// A width a line of text can be read at (KompozR's own; CSS's `max-width: 75ch`): the layout at most
    /// `max_characters` of `style`'s "0" wide (0: the `SmoothScaling`'s policy's `max_line_length`, 75 in its
    /// profiles), however wide the window is; narrower when it is given less. `style` is what the text in it is set
    /// in (its font and size; the system's font scale counts, so larger text keeps the same number of characters).
    ///
    /// Kotlin: `readableWidth(maxCharacters: Int = 0, style: TextStyle = TextStyle.Default)`
    fn readable_width(
        self,
        #[default(0)] max_characters: i32,
        #[default(TextStyle::Default)] style: TextStyle,
    ) -> Modifier {
        self.then_element(ReadableWidthElement { max_characters, style })
    }

    /// A target at least as big as the input in use can hit (KompozR's own; Material's
    /// `minimumInteractiveComponentSize`, following the pointer): `size` if given, else under a `SmoothScaling` its
    /// policy's `touch_target` while a finger is used (48 dp) and its `pointer_target` while a mouse or a pen is (24
    /// dp, WCAG 2.2's minimum), as its `input` says; outside one, a finger's on Android and iOS and a mouse's
    /// elsewhere. A smaller layout is measured that big, in the middle of it.
    ///
    /// Kotlin: `minimumTargetSize(size: Dp = Dp.Unspecified)`
    fn minimum_target_size(self, #[default(Dp::Unspecified)] size: Dp) -> Modifier {
        self.then_element(MinimumTargetElement { size })
    }
}

// ---- overflow_priority ----

#[derive(PartialEq)]
struct OverflowPriorityElement {
    priority: i32,
}

impl ModifierNodeElement for OverflowPriorityElement {
    type Node = OverflowPriorityNode;
    fn create(&self) -> OverflowPriorityNode {
        OverflowPriorityNode { priority: self.priority }
    }
    fn update(&self, node: &mut OverflowPriorityNode) {
        node.priority = self.priority;
    }
    fn name(&self) -> &'static str {
        "overflowPriority"
    }
}

struct OverflowPriorityNode {
    priority: i32,
}

impl ModifierNode for OverflowPriorityNode {
    node_capabilities!(parent_data);
}

impl ParentDataModifierNode for OverflowPriorityNode {
    fn modify_parent_data(&mut self, _: &Density, _: Option<Box<dyn Any>>) -> Option<Box<dyn Any>> {
        Some(Box::new(OverflowPriority(self.priority)))
    }
}

// ---- readable_width ----

#[derive(PartialEq)]
struct ReadableWidthElement {
    max_characters: i32,
    style: TextStyle,
}

impl ModifierNodeElement for ReadableWidthElement {
    type Node = ReadableWidthNode;
    fn create(&self) -> ReadableWidthNode {
        ReadableWidthNode {
            max_characters: self.max_characters,
            style: self.style.clone(),
            handle: None,
            measured: None,
        }
    }
    fn update(&self, node: &mut ReadableWidthNode) {
        if node.style != self.style {
            node.measured = None;
        }
        node.max_characters = self.max_characters;
        node.style = self.style.clone();
    }
    fn name(&self) -> &'static str {
        "readableWidth"
    }
}

struct ReadableWidthNode {
    max_characters: i32,
    style: TextStyle,
    handle: Option<NodeHandle>,
    /// The width of a "0" (px) at the density it was measured in.
    measured: Option<(Density, f32)>,
}

impl ModifierNode for ReadableWidthNode {
    node_capabilities!(layout);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.handle = None;
    }
}

impl ReadableWidthNode {
    /// The width of the style's "0" (px), measured once per density and style.
    fn zero_width(&mut self, density: Density) -> f32 {
        if let Some((d, w)) = self.measured
            && d == density
        {
            return w;
        }
        let Some(cx) = self.handle.as_ref().and_then(NodeHandle::cx) else { return density.to_px(Dp(8.0)) };
        let measurer =
            TextMeasurer::new(cx.current_value_of(&LocalFontFamilyResolver), density, LayoutDirection::Ltr, 1);
        // (ten of them: the width of one to a tenth of a pixel)
        let width =
            kompoz_runtime::named_args!(measurer.measure("0000000000", style = self.style.clone(), soft_wrap = false))
                .size
                .width as f32
                / 10.0;
        let width = if width > 0.0 { width } else { density.to_px(Dp(8.0)) };
        self.measured = Some((density, width));
        width
    }
}

impl LayoutModifierNode for ReadableWidthNode {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        let info =
            self.handle.as_ref().and_then(NodeHandle::cx).and_then(|cx| cx.current_value_of(&LocalSmoothScaling));
        let characters = if self.max_characters > 0 {
            self.max_characters
        } else {
            info.map_or(SmoothScalingDefaults::standard().max_line_length, |i| i.policy().max_line_length)
        };
        let most = (self.zero_width(scope.density()) * characters.max(1) as f32).ceil() as i32;
        let max_width = constraints.max_width.min(most).max(constraints.min_width);
        let placeable = measurable.measure(Constraints { max_width, ..constraints });
        scope.layout(placeable.width(), placeable.height(), move |p| p.place(&placeable, 0, 0))
    }
}

// ---- minimum_target_size ----

#[derive(PartialEq)]
struct MinimumTargetElement {
    size: Dp,
}

impl ModifierNodeElement for MinimumTargetElement {
    type Node = MinimumTargetNode;
    fn create(&self) -> MinimumTargetNode {
        MinimumTargetNode { size: self.size, handle: None }
    }
    fn update(&self, node: &mut MinimumTargetNode) {
        node.size = self.size;
    }
    fn name(&self) -> &'static str {
        "minimumTargetSize"
    }
}

struct MinimumTargetNode {
    size: Dp,
    handle: Option<NodeHandle>,
}

impl ModifierNode for MinimumTargetNode {
    node_capabilities!(layout);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.handle = None;
    }
}

impl LayoutModifierNode for MinimumTargetNode {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        let size = if self.size.0.is_nan() {
            let info =
                self.handle.as_ref().and_then(NodeHandle::cx).and_then(|cx| cx.current_value_of(&LocalSmoothScaling));
            target_size_of(info.as_ref())
        } else {
            Dp(self.size.0.max(0.0))
        };
        let px = scope.round_to_px(size);
        let placeable = measurable.measure(constraints);
        let width = constraints.constrain_width(placeable.width().max(px));
        let height = constraints.constrain_height(placeable.height().max(px));
        scope.layout(width, height, move |p| {
            p.place(&placeable, (width - placeable.width()) / 2, (height - placeable.height()) / 2)
        })
    }
}
