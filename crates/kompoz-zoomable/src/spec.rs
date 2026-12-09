//! telephoto's specs: [`ZoomSpec`] and [`DynamicZoomSpec`], [`EnabledZoomGestures`], [`DoubleClickToZoomListener`],
//! the hardware shortcuts, [`ZoomableContentLocation`] and [`ZoomableContentTransformation`].

use crate::state::ZoomableState;
use kompoz_graphics::{ContentScale, IntSize, LayoutDirection, Offset, Rect, ScaleFactor, Size};
use kompoz_runtime::named;
use kompoz_ui::Alignment;
use kompoz_ui::input::{Key, KeyEvent, PointerEvent, PointerEventType};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

// ---- Zoom limits ---------------------------------------------------------------------------------------------------

/// What zooming past a limit does (telephoto's `OverzoomEffect`): stretches a little and springs back
/// (`RubberBanding`), goes on until the gesture ends and springs back then (`NoLimits`), or stops there (`Disabled`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OverzoomEffect {
    #[default]
    RubberBanding,
    NoLimits,
    Disabled,
}

impl fmt::Debug for OverzoomEffect {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            OverzoomEffect::RubberBanding => "OverzoomEffect.RubberBanding",
            OverzoomEffect::NoLimits => "OverzoomEffect.NoLimits",
            OverzoomEffect::Disabled => "OverzoomEffect.Disabled",
        })
    }
}

/// A zoom limit (telephoto's `ZoomLimit`): the factor, and what zooming past it does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ZoomLimit {
    pub factor: f32,
    pub overzoom_effect: OverzoomEffect,
}

/// telephoto's `ZoomLimit(factor, overzoomEffect)`.
#[named(type)]
pub fn ZoomLimit(factor: f32, #[default(OverzoomEffect::RubberBanding)] overzoom_effect: OverzoomEffect) -> ZoomLimit {
    ZoomLimit { factor, overzoom_effect }
}

/// How far the content zooms (telephoto's `ZoomSpec`): `maximum` as a share of its own size (2: twice its size; of
/// the size it is first shown at when that is already bigger, through [`DynamicZoomSpec::recommend`]), `minimum` of
/// the size it is first shown at (its content scale's).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ZoomSpec {
    pub maximum: ZoomLimit,
    pub minimum: ZoomLimit,
}

impl Default for ZoomSpec {
    fn default() -> ZoomSpec {
        ZoomSpec::new(ZoomLimit { factor: 2.0, overzoom_effect: OverzoomEffect::RubberBanding }, None)
    }
}

impl ZoomSpec {
    /// Of its two limits (telephoto's primary constructor; the minimum 1 by default).
    ///
    /// Kotlin: `ZoomSpec(maximum: ZoomLimit = ZoomLimit(2f), minimum: ZoomLimit = ZoomLimit(1f))`
    pub fn new(maximum: ZoomLimit, minimum: Option<ZoomLimit>) -> ZoomSpec {
        ZoomSpec {
            maximum,
            minimum: minimum.unwrap_or(ZoomLimit { factor: 1.0, overzoom_effect: OverzoomEffect::RubberBanding }),
        }
    }
}

/// telephoto's `ZoomSpec(maxZoomFactor, minZoomFactor, overzoomEffect)`: both limits of one effect.
#[named(type)]
pub fn ZoomSpec(
    #[default(2.0)] max_zoom_factor: f32,
    #[default(1.0)] min_zoom_factor: f32,
    #[default(OverzoomEffect::RubberBanding)] overzoom_effect: OverzoomEffect,
) -> ZoomSpec {
    ZoomSpec {
        maximum: ZoomLimit { factor: max_zoom_factor, overzoom_effect },
        minimum: ZoomLimit { factor: min_zoom_factor, overzoom_effect },
    }
}

