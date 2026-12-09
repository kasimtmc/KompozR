use kompoz::prelude::*;
use std::rc::Rc;

#[kompozable]
pub fn BudgetChart(#[default(Modifier)] modifier: Modifier) {
    let model_producer = remember(PieChartModelProducer::new);
    let producer = model_producer.clone();
    LaunchedEffect((), async move {
        producer.run_transaction(|t| t.pie_model(|m| m.series([50, 30, 20]))).await;
    });
    let colors = [Color(0xFF3949ABu32), Color(0xFF00897Bu32), Color(0xFFF4511Eu32)];
    let label = remember_text_component();
    let slice = |color: Color| PieChartSlice {
        fill: VicoFill(color),
        label: Some(outside_slice_label(text_component = label.clone())),
        ..PieChartSlice()
    };
    let percent = |_: &PieChartMeasuringContext, value: f32, _: i32| format!("{}%", value as i32);
    PieChartHost(
        remember_pie_chart(
            slice_provider = series_slice_provider(colors.map(slice).to_vec()),
            spacing = 2.dp(),
            // A donut: the hole 80 dp across.
            inner_size = fixed_inner_pie_size(80.dp()),
            value_formatter = Rc::new(percent),
        ),
        model_producer,
        modifier = modifier.fill_max_width(),
        // Dragged around, it turns.
        rotation_state = remember_pie_rotation_state(rotation_enabled = true),
    );
}
