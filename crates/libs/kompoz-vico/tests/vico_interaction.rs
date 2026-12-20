//! Charts headless, beyond where things are drawn: scrolling, zooming, markers, legends, decorations, fading edges,
//! animated data, candlesticks and pies. Numbers in px (density 1).

#![allow(non_snake_case)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::{KompozTestRule, RecordingCanvas};
use kompoz_text::AnnotatedString;
use kompoz_ui::input::PointerType;
use kompoz_ui::*;
use kompoz_vico::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

tests!(
    scrolling_by_drag_and_code,
    the_initial_scroll,
    zooming,
    a_marker_on_press,
    markers_on_hover_and_tap,
    persistent_markers,
    legends,
    decorations,
    fading_edges,
    animated_data,
    candlesticks,
    candlestick_entries,
    pie_slices,
    pie_labels_and_hole,
    a_pie_from_a_producer,
    turning_a_pie,
);

const RED: Color = Color::Red;
const GREEN: Color = Color::Green;
const BLUE: Color = Color::Blue;

fn column_data(values: &[i32]) -> CartesianChartModel {
    let model = ColumnCartesianLayerModel::build(|s| s.series(values.iter().copied()));
    CartesianChartModel::new(vec![Arc::new(model)], ExtraStore::new())
}

fn column_layer(color: Color) -> Rc<dyn CartesianLayer> {
    let column = LineComponent { thickness: Dp(16.0), ..LineComponent(VicoFill::from(color)) };
    Rc::new(ColumnCartesianLayer(series_column_provider(vec![column])))
}

fn rects(c: &RecordingCanvas, color: Color) -> Vec<Rect> {
    c.rects.iter().zip(&c.rect_colors).filter(|(_, c)| **c == color).map(|(r, _)| *r).collect()
}

fn paths(c: &RecordingCanvas, color: Color) -> Vec<Rect> {
    c.paths.iter().zip(&c.path_colors).filter(|(_, c)| **c == color).map(|(r, _)| *r).collect()
}

fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

fn down(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
}

fn mv(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_move(p, -1, 0);
}

fn up(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_up(p, -1, 0);
}

/// A finger along `points`, a frame each, held still, then lifted (no fling).
fn slow_drag(rule: &KompozTestRule, points: &[Offset]) {
    down(rule, points[0]);
    for p in &points[1..] {
        rule.advance_frame();
        mv(rule, *p);
    }
    rule.main_clock().advance_time_by(300);
    up(rule, *points.last().unwrap());
    rule.advance_frame();
    rule.wait_for_idle();
}

/// What a test reaches into the composition with: its states and its coroutine scope.
#[derive(Default)]
struct Held {
    scroll: RefCell<Option<VicoScrollState>>,
    zoom: RefCell<Option<VicoZoomState>>,
    scope: RefCell<Option<CoroutineScope>>,
}

impl Held {
    fn scroll(&self) -> VicoScrollState {
        self.scroll.borrow().clone().unwrap()
    }
    fn zoom(&self) -> VicoZoomState {
        self.zoom.borrow().clone().unwrap()
    }
    fn launch(&self, f: impl std::future::Future<Output = ()> + 'static) {
        self.scope.borrow().as_ref().unwrap().launch(f);
    }
}

// ---- Scrolling and zooming -------------------------------------------------------------------------------------------