/// What a dynamic zoom spec is computed from (telephoto's `DynamicZoomSpecInputs`, px): the content's own size, its
/// bounds at its content scale, and the viewport's less its content padding.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DynamicZoomSpecInputs {
    pub unscaled_content_size: Size,
    pub scaled_content_bounds: Rect,
    pub padded_viewport_bounds: Rect,
}

#[derive(Clone)]
enum DynamicKind {
    Recommend(ZoomSpec),
    Fixed(ZoomSpec),
    Own(Rc<dyn Fn(&DynamicZoomSpecInputs) -> ZoomSpec>),
}

/// A zoom spec computed from the content's size (telephoto's `DynamicZoomSpec`): [`recommend`](Self::recommend), the
/// default, raises the maximum for content first shown bigger than its own size (so it still zooms);
/// [`fixed`](Self::fixed) is the spec as it is; or one's own ([`DynamicZoomSpec::new`]). Equal when both are
/// recommend's or fixed's of one spec; one's own only to a clone of it.
#[derive(Clone)]
pub struct DynamicZoomSpec {
    kind: DynamicKind,
}

impl PartialEq for DynamicZoomSpec {
    fn eq(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (DynamicKind::Recommend(a), DynamicKind::Recommend(b)) | (DynamicKind::Fixed(a), DynamicKind::Fixed(b)) => {
                a == b
            }
            (DynamicKind::Own(a), DynamicKind::Own(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Debug for DynamicZoomSpec {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            DynamicKind::Recommend(s) => write!(f, "DynamicZoomSpec.recommend({s:?})"),
            DynamicKind::Fixed(s) => write!(f, "DynamicZoomSpec.fixed({s:?})"),
            DynamicKind::Own(_) => f.write_str("DynamicZoomSpec(…)"),
        }
    }
}

impl DynamicZoomSpec {
    /// One of one's own (Kotlin's `DynamicZoomSpec { inputs -> … }`).
    pub fn new(compute: impl Fn(&DynamicZoomSpecInputs) -> ZoomSpec + 'static) -> DynamicZoomSpec {
        DynamicZoomSpec { kind: DynamicKind::Own(Rc::new(compute)) }
    }

    /// The spec, its maximum moved up for content first shown bigger than its own size (its content scale's): that
    /// would be past the maximum already, so the viewport is its new base (telephoto #45).
    ///
    /// Kotlin: `DynamicZoomSpec.recommend(zoomSpec: ZoomSpec = ZoomSpec())`
    pub fn recommend(zoom_spec: ZoomSpec) -> DynamicZoomSpec {
        DynamicZoomSpec { kind: DynamicKind::Recommend(zoom_spec) }
    }

    /// The spec as it is.
    ///
    /// Kotlin: `DynamicZoomSpec.fixed(zoomSpec: ZoomSpec)`
    pub fn fixed(zoom_spec: ZoomSpec) -> DynamicZoomSpec {
        DynamicZoomSpec { kind: DynamicKind::Fixed(zoom_spec) }
    }

    /// The spec for these inputs.
    pub fn compute(&self, inputs: &DynamicZoomSpecInputs) -> ZoomSpec {
        match &self.kind {
            DynamicKind::Recommend(spec) => {
                let initial = inputs.scaled_content_bounds.width().max(inputs.scaled_content_bounds.height())
                    / inputs.unscaled_content_size.width.max(inputs.unscaled_content_size.height);
                if initial.partial_cmp(&1.0) != Some(std::cmp::Ordering::Greater) {
                    return *spec;
                }
                let mut spec = *spec;
                spec.maximum.factor *= initial;
                spec
            }
            DynamicKind::Fixed(spec) => *spec,
            DynamicKind::Own(f) => f(inputs),
        }
    }
}

impl From<ZoomSpec> for DynamicZoomSpec {
    fn from(spec: ZoomSpec) -> DynamicZoomSpec {
        DynamicZoomSpec::recommend(spec)
    }
}

// ---- Gestures ------------------------------------------------------------------------------------------------------

/// The gestures zoomable answers (telephoto's `EnabledZoomGestures`): zoom (pinch and quick zoom) and pan (with one
/// finger: with two it pans as it zooms either way).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnabledZoomGestures {
    flags: u8,
}

const PINCH_TO_ZOOM: u8 = 1;
const QUICK_ZOOM: u8 = 2;
const PAN: u8 = 4;

impl EnabledZoomGestures {
    pub const ZoomAndPan: EnabledZoomGestures = EnabledZoomGestures { flags: PINCH_TO_ZOOM | QUICK_ZOOM | PAN };
    pub const ZoomOnly: EnabledZoomGestures = EnabledZoomGestures { flags: PINCH_TO_ZOOM | QUICK_ZOOM };
    pub const PanOnly: EnabledZoomGestures = EnabledZoomGestures { flags: PAN };
    pub const None: EnabledZoomGestures = EnabledZoomGestures { flags: 0 };

