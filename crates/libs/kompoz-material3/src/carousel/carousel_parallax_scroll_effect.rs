//! The parallax scroll effect of Material's uncontained multi-aspect carousels for any scrollable container, as
//! Compose's `CarouselParallaxScrollEffect.kt` (new in material3 1.6, in place of `MultiAspectCarousel.kt`): an
//! item clipped to a mask that narrows, and its content moved slower than the scroll, as it enters and leaves the
//! viewport ([`CarouselParallaxScrollEffectModifiers::carousel_parallax_scroll_effect`]), by the values a
//! [`CarouselParallaxScrollEffectState`] works out for each item ([`CarouselParallaxScrollEffectItemInfo`]) — of a
//! lazy list ([`CarouselParallaxScrollEffectState()`](fn@CarouselParallaxScrollEffectState)), a lazy grid
//! ([`GridCarouselParallaxScrollEffectState`]) or a layout of one's own (implement the trait).
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/carousel/CarouselParallaxScrollEffect.kt` (Copyright
//! 2026 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see
//! NOTICE).

use super::strategy::lerp_range;
use kompoz_foundation::BorderRenderer;
use kompoz_foundation::gestures::Orientation;
use kompoz_foundation::lazy::LazyListState;
use kompoz_foundation::lazy::grid::LazyGridState;
use kompoz_graphics::{
    BorderStroke, Constraints, Density, LayoutDirection, Offset, Outline, Path, Rect, Shape, Size, lerp,
};
use kompoz_runtime::{KotlinProperties, named, named_args};
use kompoz_ui::draw::{ContentDrawScope, DrawModifierNode, GraphicsLayer};
use kompoz_ui::layout::{GraphicsLayerScope, LayoutModifierNode, Measurable, MeasureResult, MeasureScope};
use kompoz_ui::platform::LocalPlatform;
use kompoz_ui::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

// ---- the modifier ------------------------------------------------------------------------------------------------

/// The parallax scroll effect of an item of a scrollable container (Compose's `Modifier.carouselParallaxScrollEffect`).
#[named(trait CarouselParallaxScrollEffectModifiers)]
impl Modifier {
    /// The item at `index` clipped to `shape` along its mask and its content moved by its parallax, as `state` works
    /// them out as it enters and leaves the viewport (Compose's `Modifier.carouselParallaxScrollEffect(index, state,
    /// shape, border)`); with a `border`, drawn along the masked shape (not moved). Unlike the carousels made of a
    /// pager (all their items of a size), it gives any lazy row, column or grid — or a scrollable of one's own —
    /// the look of Material's uncontained multi-aspect carousel, its items of any size.
    ///
    /// Compose's is a composable (remembering the border's mask shape, for its `Modifier.border`, as its TODO says
    /// until `BorderLogic` is public): here the border is drawn by a node of its own with foundation's
    /// [`BorderRenderer`], working its outline out of the state as it draws, so the modifier needs no composition and
    /// a scroll draws again without composing.
    ///
    /// Kotlin: `carouselParallaxScrollEffect(index: Int, state: CarouselParallaxScrollEffectState, shape: Shape, border: BorderStroke? = null): Modifier`
    fn carousel_parallax_scroll_effect(
        self,
        index: i32,
        state: Rc<dyn CarouselParallaxScrollEffectState>,
        shape: Arc<dyn Shape>,
        #[default(None)] border: Option<BorderStroke>,
    ) -> Modifier {
        let with_border = match border {
            Some(border) => {
                self.then_element(MaskBorderNodeElement { border, index, state: state.clone(), shape: shape.clone() })
            }
            None => self,
        };
        with_border.then_element(MaskParallaxNodeElement { index, state, shape })
    }
}

// ---- the mask and parallax node ------------------------------------------------------------------------------

/// Clips what it wraps to its mask shape in a layer and draws it moved by the item's parallax (Compose's private
/// `MaskParallaxNode`).
struct MaskParallaxNode {
    index: i32,
    state: Rc<dyn CarouselParallaxScrollEffectState>,
    shape: Arc<dyn Shape>,
}

impl ModifierNode for MaskParallaxNode {
    node_capabilities!(layout, draw);
}

