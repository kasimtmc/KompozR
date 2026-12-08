use crate::common::ExtraStore;
use kompoz_graphics::{Density, Dp, LayoutDirection, Size};
use kompoz_text::TextMeasurer;
use kompoz_ui::draw::DrawScope;
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

/// What measuring has (Vico's `MeasuringContext`): the canvas's size (px), the density and layout direction, what
/// lays text out, the chart's extras. Its [`Density`]'s members are its own.
#[derive(Clone)]
pub struct MeasuringContext {
    pub(crate) canvas_size: Size,
    pub(crate) density: Density,
    pub(crate) layout_direction: LayoutDirection,
    pub(crate) text_measurer: Rc<TextMeasurer>,
    pub(crate) extra_store: ExtraStore,
}

impl MeasuringContext {
    pub fn canvas_size(&self) -> Size {
        self.canvas_size
    }
    pub fn density(&self) -> Density {
        self.density
    }
    pub fn layout_direction(&self) -> LayoutDirection {
        self.layout_direction
    }
    pub fn is_ltr(&self) -> bool {
        self.layout_direction == LayoutDirection::Ltr
    }
    /// 1 left to right, -1 right to left.
    pub fn layout_direction_multiplier(&self) -> i32 {
        if self.is_ltr() { 1 } else { -1 }
    }
    pub fn text_measurer(&self) -> Rc<TextMeasurer> {
        self.text_measurer.clone()
    }
    /// The chart's data's extras.
    pub fn extra_store(&self) -> ExtraStore {
        self.extra_store.clone()
    }

    pub(crate) fn px(&self, dp: Dp) -> f32 {
        self.density.to_px(dp)
    }
    pub(crate) fn sign(&self) -> f32 {
        if self.is_ltr() { 1.0 } else { -1.0 }
    }
}

impl Deref for MeasuringContext {
    type Target = Density;
    fn deref(&self) -> &Density {
        &self.density
    }
}

impl fmt::Debug for MeasuringContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MeasuringContext({:?}, {:?})", self.canvas_size, self.layout_direction)
    }
}

/// What drawing has besides (Vico's `DrawingContext`): the [`DrawScope`] of the chart's canvas.
pub struct DrawingContext<'a, 'b> {
    pub(crate) measuring: &'a MeasuringContext,
    pub(crate) scope: &'a mut DrawScope<'b>,
}

impl<'a, 'b> DrawingContext<'a, 'b> {
    /// A context drawing into `scope`.
    pub fn new(measuring: &'a MeasuringContext, scope: &'a mut DrawScope<'b>) -> DrawingContext<'a, 'b> {
        DrawingContext { measuring, scope }
    }

    /// What it draws into (Vico's `mutableDrawScope`).
    pub fn draw_scope(&mut self) -> &mut DrawScope<'b> {
        self.scope
    }
}

impl Deref for DrawingContext<'_, '_> {
    type Target = MeasuringContext;
    fn deref(&self) -> &MeasuringContext {
        self.measuring
    }
}

/// A scope whose canvas is saved, restored when dropped.
pub(crate) struct Saved<'s, 'b> {
    scope: &'s mut DrawScope<'b>,
}

impl<'s, 'b> Saved<'s, 'b> {
    pub fn new(scope: &'s mut DrawScope<'b>) -> Saved<'s, 'b> {
        scope.canvas().save();
        Saved { scope }
    }
}

impl<'b> Deref for Saved<'_, 'b> {
    type Target = DrawScope<'b>;
    fn deref(&self) -> &DrawScope<'b> {
        self.scope
    }
}
impl<'b> DerefMut for Saved<'_, 'b> {
    fn deref_mut(&mut self) -> &mut DrawScope<'b> {
        self.scope
    }
}
impl Drop for Saved<'_, '_> {
    fn drop(&mut self) {
        self.scope.canvas().restore();
    }
}
