use kompoz::prelude::*;
use kompoz::ui::draw::DrawScope;

// A Canvas draws with DrawScope's methods, in pixels of its size.
#[kompozable]
pub fn Gauge(fraction: f32) {
    Canvas(
        Modifier.size(96.dp()),
        on_draw = move |scope: &mut DrawScope| {
            let width = scope.to_px(8.dp());
            let size = scope.size();
            named_args!(scope.draw_circle(
                Color::LightGray,
                radius = size.min_dimension() / 2.0 - width / 2.0,
                style = Stroke(width).into(),
            ));
            named_args!(scope.draw_arc(
                Color(0xFF6750A4_i64),
                -90.0,
                360.0 * fraction,
                false,
                top_left = Offset::new(width / 2.0, width / 2.0),
                size = Size::new(size.width - width, size.height - width),
                style = Stroke(width, cap = StrokeCap::Round).into(),
            ));
        },
    );
}