impl LayoutModifierNode for MaskParallaxNode {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        let placeable = measurable.measure(constraints);
        let (index, state, shape) = (self.index, self.state.clone(), self.shape.clone());
        let (width, height) = (placeable.width(), placeable.height());
        named_args!(scope.layout(width, height, move |p| {
            let (state, shape) = (state.clone(), shape.clone());
            named_args!(p.place_with_layer(
                &placeable,
                0,
                0,
                layer_block = move |layer: &mut GraphicsLayerScope| {
                    layer.clip = true;
                    // (Compose's mask shape reads the state as the layer makes its outline; KompozR's shapes are
                    // `Send + Sync` and a lazy layout's state isn't: the values are read here, in the layer block,
                    // which runs again as they change)
                    layer.shape = Arc::new(MaskShape::of(shape.clone(), &*state, index));
                }
            ));
        }))
    }
}

impl DrawModifierNode for MaskParallaxNode {
    fn draw(&mut self, scope: &mut ContentDrawScope) {
        let item_info = self.state.calculate_item_info(self.index);
        if self.state.orientation() == Orientation::Horizontal {
            scope.translate_with(item_info.parallax, 0.0, |s| s.draw_content());
        } else {
            scope.translate_with(0.0, item_info.parallax, |s| s.draw_content());
        }
    }
}

/// Compose's private `MaskParallaxNodeElement`: equal by its index, state (the same instance, as Kotlin's equals of
/// a state without one of its own) and shape.
struct MaskParallaxNodeElement {
    index: i32,
    state: Rc<dyn CarouselParallaxScrollEffectState>,
    shape: Arc<dyn Shape>,
}

impl PartialEq for MaskParallaxNodeElement {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && same_state(&self.state, &other.state) && *self.shape == *other.shape
    }
}

impl ModifierNodeElement for MaskParallaxNodeElement {
    type Node = MaskParallaxNode;

    fn create(&self) -> MaskParallaxNode {
        MaskParallaxNode { index: self.index, state: self.state.clone(), shape: self.shape.clone() }
    }

    fn update(&self, node: &mut MaskParallaxNode) {
        node.index = self.index;
        node.state = self.state.clone();
        node.shape = self.shape.clone();
    }

    fn name(&self) -> &'static str {
        "maskParallaxNodeElement"
    }
}

/// The same state: the same instance.
fn same_state(a: &Rc<dyn CarouselParallaxScrollEffectState>, b: &Rc<dyn CarouselParallaxScrollEffectState>) -> bool {
    std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b))
}

// ---- the border ------------------------------------------------------------------------------------------------

/// Draws the item's content, then `border` along its mask shape (what Compose's `Modifier.border(border,
/// MaskShape(…))` before the mask node draws: not clipped, not moved by the parallax).
struct MaskBorderNode {
    params: MaskBorderNodeElement,
    handle: Option<NodeHandle>,
    layer: Rc<RefCell<Option<GraphicsLayer>>>,
    renderer: Option<BorderRenderer>,
}

impl ModifierNode for MaskBorderNode {
    node_capabilities!(draw);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
    }

    fn on_detach(&mut self, _: &NodeCx) {
        *self.layer.borrow_mut() = None;
        self.renderer = None;
    }
}

impl DrawModifierNode for MaskBorderNode {
    fn draw(&mut self, scope: &mut ContentDrawScope) {
        scope.draw_content();
        let p = &self.params;
        let mask = MaskShape::of(p.shape.clone(), &*p.state, p.index);
        let outline = mask.create_outline(scope.size(), scope.layout_direction(), &scope.density());
        let renderer = self.renderer.get_or_insert_with(|| {
            // (the layer a generic outline is drawn in, made once in the platform of the node's layout)
            let (layer, handle) = (self.layer.clone(), self.handle.clone());
            BorderRenderer::new(move || {
                let platform = handle.as_ref().and_then(NodeHandle::cx).map(|cx| cx.current_value_of(&LocalPlatform));
                layer.borrow_mut().get_or_insert_with(|| GraphicsLayer::new(platform)).clone()
            })
        });
        renderer.draw_border(scope, p.border.width, &p.border.brush, &outline);
    }
}

/// The border's element: equal by the border, the index, the state's instance and the shape.
#[derive(Clone)]
struct MaskBorderNodeElement {
    border: BorderStroke,
    index: i32,
    state: Rc<dyn CarouselParallaxScrollEffectState>,
    shape: Arc<dyn Shape>,
}

