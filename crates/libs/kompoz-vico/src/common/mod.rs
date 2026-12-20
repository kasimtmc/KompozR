//! What every chart has (Vico's `common`): fills, insets, positions, the extra store, the theme, components.

mod component;
mod context;
mod dashed_shape;
mod format;
mod legend;
mod marker_shape;
mod text_component;
mod theme;

pub(crate) use component::fill_paint;
pub use component::{Component, LineComponent, ShapeComponent, remember_line_component, remember_shape_component};
pub(crate) use context::Saved;
pub use context::{DrawingContext, MeasuringContext};
pub use dashed_shape::{DashedShape, DashedShapeFitStrategy};
pub(crate) use format::{DecimalFormat, format_value};
pub use legend::{
    AdditionScope, HorizontalLegend, LayeredComponent, Legend, LegendItem, VerticalLegend, remember_horizontal_legend,
    remember_vertical_legend,
};
pub use marker_shape::{MarkerCornerBasedShape, MarkerTickPosition};
pub use text_component::{
    DefaultTextLayoutSize, MinWidth, TextComponent, fixed_min_width, remember_text_component, text_min_width,
};
pub use theme::{CandlestickCartesianLayerColors, ProvideVicoTheme, VicoTheme, remember_m3_vico_theme, vico_theme};

use kompoz_graphics::{Brush, BrushKind, Color, Density, Dp, LayoutDirection, Offset, Rect, ShaderKind, lerp_color};
use kompoz_runtime::{KotlinProperties, named, remember};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

// ---- Equality of interfaces' values ----------------------------------------------------------------------------------

mod same_value {
    use std::any::Any;

    /// How the values of Vico's interfaces compare: the built-in ones by type and value (Kotlin's data classes), an
    /// app's own only with themselves. (No name outside the crate: the interfaces' hidden members only.)
    pub trait SameValue: Any {
        fn same_as_any(&self) -> &dyn Any;
        fn same_value(&self, other: &dyn Any) -> bool;
    }

    impl<T: PartialEq + Any> SameValue for T {
        fn same_as_any(&self) -> &dyn Any {
            self
        }
        fn same_value(&self, other: &dyn Any) -> bool {
            other.downcast_ref::<T>().is_some_and(|o| self == o)
        }
    }
}
pub(crate) use same_value::SameValue;

pub(crate) fn same(a: Option<&dyn SameValue>, b: Option<&dyn SameValue>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.same_value(b.same_as_any()))
}

/// `==` of an interface's values: the same object, or equal built-in ones; their `Debug`.
macro_rules! interface_eq {
    ($($t:ident),*) => {$(
        impl PartialEq for dyn $t {
            fn eq(&self, other: &dyn $t) -> bool {
                std::ptr::addr_eq(self, other) || $crate::common::same(self.__same(), other.__same())
            }
        }
        impl std::fmt::Debug for dyn $t {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(stringify!($t))
            }
        }
    )*};
}
pub(crate) use interface_eq;

/// `==` of a type with interfaces' values among its fields (a derived one would move them): first the others, then
/// those.
macro_rules! parts_eq {
    ($t:ident { $($f:ident),* ; $($i:ident),* }) => {
        impl PartialEq for $t {
            fn eq(&self, o: &Self) -> bool {
                true $(&& self.$f == o.$f)* $(&& *self.$i == *o.$i)*
            }
        }
    };
}
pub(crate) use parts_eq;

/// A function given to a chart. One that captures nothing is equal to itself made again (there is nothing else it
/// could be), as a function pointer is (a parameter's default); another only where it is the same object.
pub(crate) struct Lambda<F: ?Sized> {
    pub f: Rc<F>,
    of: Option<(TypeId, usize)>,
}

impl<F: ?Sized> Lambda<F> {
    /// `f`, which calls a closure of type `G`: the function at `pointer`, where it is one.
    pub fn new<G: 'static>(f: Rc<F>, pointer: Option<usize>) -> Lambda<F> {
        let pointer = if size_of::<G>() == 0 { Some(0) } else { pointer };
        Lambda { f, of: pointer.map(|p| (TypeId::of::<G>(), p)) }
    }
}