/// 20 columns, wider than the 300 px: it scrolls.
fn scrolling_by_drag_and_code() {
    let held = Rc::new(Held::default());
    let h = held.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let scroll = remember_vico_scroll_state();
            *h.scroll.borrow_mut() = Some(scroll.clone());
            *h.scope.borrow_mut() = Some(remember_coroutine_scope());
            CartesianChartHostOfModel(
                remember_cartesian_chart(vec![column_layer(RED)]),
                column_data(&[1; 20]),
                modifier = Modifier.fill_max_size(),
                scroll_state = scroll,
            );
        }),
        IntSize::new(300, 200),
    );
    rule.wait_for_idle();
    let scroll = held.scroll();
    let max = scroll.max_value();
    assert!(scroll.value() == 0.0 && max > 300.0, "{scroll:?}");
    let first = rects(&rule.draw(), RED)[0];
    slow_drag(&rule, &[Offset::new(200.0, 100.0), Offset::new(150.0, 100.0), Offset::new(100.0, 100.0)]);
    let dragged = scroll.value();
    assert!(dragged > 60.0 && dragged <= 100.0, "{dragged}");
    let moved = rects(&rule.draw(), RED);
    assert!(moved.iter().all(|r| !near(r.left, first.left, 1.0)) || near(moved[0].left, first.left - dragged, 1.0));
    // (from code: to an x, by px, to the end, along an animation)
    let s = scroll.clone();
    held.launch(async move { s.scroll(absolute_x_scroll(5.0)).await });
    rule.wait_for_idle();
    let at_5 = scroll.value();
    assert!(at_5 > 0.0 && at_5 < max, "{at_5}");
    let s = scroll.clone();
    held.launch(async move { s.scroll(relative_pixels_scroll(-10.0)).await });
    rule.wait_for_idle();
    assert!(near(scroll.value(), at_5 - 10.0, 0.01), "{scroll:?}");
    let s = scroll.clone();
    held.launch(async move { s.scroll(<dyn AbsoluteScroll>::End).await });
    rule.wait_for_idle();
    assert_eq!(scroll.value(), max);
    let s = scroll.clone();
    held.launch(async move { named_args!(s.animate_scroll(<dyn AbsoluteScroll>::Start)).await });
    rule.wait_for_idle();
    assert_eq!(scroll.value(), 0.0);
    // (not past its ends)
    slow_drag(&rule, &[Offset::new(100.0, 100.0), Offset::new(150.0, 100.0), Offset::new(200.0, 100.0)]);
    assert_eq!(scroll.value(), 0.0);
}

fn the_initial_scroll() {
    let held = Rc::new(Held::default());
    let h = held.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let scroll = remember_vico_scroll_state(initial_scroll = Rc::new(<dyn AbsoluteScroll>::End));
            *h.scroll.borrow_mut() = Some(scroll.clone());
            CartesianChartHostOfModel(
                remember_cartesian_chart(vec![column_layer(RED)]),
                column_data(&[1; 20]),
                modifier = Modifier.fill_max_size(),
                scroll_state = scroll,
            );
        }),
        IntSize::new(300, 200),
    );
    rule.wait_for_idle();
    let scroll = held.scroll();
    assert!(scroll.max_value() > 0.0 && scroll.value() == scroll.max_value(), "{scroll:?}");
    // (the last column at the end)
    let last = rects(&rule.draw(), RED).into_iter().map(|r| r.right).fold(0.0, f32::max);
    assert!(last <= 300.0 && last > 250.0, "{last}");
}

fn zooming() {
    let held = Rc::new(Held::default());
    let h = held.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let scroll = remember_vico_scroll_state();
            let zoom = remember_vico_zoom_state(initial_zoom = Rc::new(<dyn Zoom>::Content));
            *h.scroll.borrow_mut() = Some(scroll.clone());
            *h.zoom.borrow_mut() = Some(zoom.clone());
            *h.scope.borrow_mut() = Some(remember_coroutine_scope());
            CartesianChartHostOfModel(
                remember_cartesian_chart(vec![column_layer(RED)]),
                column_data(&[1; 20]),
                modifier = Modifier.fill_max_size(),
                scroll_state = scroll,
                zoom_state = zoom,
            );
        }),
        IntSize::new(300, 200),
    );
    rule.wait_for_idle();
    let (scroll, zoom) = (held.scroll(), held.zoom());
    // (all of it in view)
    let content = zoom.value();
    assert!(content < 1.0 && scroll.max_value() == 0.0, "{zoom:?} {scroll:?}");
    assert!(near(*zoom.value_range().start(), content, 0.001) && *zoom.value_range().end() >= 10.0);
    let all = rects(&rule.draw(), RED);
    assert!(all.len() == 20 && all.iter().all(|r| r.left >= 0.0 && r.right <= 300.0));
    // (the wheel zooms in about the pointer)
    rule.host().scroll(Offset::new(150.0, 100.0), Offset::new(0.0, -1.0));
    rule.wait_for_idle();
    assert!(near(zoom.value(), content * 1.1, 0.001), "{zoom:?}");
    assert!(scroll.max_value() > 0.0 && scroll.value() > 0.0, "{scroll:?}");
    // (from code: to a factor; not under the content's)
    let z = zoom.clone();
    held.launch(async move { z.zoom(named_args!(fixed_zoom(value = 2.0))).await });
    rule.wait_for_idle();
    assert_eq!(zoom.value(), 2.0);
    let z = zoom.clone();
    held.launch(async move { z.zoom(named_args!(fixed_zoom(value = 0.01))).await });
    rule.wait_for_idle();
    assert!(near(zoom.value(), content, 0.001), "{zoom:?}");
    let z = zoom.clone();
    held.launch(async move { named_args!(z.animate_zoom(x_zoom(10.0))).await });
    rule.wait_for_idle();
    assert!(zoom.value() > content * 1.5, "{zoom:?}");
}