impl PartialEq for MaskBorderNodeElement {
    fn eq(&self, other: &Self) -> bool {
        self.border == other.border
            && self.index == other.index
            && same_state(&self.state, &other.state)
            && *self.shape == *other.shape
    }
}

impl ModifierNodeElement for MaskBorderNodeElement {
    type Node = MaskBorderNode;

    fn create(&self) -> MaskBorderNode {
        MaskBorderNode { params: self.clone(), handle: None, layer: Rc::new(RefCell::new(None)), renderer: None }
    }

    fn update(&self, node: &mut MaskBorderNode) {
        node.params = self.clone();
    }

    fn name(&self) -> &'static str {
        "border"
    }
}

// ---- the mask shape ----------------------------------------------------------------------------------------------

/// `shape` within an item's mask along the main axis (Compose's private `MaskShape`): across, the item's size; the
/// whole size while the item's masked size is 0; an empty path, a rectangle of the size.
///
/// Compose's reads its state as each outline is made. KompozR's shapes are `Send + Sync` (held in layers'
/// properties) and a lazy layout's state isn't: the shape holds the values read where it is made (the layer block,
/// run again as they change; the border's draw).
#[derive(Clone, Debug)]
struct MaskShape {
    shape: Arc<dyn Shape>,
    size: f32,
    horizontal: bool,
    mask_start: f32,
    mask_end: f32,
}

impl PartialEq for MaskShape {
    fn eq(&self, other: &Self) -> bool {
        *self.shape == *other.shape
            && self.size == other.size
            && self.horizontal == other.horizontal
            && self.mask_start == other.mask_start
            && self.mask_end == other.mask_end
    }
}

impl MaskShape {
    fn of(shape: Arc<dyn Shape>, state: &dyn CarouselParallaxScrollEffectState, index: i32) -> MaskShape {
        let item_info = state.calculate_item_info(index);
        MaskShape {
            shape,
            size: item_info.size(),
            horizontal: state.orientation() == Orientation::Horizontal,
            mask_start: item_info.mask_start,
            mask_end: item_info.mask_end,
        }
    }
}

impl Shape for MaskShape {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
        let mut path = Path::new();
        let shape_size = size.to_rect();
        let rect = if self.size == 0.0 {
            shape_size
        } else if self.horizontal {
            Rect::new(self.mask_start, shape_size.top, self.mask_end, shape_size.bottom)
        } else {
            Rect::new(shape_size.left, self.mask_start, shape_size.right, self.mask_end)
        };
        path.add_outline(&self.shape.create_outline(rect.size(), layout_direction, density));
        path.translate(Offset::new(rect.left, rect.top));
        path.close();

        if path.is_empty() { Outline::Rectangle(size.to_rect()) } else { Outline::Generic(path) }
    }
}

// ---- CarouselParallaxScrollEffectItemInfo ------------------------------------------------------------------------

/// The effect's values for an item of a scrollable container (Compose's `CarouselParallaxScrollEffectItemInfo`):
/// where along the main axis its mask starts and ends (px from the start of its bounds), how far its content is
/// moved, and how far masked it is (0 not at all, 1 the most). Equal when all four are.
#[derive(Clone, Copy, PartialEq, KotlinProperties)]
pub struct CarouselParallaxScrollEffectItemInfo {
    /// The offset in px from the start of the item's bounds by which it is masked (Compose's `maskStart`).
    pub mask_start: f32,
    /// The offset in px from the start of the item's bounds to the end of the visible mask (Compose's `maskEnd`).
    pub mask_end: f32,
    /// The distance in px to move the item's content along the main axis (Compose's `parallax`).
    pub parallax: f32,
    /// The progress of the mask effect, from 0 (not masked) to 1 (masked the most) (Compose's `maskProgress`).
    pub mask_progress: f32,
}

impl CarouselParallaxScrollEffectItemInfo {
    /// Kotlin: `CarouselParallaxScrollEffectItemInfo(maskStart: Float, maskEnd: Float, parallax: Float, maskProgress: Float)`
    pub fn new(mask_start: f32, mask_end: f32, parallax: f32, mask_progress: f32) -> Self {
        CarouselParallaxScrollEffectItemInfo { mask_start, mask_end, parallax, mask_progress }
    }

    /// The item's size along the main axis now, its masks taken off (Compose's `size`): never below 0.
    pub fn size(&self) -> f32 {
        (self.mask_end - self.mask_start).max(0.0)
    }
}

