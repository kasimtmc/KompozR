//! (stage 18) Media3's effect classes where Kotlin takes their interface (kr/media_effects.kr, the golden's Kotlin):
//! `HslAdjustment`, `Presentation`, `OverlayEffect`… as `Effect`s, `TextOverlay` as a `TextureOverlay` — in a list
//! (its type written, the result's, their common interface's, Guava's `ImmutableList.of`), a value, a result, an
//! `if`'s branches, an argument, a variable's new value, a class's and a top-level property, a mutable list's `add`.

#![allow(non_snake_case, non_upper_case_globals, dead_code, unused_variables)]

mod common;

use kompoz::media_effect::OverlayKind;
use kompoz::prelude::*;

kompoz_file!("tests/kr/media_effects.kr");

/// Each effect's kind, as its variant names it.
fn kinds(effects: &[Effect]) -> Vec<&'static str> {
    effects.iter().map(kind).collect()
}

fn kind(e: &Effect) -> &'static str {
    match e {
        Effect::ScaleAndRotate(_) => "rotate",
        Effect::Presentation(_) => "presentation",
        Effect::Crop(_) => "crop",
        Effect::Matrix(_) => "matrix",
        Effect::RgbMatrix(_) => "rgb",
        Effect::Hsl(_) => "hsl",
        Effect::Lut(_) => "lut",
        Effect::Overlay(_) => "overlay",
    }
}

fn lists_take_the_interface() {
    assert_eq!(kinds(&grey()), ["hsl"]);
    assert_eq!(kinds(&effects_of(1)), ["hsl"]);
    assert_eq!(kinds(&effects_of(2)), ["rotate", "overlay"]);
    assert!(effects_of(0).is_empty());
    assert_eq!(kinds(&mixed()), ["presentation", "hsl"]);
    assert_eq!(kinds(&guava()), ["presentation", "hsl"]);
    assert_eq!(kinds(&added().to_vec()), ["presentation"]);
    assert_eq!(kinds(&effects().video_effects), ["presentation", "hsl"]);
    let Effect::Overlay(o) = &effects_of(2)[1] else { panic!("an overlay") };
    assert!(matches!(o.overlays[0].kind, OverlayKind::Text(_)));
}

fn values_take_the_interface() {
    assert_eq!(kind(&one(true)), "presentation");
    assert_eq!(kind(&one(false)), "hsl");
    assert_eq!(kind(&shown()), "presentation");
    assert_eq!((kind(&changed(true)), kind(&changed(false))), ("hsl", "presentation"));
    assert_eq!(counted(), 1);
    assert!(matches!(overlay().kind, OverlayKind::Text(_)));
    let h = Holder();
    assert_eq!((kind(&h.effect()), kind(&h.other())), ("presentation", "hsl"));
    assert_eq!(top_level.with(kind), "presentation");
}

tests!(lists_take_the_interface, values_take_the_interface);