// ---- Markers ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Seen {
    shown: Cell<i32>,
    updated: Cell<i32>,
    hidden: Cell<i32>,
    x: Cell<f64>,
}

struct Listener(Rc<Seen>);

impl CartesianMarkerVisibilityListener for Listener {
    fn on_shown(&self, _: &dyn CartesianMarker, targets: &[Rc<dyn CartesianMarkerTarget>]) {
        self.0.shown.set(self.0.shown.get() + 1);
        self.0.x.set(targets[0].x());
    }
    fn on_updated(&self, _: &dyn CartesianMarker, targets: &[Rc<dyn CartesianMarkerTarget>]) {
        self.0.updated.set(self.0.updated.get() + 1);
        self.0.x.set(targets[0].x());
    }
    fn on_hidden(&self, _: &dyn CartesianMarker) {
        self.0.hidden.set(self.0.hidden.get() + 1);
    }
}

/// A chart of columns 1, 2, 3 over 300 px with a marker its `controller` shows: where the columns are.
fn marker_chart(
    controller: impl Fn() -> Rc<dyn CartesianMarkerController> + 'static,
    seen: Rc<Seen>,
    persistent: Option<f64>,
) -> (KompozTestRule, [f32; 3]) {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let marker = remember_default_cartesian_marker(
                remember_text_component(),
                guideline = Some(LineComponent(VicoFill::from(GREEN))),
            );
            let listener: Rc<dyn CartesianMarkerVisibilityListener> = Rc::new(Listener(seen.clone()));
            let kept = marker.clone();
            let persistent_markers = persistent.map(|x| {
                Rc::new(move |s: &mut PersistentMarkerScope, _: &ExtraStore| s.at(&kept, x))
                    as Rc<dyn Fn(&mut PersistentMarkerScope, &ExtraStore)>
            });
            CartesianChartHostOfModel(
                remember_cartesian_chart(
                    vec![column_layer(RED)],
                    marker = Some(marker),
                    marker_visibility_listener = Some(listener),
                    persistent_markers = persistent_markers,
                    marker_controller = controller(),
                ),
                column_data(&[1, 2, 3]),
                modifier = Modifier.fill_max_size(),
                scroll_state = remember_vico_scroll_state(scroll_enabled = false),
            );
        }),
        IntSize::new(300, 200),
    );
    rule.wait_for_idle();
    let columns = rects(&rule.draw(), RED);
    assert_eq!(columns.len(), 3);
    let x = [0, 1, 2].map(|i| columns[i].center().x);
    (rule, x)
}

fn a_marker_on_press() {
    let seen = Rc::new(Seen::default());
    let (rule, x) = marker_chart(|| remember_show_on_press(), seen.clone(), None);
    assert!(rule.draw().texts.is_empty());
    down(&rule, Offset::new(x[1] + 3.0, 150.0));
    rule.wait_for_idle();
    let c = rule.draw();
    assert_eq!(c.texts, ["2"]);
    assert_eq!((seen.shown.get(), seen.x.get()), (1, 1.0));
    // (the guideline down the column's middle)
    let guideline = rects(&c, GREEN);
    assert!(guideline.len() == 1 && near(guideline[0].center().x, x[1], 1.0), "{guideline:?}");
    // (the label over the column's top, its middle at the x)
    let label = c.baselines[0];
    assert!(label.y < rects(&c, RED)[1].top && label.x < x[1], "{label:?}");
    // (moving to the next column moves it)
    mv(&rule, Offset::new(x[2] - 3.0, 150.0));
    rule.wait_for_idle();
    assert_eq!(rule.draw().texts, ["3"]);
    assert_eq!((seen.updated.get(), seen.x.get()), (1, 2.0));
    up(&rule, Offset::new(x[2], 150.0));
    rule.wait_for_idle();
    assert!(rule.draw().texts.is_empty());
    assert_eq!(seen.hidden.get(), 1);
}

