//! (stage 19) KompozR's own motion components (kompoz-motion, Kotlin's `dev.kompozr.motion`) in Kotlin's syntax
//! (kr/motion.kr through `kompoz_file!`, imported from their package): the animated indicators tell accessibility
//! their progress and draw in the theme's colors; the sun thumb's rays reach further while it is pressed and rest
//! where the system's animations are off; the marks of a track without steps stand at their fractions, none in the
//! thumb's gap, and Compose's own `SliderDefaults.Track` draws none.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::coroutines::{LocalEffectCoroutineContext, current_effect_coroutine_context};
use kompoz::prelude::*;
use kompoz::test::{KompozTestRule, RecordingCanvas};
use kompoz::ui::MotionDurationScale;
use kompoz::ui::semantics::ProgressBarRangeInfo;

kompoz_file!("tests/kr/motion.kr");

kompoz! {
    @Kompozable
    fun LoneSun(motion: SunRayMotion) {
        val source = remember { MutableInteractionSource() }
        Box(modifier = Modifier.padding(10.dp)) {
            SunThumb(source, rayMotion = motion, modifier = Modifier.testTag("lone"))
        }
    }

    @Kompozable
    fun Marked(value: Float, plain: Boolean) {
        val state = rememberSliderState(value = value)
        Slider(state = state, onValueChange = { state.value = it }, modifier = Modifier.width(300.dp).testTag("marked"),
               track = { s ->
                   if (plain) SliderDefaults.Track(s, drawTick = { offset, _ -> drawLine(Color.Red, offset, offset + Offset(0f, 1f), strokeWidth = 2f) })
                   else SliderDefaults.MarkedTrack(s, SliderMarks.at(0.25f, 0.5f, 0.8f),
                                                   drawMark = { offset, _ -> drawLine(Color.Red, offset, offset + Offset(0f, 1f), strokeWidth = 2f) })
               })
    }
}

fn determinate(current: f32) -> ProgressBarRangeInfo {
    ProgressBarRangeInfo::new(current, 0.0..=1.0, 0)
}

fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

fn indicators_tell_their_progress() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| MotionIndicators(0.4)));
    for tag in ["striped", "segments", "pulsing", "ring", "dots"] {
        rule.on_node_with_tag(tag).assert_exists().assert_range_info_equals(determinate(0.4));
    }
    for tag in ["pole", "segments-wave", "breathing", "comet", "dots-wave"] {
        rule.on_node_with_tag(tag).assert_exists().assert_range_info_equals(ProgressBarRangeInfo::Indeterminate);
    }
    // Their sizes unless the modifier says: the bars 240 dp wide (8, 6 and 4 high), the ring 40, four dots of 8 dp
    // 6 apart.
    let size = |tag: &str| rule.on_node_with_tag(tag).get_unclipped_bounds_in_root();
    let striped = size("striped");
    assert!(near(striped.width(), 240.0, 0.01) && near(striped.height(), 8.0, 0.01), "{striped:?}");
    assert!(near(size("segments").height(), 6.0, 0.01) && near(size("pulsing").height(), 4.0, 0.01));
    assert!(near(size("ring").width(), 40.0, 0.01) && near(size("ring").height(), 40.0, 0.01));
    assert!(near(size("dots").width(), 4.0 * 8.0 + 3.0 * 6.0, 0.01));
    // In the theme's colors: its primary for the progress, the secondary container for the tracks.
    let cs = light_color_scheme();
    let canvas = rule.draw();
    let colors: Vec<Color> = canvas.path_colors.iter().chain(&canvas.rect_colors).copied().collect();
    assert!(colors.contains(&cs.primary), "{colors:?}");
    assert!(colors.contains(&cs.secondary_container), "{colors:?}");
    // The rings' 4 dp strokes: the determinate one's track and progress, the comet.
    let d = rule.density().density;
    let rings = canvas.path_strokes.iter().filter(|w| near(**w, 4.0 * d, 0.01)).count();
    assert!(rings >= 3, "{:?}", canvas.path_strokes);
}

/// The stroked paths in `color` (a line with round caps is one): where each lands (its caps left out).
fn stroked(canvas: &RecordingCanvas, color: Color) -> Vec<Rect> {
    (0..canvas.paths.len())
        .filter(|&i| canvas.path_colors[i] == color && canvas.path_strokes[i] > 0.0)
        .map(|i| canvas.paths[i])
        .collect()
}

/// The sun's rays (its stroked lines) and their mean length.
fn rays(canvas: &RecordingCanvas, color: Color) -> (usize, f32) {
    let lengths: Vec<f32> = stroked(canvas, color).iter().map(|r| r.width().hypot(r.height())).collect();
    let mean = if lengths.is_empty() { 0.0 } else { lengths.iter().sum::<f32>() / lengths.len() as f32 };
    (lengths.len(), mean)
}

