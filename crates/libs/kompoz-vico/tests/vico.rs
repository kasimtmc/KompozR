//! Charts drawn headless: where the layers, axes and labels go.

#![allow(non_snake_case)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::{KompozTestRule, RecordingCanvas};
use kompoz_ui::platform::LocalLayoutDirection;
use kompoz_ui::*;
use kompoz_vico::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

tests!(
    lines_fit_the_width,
    a_gap_breaks_the_line,
    columns_grouped_and_negative,
    columns_stacked_by_key,
    both_layers_in_one_chart,
    layers_with_axes_of_their_own,
    axes_and_their_labels,
    axis_sizes_titles_and_inside_labels,
    right_to_left,
    labels_that_do_not_fit_are_left_out,
    a_segmented_axis,
    fills_by_y,
    points_and_data_labels,
    the_producer_and_its_extras,
    an_app_own_parts,
    the_host_s_size,
    small_and_odd_data,
    an_equal_chart_is_not_drawn_anew,
    the_theme,
);

const RED: Color = Color::Red;
const GREEN: Color = Color::Green;
const BLUE: Color = Color::Blue;

fn line_data(series: Vec<Vec<Option<f64>>>) -> CartesianChartModel {
    let model = LineCartesianLayerModel::build(|s| series.into_iter().for_each(|y| s.series(y)));
    CartesianChartModel::new(vec![Arc::new(model)], ExtraStore::new())
}

fn columns(series: &[&[i32]]) -> ColumnCartesianLayerModel {
    ColumnCartesianLayerModel::build(|s| series.iter().for_each(|y| s.series(y.iter().copied())))
}

fn column_data(series: &[&[i32]]) -> CartesianChartModel {
    CartesianChartModel::new(vec![Arc::new(columns(series))], ExtraStore::new())
}

/// A line 2 px thick in a color.
fn a_line(color: Color) -> LineCartesianLayerLine {
    LineCartesianLayerLine(single_line_fill(color))
}

fn lines(lines: Vec<LineCartesianLayerLine>) -> Rc<dyn CartesianLayer> {
    Rc::new(LineCartesianLayer(series_line_provider(lines)))
}

fn column(color: Color) -> LineComponent {
    LineComponent { thickness: Dp(16.0), ..LineComponent(VicoFill::from(color)) }
}

fn column_layer(colors: &[Color]) -> ColumnCartesianLayer {
    ColumnCartesianLayer(series_column_provider(colors.iter().map(|c| column(*c)).collect()))
}

fn draw(width: i32, height: i32, content: impl Fn() + 'static) -> RecordingCanvas {
    let rule = KompozTestRule::with_viewport(content, IntSize::new(width, height));
    rule.wait_for_idle();
    rule.draw()
}

/// A chart without axes over the whole viewport.
fn draw_layers(
    width: i32,
    height: i32,
    layers: Vec<Rc<dyn CartesianLayer>>,
    model: CartesianChartModel,
) -> RecordingCanvas {
    draw(
        width,
        height,
        kompozable_lambda!(move || {
            CartesianChartHostOfModel(
                remember_cartesian_chart(layers.clone()),
                model.clone(),
                modifier = Modifier.fill_max_size(),
                scroll_state = remember_vico_scroll_state(scroll_enabled = false),
            );
        }),
    )
}

fn rects(c: &RecordingCanvas, color: Color) -> Vec<Rect> {
    c.rects.iter().zip(&c.rect_colors).filter(|(_, c)| **c == color).map(|(r, _)| *r).collect()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.51
}

#[track_caller]
fn assert_rect(r: Rect, left: f32, top: f32, right: f32, bottom: f32) {
    let all = close(r.left, left) && close(r.top, top) && close(r.right, right) && close(r.bottom, bottom);
    assert!(all, "{r:?}, not {left} {top} {right} {bottom}");
}

/// Where a text starts.
#[track_caller]
fn at(c: &RecordingCanvas, text: &str) -> Offset {
    let i = c.texts.iter().position(|t| t == text).unwrap_or_else(|| panic!("no {text:?} in {:?}", c.texts));
    c.baselines[i]
}

// ---- Layers ----------------------------------------------------------------------------------------------------------