fn markers_on_hover_and_tap() {
    let seen = Rc::new(Seen::default());
    let (rule, x) = marker_chart(|| remember_show_on_hover(), seen.clone(), None);
    rule.on_root().perform_mouse_input(|m| m.move_to(Offset::new(x[0], 100.0)));
    rule.wait_for_idle();
    assert_eq!(rule.draw().texts, ["1"]);
    rule.on_root().perform_mouse_input(|m| m.move_to(Offset::new(x[2], 100.0)));
    rule.wait_for_idle();
    assert_eq!(rule.draw().texts, ["3"]);
    // (out of the chart: the pointer leaves it)
    rule.on_root().perform_mouse_input(|m| m.move_to(Offset::new(310.0, 100.0)));
    rule.wait_for_idle();
    assert!(rule.draw().texts.is_empty());
    assert_eq!((seen.shown.get(), seen.hidden.get()), (1, 1));

    let seen = Rc::new(Seen::default());
    let (rule, x) = marker_chart(|| remember_toggle_on_tap(), seen.clone(), None);
    let tap = |p: Offset| {
        down(&rule, p);
        rule.advance_frame();
        up(&rule, p);
        rule.main_clock().advance_time_by(400);
        rule.wait_for_idle();
    };
    tap(Offset::new(x[1], 100.0));
    assert_eq!(rule.draw().texts, ["2"]);
    tap(Offset::new(x[0], 100.0));
    assert_eq!(rule.draw().texts, ["1"]);
    tap(Offset::new(x[0], 100.0));
    assert!(rule.draw().texts.is_empty());
    assert_eq!((seen.shown.get(), seen.updated.get(), seen.hidden.get()), (1, 1, 1));
}

fn persistent_markers() {
    let seen = Rc::new(Seen::default());
    let (rule, x) = marker_chart(|| remember_show_on_press(), seen.clone(), Some(2.0));
    let c = rule.draw();
    assert_eq!(c.texts, ["3"]);
    assert!(near(rects(&c, GREEN)[0].center().x, x[2], 1.0));
    // (the one the user shows besides; the listener hears of that one only)
    down(&rule, Offset::new(x[0], 150.0));
    rule.wait_for_idle();
    let mut texts = rule.draw().texts;
    texts.sort();
    assert_eq!(texts, ["1", "3"]);
    assert_eq!(seen.shown.get(), 1);
    up(&rule, Offset::new(x[0], 150.0));
}

// ---- Legends, decorations, fading edges -----------------------------------------------------------------------------

fn legends() {
    let draw = |vertical: bool| {
        let rule = KompozTestRule::with_viewport(
            kompozable_lambda!(move || {
                let label = remember_text_component();
                let icon: Rc<dyn Component> = Rc::new(ShapeComponent(fill = VicoFill::from(GREEN)));
                let items = move |s: &mut AdditionScope<LegendItem>, _: &ExtraStore| {
                    s.add(LegendItem(icon.clone(), label.clone(), "Sales".into()));
                    s.add(LegendItem(icon.clone(), label.clone(), "Costs".into()));
                };
                let legend = if vertical { remember_vertical_legend(items) } else { remember_horizontal_legend(items) };
                CartesianChartHostOfModel(
                    remember_cartesian_chart(vec![column_layer(RED)], legend = Some(legend)),
                    column_data(&[1, 2]),
                    modifier = Modifier.fill_max_size(),
                    scroll_state = remember_vico_scroll_state(scroll_enabled = false),
                );
            }),
            IntSize::new(300, 200),
        );
        rule.wait_for_idle();
        rule.draw()
    };
    let c = draw(false);
    assert_eq!(c.texts, ["Sales", "Costs"]);
    let (icons, columns) = (rects(&c, GREEN), rects(&c, RED));
    let bottom = columns.iter().map(|r| r.bottom).fold(0.0, f32::max);
    // (under the layers, side by side)
    assert!(icons.len() == 2 && icons.iter().all(|r| r.top >= bottom && near(r.width(), 8.0, 0.5)), "{icons:?}");
    assert!(near(icons[0].top, icons[1].top, 0.5) && icons[1].left > icons[0].right + 16.0);
    let c = draw(true);
    let icons = rects(&c, GREEN);
    // (one under the other, the layers shorter)
    assert!(icons.len() == 2 && icons[1].top > icons[0].bottom && near(icons[0].left, icons[1].left, 0.5));
    let vertical_bottom = rects(&c, RED).iter().map(|r| r.bottom).fold(0.0, f32::max);
    assert!(vertical_bottom < bottom, "{vertical_bottom} {bottom}");
}

