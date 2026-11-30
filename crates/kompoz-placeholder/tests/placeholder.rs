//! compose-placeholder's and compose-shimmer's: the C++ Kompoz's tests by name (kompoz_tests_more.cpp).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_animation::{
    Animation, AnimationVector1D, RepeatMode, TargetBasedAnimation, VectorConverter, infinite_repeatable, tween,
};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3::{MaterialTheme, Text};
use kompoz_placeholder::*;
use kompoz_runtime::*;
use kompoz_shimmer::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::*;

tests!(placeholder_highlights_and_defaults, placeholder_and_shimmer_compose_and_go);

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

// compose-placeholder's highlights: a fade (its color at the progress as its alpha) and a shimmer (a radial glow from
// the top start corner, twice the longer side at the end, brightest at progressForMaxAlpha); Material 3's defaults.
fn placeholder_highlights_and_defaults() {
    let fade = named_args!(PlaceholderHighlight.fade(highlight_color = Color::White));
    assert!(fade.alpha(0.25) == 0.25 && fade.animation_spec() == Some(PlaceholderDefaults::fade_animation_spec()));
    let shimmer = named_args!(PlaceholderHighlight.shimmer(
        highlight_color = Color::White,
        animation_spec = PlaceholderDefaults::shimmer_animation_spec(),
        progress_for_max_alpha = 0.6,
    ));
    assert!(near(shimmer.alpha(0.3), 0.5) && near(shimmer.alpha(0.6), 1.0));
    assert!(near(shimmer.alpha(0.8), 0.5) && near(shimmer.alpha(1.0), 0.0));
    let again = named_args!(PlaceholderHighlight.shimmer(
        highlight_color = Color::White,
        animation_spec = PlaceholderDefaults::shimmer_animation_spec(),
        progress_for_max_alpha = 0.6,
    ));
    assert!(shimmer == again && shimmer != fade);
    let expected = named_args!(infinite_repeatable(tween(1700, 200), repeat_mode = RepeatMode::Restart));
    assert!(PlaceholderDefaults::shimmer_animation_spec() == expected);
    // A shimmer's sweep: 0 to 1 in 800 ms, then 1 for 1.5 s.
    let sweep = named_args!(shimmer_spec(duration_millis = 800, delay_millis = 1500));
    let anim: TargetBasedAnimation<f32, AnimationVector1D> =
        TargetBasedAnimation::new(&sweep, f32::VectorConverter, 0.0, 1.0, None);
    let at = |ms: i64| anim.get_value_from_nanos(ms * 1_000_000);
    assert!(near(at(400), 0.5) && near(at(800), 1.0) && near(at(2000), 1.0));
    let theme = default_shimmer_theme();
    assert!(theme.blend_mode == BlendMode::DstIn && theme.rotation == 15.0 && theme.shimmer_width == Dp(400.0));
    // Material 3's colors: the surface's content at 10% over it; the shimmer's inverseSurface at 75%.
    let checked = std::rc::Rc::new(std::cell::Cell::new(false));
    let c = checked.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let cs = MaterialTheme::color_scheme();
        let ten = named_args!(cs.on_surface.copy(alpha = 0.1)).composite_over(cs.surface);
        assert_eq!(PlaceholderDefaults.color(), ten);
        assert_eq!(PlaceholderDefaults.shimmer_highlight_color(), named_args!(cs.inverse_surface.copy(alpha = 0.75)));
        c.set(true);
        Text("x");
    }));
    rule.wait_for_idle();
    assert!(checked.get());
}

// A placeholder over a node while visible, its content back as it goes; a shimmer over a skeleton (each node its own,
// and a window's shared).
fn placeholder_and_shimmer_compose_and_go() {
    let loading = mutable_state_of(true);
    let l = loading.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let l = l.clone();
            Column(move || {
                let highlight = named_args!(PlaceholderHighlight.shimmer());
                Text(
                    "Ada Lovelace",
                    modifier = Modifier.test_tag("ad").placeholder(l.get(), highlight = Some(highlight)),
                );
                Box(modifier = Modifier.size_wh(Dp(80.0), Dp(20.0)).placeholder(l.get()));
                let shared = remember_shimmer(ShimmerBounds::Window);
                Box(modifier = Modifier
                    .size_wh(Dp(120.0), Dp(16.0))
                    .shimmer(custom_shimmer = Some(shared))
                    .background(Color::LightGray));
                Box(modifier = Modifier.size_wh(Dp(60.0), Dp(16.0)).shimmer().background(Color::LightGray));
            });
        }),
        IntSize::new(400, 800),
    );
    assert!(rule.on_node_with_tag("ad").exists()); // (laid out as it will be: the placeholder takes its room)
    rule.draw();
    rule.advance_time_by(500);
    rule.draw();
    loading.set(false);
    rule.advance_time_by(1000);
    rule.draw();
    assert!(rule.on_node_with_text("Ada Lovelace").exists());
}