fn lines_fit_the_width() {
    // (11 points 32 dp apart: 320 px in 100 and in 400)
    for width in [100, 400] {
        let y = (0..=10).map(|y| Some(f64::from(y))).collect();
        let c = draw_layers(width, 102, vec![lines(vec![a_line(RED)])], line_data(vec![y]));
        assert_eq!(c.paths.len(), 1);
        // (from 0 at the bottom to 10 at the top, the line's half thickness in from the edges)
        let r = c.paths[0];
        assert!(r.left > -2.0 && r.left < 2.0 && r.right > width as f32 - 2.0, "{r:?}");
        assert!(r.top < 3.0 && r.bottom > 99.0, "{r:?}");
    }
}

fn a_gap_breaks_the_line() {
    let model = line_data(vec![vec![Some(1.0), Some(2.0), None, Some(2.0), Some(1.0), None, Some(1.0)]]);
    let area = LineCartesianLayerLine { area_fill: Some(single_area_fill(GREEN)), ..a_line(RED) };
    let c = draw_layers(182, 102, vec![lines(vec![area])], model);
    // (an area for each part of two points, then the line)
    assert_eq!(c.paths.len(), 3, "{:?}", c.paths);
    assert!(close(c.paths[0].left, 0.0) && close(c.paths[0].right, 30.3), "{:?}", c.paths[0]);
    assert!(close(c.paths[1].left, 91.0) && close(c.paths[1].right, 121.3), "{:?}", c.paths[1]);
    assert_eq!(c.path_colors, [GREEN, GREEN, RED]);
}

fn columns_grouped_and_negative() {
    // (a group 16 + 8 + 16 wide, 16 between two: 96 wide, in 192 twice that)
    let c = draw_layers(192, 100, vec![Rc::new(column_layer(&[RED, BLUE]))], column_data(&[&[10, -10], &[5, 10]]));
    let (red, blue) = (rects(&c, RED), rects(&c, BLUE));
    assert_rect(red[0], 0.0, 0.0, 32.0, 50.0);
    assert_rect(blue[0], 48.0, 25.0, 80.0, 50.0);
    assert_rect(red[1], 112.0, 50.0, 144.0, 100.0);
    assert_rect(blue[1], 160.0, 0.0, 192.0, 50.0);
}

fn columns_stacked_by_key() {
    let model = column_data(&[&[3, -4], &[7, -6], &[5, 5]]);
    let columns = series_column_provider(vec![column(RED), column(GREEN), column(BLUE)]);
    let stacked = named_args!(ColumnCartesianLayer(columns, stack_key_provider = Rc::new(StackedStackKeyProvider)));
    let c = draw_layers(96, 200, vec![Rc::new(stacked)], model);
    // (15 over 0 and 10 under it, 8 px a unit; 16 + 16 + 16 wide, twice that)
    assert_rect(rects(&c, RED)[0], 0.0, 96.0, 32.0, 120.0);
    assert_rect(rects(&c, GREEN)[0], 0.0, 40.0, 32.0, 96.0);
    assert_rect(rects(&c, BLUE)[0], 0.0, 0.0, 32.0, 40.0);
    assert_rect(rects(&c, RED)[1], 64.0, 120.0, 96.0, 152.0);
    assert_rect(rects(&c, GREEN)[1], 64.0, 152.0, 96.0, 200.0);
    assert_rect(rects(&c, BLUE)[1], 64.0, 80.0, 96.0, 120.0);
}

fn both_layers_in_one_chart() {
    let line = LineCartesianLayerModel::build(|s| s.series([10, 0]));
    // (each layer the model of its kind, whatever the order)
    let model = CartesianChartModel::new(vec![Arc::new(line), Arc::new(columns(&[&[5, 10]]))], ExtraStore::new());
    let layers: Vec<Rc<dyn CartesianLayer>> = vec![Rc::new(column_layer(&[BLUE])), lines(vec![a_line(RED)])];
    let c = draw_layers(96, 102, layers, model);
    assert_rect(rects(&c, BLUE)[0], 0.0, 51.0, 32.0, 101.0);
    // (the line from a column's middle to the other's)
    let r = c.paths[0];
    assert!(close(r.center().x, 48.0) && r.width() > 63.0 && r.width() < 68.0, "{r:?}");
}