impl fmt::Debug for CarouselParallaxScrollEffectItemInfo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "CarouselParallaxScrollEffectItemInfo(maskStart={:?}, maskEnd={:?}, parallax={:?}, maskProgress={:?}, \
             size={:?})",
            self.mask_start,
            self.mask_end,
            self.parallax,
            self.mask_progress,
            self.size()
        )
    }
}

/// An item not shown, or of no size: no mask, no parallax (Compose's private
/// `EmptyCarouselParallaxScrollEffectItemInfo`).
const EMPTY_ITEM_INFO: CarouselParallaxScrollEffectItemInfo =
    CarouselParallaxScrollEffectItemInfo { mask_start: 0.0, mask_end: 0.0, parallax: 0.0, mask_progress: 0.0 };

// ---- CarouselParallaxScrollEffectState ---------------------------------------------------------------------------

/// What [`carousel_parallax_scroll_effect`](CarouselParallaxScrollEffectModifiers::carousel_parallax_scroll_effect)
/// asks of the scrollable container (Compose's interface `CarouselParallaxScrollEffectState`): made of a lazy list
/// ([`CarouselParallaxScrollEffectState()`](fn@CarouselParallaxScrollEffectState)) or grid
/// ([`GridCarouselParallaxScrollEffectState`]), or implemented for a layout of one's own. Shared as an `Rc<dyn
/// CarouselParallaxScrollEffectState>`; the modifier's elements are equal for the same instance.
pub trait CarouselParallaxScrollEffectState: kompoz_runtime::kt::KtClassOf {
    /// The effect's values for the item at `index` (Compose's `calculateItemInfo`). They change at every scroll:
    /// read them where an item lays out or draws (a modifier node), not in a composition, which would compose again
    /// at every frame of a scroll.
    fn calculate_item_info(&self, index: i32) -> CarouselParallaxScrollEffectItemInfo;

    /// The container's scrolling orientation (Compose's `orientation`).
    fn orientation(&self) -> Orientation;
}

impl fmt::Debug for dyn CarouselParallaxScrollEffectState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "CarouselParallaxScrollEffectState(orientation={:?})", self.orientation())
    }
}

/// The effect's state of a lazy row or column of `state` (Compose's `CarouselParallaxScrollEffectState(state:
/// LazyListState)`): remember one for the list (made anew, it is another state: the items' modifiers are made again)
/// and give it to each item's
/// [`carousel_parallax_scroll_effect`](CarouselParallaxScrollEffectModifiers::carousel_parallax_scroll_effect). An
/// item's cross size is the viewport's. (Compose keeps the last item's values for the layout info it was read of;
/// KompozR's lazy states hand their layout info out as a value, without an identity to compare: they are worked out
/// at each read, the same values.)
///
/// Kotlin: `CarouselParallaxScrollEffectState(state: LazyListState): CarouselParallaxScrollEffectState`
pub fn CarouselParallaxScrollEffectState(state: LazyListState) -> Rc<dyn CarouselParallaxScrollEffectState> {
    Rc::new(ListParallaxScrollEffectState(state))
}

/// The effect's state of a lazy grid of `state` (Compose's `CarouselParallaxScrollEffectState(state:
/// LazyGridState)`; named apart here, as Rust has no overloads): as
/// [`CarouselParallaxScrollEffectState()`](fn@CarouselParallaxScrollEffectState), an item's cross size its own.
///
/// Kotlin: `CarouselParallaxScrollEffectState(state: LazyGridState): CarouselParallaxScrollEffectState`
pub fn GridCarouselParallaxScrollEffectState(state: LazyGridState) -> Rc<dyn CarouselParallaxScrollEffectState> {
    Rc::new(GridParallaxScrollEffectState(state))
}

/// Compose's anonymous `CarouselParallaxScrollEffectState` of a `LazyListState`.
struct ListParallaxScrollEffectState(LazyListState);

impl CarouselParallaxScrollEffectState for ListParallaxScrollEffectState {
    fn calculate_item_info(&self, index: i32) -> CarouselParallaxScrollEffectItemInfo {
        let layout_info = self.0.layout_info();
        let item_info = layout_info.visible_items_info().into_iter().find(|it| it.index() == index);
        let item_cross_axis_size = if layout_info.orientation() == Orientation::Horizontal {
            layout_info.viewport_size().height as f32
        } else {
            layout_info.viewport_size().width as f32
        };
        calculate_item_info(
            item_info.is_some(),
            item_info.as_ref().map_or(0.0, |it| it.size() as f32),
            item_cross_axis_size,
            item_info.as_ref().map_or(0.0, |it| it.offset() as f32),
            layout_info.viewport_start_offset() as f32,
            layout_info.viewport_end_offset() as f32,
        )
    }