    pub fn zoom(&self) -> bool {
        self.pinch_to_zoom() || self.quick_zoom()
    }
    pub fn pan(&self) -> bool {
        self.flags & PAN != 0
    }
    pub fn pinch_to_zoom(&self) -> bool {
        self.flags & PINCH_TO_ZOOM != 0
    }
    pub fn quick_zoom(&self) -> bool {
        self.flags & QUICK_ZOOM != 0
    }
}

impl fmt::Debug for EnabledZoomGestures {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "EnabledZoomGestures(zoom={}, pan={})", self.zoom(), self.pan())
    }
}

impl Default for EnabledZoomGestures {
    fn default() -> Self {
        EnabledZoomGestures::ZoomAndPan
    }
}

/// telephoto's `EnabledZoomGestures(zoom, pan)`.
#[named(type)]
pub fn EnabledZoomGestures(#[default(true)] zoom: bool, #[default(true)] pan: bool) -> EnabledZoomGestures {
    EnabledZoomGestures { flags: if zoom { PINCH_TO_ZOOM | QUICK_ZOOM } else { 0 } | if pan { PAN } else { 0 } }
}

/// What a double click's listener does: a coroutine given the state and where it was clicked.
pub type OnDoubleClick = Rc<dyn Fn(ZoomableState, Offset) -> Pin<Box<dyn Future<Output = ()>>>>;

#[derive(Clone)]
enum ListenerKind {
    Cycle(Option<f32>),
    Own(OnDoubleClick),
}

/// What a double click (a double tap) on zoomable's content does (telephoto's `DoubleClickToZoomListener`):
/// [`cycle`](Self::cycle), the default, zooms in to `max_zoom_factor` (the spec's maximum unless given) around where
/// it was clicked, and back out when it is (nearly) there; or a coroutine of one's own
/// ([`DoubleClickToZoomListener::new`]). The value of the same name is the interface's companion (`cycle()`), on
/// which `cycle` is called: `DoubleClickToZoomListener.cycle(maxZoomFactor = 2f)`. Equal when both are cycle's of one
/// factor; one's own only to a clone of it.
#[derive(Clone)]
pub struct DoubleClickToZoomListener {
    kind: ListenerKind,
}

/// The companion (Kotlin's `DoubleClickToZoomListener`): the default, `cycle()`.
pub const DoubleClickToZoomListener: DoubleClickToZoomListener =
    DoubleClickToZoomListener { kind: ListenerKind::Cycle(None) };

