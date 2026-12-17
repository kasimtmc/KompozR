//! KompozR's own smooth text transitions (`SmoothText`, `TextTransition`) with the fake measurer's numbers (16 sp:
//! 8 px a character, lines of 20 px): a text that wraps to more lines glides to its new height and what is below moves
//! with it, a change of its room is followed at once, nothing glides outside a SmoothText or with animations off, it
//! is clipped only while it glides, and a crossfade shows the old text going and the new one coming, the old one
//! hidden from accessibility.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use common::*;
use kompoz_coroutines::{LocalEffectCoroutineContext, current_effect_coroutine_context};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_text::*;
use kompoz_ui::*;
use std::rc::Rc;

const Short: &str = "kısa";
// (80 px hold 10 characters: three lines, "bir iki üç", "dört beş", "altı yedi")
const Long: &str = "bir iki üç dört beş altı yedi";

fn sized(px: f32) -> TextStyle {
    TextStyle { font_size: px.sp(), ..TextStyle::Default }
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).get_unclipped_bounds_in_root()
}

/// A text 80 px wide showing `long`'s text, a box below it, under `transition` (none: no SmoothText); the text's
/// width from `width`.
fn texts(
    long: &MutableState<bool>,
    width: &MutableState<f32>,
    transition: Option<TextTransition>,
    animations: bool,
) -> KompozTestRule {
    let (long, width) = (long.clone(), width.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (long, width, transition) = (long.clone(), width.clone(), transition.clone());
        let column = move || {
            let (long, width) = (long.clone(), width.clone());
            Column(move || {
                let text = if long.get() { Long } else { Short };
                BasicText(text, modifier = Modifier.width(width.get().dp()).test_tag("t"), style = sized(16.0));
                Box(Modifier.size(10.dp()).test_tag("below"));
            });
        };
        let content: Rc<dyn Fn()> = match transition {
            Some(transition) => Rc::new(move || {
                let column = column.clone();
                SmoothText(transition = transition.clone(), content = move || column());
            }),
            None => Rc::new(column),
        };
        if animations {
            content();
        } else {
            let context = current_effect_coroutine_context().plus_element(MotionDurationScale::new(0.0));
            KompozitionLocalProvider(&[LocalEffectCoroutineContext.provides_unequal(context)], move || content());
        }
    }));
    rule.main_clock().set_auto_advance(false);
    rule
}

fn a_text_that_wraps_glides_to_its_new_height() {
    let (long, width) = (mutable_state_of(false), mutable_state_of(80.0));
    let rule = texts(&long, &width, Some(TextTransitionDefaults::standard()), true);
    rule.advance_frame();
    // The first layout isn't animated.
    assert_eq!(bounds(&rule, "t").height(), 20.0);
    assert_eq!(bounds(&rule, "below").top, 20.0);
    long.set(true);
    rule.advance_time_by(64);
    let mid = bounds(&rule, "t").height();
    assert!(mid > 20.0 && mid < 60.0, "{mid}");
    // What is below moves with it.
    assert_eq!(bounds(&rule, "below").top, mid);
    // Clipped while it glides.
    let canvas = rule.draw();
    assert!(canvas.clips.iter().any(|c| (c.height() - mid).abs() < 0.5), "{:?}", canvas.clips);
    settle(&rule);
    assert_eq!(bounds(&rule, "t").height(), 60.0);
    assert_eq!(bounds(&rule, "below").top, 60.0);
    // At rest, not clipped (a glyph above its line isn't cut).
    assert!(rule.draw().clips.is_empty(), "{:?}", rule.draw().clips);
    // And back, from where it is.
    long.set(false);
    rule.advance_time_by(48);
    let back = bounds(&rule, "t").height();
    assert!(back > 20.0 && back < 60.0, "{back}");
    settle(&rule);
    assert_eq!(bounds(&rule, "t").height(), 20.0);
}

