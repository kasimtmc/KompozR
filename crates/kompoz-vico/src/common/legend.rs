//! Legends (Vico's `Legend`, `HorizontalLegend`, `VerticalLegend`, `LegendItem`): what the colors of a chart stand
//! for, under it.

use super::{
    Component, DefaultTextLayoutSize, DrawingContext, ExtraStore, Lambda, MeasuringContext, PositionHorizontal,
    PositionVertical, SameValue, TextComponent, VicoInsets, interface_eq, parts_eq, remember_equal,
};
use kompoz_graphics::{Dp, Rect};
use kompoz_runtime::{KotlinProperties, kompozable, named};
use kompoz_text::AnnotatedString;
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

/// What adds elements to a collection (Vico's `fun interface AdditionScope<E>`): a legend's items are added with it.
pub struct AdditionScope<E> {
    elements: Vec<E>,
}

impl<E> AdditionScope<E> {
    /// Adds `element`.
    pub fn add(&mut self, element: E) {
        self.elements.push(element);
    }
}

/// A legend's item (Vico's `LegendItem`): an icon and its label.
#[derive(Clone, Debug, KotlinProperties)]
pub struct LegendItem {
    pub icon: Rc<dyn Component>,
    pub label_component: TextComponent,
    pub label: AnnotatedString,
}

impl PartialEq for LegendItem {
    fn eq(&self, o: &Self) -> bool {
        *self.icon == *o.icon && self.label_component == o.label_component && self.label == o.label
    }
}

/// A legend item (its label a text: `"Sales".into()`).
///
/// Kotlin: `LegendItem(icon: Component, labelComponent: TextComponent, label: CharSequence)`
#[named(type)]
pub fn LegendItem(icon: Rc<dyn Component>, label_component: TextComponent, label: AnnotatedString) -> LegendItem {
    LegendItem { icon, label_component, label }
}

impl LegendItem {
    fn label_width_room(&self, context: &MeasuringContext, icon_size: Dp, icon_label_spacing: Dp, max: f32) -> i32 {
        (max - context.px(icon_size) - context.px(icon_label_spacing)) as i32
    }

    /// Its label's height (Vico's `getLabelHeight`).
    pub fn get_label_height(
        &self,
        context: &MeasuringContext,
        icon_size: Dp,
        icon_label_spacing: Dp,
        max_width: f32,
    ) -> f32 {
        let room = self.label_width_room(context, icon_size, icon_label_spacing, max_width);
        self.label_component.get_height(context, self.label.clone(), room, DefaultTextLayoutSize, 0.0, false)
    }

    /// Its label's width (Vico's `getLabelWidth`).
    pub fn get_label_width(
        &self,
        context: &MeasuringContext,
        icon_size: Dp,
        icon_label_spacing: Dp,
        max_width: f32,
    ) -> f32 {
        let room = self.label_width_room(context, icon_size, icon_label_spacing, max_width);
        self.label_component.get_width(context, self.label.clone(), room, DefaultTextLayoutSize, 0.0, false)
    }

    /// Its width, its icon's in (Vico's `getWidth`).
    pub fn get_width(&self, context: &MeasuringContext, icon_size: Dp, icon_label_spacing: Dp, max_width: f32) -> f32 {
        self.get_label_width(context, icon_size, icon_label_spacing, max_width)
            + context.px(icon_size)
            + context.px(icon_label_spacing)
    }

    /// Draws its icon `icon_size` across, its middle at `center_y`, from `start_x` (its left, or its right from right
    /// to left), its label after it.
    fn draw(
        &self,
        context: &mut DrawingContext<'_, '_>,
        start_x: f32,
        center_y: f32,
        (icon_size, icon_label_spacing): (Dp, Dp),
        max_width: i32,
    ) {
        let (icon, spacing) = (context.px(icon_size), context.px(icon_label_spacing));
        let half = icon / 2.0;
        let left = if context.is_ltr() { start_x } else { start_x - icon };
        self.icon.draw(context, left, center_y - half, left + icon, center_y + half);
        let x = start_x + context.sign() * (icon + spacing);
        let (end, center) = (PositionHorizontal::End, PositionVertical::Center);
        self.label_component.draw(
            context,
            self.label.clone(),
            x,
            center_y,
            end,
            center,
            max_width,
            DefaultTextLayoutSize,
            0.0,
        );
    }
}