impl PartialEq for DoubleClickToZoomListener {
    fn eq(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (ListenerKind::Cycle(a), ListenerKind::Cycle(b)) => a == b,
            (ListenerKind::Own(a), ListenerKind::Own(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Debug for DoubleClickToZoomListener {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            ListenerKind::Cycle(m) => write!(f, "DoubleClickToZoomListener.cycle({m:?})"),
            ListenerKind::Own(_) => f.write_str("DoubleClickToZoomListener(…)"),
        }
    }
}

#[named]
impl DoubleClickToZoomListener {
    /// In to `max_zoom_factor` (the spec's maximum when none) around the click, or out when (nearly) there
    /// (telephoto's `CycleZoomOnDoubleClick`).
    pub fn cycle(&self, #[default(None)] max_zoom_factor: Option<f32>) -> DoubleClickToZoomListener {
        DoubleClickToZoomListener { kind: ListenerKind::Cycle(max_zoom_factor) }
    }
}

impl DoubleClickToZoomListener {
    /// One of one's own (Kotlin's `DoubleClickToZoomListener { centroid -> … }`, its receiver the state).
    pub fn new<F: Future<Output = ()> + 'static>(
        on_double_click: impl Fn(ZoomableState, Offset) -> F + 'static,
    ) -> DoubleClickToZoomListener {
        DoubleClickToZoomListener { kind: ListenerKind::Own(Rc::new(move |s, at| Box::pin(on_double_click(s, at)))) }
    }

    /// What it does for a double click at `centroid` (in the viewport).
    pub fn on_double_click(&self, state: ZoomableState, centroid: Offset) -> Pin<Box<dyn Future<Output = ()>>> {
        match &self.kind {
            ListenerKind::Own(f) => f(state, centroid),
            ListenerKind::Cycle(max) => {
                let max = *max;
                Box::pin(async move {
                    let t = state.content_transformation();
                    let Some(fraction) = state.zoom_fraction() else { return }; // (not ready)
                    if !t.is_specified() {
                        return;
                    }
                    let at_max = match max {
                        Some(m) => m - t.scale.scale_x.max(t.scale.scale_y) < 0.05,
                        None => fraction >= 0.95,
                    };
                    if at_max {
                        state.reset_zoom_with(crate::state::default_zoom_spec_animation()).await;
                    } else {
                        let factor = max.unwrap_or(state.zoom_spec().maximum.factor);
                        state.zoom_to_with(factor, centroid, crate::state::default_zoom_spec_animation()).await;
                    }
                })
            }
        }
    }
}

// ---- Hardware shortcuts --------------------------------------------------------------------------------------------

/// Which way a shortcut zooms.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ZoomDirection {
    In,
    Out,
}

/// Which way a shortcut pans.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PanDirection {
    Up,
    Down,
    Left,
    Right,
}

/// A shortcut's effect (telephoto's `HardwareShortcutDetector.ShortcutEvent`): zoom in or out by 1 ± `zoom_factor`
/// around `centroid` (unspecified: the viewport's center), or pan by `pan_offset` px that way.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ShortcutEvent {
    Zoom { direction: ZoomDirection, zoom_factor: f32, centroid: Offset },
    Pan { direction: PanDirection, pan_offset: f32 },
}

impl ShortcutEvent {
    pub const DefaultZoomFactor: f32 = 0.2;
    pub const DefaultPanOffset: f32 = 50.0;
}

/// Keys and the mouse wheel as zoom and pan (telephoto's `HardwareShortcutDetector`): [`Default`](Self::Default)'s,
/// or one's own `detect_key` and `detect_scroll`. Equal only to a clone.
#[derive(Clone)]
pub struct HardwareShortcutDetector {
    pub detect_key: Rc<dyn Fn(&KeyEvent) -> Option<ShortcutEvent>>,
    pub detect_scroll: Rc<dyn Fn(&PointerEvent) -> Option<ShortcutEvent>>,
}

impl PartialEq for HardwareShortcutDetector {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.detect_key, &other.detect_key) && Rc::ptr_eq(&self.detect_scroll, &other.detect_scroll)
    }
}

impl fmt::Debug for HardwareShortcutDetector {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("HardwareShortcutDetector")
    }
}

