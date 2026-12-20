use kompoz::prelude::*;
use kompoz::ui::draw::DrawScope;

// Sizes are written in dp; pointer positions, drawing and layout are in pixels. The density converts.
#[kompozable]
pub fn TapRuler() {
    let density = LocalDensity.current();
    let tapped = remember(mutable_state_of(String::from("Tap the ruler")));
    let shown = tapped.clone();
    let on_tap = move |s: PointerInputScope| {
        let shown = shown.clone();
        async move {
            s.detect_tap_gestures()
                .on_tap(move |offset: Offset| {
                    // A tap's position is in pixels: to_dp gives it in dp.
                    let x = density.to_dp(offset.x);
                    shown.set(format!("Tapped at {} dp", x.value() as i32));
                })
                .await
        }
    };
    Column(
        content = {
            Text(format!("24 dp = {} px", density.round_to_px(24.dp())));
            Canvas(
                Modifier.size_wh(240.dp(), 48.dp()).pointer_input((), on_tap),
                on_draw = |scope: &mut DrawScope| {
                    // DrawScope is a Density: to_px gives the ticks' dp in this screen's pixels.
                    let step = scope.to_px(24.dp());
                    let (width, tick) = (scope.size().width, scope.to_px(12.dp()));
                    let mut x = 0.0;
                    while x <= width {
                        scope.draw_line(Color::Gray, Offset::new(x, 0.0), Offset::new(x, tick));
                        x += step;
                    }
                },
            );
            Text(tapped.get());
        },
    );
}
