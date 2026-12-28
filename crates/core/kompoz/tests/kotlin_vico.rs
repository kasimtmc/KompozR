//! (stage 18 E) Vico's charts in Kotlin (kr/vico.kr, kr/vico_fills.kr): its nested names (`VerticalAxis.ItemPlacer.
//! step`), its `Fill` and `Insets` by the file's import, a series' numbers and gaps, its interfaces implemented.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::{KompozTestRule, RecordingCanvas};

kompoz_file!("tests/kr/vico.kr");

// (a module of its own: `Fill` by its name, beside Compose's as another)
mod fills {
    use kompoz::prelude::*;
    kompoz::kompoz_file!("tests/kr/vico_fills.kr");
}

// (scrolling, markers, legends, candlesticks, pies)
mod more {
    use kompoz::prelude::*;
    kompoz::kompoz_file!("tests/kr/vico_more.kr");
}

fn draw(content: impl Fn() + 'static) -> RecordingCanvas {
    let rule = KompozTestRule::with_viewport(content, IntSize::new(400, 300));
    rule.wait_for_idle();
    rule.draw()
}

fn rects(c: &RecordingCanvas, color: Color) -> Vec<Rect> {
    c.rects.iter().zip(&c.rect_colors).filter(|(_, c)| **c == color).map(|(r, _)| *r).collect()
}

fn a_chart_of_produced_data() {
    let producer = CartesianChartModelProducer::new();
    let c = draw(kompozable_lambda!(move || ProducedChart(producer.clone())));
    let (red, blue) = (rects(&c, Color::Red), rects(&c, Color::Blue));
    assert_eq!((red.len(), blue.len()), (4, 4));
    for (r, b) in red.iter().zip(&blue) {
        assert!((r.top - b.bottom).abs() < 0.5 && r.left == b.left, "{r:?} {b:?}");
    }
    for text in ["10 kg", "20 kg", "Mo", "Th"] {
        assert!(c.texts.iter().any(|t| t == text), "{text}: {:?}", c.texts);
    }
    assert!(c.path_colors.contains(&Color::Green) && c.path_colors.contains(&Color::Magenta));
}

fn a_line_s_parts() {
    let c = draw(kompozable_lambda!(|| LineParts()));
    assert_eq!(rects(&c, Color::Cyan).len(), 2);
    assert!(c.texts.iter().any(|t| t == "10") && c.gradients > 0, "{:?} {}", c.texts, c.gradients);
}

fn axes_parts() {
    let c = draw(kompozable_lambda!(|| AxisParts(bar_model())));
    // (30 dp with the margins)
    assert!(rects(&c, Color::Red)[0].left >= 70.0);
    assert!(rects(&c, Color::Yellow).iter().all(|r| r.width() >= 27.9));
    assert!(!rects(&c, Color::Yellow).is_empty() && c.texts.iter().any(|t| t == "kg"), "{:?}", c.texts);
}

fn an_app_s_own_parts() {
    let producer = CartesianChartModelProducer::new();
    let shown = producer.clone();
    let content = kompozable_lambda!(move || OwnParts(shown.clone()));
    let rule = KompozTestRule::with_viewport(content, IntSize::new(400, 300));
    rule.wait_for_idle();
    assert_eq!(rule.draw().texts, ["nothing yet"]);
    producer.transact(|t| {
        t.column_series(|s| s.series([10, 30]));
        t.line_series(|s| s.series([10, 30]));
        t.extras(|e| e.set(LimitKey.with(|k| *k), 20.0));
    });
    rule.wait_for_idle();
    let c = rule.draw();
    let (low, high) = (rects(&c, Color::Blue), rects(&c, Color::Red));
    // (30 and 10 of 50, but for the points' halves)
    assert!((high[0].top - 120.0).abs() < 4.0 && (low[0].top - 240.0).abs() < 4.0, "{low:?} {high:?}");
}

fn fills_by_their_imports() {
    let c = draw(kompozable_lambda!(|| fills::BothFills()));
    assert_eq!(rects(&c, Color::Red).len(), 2);
    assert!(rects(&c, Color::Blue).len() == 1);
}

fn the_theme() {
    let c = draw(kompozable_lambda!(|| Themed(|| AxisParts(bar_model()))));
    assert!(c.colors.contains(&Color::Red));
}

fn scrolled_with_a_marker_legend_and_line() {
    let c = draw(kompozable_lambda!(|| more::ScrolledChart()));
    // (scrolled to the end: the last column, 3 high, at the right; the persistent marker on it)
    let red = rects(&c, Color::Red);
    let last = red.iter().map(|r| r.right).fold(0.0, f32::max);
    assert!(last > 360.0 && last <= 400.0, "{red:?}");
    assert!(c.texts.iter().any(|t| t == "2 kg") && c.texts.iter().any(|t| t == "Kilos"), "{:?}", c.texts);
    // (the guideline, the line at 2; the legend's round icon and the marker's indicator)
    assert!(!rects(&c, Color::Green).is_empty() && !rects(&c, Color::Blue).is_empty(), "{:?}", c.rect_colors);
    assert!(c.path_colors.contains(&Color::Cyan) && c.path_colors.contains(&Color::Red), "{:?}", c.path_colors);
    assert!(c.layers >= 1 && c.gradients >= 1);
}

fn zoomed_and_scrolled_from_code() {
    let scrolled = mutable_state_of(-1.0f32);
    let s = scrolled.clone();
    let rule =
        KompozTestRule::with_viewport(kompozable_lambda!(move || more::ZoomedChart(s.clone())), IntSize::new(400, 300));
    rule.wait_for_idle();
    assert!(scrolled.get() > 0.0, "{}", scrolled.get());
}

fn candles_in_kotlin() {
    let producer = CartesianChartModelProducer::new();
    let p = producer.clone();
    let c = draw(kompozable_lambda!(move || more::Candles(p.clone())));
    assert!(rects(&c, Color::Green).len() == 3 && rects(&c, Color::Red).len() == 3, "{:?}", c.rect_colors);
    assert!(c.texts.iter().any(|t| t == "4"), "{:?}", c.texts);
}

fn pies_in_kotlin() {
    let producer = PieChartModelProducer::new();
    let p = producer.clone();
    let c = draw(kompozable_lambda!(move || more::Donut(p.clone())));
    assert_eq!(c.texts, ["0: 1", "1: 3"]);
    let colors = &c.path_colors;
    assert!(colors.contains(&Color::Red) && colors.contains(&Color::Green), "{colors:?}");
    let c = draw(kompozable_lambda!(|| more::PlainPie()));
    assert_eq!(c.paths.len(), 3);
}

tests!(
    a_chart_of_produced_data,
    a_line_s_parts,
    axes_parts,
    an_app_s_own_parts,
    fills_by_their_imports,
    the_theme,
    scrolled_with_a_marker_legend_and_line,
    zoomed_and_scrolled_from_code,
    candles_in_kotlin,
    pies_in_kotlin,
);