/// The default's keys: Ctrl (Command on macOS) and = or + zooms in, and - out (the zoom keys too); the arrows pan
/// (50 px, ten times that with Alt).
fn default_detect_key(event: &KeyEvent) -> Option<ShortcutEvent> {
    let ctrl = event.is_ctrl_pressed() || event.is_meta_pressed();
    let key = event.key;
    let zoom = |direction| ShortcutEvent::Zoom {
        direction,
        zoom_factor: ShortcutEvent::DefaultZoomFactor,
        centroid: Offset::Unspecified,
    };
    if key == Key::ZoomIn || (ctrl && (key == Key::Equals || key == Key::Plus || key == Key::NumPadAdd)) {
        return Some(zoom(ZoomDirection::In));
    }
    if key == Key::ZoomOut || (ctrl && (key == Key::Minus || key == Key::NumPadSubtract)) {
        return Some(zoom(ZoomDirection::Out));
    }
    let direction = if key == Key::DirectionUp {
        PanDirection::Up
    } else if key == Key::DirectionDown {
        PanDirection::Down
    } else if key == Key::DirectionLeft {
        PanDirection::Left
    } else if key == Key::DirectionRight {
        PanDirection::Right
    } else {
        return None;
    };
    let by = if event.is_alt_pressed() { 10.0 } else { 1.0 };
    Some(ShortcutEvent::Pan { direction, pan_offset: ShortcutEvent::DefaultPanOffset * by })
}

/// The default's wheel: Alt and the wheel zooms around the pointer (telephoto leaves the wheel alone without it, for
/// scrolling).
fn default_detect_scroll(event: &PointerEvent) -> Option<ShortcutEvent> {
    if event.r#type != PointerEventType::Scroll || !event.keyboard_modifiers.is_alt_pressed() {
        return None;
    }
    let scroll_y: f32 = event.changes.iter().map(|c| c.scroll_delta.y).sum();
    if scroll_y == 0.0 {
        return None;
    }
    let n = event.changes.len() as f32;
    let centroid = if n > 0.0 {
        let sum = event.changes.iter().fold(Offset::Zero, |a, c| a + c.position);
        Offset::new(sum.x / n, sum.y / n)
    } else {
        Offset::Unspecified
    };
    Some(ShortcutEvent::Zoom {
        direction: if scroll_y < 0.0 { ZoomDirection::In } else { ZoomDirection::Out },
        zoom_factor: ShortcutEvent::DefaultZoomFactor / 2.0 * scroll_y.abs(),
        centroid,
    })
}

kompoz_runtime::tls::thread_local! {
    static DEFAULT_DETECTOR: HardwareShortcutDetector = HardwareShortcutDetector {
        detect_key: Rc::new(default_detect_key),
        detect_scroll: Rc::new(default_detect_scroll),
    };
}

impl HardwareShortcutDetector {
    /// telephoto's `HardwareShortcutDetector.Default`.
    #[allow(clippy::should_implement_trait)]
    pub fn Default() -> HardwareShortcutDetector {
        DEFAULT_DETECTOR.with(|d| d.clone())
    }
}

/// Whether zoomable takes keys and the wheel (telephoto's `HardwareShortcutsSpec`): enabled, it is focusable, and
/// takes them while it has the focus.
#[derive(Clone, PartialEq, Debug)]
pub struct HardwareShortcutsSpec {
    pub enabled: bool,
    pub shortcut_detector: HardwareShortcutDetector,
}

/// telephoto's `HardwareShortcutsSpec(enabled, shortcutDetector)`.
#[named(type)]
pub fn HardwareShortcutsSpec(
    #[default(true)] enabled: bool,
    #[default(HardwareShortcutDetector::Default())] shortcut_detector: HardwareShortcutDetector,
) -> HardwareShortcutsSpec {
    HardwareShortcutsSpec { enabled, shortcut_detector }
}