fn layers_with_axes_of_their_own() {
    let layer = |color, position| -> Rc<dyn CartesianLayer> {
        let columns = series_column_provider(vec![column(color)]);
        Rc::new(named_args!(ColumnCartesianLayer(columns, vertical_axis_position = Some(position))))
    };
    let model = || Arc::new(columns(&[&[10]]));
    let large = Arc::new(columns(&[&[20]]));
    let data = CartesianChartModel::new(vec![model(), large], ExtraStore::new());
    let own = vec![layer(RED, AxisPositionVertical::Start), layer(BLUE, AxisPositionVertical::End)];
    let c = draw_layers(100, 100, own, data.clone());
    assert_rect(rects(&c, RED)[0], 0.0, 0.0, 100.0, 100.0);
    assert_rect(rects(&c, BLUE)[0], 0.0, 0.0, 100.0, 100.0);
    let shared: Vec<Rc<dyn CartesianLayer>> = vec![Rc::new(column_layer(&[RED])), Rc::new(column_layer(&[BLUE]))];
    let c = draw_layers(100, 100, shared, data);
    assert_rect(rects(&c, RED)[0], 0.0, 50.0, 100.0, 100.0);
}

// ---- Axes ------------------------------------------------------------------------------------------------------------

fn themed(content: impl Fn() + 'static) -> impl Fn() + 'static {
    let content = Rc::new(content);
    kompozable_lambda!(move || {
        let content = content.clone();
        let theme = VicoTheme { line_color: GREEN, text_color: BLUE, ..VicoTheme::light() };
        ProvideVicoTheme(theme, move || content());
    })
}

fn axes_and_their_labels() {
    let model = column_data(&[&[10, 20, 30]]);
    let c = draw(
        300,
        200,
        themed(kompozable_lambda!(move || {
            CartesianChartHostOfModel(
                remember_cartesian_chart(
                    vec![Rc::new(column_layer(&[RED])) as Rc<dyn CartesianLayer>],
                    start_axis = Some(remember_start_axis()),
                    top_axis = Some(remember_top_axis()),
                    end_axis = Some(remember_end_axis()),
                    bottom_axis = Some(remember_bottom_axis()),
                ),
                model.clone(),
                modifier = Modifier.fill_max_size(),
            );
        })),
    );
    assert_eq!(c.texts.iter().filter(|t| *t == "30").count(), 2, "{:?}", c.texts);
    assert_eq!(c.texts.iter().filter(|t| *t == "1").count(), 2, "{:?}", c.texts);
    assert!(c.colors.iter().all(|c| *c == BLUE));
    let column = rects(&c, RED)[2];
    // (the greatest value's label beside its column's top, 0's beside its foot; the x-values' under the columns)
    // (the top axis's "0" is the first drawn, or the second)
    let zeros = c.texts.iter().zip(&c.baselines).filter(|(t, _)| *t == "0").map(|(_, b)| *b);
    let (top, zero) = (at(&c, "30"), zeros.min_by(|a, b| a.x.total_cmp(&b.x)).unwrap());
    assert!((top.y - column.top).abs() < 8.0 && (zero.y - column.bottom).abs() < 20.0, "{top:?} {zero:?} {column:?}");
    let last = at(&c, "2");
    assert!(last.x > column.left && last.x < column.right, "{last:?} {column:?}");
    // (the axes' lines: two along, two down, the first from edge to edge of the others)
    let green = rects(&c, GREEN);
    let down: Vec<&Rect> = green.iter().filter(|r| r.width() <= 1.01 && r.height() > 100.0).collect();
    let along: Vec<&Rect> = green.iter().filter(|r| r.height() <= 1.01 && r.width() > 100.0).collect();
    assert_eq!((down.len(), along.len()), (2, 2), "{green:?}");
    for line in along {
        assert!(line.left <= down[0].left && line.right >= down[1].right, "{line:?} {down:?}");
    }
    // (the guidelines are dashed)
    assert!(c.paths.len() > 4);
}

fn axis_sizes_titles_and_inside_labels() {
    let model = column_data(&[&[10, 20, 30]]);
    let sized = move |size: BaseAxisSize, inside: bool, title: TitlePosition| {
        let model = model.clone();
        draw(
            300,
            200,
            themed(kompozable_lambda!(move || {
                let position = if inside { HorizontalLabelPosition::Inside } else { HorizontalLabelPosition::Outside };
                CartesianChartHostOfModel(
                    remember_cartesian_chart(
                        vec![Rc::new(column_layer(&[RED])) as Rc<dyn CartesianLayer>],
                        start_axis = Some(remember_start_axis(
                            size = size.clone(),
                            horizontal_label_position = position,
                            title_component = Some(TextComponent()),
                            title = |_: &ExtraStore| Some("kg".into()),
                            title_position = title,
                        )),
                    ),
                    model.clone(),
                    modifier = Modifier.fill_max_size(),
                );
            })),
        )
    };
    let first = |c: &RecordingCanvas| rects(c, RED)[0].left;
    let fixed = sized(BaseAxisSize::Fixed(Dp(60.0)), false, TitlePosition::Side);
    assert!(close(first(&fixed), 60.0), "{}", first(&fixed));
    // (the side's title turned, read upwards)
    assert!(fixed.texts.contains(&"kg".to_string()) && !fixed.transforms.is_empty());
    let auto = sized(auto_axis_size(), false, TitlePosition::Side);
    let wide = sized(BaseAxisSize::Text("1000000".into()), false, TitlePosition::Side);
    assert!(first(&auto) > 20.0 && first(&auto) < first(&wide), "{} {}", first(&auto), first(&wide));
    let inside = sized(auto_axis_size(), true, TitlePosition::Side);
    assert!(first(&inside) < first(&auto) - 10.0 && at(&inside, "30").x > first(&inside));
    let over = sized(auto_axis_size(), false, TitlePosition::End);
    assert!(over.transforms.is_empty() && at(&over, "kg").y < at(&over, "30").y);
}

fn right_to_left() {
    let model = column_data(&[&[10, 20, 30]]);
    let in_direction = move |direction| {
        let model = model.clone();
        draw(
            300,
            200,
            kompozable_lambda!(move || {
                let model = model.clone();
                KompozitionLocalProvider(&[LocalLayoutDirection.provides(direction)], move || {
                    CartesianChartHostOfModel(
                        remember_cartesian_chart(
                            vec![Rc::new(column_layer(&[RED])) as Rc<dyn CartesianLayer>],
                            start_axis = Some(remember_start_axis()),
                            bottom_axis = Some(remember_bottom_axis()),
                        ),
                        model.clone(),
                        modifier = Modifier.fill_max_size(),
                    );
                });
            }),
        )
    };
    let (ltr, rtl) = (in_direction(LayoutDirection::Ltr), in_direction(LayoutDirection::Rtl));
    for (a, b) in rects(&ltr, RED).into_iter().zip(rects(&rtl, RED)) {
        assert_rect(b, 300.0 - a.right, a.top, 300.0 - a.left, a.bottom);
    }
    // (the values at the right, the x-values from there)
    assert!(at(&ltr, "30").x < 20.0 && at(&rtl, "30").x > 270.0);
    assert!(at(&rtl, "0").x > at(&rtl, "2").x);
}

fn labels_that_do_not_fit_are_left_out() {
    let y: Vec<i32> = (0..100).collect();
    let model = column_data(&[&y]);
    for segmented in [false, true] {
        let model = model.clone();
        let c = draw(
            300,
            200,
            kompozable_lambda!(move || {
                let placer = if segmented { segmented_item_placer() } else { aligned_item_placer() };
                CartesianChartHostOfModel(
                    remember_cartesian_chart(
                        vec![Rc::new(column_layer(&[RED])) as Rc<dyn CartesianLayer>],
                        bottom_axis = Some(remember_bottom_axis(item_placer = placer)),
                    ),
                    model.clone(),
                    modifier = Modifier.fill_max_size(),
                );
            }),
        );
        // (two digits and their padding: some 22 px)
        assert!(c.texts.len() > 5 && c.texts.len() < 15, "{:?}", c.texts);
        assert!(c.texts.iter().all(|t| t.parse::<i32>().is_ok()), "{:?}", c.texts);
        assert!(c.baselines.windows(2).all(|w| w[1].x - w[0].x > 15.0));
    }
}

fn a_segmented_axis() {
    let model = column_data(&[&[1, 2, 3]]);
    let c = draw(
        296,
        200,
        themed(kompozable_lambda!(move || {
            CartesianChartHostOfModel(
                remember_cartesian_chart(
                    vec![Rc::new(column_layer(&[RED])) as Rc<dyn CartesianLayer>],
                    bottom_axis = Some(remember_bottom_axis(item_placer = segmented_item_placer())),
                    layer_padding = |_: &ExtraStore| CartesianLayerPadding {
                        scalable_start: Dp(8.0),
                        scalable_end: Dp(8.0),
                        ..CartesianLayerPadding()
                    },
                ),
                model.clone(),
                modifier = Modifier.fill_max_size(),
            );
        })),
    );
    // (a tick before each column and after the last one)
    let ticks: Vec<Rect> = rects(&c, GREEN).into_iter().filter(|r| r.width() <= 1.01).collect();
    assert_eq!(ticks.len(), 4, "{ticks:?}");
    assert!(close(ticks[0].left, 0.0) && close(ticks[3].right, 296.0), "{ticks:?}");
    for (column, pair) in rects(&c, RED).iter().zip(ticks.windows(2)) {
        assert!(close(column.center().x, (pair[0].center().x + pair[1].center().x) / 2.0), "{column:?} {pair:?}");
    }
}

// ---- Parts -----------------------------------------------------------------------------------------------------------

fn fills_by_y() {
    let model = line_data(vec![vec![Some(10.0), Some(-10.0)]]);
    let line = |fill, area| LineCartesianLayerLine { area_fill: area, ..LineCartesianLayerLine(fill) };
    let double = line(double_line_fill(RED, BLUE), Some(double_area_fill(RED, BLUE)));
    let c = draw_layers(100, 102, vec![lines(vec![double])], model.clone());
    // (the line black on a layer, the fills kept where it is)
    let (red, blue) = (rects(&c, RED), rects(&c, BLUE));
    assert_rect(red[0], 0.0, 0.0, 100.0, 52.0);
    assert_rect(blue[0], 0.0, 52.0, 100.0, 102.0);
    assert_eq!(c.path_colors.iter().filter(|c| **c == RED || **c == BLUE).count(), 2);
    let scale = |s: &mut ColorScaleScope| {
        s.at(RED, 10);
        s.at(BLUE, -10.0);
    };
    let scaled = line(color_scale_line_fill(scale), Some(color_scale_area_fill(scale)));
    let c = draw_layers(100, 102, vec![lines(vec![scaled])], model);
    assert!(c.gradients >= 1, "{}", c.gradients);
}

fn points_and_data_labels() {
    let point = LineCartesianLayerPoint(Rc::new(ShapeComponent()) as Rc<dyn Component>);
    let line = LineCartesianLayerLine {
        point_provider: Some(single_point_provider(point)),
        data_label: Some(TextComponent()),
        ..a_line(RED)
    };
    let model = line_data(vec![vec![Some(1.0), Some(20.0), None, Some(0.5)]]);
    let c = draw_layers(308, 108, vec![lines(vec![line])], model);
    let points = rects(&c, Color::Black);
    // (8 px, whole at the ends)
    assert_eq!(points.len(), 3);
    assert_rect(points[0], 0.0, 95.0, 8.0, 103.0);
    assert_rect(points[1], 100.0, 0.0, 108.0, 8.0);
    assert!(close(points[2].right, 308.0));
    // (over its point, under it where there is no room over it; the first's has none beside it)
    let label = at(&c, "20");
    assert!(label.y > points[1].bottom && label.x < 104.0, "{label:?}");

    let provider = series_column_provider(vec![column(RED)]);
    let columns = named_args!(ColumnCartesianLayer(provider, data_label = Some(TextComponent())));
    let c = draw_layers(300, 200, vec![Rc::new(columns)], column_data(&[&[10, -5, 20, -20]]));
    let red = rects(&c, RED);
    assert!(at(&c, "10").y < red[0].top && at(&c, "10").x > red[0].left);
    assert!(at(&c, "\u{2212}5").y > red[1].bottom, "{:?}", c.texts);
}

fn the_producer_and_its_extras() {
    let producer = CartesianChartModelProducer::new();
    let names: ExtraStoreKey<Vec<String>> = ExtraStoreKey::new();
    let shown = producer.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let formatter = move |context: &CartesianMeasuringContext, x: f64, _: Option<AxisPositionVertical>| {
                context.extra_store().get(names)[x as usize].clone()
            };
            CartesianChartHost(
                remember_cartesian_chart(
                    vec![remember_column_cartesian_layer()],
                    bottom_axis = Some(remember_bottom_axis(value_formatter = Rc::new(formatter))),
                ),
                shown.clone(),
                modifier = Modifier.fill_max_size(),
                placeholder = || kompoz_foundation::text::BasicText("loading"),
            );
        }),
        IntSize::new(300, 200),
    );
    assert_eq!(rule.draw().texts, ["loading"]);
    let transact = |values: [i32; 2], of: [&str; 2]| {
        let of: Vec<String> = of.map(String::from).to_vec();
        producer.transact(move |t| {
            t.column_series(|s| s.series(values));
            t.extras(|e| e.set(names, of));
        });
        rule.wait_for_idle();
        rule.draw()
    };
    let c = transact([1, 2], ["Jan", "Feb"]);
    assert_eq!(c.texts, ["Jan", "Feb"]);
    let heights = |c: &RecordingCanvas| -> Vec<f32> {
        rects(c, VicoTheme::light().column_cartesian_layer_colors[0]).iter().map(|r| r.height()).collect()
    };
    let before = heights(&c);
    assert!(close(before[0] * 2.0, before[1]), "{before:?}");
    let c = transact([2, 1], ["Mar", "Apr"]);
    assert_eq!(c.texts, ["Mar", "Apr"]);
    assert!(close(heights(&c)[0], before[1]));
}

