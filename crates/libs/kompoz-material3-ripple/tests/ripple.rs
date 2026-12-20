//! The Material 3 ripple node, as Compose's material3-ripple: what its configuration says of each kind of
//! interaction (an opacity, nothing), an inset focus ring of two strokes growing in on focus and out on losing it,
//! and its configuration read again when what it read changes.

#![allow(non_snake_case, non_upper_case_globals)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_animation::{FiniteAnimationSpec, LinearEasing, TweenSpec};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3_ripple::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::input::{Key, KeyModifiers, PointerType};
use kompoz_ui::*;
use std::rc::Rc;
use std::sync::Arc;

/// An indication of the node of `configuration` (made again each time it is read).
struct ConfiguredRipple(Rc<dyn Fn() -> RippleNodeConfiguration>);

impl PartialEq for ConfiguredRipple {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Indication for ConfiguredRipple {
    fn as_node_factory(&self) -> Option<&dyn IndicationNodeFactory> {
        Some(self)
    }
}

impl IndicationNodeFactory for ConfiguredRipple {
    fn create(&self, interaction_source: InteractionSource) -> Box<dyn ModifierNode> {
        let configuration = self.0.clone();
        create_ripple_modifier_node(interaction_source, move || configuration())
    }
}

fn tween(ms: i32) -> Arc<dyn FiniteAnimationSpec<f32>> {
    Arc::new(TweenSpec::new(ms, 0, LinearEasing))
}

fn configuration(press: PressConfiguration, focus: FocusConfiguration) -> RippleNodeConfiguration {
    RippleNodeConfiguration {
        is_bounded: true,
        radius: Dp::Unspecified,
        color: ColorProducer::new(|| Color::Black),
        press_configuration: press,
        focus_configuration: focus,
        hover_configuration: HoverConfiguration::Opacity(0.08),
        drag_configuration: DragConfiguration::Opacity(0.16),
    }
}

fn inset_ring() -> FocusConfiguration {
    FocusConfiguration::InsetRing(InsetRing {
        shape: Arc::new(RectangleShape),
        outer_stroke_inset: Dp(0.0),
        outer_stroke_width: Dp(2.0),
        outer_stroke_color: ColorProducer::new(|| Color::Red),
        inner_stroke_inset: Dp(1.0),
        inner_stroke_width: Dp(3.0),
        inner_stroke_color: ColorProducer::new(|| Color::Blue),
        focusing_animation_spec: tween(100),
        unfocusing_animation_spec: tween(100),
    })
}

/// The circles drawn (round rects as wide as tall, rounded all the way) and their alphas.
fn circles(canvas: &RecordingCanvas) -> Vec<(Rect, f32)> {
    canvas
        .rects
        .iter()
        .zip(&canvas.rect_colors)
        .zip(&canvas.rect_radii)
        .filter(|((r, _), radius)| {
            (r.width() - r.height()).abs() < 0.01 && r.width() > 0.0 && (**radius - r.width() / 2.0).abs() < 0.01
        })
        .map(|((r, c), _)| (*r, c.alpha()))
        .collect()
}

fn the_configuration_says_what_each_interaction_shows() {
    // A press shown by nothing: no ripple; a focus shown as an inset ring: no state layer for it, but its two strokes
    // in their colors, grown in over the focusing spec, the outer one on the edge, the inner one a pixel in.
    let config: Rc<dyn Fn() -> RippleNodeConfiguration> =
        Rc::new(|| configuration(PressConfiguration::None, inset_ring()));
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let indication: Rc<dyn Indication> = Rc::new(ConfiguredRipple(config.clone()));
        Column(move || {
            Box(Modifier
                .size(100.dp())
                .clickable_indication(None, Some(indication.clone()), on_click = || {})
                .test_tag("kutu"));
            Box(Modifier.size(20.dp()).clickable_indication(None, None, on_click = || {}));
        });
    }));
    let b = rule.on_node_with_tag_unmerged("kutu").get_bounds_in_root();
    rule.host().pointer_down(Offset::new(b.left + 10.0, b.top + 10.0), -1, 0, PointerType::Touch);
    rule.advance_time_by(100);
    assert!(circles(&rule.draw()).is_empty());
    rule.host().pointer_up(Offset::new(b.left + 10.0, b.top + 10.0), -1, 0);
    rule.wait_for_idle();
    // Focused by the keyboard: the ring grows in.
    rule.host().key_down(Key::Tab, KeyModifiers::None);
    rule.host().key_up(Key::Tab, KeyModifiers::None);
    rule.advance_time_by(50);
    let half = rule.draw();
    rule.wait_for_idle();
    let full = rule.draw();
    assert!(circles(&full).is_empty(), "no state layer for an inset ring focus");
    assert_eq!(full.stroke_colors.iter().filter(|c| **c == Color::Red || **c == Color::Blue).count(), 2);
    let outer = full.strokes[full.stroke_colors.iter().position(|c| *c == Color::Red).expect("the outer stroke")];
    let inner = full.strokes[full.stroke_colors.iter().position(|c| *c == Color::Blue).expect("the inner stroke")];
    // (a stroke recorded by its outer edge: the outer 2 px wide on the edge, the inner 3 px wide from 1 px in)
    assert!((outer.left - b.left).abs() < 0.5 && (outer.width() - 100.0).abs() < 0.5, "{outer:?}");
    assert!((inner.left - (b.left + 1.0)).abs() < 0.5 && (inner.width() - 98.0).abs() < 0.5, "{inner:?}");
    // Half way it is already drawn, growing.
    assert!(half.stroke_colors.contains(&Color::Red) && half.stroke_colors.contains(&Color::Blue));
    // Losing focus (Tab to the next one): the ring goes.
    rule.host().key_down(Key::Tab, KeyModifiers::None);
    rule.host().key_up(Key::Tab, KeyModifiers::None);
    rule.wait_for_idle();
    assert!(rule.draw().stroke_colors.iter().all(|c| *c != Color::Red));
}