    fn orientation(&self) -> Orientation {
        self.0.layout_info().orientation()
    }
}

/// Compose's anonymous `CarouselParallaxScrollEffectState` of a `LazyGridState`.
struct GridParallaxScrollEffectState(LazyGridState);

impl CarouselParallaxScrollEffectState for GridParallaxScrollEffectState {
    fn calculate_item_info(&self, index: i32) -> CarouselParallaxScrollEffectItemInfo {
        let layout_info = self.0.layout_info();
        let horizontal = layout_info.orientation() == Orientation::Horizontal;
        let item_info = layout_info.visible_items_info().into_iter().find(|it| it.index() == index);
        let (main, cross, offset) = match &item_info {
            Some(it) => {
                let (size, offset) = (it.size(), it.offset());
                if horizontal {
                    (size.width as f32, size.height as f32, offset.x as f32)
                } else {
                    (size.height as f32, size.width as f32, offset.y as f32)
                }
            }
            None => (0.0, 0.0, 0.0),
        };
        calculate_item_info(
            item_info.is_some(),
            main,
            cross,
            offset,
            layout_info.viewport_start_offset() as f32,
            layout_info.viewport_end_offset() as f32,
        )
    }

    fn orientation(&self) -> Orientation {
        self.0.layout_info().orientation()
    }
}

/// The effect's values of an item `item_main_axis_size` long at `item_offset` in a viewport from
/// `viewport_start_offset` to `viewport_end_offset` (Compose's private `calculateItemInfo`): leaving the start, its
/// mask's start moves in (up to its size × (1 − the mask intensity)) and its content follows (up to its size × the
/// intensity) over a distance of its size; leaving the end, its mask's end moves in and its content back the same
/// way; fully in, none.
fn calculate_item_info(
    is_item_visible: bool,
    item_main_axis_size: f32,
    item_cross_axis_size: f32,
    item_offset: f32,
    viewport_start_offset: f32,
    viewport_end_offset: f32,
) -> CarouselParallaxScrollEffectItemInfo {
    if !is_item_visible || item_main_axis_size == 0.0 {
        return EMPTY_ITEM_INFO;
    }

    let mask_intensity = get_mask_intensity(item_main_axis_size, item_cross_axis_size);
    let parallax_distance = item_main_axis_size * mask_intensity;

    // When the item is entering/exiting the left/top side of the viewport
    if item_offset < viewport_start_offset {
        let offscreen_distance = viewport_start_offset - item_offset;
        let mask_progress = (offscreen_distance / item_main_axis_size).clamp(0.0, 1.0);
        return CarouselParallaxScrollEffectItemInfo {
            mask_start: lerp(0.0, item_main_axis_size * (1.0 - mask_intensity), mask_progress),
            mask_end: item_main_axis_size,
            parallax: lerp(0.0, parallax_distance, mask_progress),
            mask_progress,
        };
    }

    // When the item is entering/exiting the right/bottom side of the viewport
    if item_offset > viewport_end_offset - item_main_axis_size {
        let offscreen_distance = -(viewport_end_offset - item_offset - item_main_axis_size);
        let mask_progress = (offscreen_distance / item_main_axis_size).clamp(0.0, 1.0);
        return CarouselParallaxScrollEffectItemInfo {
            mask_start: 0.0,
            mask_end: lerp(item_main_axis_size, item_main_axis_size * mask_intensity, mask_progress),
            parallax: -lerp(0.0, parallax_distance, mask_progress),
            mask_progress,
        };
    }

    CarouselParallaxScrollEffectItemInfo {
        mask_start: 0.0,
        mask_end: item_main_axis_size,
        parallax: 0.0,
        mask_progress: 0.0,
    }
}