fn decorations() {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let label = remember_text_component();
            let line = HorizontalLine(
                |_: &ExtraStore| 2.0,
                LineComponent(VicoFill::from(GREEN)),
                label_component = Some(label.clone()),
            );
            let area = HorizontalBox(
                |_: &ExtraStore| 1.0..=3.0,
                ShapeComponent(fill = VicoFill::from(BLUE)),
                label_component = Some(label),
            );
            CartesianChartHostOfModel(
                remember_cartesian_chart(
                    vec![column_layer(RED)],
                    decorations = vec![Rc::new(area) as Rc<dyn Decoration>, Rc::new(line)],
                ),
                column_data(&[1, 4]),
                modifier = Modifier.fill_max_size(),
                scroll_state = remember_vico_scroll_state(scroll_enabled = false),
            );
        }),
        IntSize::new(300, 200),
    );
    rule.wait_for_idle();
    let c = rule.draw();
    // (y 0 to 4 over the 200 px: 2 at 100, 1 to 3 from 150 to 50, both labeled)
    let line = rects(&c, GREEN);
    assert!(line.len() == 1 && near(line[0].center().y, 100.0, 1.0) && near(line[0].width(), 300.0, 1.0), "{line:?}");
    let area = rects(&c, BLUE);
    assert!(area.len() == 1 && near(area[0].top, 50.0, 1.0) && near(area[0].bottom, 150.0, 1.0), "{area:?}");
    assert!(c.texts.contains(&"2".to_string()) && c.texts.iter().any(|t| t.contains('1')), "{:?}", c.texts);
}

fn fading_edges() {
    let draw = |edges: bool| {
        let rule = KompozTestRule::with_viewport(
            kompozable_lambda!(move || {
                let fading_edges = edges.then(|| remember_fading_edges());
                CartesianChartHostOfModel(
                    remember_cartesian_chart(vec![column_layer(RED)], fading_edges = fading_edges),
                    column_data(&[1; 20]),
                    modifier = Modifier.fill_max_size(),
                );
            }),
            IntSize::new(300, 200),
        );
        rule.wait_for_idle();
        rule.draw()
    };
    let (plain, faded) = (draw(false), draw(true));
    // (a layer the edges are drawn over; at the start, only the end's)
    assert_eq!(faded.layers, plain.layers + 1);
    assert_eq!(faded.gradients, plain.gradients + 1);
}

// ---- Animated data ---------------------------------------------------------------------------------------------------

fn animated_data() {
    let producer = CartesianChartModelProducer::new();
    let shown = producer.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            CartesianChartHost(
                remember_cartesian_chart(vec![column_layer(RED)]),
                shown.clone(),
                modifier = Modifier.fill_max_size(),
                scroll_state = remember_vico_scroll_state(scroll_enabled = false),
            );
        }),
        IntSize::new(300, 200),
    );
    rule.wait_for_idle();
    let heights = || rects(&rule.draw(), RED).iter().map(|r| r.height()).collect::<Vec<_>>();
    rule.main_clock().set_auto_advance(false);
    producer.transact(|t| t.column_series(|s| s.series([2, 4])));
    rule.advance_frame();
    rule.advance_frame();
    // (growing from nothing along the 500 ms)
    rule.main_clock().advance_time_by(200);
    let growing = heights();
    assert!(growing.len() == 2 && growing[1] > 0.0 && growing[1] < 199.0, "{growing:?}");
    assert!(near(growing[0] * 2.0, growing[1], 1.0));
    rule.main_clock().advance_time_by(1000);
    rule.main_clock().set_auto_advance(true);
    rule.wait_for_idle();
    let full = heights();
    assert!(near(full[1], 200.0, 0.5) && near(full[0], 100.0, 0.5), "{full:?}");
    // (a change: from the old heights to the new, x 0 from 2 to 4; x 1 no longer drawn)
    rule.main_clock().set_auto_advance(false);
    producer.transact(|t| t.column_series(|s| s.series([4])));
    rule.advance_frame();
    rule.advance_frame();
    rule.main_clock().advance_time_by(150);
    let changing = heights();
    assert!(changing.len() == 1 && changing[0] > 100.5 && changing[0] < 199.5, "{changing:?}");
    rule.main_clock().advance_time_by(1000);
    rule.main_clock().set_auto_advance(true);
    rule.wait_for_idle();
    let done = heights();
    assert!(done.len() == 1 && near(done[0], 200.0, 0.5), "{done:?}");
}

// ---- Candlesticks ----------------------------------------------------------------------------------------------------