impl<F: ?Sized> Clone for Lambda<F> {
    fn clone(&self) -> Self {
        Lambda { f: self.f.clone(), of: self.of }
    }
}

impl<F: ?Sized> PartialEq for Lambda<F> {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.f, &o.f) || (self.of.is_some() && self.of == o.of)
    }
}

impl<F: ?Sized> fmt::Debug for Lambda<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Lambda")
    }
}

/// One that reads the extras (Vico's `(ExtraStore) -> R`).
pub(crate) type ExtraLambda<R> = Lambda<dyn Fn(&ExtraStore) -> R>;

/// `given` as one of those.
pub(crate) fn extra_lambda<R: 'static, F: Fn(&ExtraStore) -> R + 'static>(given: F) -> ExtraLambda<R> {
    let pointer = (&given as &dyn Any).downcast_ref::<fn(&ExtraStore) -> R>().map(|f| *f as usize);
    Lambda::new::<F>(Rc::new(given), pointer)
}

/// Keeps the value remembered here while what is made is equal to it: what holds it stays the same across
/// compositions though its parts are made anew.
#[track_caller]
pub(crate) fn remember_equal<T: PartialEq + Clone + 'static>(made: T) -> T {
    let slot = remember(|| Rc::new(RefCell::new(None::<T>)));
    let mut slot = slot.borrow_mut();
    match &*slot {
        Some(kept) if *kept == made => kept.clone(),
        _ => slot.insert(made).clone(),
    }
}

// ---- Fill ------------------------------------------------------------------------------------------------------------

/// A component's paint (Vico's `Fill`): a color, or a brush. In Rust `kompoz_vico::Fill` too; by this name in the
/// prelude, beside Compose's `Fill` (the draw style).
///
/// Kotlin: `plyg.kompozr.vico.Fill`
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct VicoFill {
    pub color: Color,
    pub brush: Option<Brush>,
}

/// A fill of a color or a brush (Vico's `Fill(color)` and `Fill(brush)`).
#[named(type)]
pub fn VicoFill(fill: impl Into<VicoFill>) -> VicoFill {
    fill.into()
}

impl VicoFill {
    pub const Black: VicoFill = VicoFill { color: Color::Black, brush: None };
    pub const Transparent: VicoFill = VicoFill { color: Color::Transparent, brush: None };

    /// Whether nothing shows of it.
    pub(crate) fn is_transparent(&self) -> bool {
        self.brush.is_none() && self.color.alpha() == 0.0
    }
}

impl From<Color> for VicoFill {
    fn from(color: Color) -> VicoFill {
        VicoFill { color, brush: None }
    }
}

impl From<Brush> for VicoFill {
    fn from(brush: Brush) -> VicoFill {
        VicoFill { color: Color::Black, brush: Some(brush) }
    }
}

/// An x-value as a key in its order (0 and -0 one key).
pub(crate) fn x_key(x: f64) -> i64 {
    let bits = (x + 0.0).to_bits() as i64;
    bits ^ ((bits >> 63) as u64 >> 1) as i64
}

