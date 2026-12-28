//! (stage 20 gap 13) The names two crates have that the umbrella's table now decides (crates/core/kompoz/libraries.txt):
//! the Kotlin syntax naming each bare, without an import, means the item a Compose app's import means
//! (kr/picks.kr), and a file's import of the other crate's means that one (kr/picks_import.kr); the Rust prelude
//! means the same items.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;

kompoz_file!("tests/kr/picks.kr");

// (a module of its own: the file's import makes its `MediaItem` the transformer's)
mod imported {
    kompoz::kompoz_file!("tests/kr/picks_import.kr");
}

fn kotlin_bare_names_are_the_picks() {
    // (each argument of the expected crate's type: the Kotlin's parameter types are those items)
    assert_eq!(alignment_name(kompoz::ui::Alignment::Center), "center");
    assert_eq!(granularity_name(kompoz::text::TextGranularity::Word), "word");
    let size: kompoz::graphics::ImageRequestSize = kept_request(kompoz::graphics::ImageRequestSize::new(64, 32, false));
    assert_eq!(size.width, 64);
    let interval = kompoz::graphics::Interval { start: 1.0, end: 3.5, data: Some("a".to_string()) };
    let interval: kompoz::graphics::Interval<String> = kept_interval(interval);
    assert_eq!(interval.end - interval.start, 2.5);
    let effects: Vec<kompoz::media_effect::Effect> = Vec::new();
    assert_eq!(effect_count(effects), 0);
    let item: kompoz::media_engine::MediaItem = playlist_item();
    assert_eq!((item.uri.as_str(), item.title.as_deref()), ("a.mp4", Some("A")));
}

fn kotlin_import_of_the_other_crates() {
    let item: kompoz::media_transformer::MediaItem = imported::exported();
    assert_eq!(item.uri, "b.mp4");
}

fn rust_prelude_means_the_same() {
    fn same<T>(_: T, _: T) {}
    same(Alignment::Center, kompoz::ui::Alignment::Center);
    same(TextGranularity::Word, kompoz::text::TextGranularity::Word);
    same(ImageRequestSize::new(1, 1, false), kompoz::graphics::ImageRequestSize::new(1, 1, false));
    let _: kompoz::graphics::Interval<i32> = Interval { start: 0.0, end: 1.0, data: None };
    let _: Option<kompoz::media_effect::Effect> = None::<Effect>;
    let _: kompoz::media_engine::MediaItem = MediaItem::new("c.mp4");
    let _: Option<kompoz::animation::Transition<bool>> = None::<Transition<bool>>;
    // (foundation's `LocalFuture`, generic over its lifetime; foundation's `ShadowScope`, a trait)
    let future: LocalFuture<'static, i32> = Box::pin(async { 1 });
    let _: kompoz::foundation::gestures::LocalFuture<'static, i32> = future;
    fn takes_shadows(_: &dyn ShadowScope) {}
    let _ = takes_shadows;
}

tests!(kotlin_bare_names_are_the_picks, kotlin_import_of_the_other_crates, rust_prelude_means_the_same);