fn the_sun_reaches_out_when_pressed() {
    let primary = light_color_scheme().primary;
    let rule = KompozTestRule::empty();
    rule.main_clock().set_auto_advance(false);
    rule.set_content(kompozable_lambda!(|| MotionSliders()));
    rule.main_clock().advance_time_by(100);
    let (count, rest) = rays(&rule.draw(), primary);
    assert_eq!(count, 12, "its rays");
    // Held (the slider pressed where its thumb is): its rays half again as long, once the spring has settled.
    let thumb = rule.on_node_with_tag_unmerged("sun").get_unclipped_bounds_in_root();
    let slider = rule.on_node_with_tag("sun-slider").get_unclipped_bounds_in_root();
    let at = Offset::new(thumb.center().x - slider.left, thumb.center().y - slider.top);
    rule.on_node_with_tag("sun-slider").perform_touch_input(|t| t.down(at));
    rule.main_clock().advance_time_by(1000);
    let (_, held) = rays(&rule.draw(), primary);
    assert!(near(held, rest * 1.5, 0.05 * rest), "{rest} → {held}");
    rule.on_node_with_tag("sun-slider").perform_touch_input(|t| t.up());
    rule.main_clock().advance_time_by(1000);
    let (_, after) = rays(&rule.draw(), primary);
    assert!(near(after, rest, 0.05 * rest), "{rest} → {after}");
    rule.on_node_with_text("seviye: 30").assert_exists();
}

fn the_sun_rests_where_animations_are_off() {
    // A MotionDurationScale of 0 (the system's animations off): the pulse at rest (its rays 4 dp), the turn whole
    // (the first ray straight up), however long the clock runs.
    let primary = light_color_scheme().primary;
    for motion in [SunRayMotion::RotateAndPulse, SunRayMotion::Pulse, SunRayMotion::Rotate] {
        let rule = KompozTestRule::empty();
        rule.main_clock().set_auto_advance(false);
        rule.set_content(kompozable_lambda!(move || {
            let context = current_effect_coroutine_context().plus_element(MotionDurationScale::new(0.0));
            KompozitionLocalProvider(&[LocalEffectCoroutineContext.provides_unequal(context)], move || {
                LoneSun(motion);
            });
        }));
        for _ in 0..3 {
            rule.main_clock().advance_time_by(777);
            let canvas = rule.draw();
            let (count, length) = rays(&canvas, primary);
            assert_eq!(count, 8);
            let density = rule.density().density;
            assert!(near(length, 4.0 * density, 0.01), "{motion:?}: {length}");
            let thumb = rule.on_node_with_tag("lone").get_unclipped_bounds_in_root();
            let first = stroked(&canvas, primary)[0];
            assert!(
                near(first.width(), 0.0, 0.01) && first.bottom < thumb.center().y * density,
                "{motion:?}: {first:?}"
            );
            assert!(near(first.left, thumb.center().x * density, 0.01), "{motion:?}: {first:?} {thumb:?}");
        }
    }
}

/// The red marks' places along the slider, as fractions of its width.
fn red_marks(rule: &KompozTestRule) -> Vec<f32> {
    let canvas = rule.draw();
    let width = rule.on_node_with_tag("marked").get_unclipped_bounds_in_root().width() * rule.density().density;
    let left = rule.on_node_with_tag("marked").get_unclipped_bounds_in_root().left * rule.density().density;
    let lines = canvas.lines.iter().zip(&canvas.line_colors).filter(|(_, c)| **c == Color::Red).map(|(l, _)| l.0.x);
    let paths = stroked(&canvas, Color::Red).into_iter().map(|r| r.center().x);
    lines.chain(paths).map(|x| (x - left) / width).collect()
}

fn marks_stand_at_their_fractions() {
    // Away from the thumb, all three; the thumb at the middle, the middle one in its gap left out. The track's
    // ends are its corners' middles: the marks within a thumb's width of their fractions.
    let rule = KompozTestRule::new(kompozable_lambda!(|| Marked(0.0, false)));
    let marks = red_marks(&rule);
    assert_eq!(marks.len(), 3, "{marks:?}");
    for (m, f) in marks.iter().zip([0.25, 0.5, 0.8]) {
        assert!(near(*m, f, 0.03), "{marks:?}");
    }
    let rule = KompozTestRule::new(kompozable_lambda!(|| Marked(0.5, false)));
    let marks = red_marks(&rule);
    assert!(marks.len() == 2 && near(marks[0], 0.25, 0.03) && near(marks[1], 0.8, 0.03), "{marks:?}");
    // Compose's track, without steps: no ticks at all, its drawing unchanged.
    let rule = KompozTestRule::new(kompozable_lambda!(|| Marked(0.0, true)));
    assert!(red_marks(&rule).is_empty());
    assert_eq!(marks_of(3), "0.25, 0.5, 0.75");
}

fn the_morph_and_halo_thumbs_are_there() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| MotionSliders()));
    rule.on_node_with_tag_unmerged("halo").assert_exists();
    rule.on_node_with_tag_unmerged("morph").assert_exists();
    rule.on_node_with_text("aralık: 20–60").assert_exists();
    let morph = rule.on_node_with_tag_unmerged("morph").get_unclipped_bounds_in_root();
    assert!(near(morph.width(), 24.0, 0.01), "{morph:?}");
}

fn main() {
    common::run(&[
        ("indicators_tell_their_progress", indicators_tell_their_progress),
        ("the_sun_reaches_out_when_pressed", the_sun_reaches_out_when_pressed),
        ("the_sun_rests_where_animations_are_off", the_sun_rests_where_animations_are_off),
        ("marks_stand_at_their_fractions", marks_stand_at_their_fractions),
        ("the_morph_and_halo_thumbs_are_there", the_morph_and_halo_thumbs_are_there),
    ]);
}