fn a_changed_configuration_is_read_again() {
    // The configuration's reads are observed: a state it reads changing makes the node read it again (a press's
    // opacity of 0 then 0.5).
    let alpha = mutable_state_of(0.0f32);
    let a = alpha.clone();
    let config: Rc<dyn Fn() -> RippleNodeConfiguration> =
        Rc::new(move || configuration(PressConfiguration::Opacity(a.get()), FocusConfiguration::Opacity(0.1)));
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let indication: Rc<dyn Indication> = Rc::new(ConfiguredRipple(config.clone()));
        Box(Modifier.size(100.dp()).clickable_indication(None, Some(indication), on_click = || {}).test_tag("kutu"));
    }));
    let b = rule.on_node_with_tag_unmerged("kutu").get_bounds_in_root();
    let at = Offset::new(b.left + 50.0, b.top + 50.0);
    rule.host().pointer_down(at, -1, 0, PointerType::Touch);
    rule.advance_time_by(300);
    assert!(circles(&rule.draw()).is_empty(), "an opacity of 0 draws no ripple");
    alpha.set(0.5);
    rule.advance_frame();
    let pressed = circles(&rule.draw());
    assert!(pressed.iter().any(|(_, a)| (*a - 0.5).abs() < 0.01), "{pressed:?}");
    rule.host().pointer_up(at, -1, 0);
    rule.wait_for_idle();
}

fn configurations_compare_as_compose() {
    let color = ColorProducer::new(|| Color::Black);
    let a = RippleNodeConfiguration(
        true,
        Dp::Unspecified,
        color.clone(),
        PressConfiguration::Opacity(0.1),
        FocusConfiguration::None,
        HoverConfiguration::None,
        DragConfiguration::None,
    );
    // (an unspecified radius equal to itself; the color by its producer)
    assert_eq!(a, a.clone());
    assert_ne!(a, RippleNodeConfiguration { color: ColorProducer::new(|| Color::Black), ..a.clone() });
    assert_ne!(a, RippleNodeConfiguration { press_configuration: PressConfiguration::None, ..a.clone() });
    let ring = inset_ring();
    assert_eq!(ring, ring.clone());
}

tests![
    the_configuration_says_what_each_interaction_shows,
    a_changed_configuration_is_read_again,
    configurations_compare_as_compose
];