fn candlesticks() {
    let model = candlestick_model_build([0, 1, 2], [1, 2, 3], [2, 2, 1], [0, 1, 0], [3, 3, 4]);
    let data = CartesianChartModel::new(vec![Arc::new(model)], ExtraStore::new());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            CartesianChartHostOfModel(
                remember_cartesian_chart(vec![remember_candlestick_cartesian_layer()]),
                data.clone(),
                modifier = Modifier.fill_max_size(),
                scroll_state = remember_vico_scroll_state(scroll_enabled = false),
            );
        }),
        IntSize::new(300, 200),
    );
    rule.wait_for_idle();
    let c = rule.draw();
    let colors = VicoTheme::light().candlestick_cartesian_layer_colors;
    let (bullish, neutral, bearish) = (rects(&c, colors.bullish), rects(&c, colors.neutral), rects(&c, colors.bearish));
    // (a body and two wicks each; y 0 to 4 over the 200 px: the first's body from 2 to 1, 50 px)
    assert!(bullish.len() == 3 && neutral.len() >= 2 && bearish.len() == 3, "{bullish:?} {neutral:?} {bearish:?}");
    // (the candles as wide as the zoom makes them: the chart doesn't scroll, its content fills the width)
    let body = *bullish.iter().max_by(|a, b| a.width().total_cmp(&b.width())).unwrap();
    assert!(near(body.top, 100.0, 1.0) && near(body.bottom, 150.0, 1.0) && body.width() > 8.0, "{body:?}");
    let wicks: Vec<_> = bullish.iter().filter(|r| r.width() < body.width()).collect();
    let (top, bottom) =
        (wicks.iter().map(|r| r.top).fold(200.0, f32::min), wicks.iter().map(|r| r.bottom).fold(0.0, f32::max));
    assert!(near(top, 50.0, 1.0) && near(bottom, 200.0, 1.0), "{wicks:?}");
    // (the neutral one's body as thin as it may be: 1 px)
    assert!(neutral.iter().any(|r| near(r.height(), 1.0, 0.1) && near(r.width(), body.width(), 0.5)), "{neutral:?}");
}

fn candlestick_entries() {
    let model = candlestick_model_build([0, 1, 2], [1, 2, 3], [2, 2, 1], [0, 1, 0], [3, 3, 4]);
    let changes: Vec<_> = model.series().iter().map(|e| (e.absolute_change, e.relative_change)).collect();
    assert_eq!(
        changes,
        [(Change::Bullish, Change::Bullish), (Change::Neutral, Change::Neutral), (Change::Bearish, Change::Bearish),]
    );
    let model = CartesianChartModel::new(vec![Arc::new(model)], ExtraStore::new());
    assert_eq!((model.min_x(), model.max_x()), (0.0, 2.0));
    // (a low over the opening is no candle)
    assert!(std::panic::catch_unwind(|| candlestick_model_build([0], [1], [2], [1.5], [3])).is_err());
    assert!(std::panic::catch_unwind(|| candlestick_model_build([0], [1], [4], [0], [3])).is_err());
    // (from a transaction, x by index)
    let producer = CartesianChartModelProducer::new();
    producer.transact(|t| named_args!(t.candlestick_series_indexed([1, 2], [2, 1], [0, 0], [3, 3])));
    let model = producer.model().unwrap();
    assert_eq!((model.min_x(), model.max_x()), (0.0, 1.0));
}

// ---- Pies ------------------------------------------------------------------------------------------------------------

fn slice(color: Color) -> PieChartSlice {
    PieChartSlice { fill: VicoFill::from(color), ..PieChartSlice() }
}

/// A pie over 200 px, its area 200 px tall: what is drawn.
fn draw_pie(pie: impl Fn() -> PieChart + 'static, model: PieChartModel) -> RecordingCanvas {
    draw_pie_sized(pie, model).0
}

/// And the host's height.
fn draw_pie_sized(pie: impl Fn() -> PieChart + 'static, model: PieChartModel) -> (RecordingCanvas, i32) {
    let height = Rc::new(Cell::new(0));
    let seen = height.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let seen = seen.clone();
            PieChartHostOfModel(
                pie(),
                model.clone(),
                modifier = Modifier.on_size_changed(move |s| seen.set(s.height)),
                chart_area_height = Dp(200.0),
            );
        }),
        IntSize::new(200, 400),
    );
    rule.wait_for_idle();
    (rule.draw(), height.get())
}

