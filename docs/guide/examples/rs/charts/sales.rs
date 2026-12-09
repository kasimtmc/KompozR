use kompoz::prelude::*;
use std::rc::Rc;
use std::sync::LazyLock;

// What the bottom axis calls the x-values, kept beside the data.
static MONTH_NAMES: LazyLock<ExtraStoreKey<Vec<String>>> = LazyLock::new(ExtraStoreKey::new);

#[kompozable]
pub fn SalesChart(#[default(Modifier)] modifier: Modifier) {
    let model_producer = remember(CartesianChartModelProducer::new);
    let producer = model_producer.clone();
    LaunchedEffect((), async move {
        producer
            .run_transaction(|t| {
                t.column_series(|s| {
                    s.series([5, 6, 4, 8]);
                    s.series([3, 2, 4, 5]);
                });
                t.line_series(|s| s.series([Some(6.0), Some(7.5), Some(7.0), None]));
                t.extras(|e| e.set(*MONTH_NAMES, ["Jan", "Feb", "Mar", "Apr"].map(String::from).to_vec()));
            })
            .await;
    });
    let month = |context: &CartesianMeasuringContext, x: f64, _: Option<AxisPositionVertical>| {
        context.extra_store().get(*MONTH_NAMES)[x as usize].clone()
    };
    CartesianChartHost(
        remember_cartesian_chart(
            vec![
                // The columns of one month on one another.
                remember_column_cartesian_layer(
                    column_provider = series_column_provider(vec![
                        remember_line_component(fill = VicoFill(Color(0xFF6750A4u32)), thickness = 16.dp()),
                        remember_line_component(fill = VicoFill(Color(0xFFB69DF8u32)), thickness = 16.dp()),
                    ]),
                    stack_key_provider = Rc::new(StackedStackKeyProvider),
                ),
                // The plan over them; April has none yet, so the line ends in March.
                remember_line_cartesian_layer(
                    line_provider = series_line_provider(vec![remember_line(
                        fill = single_line_fill(Color(0xFFEF6C00u32)),
                        interpolator = cubic_interpolator(),
                    )]),
                ),
            ],
            start_axis = Some(remember_start_axis(value_formatter = decimal_value_formatter(suffix = "k".to_string()))),
            bottom_axis = Some(remember_bottom_axis(value_formatter = Rc::new(month))),
        ),
        model_producer,
        modifier = modifier.fill_max_width(),
    );
}