/// How strongly an item is masked, by its aspect ratio: ½ over 16:9, ⅓ to ½ between 1 and 16:9, ¼ to ⅓ between
/// 9:16 and 1, else ¼ (Compose's private `getMaskIntensity`).
fn get_mask_intensity(item_main_axis_size: f32, item_cross_axis_size: f32) -> f32 {
    // Mask intensity is based on the item's aspect ratio
    let ar = item_main_axis_size / item_cross_axis_size;
    if ar > 16.0 / 9.0 {
        1.0 / 2.0
    } else if ar < 16.0 / 9.0 && ar > 1.0 {
        lerp_range(1.0 / 3.0, 1.0 / 2.0, 1.0, 16.0 / 9.0, ar)
    } else if ar < 1.0 && ar > 9.0 / 16.0 {
        lerp_range(1.0 / 4.0, 1.0 / 3.0, 9.0 / 16.0, 1.0, ar)
    } else {
        1.0 / 4.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_info_masks_and_moves_an_item_leaving_either_end() {
        // A 200 × 100 item (2:1, over 16:9: intensity ½) in a viewport from 0 to 400.
        assert_eq!(calculate_item_info(false, 200.0, 100.0, 0.0, 0.0, 400.0), EMPTY_ITEM_INFO);
        assert_eq!(calculate_item_info(true, 0.0, 100.0, 0.0, 0.0, 400.0), EMPTY_ITEM_INFO);
        let inside = calculate_item_info(true, 200.0, 100.0, 100.0, 0.0, 400.0);
        assert_eq!(inside, CarouselParallaxScrollEffectItemInfo::new(0.0, 200.0, 0.0, 0.0));
        assert_eq!(inside.size(), 200.0);
        // Half out at the start: the mask's start at a quarter (half of the most, its size × ½), moved by 50.
        let start = calculate_item_info(true, 200.0, 100.0, -100.0, 0.0, 400.0);
        assert_eq!(start, CarouselParallaxScrollEffectItemInfo::new(50.0, 200.0, 50.0, 0.5));
        // All out at the end: the mask's end at its size × ½, moved back by 100.
        let end = calculate_item_info(true, 200.0, 100.0, 400.0, 0.0, 400.0);
        assert_eq!(end, CarouselParallaxScrollEffectItemInfo::new(0.0, 100.0, -100.0, 1.0));
        // (further out: no more than all of it)
        assert_eq!(calculate_item_info(true, 200.0, 100.0, 700.0, 0.0, 400.0).mask_progress, 1.0);
        assert_eq!(CarouselParallaxScrollEffectItemInfo::new(30.0, 10.0, 0.0, 0.0).size(), 0.0);
        assert_eq!(
            format!("{:?}", start),
            "CarouselParallaxScrollEffectItemInfo(maskStart=50.0, maskEnd=200.0, parallax=50.0, maskProgress=0.5, \
             size=150.0)"
        );
    }

    #[test]
    fn mask_intensity_follows_the_aspect_ratio() {
        assert_eq!(get_mask_intensity(200.0, 100.0), 0.5);
        assert_eq!(get_mask_intensity(100.0, 100.0), 0.25);
        assert!((get_mask_intensity(150.0, 100.0) - lerp_range(1.0 / 3.0, 0.5, 1.0, 16.0 / 9.0, 1.5)).abs() < 1e-6);
        assert!((get_mask_intensity(75.0, 100.0) - lerp_range(0.25, 1.0 / 3.0, 9.0 / 16.0, 1.0, 0.75)).abs() < 1e-6);
        assert_eq!(get_mask_intensity(50.0, 100.0), 0.25);
    }

    #[test]
    fn the_mask_shape_is_the_shape_within_the_mask() {
        let shape: Arc<dyn Shape> = Arc::new(kompoz_graphics::RectangleShape);
        let mask = MaskShape { shape: shape.clone(), size: 150.0, horizontal: true, mask_start: 50.0, mask_end: 200.0 };
        let outline = mask.create_outline(Size::new(200.0, 100.0), LayoutDirection::Ltr, &Density::new(1.0, 1.0));
        assert_eq!(outline.bounds(), Rect::new(50.0, 0.0, 200.0, 100.0));
        let whole = MaskShape { shape, size: 0.0, horizontal: false, mask_start: 0.0, mask_end: 0.0 };
        let outline = whole.create_outline(Size::new(200.0, 100.0), LayoutDirection::Ltr, &Density::new(1.0, 1.0));
        assert_eq!(outline.bounds(), Rect::new(0.0, 0.0, 200.0, 100.0));
    }
}