/// A column red where it is under 0, blue over it.
struct BySign;

impl ColumnProvider for BySign {
    fn get_column(&self, entry: &ColumnCartesianLayerModelEntry, _: &ExtraStore) -> LineComponent {
        column(if entry.y < 0.0 { RED } else { BLUE })
    }
    fn get_widest_series_column(&self, _: &SeriesKey, _: i32, _: &ExtraStore) -> LineComponent {
        column(BLUE)
    }
}

/// A cross of two rects.
struct Cross;

impl Component for Cross {
    fn draw(&self, context: &mut DrawingContext<'_, '_>, left: f32, top: f32, right: f32, bottom: f32) {
        let line = LineComponent(VicoFill::from(GREEN));
        line.draw_horizontal(context, left, right, (top + bottom) / 2.0, 1.0);
        line.draw_vertical(context, (left + right) / 2.0, top, bottom, 1.0);
    }
}

fn an_app_own_parts() {
    let c = draw_layers(96, 100, vec![Rc::new(ColumnCartesianLayer(Rc::new(BySign)))], column_data(&[&[1, -1]]));
    assert_eq!((rects(&c, BLUE).len(), rects(&c, RED).len()), (1, 1));
    let point = LineCartesianLayerPoint(Rc::new(Cross));
    let line = LineCartesianLayerLine { point_provider: Some(single_point_provider(point)), ..a_line(RED) };
    let c = draw_layers(100, 100, vec![lines(vec![line])], line_data(vec![vec![Some(1.0), Some(2.0)]]));
    assert_eq!(rects(&c, GREEN).len(), 4);
}