impl HardwareShortcutsSpec {
    /// None taken (telephoto's `HardwareShortcutsSpec.Disabled`).
    pub fn Disabled() -> HardwareShortcutsSpec {
        HardwareShortcutsSpec { enabled: false, shortcut_detector: HardwareShortcutDetector::Default() }
    }
}

impl Default for HardwareShortcutsSpec {
    fn default() -> Self {
        HardwareShortcutsSpec { enabled: true, shortcut_detector: HardwareShortcutDetector::Default() }
    }
}

// ---- Content location ----------------------------------------------------------------------------------------------

#[derive(Clone)]
enum LocationKind {
    Unspecified,
    SameAsLayoutBounds,
    /// Content of a size, scaled (Inside, centered; None: top left aligned).
    Relative(Size, bool),
    Own(Rc<dyn Fn(Size, LayoutDirection) -> Rect>),
}

/// Where the content is in zoomable's layout, unscaled (telephoto's `ZoomableContentLocation`): what is zoomed and
/// kept within the bounds. [`SameAsLayoutBounds`](Self::SameAsLayoutBounds) (the default): all of the layout;
/// [`Unspecified`](Self::Unspecified): not known yet (the content is hidden until it is). An image drawn by an Image
/// with `ContentScale.Inside` (and `Alignment.Center`): its location `scaledInsideAndCenterAligned(painter.
/// intrinsicSize)`; the state's content scale scales it up. The value of the same name is the interface's
/// companion, on which the two are called. Equal when the same kind of the same size; one's own only to a clone.
#[derive(Clone)]
pub struct ZoomableContentLocation {
    kind: LocationKind,
}

/// The companion (Kotlin's `ZoomableContentLocation`): unspecified.
pub const ZoomableContentLocation: ZoomableContentLocation =
    ZoomableContentLocation { kind: LocationKind::Unspecified };