/// The color `fill` paints at `point` of `area` (Vico's `extractColor`, for a marker's indicator): its color, or its
/// gradient's there.
pub(crate) fn fill_color_at(fill: &VicoFill, area: Rect, point: Offset) -> Color {
    let Some(brush) = &fill.brush else { return fill.color };
    if let BrushKind::SolidColor(color) = brush.kind() {
        return *color;
    }
    let size = kompoz_graphics::Size::new(area.width().max(1.0), area.height().max(1.0));
    let shader = brush.create_shader(size);
    let stops = shader.stops();
    let Some(first) = stops.first() else { return Color::Black };
    let local = Offset::new(point.x - area.left, point.y - area.top);
    let t = match shader.kind() {
        ShaderKind::Linear => {
            let (start, end) = (shader.start(), shader.end());
            let d = Offset::new(end.x - start.x, end.y - start.y);
            let length = d.x * d.x + d.y * d.y;
            if length == 0.0 { 0.0 } else { ((local.x - start.x) * d.x + (local.y - start.y) * d.y) / length }
        }
        ShaderKind::Radial => {
            let (center, radius) = (shader.start(), shader.radius());
            let (dx, dy) = (local.x - center.x, local.y - center.y);
            if radius == 0.0 { 0.0 } else { (dx * dx + dy * dy).sqrt() / radius }
        }
        ShaderKind::Sweep => {
            let center = shader.start();
            let angle = (local.y - center.y).atan2(local.x - center.x);
            angle.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU
        }
        _ => return first.color,
    };
    let t = t.clamp(0.0, 1.0);
    let mut previous = first;
    for stop in stops {
        if t <= stop.offset {
            let span = stop.offset - previous.offset;
            let f = if span <= 0.0 { 1.0 } else { (t - previous.offset) / span };
            return lerp_color(previous.color, stop.color, f);
        }
        previous = stop;
    }
    previous.color
}

// ---- Insets ----------------------------------------------------------------------------------------------------------

/// Space around something (Vico's `Insets`): start and end follow the layout direction. In Rust
/// `kompoz_vico::Insets` too; by this name in the prelude, beside the window insets' `Insets`.
///
/// Kotlin: `plyg.kompozr.vico.Insets`
#[derive(Clone, Copy, PartialEq, Debug, Default, KotlinProperties)]
pub struct VicoInsets {
    pub start: Dp,
    pub top: Dp,
    pub end: Dp,
    pub bottom: Dp,
}

impl VicoInsets {
    pub const Zero: VicoInsets = VicoInsets { start: Dp(0.0), top: Dp(0.0), end: Dp(0.0), bottom: Dp(0.0) };

    /// Kotlin: `VicoInsets(start: Dp = 0.dp, top: Dp = 0.dp, end: Dp = 0.dp, bottom: Dp = 0.dp)`
    pub const fn new(start: Dp, top: Dp, end: Dp, bottom: Dp) -> VicoInsets {
        VicoInsets { start, top, end, bottom }
    }
    /// Kotlin: `VicoInsets(horizontal: Dp = 0.dp, vertical: Dp = 0.dp)`
    pub const fn hv(horizontal: Dp, vertical: Dp) -> VicoInsets {
        VicoInsets::new(horizontal, vertical, horizontal, vertical)
    }
    /// Kotlin: `VicoInsets(all: Dp)`
    pub const fn all(all: Dp) -> VicoInsets {
        VicoInsets::new(all, all, all, all)
    }

    pub(crate) fn px(&self, density: &Density, direction: LayoutDirection) -> PxInsets {
        let (start, end) = (density.to_px(self.start), density.to_px(self.end));
        let (left, right) = if direction == LayoutDirection::Ltr { (start, end) } else { (end, start) };
        PxInsets { left, top: density.to_px(self.top), right, bottom: density.to_px(self.bottom) }
    }
}

/// [`VicoInsets`] in px, their sides left and right.
#[derive(Clone, Copy)]
pub(crate) struct PxInsets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl PxInsets {
    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }
    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

// ---- Position --------------------------------------------------------------------------------------------------------

/// Where something goes beside a point, across (Vico's `Position.Horizontal`).
///
/// Kotlin: `Position.Horizontal`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PositionHorizontal {
    Start,
    Center,
    End,
}

/// Where something goes beside a point, up and down (Vico's `Position.Vertical`).
///
/// Kotlin: `Position.Vertical`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PositionVertical {
    Top,
    Center,
    Bottom,
}

impl PositionVertical {
    /// The other side (Vico's `-position`): where a negative value's label goes.
    pub(crate) fn flipped(self) -> PositionVertical {
        match self {
            PositionVertical::Top => PositionVertical::Bottom,
            PositionVertical::Center => PositionVertical::Center,
            PositionVertical::Bottom => PositionVertical::Top,
        }
    }