// ---- The host --------------------------------------------------------------------------------------------------------

fn the_host_s_size() {
    let model = column_data(&[&[1, 2, 3]]);
    let sizes = Rc::new(Cell::new((IntSize::Zero, IntSize::Zero)));
    let seen = sizes.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (first, second, model) = (seen.clone(), seen.clone(), model.clone());
            Column(|| {
                let layers = vec![Rc::new(column_layer(&[RED])) as Rc<dyn CartesianLayer>];
                CartesianChartHostOfModel(
                    remember_cartesian_chart(layers.clone()),
                    model.clone(),
                    modifier = Modifier.on_size_changed(move |s| first.set((s, first.get().1))),
                    chart_area_height = Dp(120.0),
                );
                CartesianChartHostOfModel(
                    remember_cartesian_chart(layers, bottom_axis = Some(remember_bottom_axis())),
                    model.clone(),
                    modifier = Modifier.on_size_changed(move |s| second.set((second.get().0, s))),
                    chart_area_height = Dp(120.0),
                );
            });
        }),
        IntSize::new(300, 800),
    );
    rule.wait_for_idle();
    let (bare, with_axis) = sizes.get();
    assert_eq!(bare, IntSize::new(300, 120));
    assert!(with_axis.width == 300 && with_axis.height > 130 && with_axis.height < 160, "{with_axis:?}");
}