/// What draws a legend (Vico's `Legend`): [`remember_horizontal_legend`], [`remember_vertical_legend`], or an app's
/// own. A chart asks for its height for the canvas's width, gives it its bounds under the chart, and draws it.
pub trait Legend {
    /// Its height, `max_width` wide.
    fn get_height(&self, context: &MeasuringContext, max_width: f32) -> f32;
    /// Draws it in its [`bounds`](Self::bounds).
    fn draw(&self, context: &mut DrawingContext<'_, '_>);
    /// Where it is drawn (Vico's `Bounded.bounds`).
    fn bounds(&self) -> Rect;
    /// Sets where it is drawn (Vico's `Bounded.setBounds`).
    fn set_bounds(&self, left: f32, top: f32, right: f32, bottom: f32);
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(Legend);

/// The items a legend's lambda adds.
type Items = Lambda<dyn Fn(&mut AdditionScope<LegendItem>, &ExtraStore)>;

fn items_lambda<F: Fn(&mut AdditionScope<LegendItem>, &ExtraStore) + 'static>(f: F) -> Items {
    let pointer =
        (&f as &dyn Any).downcast_ref::<fn(&mut AdditionScope<LegendItem>, &ExtraStore)>().map(|f| *f as usize);
    Lambda::new::<F>(Rc::new(f), pointer)
}

fn items_of(items: &Items, context: &MeasuringContext) -> Vec<LegendItem> {
    let mut scope = AdditionScope { elements: Vec::new() };
    (items.f)(&mut scope, &context.extra_store);
    scope.elements
}

/// Its items in lines (Vico's `HorizontalLegend`): one after another, on the next line where they don't fit.
#[derive(Debug)]
pub struct HorizontalLegend {
    items: Items,
    icon_size: Dp,
    icon_label_spacing: Dp,
    row_spacing: Dp,
    column_spacing: Dp,
    padding: VicoInsets,
    bounds: Cell<Rect>,
}

parts_eq!(HorizontalLegend { items, icon_size, icon_label_spacing, row_spacing, column_spacing, padding; });

impl HorizontalLegend {
    fn lines(&self, context: &MeasuringContext, items: Vec<LegendItem>, width: f32) -> Vec<Vec<LegendItem>> {
        let (icon, spacing, column) = (self.icon_size, self.icon_label_spacing, context.px(self.column_spacing));
        let mut lines: Vec<Vec<LegendItem>> = vec![Vec::new()];
        let mut remaining = width;
        for item in items {
            let item_width = item.get_width(context, icon, spacing, width) + column;
            remaining -= item_width;
            if remaining >= 0.0 || lines.last().is_some_and(Vec::is_empty) {
                lines.last_mut().expect("a line").push(item);
                continue;
            }
            remaining = width - item_width;
            lines.push(vec![item]);
        }
        lines
    }

    fn line_height(&self, context: &MeasuringContext, line: &[LegendItem], width: f32) -> f32 {
        let icon = context.px(self.icon_size);
        let label = |i: &LegendItem| i.get_label_height(context, self.icon_size, self.icon_label_spacing, width);
        line.iter().map(label).fold(icon, f32::max)
    }
}

impl Legend for HorizontalLegend {
    fn get_height(&self, context: &MeasuringContext, max_width: f32) -> f32 {
        let items = items_of(&self.items, context);
        if items.is_empty() {
            return 0.0;
        }
        let lines = self.lines(context, items, max_width);
        let heights: f32 = lines.iter().map(|l| self.line_height(context, l, max_width)).sum();
        let padding = context.px(self.padding.top) + context.px(self.padding.bottom);
        heights + (lines.len() - 1) as f32 * context.px(self.row_spacing) + padding
    }