fn a_change_of_room_is_followed_at_once() {
    // The window resized: the text wraps at the new width at once (a drag of its edge stays direct).
    let (long, width) = (mutable_state_of(true), mutable_state_of(240.0));
    let rule = texts(&long, &width, Some(TextTransitionDefaults::standard()), true);
    rule.advance_frame();
    assert_eq!(bounds(&rule, "t").height(), 20.0);
    width.set(80.0);
    rule.advance_frame();
    assert_eq!(bounds(&rule, "t").height(), 60.0);
    assert_eq!(bounds(&rule, "below").top, 60.0);
    width.set(240.0);
    rule.advance_frame();
    assert_eq!(bounds(&rule, "t").height(), 20.0);
}

fn nothing_glides_outside_a_smooth_text_or_with_animations_off() {
    for (transition, animations) in [
        (None, true),
        (Some(TextTransitionDefaults::none()), true),
        (Some(TextTransitionDefaults::standard()), false),
        (Some(TextTransitionDefaults::crossfade()), false),
    ] {
        let (long, width) = (mutable_state_of(false), mutable_state_of(80.0));
        let rule = texts(&long, &width, transition.clone(), animations);
        rule.advance_frame();
        long.set(true);
        rule.advance_frame();
        assert_eq!(bounds(&rule, "t").height(), 60.0, "{transition:?} {animations}");
        assert_eq!(bounds(&rule, "below").top, 60.0);
        let canvas = rule.draw();
        assert_eq!(canvas.texts.join(" "), Long, "{transition:?} {animations}");
        assert!(canvas.clips.is_empty(), "{transition:?} {animations} {:?}", canvas.clips);
    }
}

fn a_crossfade_shows_the_old_text_going_and_the_new_one_coming() {
    let (long, width) = (mutable_state_of(false), mutable_state_of(80.0));
    let rule = texts(&long, &width, Some(TextTransitionDefaults::crossfade()), true);
    rule.advance_frame();
    assert_eq!(rule.draw().texts.join(" "), Short);
    long.set(true);
    rule.advance_time_by(48);
    // Both drawn, the old one under the new one; the height on its way to the new text's.
    let canvas = rule.draw();
    assert_eq!(canvas.texts.join(" "), format!("{Short} {Long}"));
    let mid = bounds(&rule, "t").height();
    assert!(mid > 20.0 && mid < 60.0, "{mid}");
    // Only the new one is said to accessibility.
    rule.on_node_with_text(Long).assert_exists();
    rule.on_node_with_text(Short).assert_does_not_exist();
    settle(&rule);
    assert_eq!(rule.draw().texts.join(" "), Long);
    assert_eq!(bounds(&rule, "t").height(), 60.0);
    // Changes faster than the fade: at most three shown, the newest last.
    for i in 0..6 {
        long.set(i % 2 == 0);
        rule.advance_frame();
    }
    let canvas = rule.draw();
    let shown = canvas.texts.iter().filter(|t| t.as_str() == Short || t.as_str() == "bir iki üç").count();
    assert!((1..=3).contains(&shown), "{:?}", canvas.texts);
    settle(&rule);
    assert_eq!(rule.draw().texts.join(" "), Short);
    assert_eq!(bounds(&rule, "t").height(), 20.0);
}

fn the_transitions_compare_by_their_specs() {
    assert_eq!(TextTransitionDefaults::standard(), TextTransitionDefaults::standard());
    assert_ne!(TextTransitionDefaults::standard(), TextTransitionDefaults::crossfade());
    assert_eq!(TextTransition::default(), TextTransitionDefaults::none());
    assert!(!TextTransitionDefaults::none().is_animated());
    assert_eq!(named_args!(TextTransition()), TextTransitionDefaults::standard());
    let t = named_args!(TextTransition(fade_animation_spec = Some(TextTransitionDefaults::fade_animation_spec())));
    assert_eq!(t, TextTransitionDefaults::crossfade());
}

tests!(
    a_text_that_wraps_glides_to_its_new_height,
    a_change_of_room_is_followed_at_once,
    nothing_glides_outside_a_smooth_text_or_with_animations_off,
    a_crossfade_shows_the_old_text_going_and_the_new_one_coming,
    the_transitions_compare_by_their_specs,
);
