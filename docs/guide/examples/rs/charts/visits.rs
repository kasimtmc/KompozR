use kompoz::prelude::*;
use std::rc::Rc;
use std::sync::Arc;

// A month of visits: wider than the screen, so the chart scrolls and zooms.
pub const DAILY_VISITS: [i32; 30] = [
    12, 15, 11, 18, 22, 19, 25, 24, 21, 27, 30, 28, 26, 31, 35, 33, 29, 32, 38, 41, 37, 34, 39, 43, 40, 36, 42, 46, 44,
    48,
];

#[kompozable]
pub fn VisitsChart(#[default(Modifier)] modifier: Modifier) {
    let model = remember(|| {
        let columns = ColumnCartesianLayerModel::build(|s| s.series(DAILY_VISITS));
        CartesianChartModel::new(vec![Arc::new(columns)], ExtraStore::new())
    });
    // Shown on the last day at first; ten days in view.
    let scroll_state = remember_vico_scroll_state(initial_scroll = Rc::new(<dyn AbsoluteScroll>::End));
    let zoom_state = remember_vico_zoom_state(initial_zoom = x_zoom(10.0));
    let label = remember_text_component();
    let marker = remember_default_cartesian_marker(
        label.clone(),
        value_formatter = default_marker_value_formatter(decimal_count = 0, suffix = " visits".to_string()),
        guideline = Some(remember_line_component(fill = VicoFill(Color::Gray), thickness = 1.dp())),
    );
    let best = DAILY_VISITS.iter().enumerate().max_by_key(|(_, v)| **v).map_or(0, |(i, _)| i);
    let on_best = marker.clone();
    let icon: Rc<dyn Component> =
        Rc::new(ShapeComponent(fill = VicoFill(Color(0xFF00897Bu32)), shape = Arc::new(CircleShape)));
    let legend_label = label.clone();
    CartesianChartHostOfModel(
        remember_cartesian_chart(
            vec![remember_column_cartesian_layer(
                column_provider = series_column_provider(vec![remember_line_component(
                    fill = VicoFill(Color(0xFF00897Bu32)),
                    thickness = 12.dp(),
                )]),
            )],
            start_axis = Some(remember_start_axis()),
            bottom_axis = Some(remember_bottom_axis(
                value_formatter = Rc::new(|_: &CartesianMeasuringContext, x: f64, _: Option<AxisPositionVertical>| {
                    format!("{}", x as i32 + 1)
                }),
            )),
            // Where a column is pressed, and on the best day always.
            marker = Some(marker),
            persistent_markers =
                Some(Rc::new(move |s: &mut PersistentMarkerScope, _: &ExtraStore| s.at(&on_best, best as i32))),
            // The goal as a line, and what the colors are.
            decorations = vec![Rc::new(HorizontalLine(
                |_: &ExtraStore| 30.0,
                remember_line_component(fill = VicoFill(Color::Red), thickness = 1.dp()),
                label_component = Some(label),
            )) as Rc<dyn Decoration>],
            legend = Some(remember_horizontal_legend(move |s: &mut AdditionScope<LegendItem>, _: &ExtraStore| {
                s.add(LegendItem(icon.clone(), legend_label.clone(), "Visits".into()))
            })),
            fading_edges = Some(remember_fading_edges()),
        ),
        model,
        modifier = modifier.fill_max_width(),
        scroll_state = scroll_state,
        zoom_state = zoom_state,
    );
}
