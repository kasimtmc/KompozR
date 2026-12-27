use kompoz::prelude::*;
use kompoz::ui::draw::DrawScope;

// The sound a player plays as bars: 8 bands from 100 Hz to 10 kHz. Read while drawing, the spectrum draws the Canvas
// again every frame without composing anything again; a beat makes the bars brighter for a moment.
#[kompozable]
pub fn SpectrumBars(player: MediaPlaybackState) {
    let spectrum = named_args!(remember_audio_spectrum(player, bands = 8, min_hz = 100.0, max_hz = 10_000.0));
    Canvas(
        Modifier.size_wh(160.dp(), 64.dp()),
        on_draw = move |scope: &mut DrawScope| {
            let bands = spectrum.bands();
            let size = scope.size();
            let width = size.width / bands.len() as f32;
            for (i, band) in bands.iter().enumerate() {
                let height = size.height * band;
                named_args!(scope.draw_rect(
                    Color(0xFF6750A4_i64),
                    top_left = Offset::new(i as f32 * width, size.height - height),
                    size = Size::new(width * 0.8, height),
                    alpha = 0.6 + 0.4 * spectrum.beat(),
                ));
            }
        },
    );
}