fn small_and_odd_data() {
    let all_axes = |model: CartesianChartModel, width, height| {
        draw(
            width,
            height,
            kompozable_lambda!(move || {
                CartesianChartHostOfModel(
                    remember_cartesian_chart(
                        vec![remember_column_cartesian_layer(), remember_line_cartesian_layer()],
                        start_axis = Some(remember_start_axis(item_placer = count_item_placer())),
                        end_axis = Some(remember_end_axis()),
                        top_axis = Some(remember_top_axis(item_placer = extremes_item_placer())),
                        bottom_axis = Some(remember_bottom_axis()),
                    ),
                    model.clone(),
                    modifier = Modifier.fill_max_size(),
                );
            }),
        )
    };
    // (one value, no values, none at all, values all the same, no room: nothing panics, nothing is NaN)
    for model in [
        column_data(&[&[0]]),
        line_data(vec![vec![Some(5.0)]]),
        line_data(vec![vec![None, None]]),
        line_data(vec![vec![Some(1e-12), Some(1e12)]]),
        CartesianChartModel::new(Vec::new(), ExtraStore::new()),
    ] {
        for (width, height) in [(300, 200), (40, 30), (3, 3)] {
            let c = all_axes(model.clone(), width, height);
            assert!(c.rects.iter().chain(&c.paths).all(|r| r.left.is_finite() && r.top.is_finite()));
            assert!(c.baselines.iter().all(|b| b.x.is_finite() && b.y.is_finite()));
        }
    }
}