    fn draw(&self, context: &mut DrawingContext<'_, '_>) {
        let bounds = self.bounds.get();
        let items = items_of(&self.items, context);
        if items.is_empty() {
            return;
        }
        let width = bounds.width();
        let (icon, spacing, column) =
            (context.px(self.icon_size), context.px(self.icon_label_spacing), context.px(self.column_spacing));
        let padding = self.padding.px(&context.density, context.layout_direction);
        let start = if context.is_ltr() { bounds.left + padding.left } else { bounds.right - padding.right };
        let max_width = (width - icon - spacing - padding.horizontal()) as i32;
        let mut top = bounds.top + padding.top;
        for line in self.lines(context, items, width) {
            let height = self.line_height(context, &line, width);
            let center_y = top + height / 2.0;
            let mut x = start;
            for item in &line {
                item.draw(context, x, center_y, (self.icon_size, self.icon_label_spacing), max_width);
                let label = item.get_label_width(context, self.icon_size, self.icon_label_spacing, width);
                x += context.sign() * (icon + spacing + label + column);
            }
            top += height + context.px(self.row_spacing);
        }
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }
    fn set_bounds(&self, left: f32, top: f32, right: f32, bottom: f32) {
        self.bounds.set(Rect { left, top, right, bottom });
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Its items one under another (Vico's `VerticalLegend`).
#[derive(Debug)]
pub struct VerticalLegend {
    items: Items,
    icon_size: Dp,
    icon_label_spacing: Dp,
    row_spacing: Dp,
    padding: VicoInsets,
    bounds: Cell<Rect>,
}

parts_eq!(VerticalLegend { items, icon_size, icon_label_spacing, row_spacing, padding; });

impl VerticalLegend {
    fn item_height(&self, context: &MeasuringContext, item: &LegendItem, width: f32) -> f32 {
        let label = item.get_label_height(context, self.icon_size, self.icon_label_spacing, width);
        label.max(context.px(self.icon_size))
    }
}

impl Legend for VerticalLegend {
    fn get_height(&self, context: &MeasuringContext, max_width: f32) -> f32 {
        let items = items_of(&self.items, context);
        if items.is_empty() {
            return 0.0;
        }
        let heights: f32 = items.iter().map(|i| self.item_height(context, i, max_width)).sum();
        let padding = context.px(self.padding.top) + context.px(self.padding.bottom);
        heights + padding + (items.len() - 1) as f32 * context.px(self.row_spacing)
    }

    fn draw(&self, context: &mut DrawingContext<'_, '_>) {
        let bounds = self.bounds.get();
        let width = bounds.width();
        let (icon, spacing) = (context.px(self.icon_size), context.px(self.icon_label_spacing));
        let padding = self.padding.px(&context.density, context.layout_direction);
        let start = if context.is_ltr() { bounds.left + padding.left } else { bounds.right - padding.right };
        let max_width = (width - icon - spacing - padding.horizontal()) as i32;
        let mut top = bounds.top + padding.top;
        for item in items_of(&self.items, context) {
            let height = self.item_height(context, &item, width);
            item.draw(context, start, top + height / 2.0, (self.icon_size, self.icon_label_spacing), max_width);
            top += height + context.px(self.row_spacing);
        }
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }
    fn set_bounds(&self, left: f32, top: f32, right: f32, bottom: f32) {
        self.bounds.set(Rect { left, top, right, bottom });
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A legend of the items `items` adds, in lines (Vico's `HorizontalLegend`).
///
/// Kotlin: `HorizontalLegend(items: AdditionScope<LegendItem>.(ExtraStore) -> Unit, iconSize: Dp = 8.dp, iconLabelSpacing: Dp = 8.dp, rowSpacing: Dp = 10.dp, columnSpacing: Dp = 16.dp, padding: Insets = Insets.Zero)`
#[named(type)]
pub fn HorizontalLegend(
    items: impl Fn(&mut AdditionScope<LegendItem>, &ExtraStore) + 'static,
    #[default(Dp(8.0))] icon_size: Dp,
    #[default(Dp(8.0))] icon_label_spacing: Dp,
    #[default(Dp(10.0))] row_spacing: Dp,
    #[default(Dp(16.0))] column_spacing: Dp,
    #[default(VicoInsets::Zero)] padding: VicoInsets,
) -> HorizontalLegend {
    let items = items_lambda(items);
    HorizontalLegend {
        items,
        icon_size,
        icon_label_spacing,
        row_spacing,
        column_spacing,
        padding,
        bounds: Cell::default(),
    }
}

/// A legend of the items `items` adds, one under another (Vico's `VerticalLegend`).
///
/// Kotlin: `VerticalLegend(items: AdditionScope<LegendItem>.(ExtraStore) -> Unit, iconSize: Dp = 8.dp, iconLabelSpacing: Dp = 8.dp, rowSpacing: Dp = 10.dp, padding: Insets = Insets.Zero)`
#[named(type)]
pub fn VerticalLegend(
    items: impl Fn(&mut AdditionScope<LegendItem>, &ExtraStore) + 'static,
    #[default(Dp(8.0))] icon_size: Dp,
    #[default(Dp(8.0))] icon_label_spacing: Dp,
    #[default(Dp(10.0))] row_spacing: Dp,
    #[default(VicoInsets::Zero)] padding: VicoInsets,
) -> VerticalLegend {
    let items = items_lambda(items);
    VerticalLegend { items, icon_size, icon_label_spacing, row_spacing, padding, bounds: Cell::default() }
}

/// A horizontal legend remembered for its values (Vico's `rememberHorizontalLegend`): `items` adds its items, read
/// with the chart's extras; the next line where one doesn't fit.
#[kompozable]
pub fn remember_horizontal_legend(
    items: impl Fn(&mut AdditionScope<LegendItem>, &ExtraStore) + 'static,
    #[default(Dp(8.0))] icon_size: Dp,
    #[default(Dp(8.0))] icon_label_spacing: Dp,
    #[default(Dp(10.0))] row_spacing: Dp,
    #[default(Dp(16.0))] column_spacing: Dp,
    #[default(VicoInsets::Zero)] padding: VicoInsets,
) -> Rc<dyn Legend> {
    let items = items_lambda(items);
    let legend = HorizontalLegend {
        items,
        icon_size,
        icon_label_spacing,
        row_spacing,
        column_spacing,
        padding,
        bounds: Cell::default(),
    };
    remember_equal::<Rc<dyn Legend>>(Rc::new(legend))
}

/// A vertical legend remembered for its values (Vico's `rememberVerticalLegend`).
#[kompozable]
pub fn remember_vertical_legend(
    items: impl Fn(&mut AdditionScope<LegendItem>, &ExtraStore) + 'static,
    #[default(Dp(8.0))] icon_size: Dp,
    #[default(Dp(8.0))] icon_label_spacing: Dp,
    #[default(Dp(10.0))] row_spacing: Dp,
    #[default(VicoInsets::Zero)] padding: VicoInsets,
) -> Rc<dyn Legend> {
    let items = items_lambda(items);
    let legend = VerticalLegend { items, icon_size, icon_label_spacing, row_spacing, padding, bounds: Cell::default() };
    remember_equal::<Rc<dyn Legend>>(Rc::new(legend))
}

/// Two components on one another (Vico's `LayeredComponent`): `back`, and `front` within `padding` of it.
#[derive(Clone, Debug)]
pub struct LayeredComponent {
    back: Rc<dyn Component>,
    front: Rc<dyn Component>,
    padding: VicoInsets,
    margins: VicoInsets,
}

parts_eq!(LayeredComponent { padding, margins; back, front });

/// A layered component.
///
/// Kotlin: `LayeredComponent(back: Component, front: Component, padding: Insets = Insets.Zero, margins: Insets = Insets.Zero)`
#[named(type)]
pub fn LayeredComponent(
    back: Rc<dyn Component>,
    front: Rc<dyn Component>,
    #[default(VicoInsets::Zero)] padding: VicoInsets,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
) -> LayeredComponent {
    LayeredComponent { back, front, padding, margins }
}

impl Component for LayeredComponent {
    fn draw(&self, context: &mut DrawingContext<'_, '_>, left: f32, top: f32, right: f32, bottom: f32) {
        let (density, direction) = (context.density, context.layout_direction);
        let m = self.margins.px(&density, direction);
        let (left, top, right, bottom) = (left + m.left, top + m.top, right - m.right, bottom - m.bottom);
        self.back.draw(context, left, top, right, bottom);
        let p = self.padding.px(&density, direction);
        self.front.draw(context, left + p.left, top + p.top, right - p.right, bottom - p.bottom);
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}