fn pie_slices() {
    let slices = || series_slice_provider(vec![slice(RED), slice(GREEN)]);
    let c = draw_pie(move || named_args!(remember_pie_chart(slice_provider = slices())), PieChartModel::build([1, 3]));
    // (from the top clockwise: a quarter, then the rest; the whole 200 px across)
    let (red, green) = (paths(&c, RED), paths(&c, GREEN));
    assert!(red.len() == 1 && green.len() == 1);
    let r = red[0];
    assert!(
        near(r.left, 100.0, 1.0) && near(r.top, 0.0, 1.0) && near(r.right, 200.0, 1.0) && near(r.bottom, 100.0, 1.0),
        "{r:?}"
    );
    let g = green[0];
    assert!(
        near(g.left, 0.0, 1.0) && near(g.top, 0.0, 1.0) && near(g.right, 200.0, 1.0) && near(g.bottom, 200.0, 1.0),
        "{g:?}"
    );
    // (the theme's colors by default; slices repeated; a whole one alone)
    let c = draw_pie(|| remember_pie_chart(), PieChartModel::build([1, 1, 1, 1]));
    assert_eq!(c.paths.len(), 4);
    let colors = VicoTheme::light().pie_chart_colors;
    assert_eq!(c.path_colors[0], colors[0]);
    let c =
        draw_pie(move || named_args!(remember_pie_chart(slice_provider = slices())), PieChartModel::build([1, 1, 1]));
    assert_eq!((paths(&c, RED).len(), paths(&c, GREEN).len()), (2, 1));
    let c = draw_pie(move || named_args!(remember_pie_chart(slice_provider = slices())), PieChartModel::build([5]));
    assert!(paths(&c, RED).len() == 1 && near(paths(&c, RED)[0].width(), 200.0, 1.0));
    // (spacing between them: the quarter moved in from the edges by half of it)
    let c = draw_pie(
        move || named_args!(remember_pie_chart(slice_provider = slices(), spacing = Dp(10.0))),
        PieChartModel::build([1, 3]),
    );
    let r = paths(&c, RED)[0];
    assert!(r.left > 102.0 && r.bottom < 98.0, "{r:?}");
    // (an outer size)
    let c = draw_pie(
        move || {
            named_args!(remember_pie_chart(slice_provider = slices(), outer_size = fixed_outer_pie_size(Dp(100.0))))
        },
        PieChartModel::build([1, 3]),
    );
    assert!(near(paths(&c, GREEN)[0].width(), 100.0, 1.0));
    // (values that aren't)
    assert!(std::panic::catch_unwind(|| PieChartModel::build([-1])).is_err());
}

fn pie_labels_and_hole() {
    let slices = |label: PieChartSliceLabel| {
        let slice = |color| PieChartSlice { label: Some(label.clone()), ..slice(color) };
        series_slice_provider(vec![slice(RED), slice(GREEN)])
    };
    // (inside: in the middle of the slices)
    let c = draw_pie(
        move || {
            named_args!(remember_pie_chart(
                slice_provider = slices(named_args!(inside_slice_label(text_component = remember_text_component())))
            ))
        },
        PieChartModel::build([1, 3]),
    );
    assert_eq!(c.texts, ["1", "3"]);
    let (one, three) = (c.baselines[0], c.baselines[1]);
    assert!(one.x > 100.0 && one.y < 100.0 && three.x < 100.0, "{one:?} {three:?}");
    // (outside: room over and under the pie for them, a line out to each)
    let (c, height) = draw_pie_sized(
        move || {
            named_args!(remember_pie_chart(
                slice_provider = slices(named_args!(outside_slice_label(text_component = remember_text_component())))
            ))
        },
        PieChartModel::build([1, 3]),
    );
    assert_eq!(c.texts, ["1", "3"]);
    let green = paths(&c, GREEN)[0];
    assert!(height > 210 && green.top > 5.0 && near(green.width(), 200.0, 1.0), "{height} {green:?}");
    assert!(c.rects.len() + c.paths.len() >= 4, "{:?}", c.rects);
    // (a formatter's)
    let formatter: Rc<dyn PieValueFormatter> =
        Rc::new(|_: &PieChartMeasuringContext, v: f32, i: i32| AnnotatedString::from(format!("{i}: {v}%")));
    let f = formatter.clone();
    let c = draw_pie(
        move || {
            named_args!(remember_pie_chart(
                slice_provider = slices(named_args!(inside_slice_label(text_component = remember_text_component()))),
                value_formatter = f.clone(),
            ))
        },
        PieChartModel::build([25, 75]),
    );
    assert_eq!(c.texts, ["0: 25%", "1: 75%"]);
    // (a hole: an eighth no longer to the center)
    let plain = || series_slice_provider(vec![slice(RED), slice(GREEN)]);
    let c = draw_pie(move || named_args!(remember_pie_chart(slice_provider = plain())), PieChartModel::build([1, 7]));
    assert!(near(paths(&c, RED)[0].bottom, 100.0, 1.0));
    let c = draw_pie(
        move || named_args!(remember_pie_chart(slice_provider = plain(), inner_size = fixed_inner_pie_size(Dp(100.0)))),
        PieChartModel::build([1, 7]),
    );
    let r = paths(&c, RED)[0];
    assert!(near(r.bottom, 100.0 - 50.0 * std::f32::consts::FRAC_1_SQRT_2, 1.0), "{r:?}");
}