fn an_equal_chart_is_not_drawn_anew() {
    let (recomposed, count) = (mutable_state_of(0), Rc::new(Cell::new(0)));
    let (state, kept) = (recomposed.clone(), Rc::new(std::cell::RefCell::new(Vec::new())));
    let (seen, charts) = (count.clone(), kept.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let _ = state.get();
            seen.set(seen.get() + 1);
            let chart = remember_cartesian_chart(
                vec![
                    remember_column_cartesian_layer(),
                    remember_line_cartesian_layer(
                        line_provider = series_line_provider(vec![remember_line(interpolator = cubic_interpolator())]),
                    ),
                ],
                start_axis = Some(remember_start_axis(
                    item_placer = step_item_placer(step = |_: &ExtraStore| Some(5.0)),
                    title = |_: &ExtraStore| Some("y".into()),
                )),
                bottom_axis = Some(remember_bottom_axis()),
            );
            charts.borrow_mut().push(chart);
        }),
        IntSize::new(100, 100),
    );
    recomposed.set(1);
    rule.wait_for_idle();
    assert_eq!(count.get(), 2);
    let kept = kept.borrow();
    assert!(kept[0] == kept[1] && Rc::ptr_eq(&kept[0].layers()[0], &kept[1].layers()[0]));
}

fn the_theme() {
    let model = column_data(&[&[1]]);
    let c = draw(
        100,
        100,
        kompozable_lambda!(move || {
            let model = model.clone();
            kompoz_material3::MaterialTheme(move || {
                let model = model.clone();
                ProvideVicoTheme(remember_m3_vico_theme(), move || {
                    CartesianChartHostOfModel(
                        remember_cartesian_chart(vec![remember_column_cartesian_layer()]),
                        model.clone(),
                        modifier = Modifier.fill_max_size(),
                    );
                });
            });
        }),
    );
    assert_eq!(rects(&c, kompoz_material3::light_color_scheme().primary).len(), 1, "{:?}", c.rect_colors);
}