    /// The position kept where something `height` tall fits in `bounds` at `distance` from `y`, else the other side
    /// (Vico's `inBounds`).
    pub(crate) fn in_bounds(self, bounds: Rect, height: f32, y: f32, distance: f32) -> PositionVertical {
        let top_fits = y - distance - height >= bounds.top;
        let center_fits = y - height / 2.0 >= bounds.top && y + height / 2.0 <= bounds.bottom;
        let bottom_fits = y + distance + height <= bounds.bottom;
        match self {
            PositionVertical::Top if top_fits => self,
            PositionVertical::Bottom if bottom_fits => self,
            PositionVertical::Center if center_fits => self,
            PositionVertical::Center if top_fits => PositionVertical::Top,
            PositionVertical::Bottom => PositionVertical::Top,
            _ => PositionVertical::Bottom,
        }
    }
}

// ---- ExtraStore ------------------------------------------------------------------------------------------------------

/// What an [`ExtraStore`] keeps a value by (Vico's `ExtraStore.Key<T>`): each one made is another key, its copies
/// the same.
///
/// Kotlin: `ExtraStore.Key`
pub struct ExtraStoreKey<T> {
    id: u64,
    of: PhantomData<fn() -> T>,
}

impl<T> ExtraStoreKey<T> {
    /// A key of its own.
    ///
    /// Kotlin: `ExtraStore.Key()`
    pub fn new() -> ExtraStoreKey<T> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        ExtraStoreKey { id: NEXT.fetch_add(1, Ordering::Relaxed), of: PhantomData }
    }
}

impl<T> Default for ExtraStoreKey<T> {
    fn default() -> Self {
        ExtraStoreKey::new()
    }
}

impl<T> Clone for ExtraStoreKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for ExtraStoreKey<T> {}

impl<T> PartialEq for ExtraStoreKey<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> fmt::Debug for ExtraStoreKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ExtraStoreKey({})", self.id)
    }
}

trait ExtraValue: SameValue + Send + Sync {}
impl<T: SameValue + Send + Sync> ExtraValue for T {}

/// Values a chart keeps beside its data, by key (Vico's `ExtraStore`, and its `MutableExtraStore`): what a
/// transaction's `extras` gave, read back by the chart's providers and formatters. Cloning is cheap.
#[derive(Clone, Default)]
pub struct ExtraStore {
    values: Arc<BTreeMap<u64, Arc<dyn ExtraValue>>>,
}

impl ExtraStore {
    /// One with no value.
    pub fn new() -> ExtraStore {
        ExtraStore::default()
    }

    /// The value of `key`, `None` without one.
    pub fn get_or_null<T: Clone + 'static>(&self, key: ExtraStoreKey<T>) -> Option<T> {
        self.values.get(&key.id).and_then(|v| (**v).same_as_any().downcast_ref::<T>().cloned())
    }

    /// The value of `key` (Kotlin's `extraStore[key]`). Panics without one, as Vico throws.
    #[track_caller]
    pub fn get<T: Clone + 'static>(&self, key: ExtraStoreKey<T>) -> T {
        self.get_or_null(key).expect("kompoz: ExtraStore: no value for this key")
    }

    /// Keeps `value` by `key` (Kotlin's `it[key] = value` in `extras { … }`).
    pub fn set<T: PartialEq + Send + Sync + 'static>(&mut self, key: ExtraStoreKey<T>, value: T) {
        Arc::make_mut(&mut self.values).insert(key.id, Arc::new(value));
    }

    /// Forgets the value of `key`.
    pub fn remove<T>(&mut self, key: ExtraStoreKey<T>) {
        Arc::make_mut(&mut self.values).remove(&key.id);
    }

    pub fn clear(&mut self) {
        self.values = Arc::default();
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

impl PartialEq for ExtraStore {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.values, &other.values)
            || (self.values.len() == other.values.len()
                && self.values.iter().all(|(k, a)| {
                    other.values.get(k).is_some_and(|b| Arc::ptr_eq(a, b) || (**a).same_value((**b).same_as_any()))
                }))
    }
}

impl fmt::Debug for ExtraStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ExtraStore({} values)", self.values.len())
    }
}