fn a_pie_from_a_producer() {
    let producer = PieChartModelProducer::new();
    let shown = producer.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            PieChartHost(
                named_args!(remember_pie_chart(slice_provider = series_slice_provider(vec![slice(RED), slice(GREEN)]))),
                shown.clone(),
                modifier = Modifier.fill_max_size(),
                placeholder = || kompoz_foundation::text::BasicText("loading"),
            );
        }),
        IntSize::new(200, 200),
    );
    rule.wait_for_idle();
    assert_eq!(rule.draw().texts, ["loading"]);
    rule.main_clock().set_auto_advance(false);
    producer.transact(|t| t.pie_model(|m| m.series([1, 3])));
    rule.advance_frame();
    rule.advance_frame();
    rule.main_clock().advance_time_by(300);
    // (animated in: the slices from nothing, fading in)
    let c = rule.draw();
    let red = paths(&c, RED);
    assert!(red.len() == 1 && red[0].right < 199.0 && c.layers >= 2, "{red:?}");
    rule.main_clock().advance_time_by(2000);
    rule.main_clock().set_auto_advance(true);
    rule.wait_for_idle();
    let c = rule.draw();
    assert!(near(paths(&c, RED)[0].right, 200.0, 1.0) && c.layers == 0, "{:?}", c.paths);
    // (extras, and the same data's model)
    let key: ExtraStoreKey<i32> = ExtraStoreKey::new();
    producer.transact(|t| {
        t.pie_model(|m| m.series([1.5, 2.5]));
        t.extras(|e| e.set(key, 7));
    });
    let model = producer.model().unwrap();
    assert_eq!((model.sum(), model.extra_store().get(key)), (4.0, 7));
    assert_eq!(model.entries()[0].value, 1.5);
    assert_eq!(PieChartModel::partial([1.5, 2.5]).complete(model.extra_store()), model);
}

fn turning_a_pie() {
    let held: Rc<RefCell<Option<PieRotationState>>> = Rc::default();
    let turn = |enabled: bool| {
        let h = held.clone();
        let rule = KompozTestRule::with_viewport(
            kompozable_lambda!(move || {
                let rotation = remember_pie_rotation_state(rotation_enabled = enabled, initial_rotation = 0.0);
                *h.borrow_mut() = Some(rotation.clone());
                PieChartHostOfModel(
                    named_args!(remember_pie_chart(
                        slice_provider = series_slice_provider(vec![slice(RED), slice(GREEN)])
                    )),
                    PieChartModel::build([1, 3]),
                    modifier = Modifier.fill_max_size(),
                    rotation_state = rotation,
                );
            }),
            IntSize::new(200, 200),
        );
        rule.wait_for_idle();
        assert_eq!(held.borrow().as_ref().unwrap().angle(), 0.0);
        // (a quarter turn clockwise along the ring, a frame each 10 degrees)
        let points: Vec<_> = (0..=9)
            .map(|i| {
                let a = (i as f32 * 10.0).to_radians();
                Offset::new(100.0 + 80.0 * a.cos(), 100.0 + 80.0 * a.sin())
            })
            .collect();
        slow_drag(&rule, &points);
        (held.borrow().as_ref().unwrap().angle(), rule.draw())
    };
    let (angle, c) = turn(true);
    assert!(angle > 80.0 && angle <= 90.5, "{angle}");
    // (the quarter from 3 o'clock to 6 turned to from 6 to 9: left and below)
    let r = paths(&c, RED)[0];
    assert!(near(r.right, 100.0, 12.0) && near(r.top, 100.0, 12.0) && r.left < 12.0 && r.bottom > 188.0, "{r:?}");
    let (angle, _) = turn(false);
    assert_eq!(angle, 0.0);
}