impl PartialEq for ZoomableContentLocation {
    fn eq(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (LocationKind::Unspecified, LocationKind::Unspecified)
            | (LocationKind::SameAsLayoutBounds, LocationKind::SameAsLayoutBounds) => true,
            (LocationKind::Relative(a, x), LocationKind::Relative(b, y)) => a == b && x == y,
            (LocationKind::Own(a), LocationKind::Own(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Debug for ZoomableContentLocation {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            LocationKind::Unspecified => f.write_str("ZoomableContentLocation.Unspecified"),
            LocationKind::SameAsLayoutBounds => f.write_str("ZoomableContentLocation.SameAsLayoutBounds"),
            LocationKind::Relative(s, true) => write!(f, "ZoomableContentLocation.scaledInsideAndCenterAligned({s:?})"),
            LocationKind::Relative(s, false) => write!(f, "ZoomableContentLocation.unscaledAndTopLeftAligned({s:?})"),
            LocationKind::Own(_) => f.write_str("ZoomableContentLocation(…)"),
        }
    }
}

fn has_area(s: Size) -> bool {
    s.width.is_finite() && s.height.is_finite() && s.width > 0.0 && s.height > 0.0
}

/// An alignment's offset for content in a space, the start side mirrored right to left (Compose's
/// `BiasAlignment.align`), in px.
pub(crate) fn aligned(a: &Alignment, content: Size, space: Size, direction: LayoutDirection) -> Offset {
    let o = a.align(
        IntSize::new(content.width.round() as i32, content.height.round() as i32),
        IntSize::new(space.width.round() as i32, space.height.round() as i32),
        direction,
    );
    Offset::new(o.x as f32, o.y as f32)
}

impl ZoomableContentLocation {
    /// Not known yet: the content is hidden until it is.
    pub const Unspecified: ZoomableContentLocation = ZoomableContentLocation { kind: LocationKind::Unspecified };
    /// All of the layout.
    pub const SameAsLayoutBounds: ZoomableContentLocation =
        ZoomableContentLocation { kind: LocationKind::SameAsLayoutBounds };

    /// One of one's own: where it is in a layout of that size.
    pub fn new(location: impl Fn(Size, LayoutDirection) -> Rect + 'static) -> ZoomableContentLocation {
        ZoomableContentLocation { kind: LocationKind::Own(Rc::new(location)) }
    }

    /// Whether it isn't known yet.
    pub fn is_unspecified(&self) -> bool {
        matches!(self.kind, LocationKind::Unspecified)
    }

    /// Where it is in a layout of `layout_size`.
    pub fn location(&self, layout_size: Size, direction: LayoutDirection) -> Rect {
        match &self.kind {
            LocationKind::Unspecified => Rect::Zero,
            LocationKind::SameAsLayoutBounds => Rect::new(0.0, 0.0, layout_size.width, layout_size.height),
            LocationKind::Own(f) => f(layout_size, direction),
            LocationKind::Relative(size, inside) => {
                let scale = if *inside { ContentScale::Inside } else { ContentScale::None };
                let s = scale.compute_scale_factor(*size, layout_size);
                let scaled = Size::new(size.width * s.scale_x, size.height * s.scale_y);
                let at = if *inside {
                    aligned(&Alignment::Center, scaled, layout_size, direction)
                } else {
                    Offset::Zero // (top left: left stays left)
                };
                Rect::new(at.x, at.y, at.x + scaled.width, at.y + scaled.height)
            }
        }
    }
}

#[named]
impl ZoomableContentLocation {
    /// Content of `size` scaled as Inside, centered (telephoto's `scaledInsideAndCenterAligned`): no size,
    /// unspecified; one without width or height (a painter without an intrinsic size), the layout's bounds.
    pub fn scaled_inside_and_center_aligned(&self, size: Option<Size>) -> ZoomableContentLocation {
        relative(size, true)
    }

    /// Content of `size` as it is, at the top left (telephoto's `unscaledAndTopLeftAligned`).
    pub fn unscaled_and_top_left_aligned(&self, size: Option<Size>) -> ZoomableContentLocation {
        relative(size, false)
    }
}

fn relative(size: Option<Size>, inside: bool) -> ZoomableContentLocation {
    match size {
        None => ZoomableContentLocation::Unspecified,
        Some(s) if !has_area(s) || s.is_unspecified() => ZoomableContentLocation::SameAsLayoutBounds,
        Some(s) => ZoomableContentLocation { kind: LocationKind::Relative(s, inside) },
    }
}

// ---- Transformation ------------------------------------------------------------------------------------------------

/// How the content is drawn, zoomed and panned (telephoto's `ZoomableContentTransformation`): scaled by `scale`
/// about `transform_origin` (its top left) and moved by `offset`; unspecified (scale 0, hidden) until the content's
/// size and location are known. `initial_scale` is the scale it was first shown at (its content scale's),
/// `user_zoom` the user's over it (its `scaleMetadata`); `centroid` the last gesture's, in the viewport.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ZoomableContentTransformation {
    pub scale: ScaleFactor,
    pub initial_scale: ScaleFactor,
    pub user_zoom: f32,
    pub rotation_z: f32,
    pub offset: Offset,
    pub transform_origin: Offset,
    pub centroid: Option<Offset>,
    pub(crate) specified: bool,
}

impl ZoomableContentTransformation {
    pub(crate) const Unspecified: ZoomableContentTransformation = ZoomableContentTransformation {
        scale: ScaleFactor::new(0.0, 0.0),
        initial_scale: ScaleFactor::new(0.0, 0.0),
        user_zoom: 0.0,
        rotation_z: 0.0,
        offset: Offset::Zero,
        transform_origin: Offset::Zero,
        centroid: None,
        specified: false,
    };

    /// Whether the content's size and location are known.
    pub fn is_specified(&self) -> bool {
        self.specified
    }

    /// Whether they aren't yet.
    pub fn is_unspecified(&self) -> bool {
        !self.specified
    }
}
