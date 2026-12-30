//! (stage 20 gap 13) The names two crates have that the umbrella's table now decides (crates/core/kompoz/libraries.txt):
//! the Kotlin syntax naming each bare, without an import, means the item a Compose app's import means
//! (kr/picks.kr), and a file's import of the other crate's means that one (kr/picks_import.kr), in that file only;
//! the Rust prelude means the same items. (updater K3) Two files of one module may import the same names.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;

kompoz_file!("tests/kr/picks.kr");
// ((updater K3) in the same module: the file's import makes its own `MediaItem` the transformer's, written by its
// path, and leaves picks.kr's the engine's)
kompoz_file!("tests/kr/picks_import.kr");

// (updater K3) Two files of one module importing the same names, `import io.ktor.http.*`'s `ContentType` and
// `Cookie` (kompoz-http's): neither defines them again for the other; the second reads the first's `jsonType()`
mod ktor {
    use kompoz::prelude::*;
    kompoz_file!("../kompoz-kotlin/tests/golden/ktor_picks.file.kr");
    kompoz_file!("../kompoz-kotlin/tests/golden/ktor_picks_other.file.kr");
}

// (updater) Ktor's public fields read as fields (kompoz-http's `Cookie`, not the web view's of that name) and written
// through the blocks' receivers; the WebSocket's and SSE's blocks with their sessions as receivers
mod ktor_fields {
    use kompoz::prelude::*;
    kompoz_file!("../kompoz-kotlin/tests/golden/ktor_fields.file.kr");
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
    let item: kompoz::media_transformer::MediaItem = exported();
    assert_eq!(item.uri, "b.mp4");
}

fn ktor_names_of_two_files_of_one_module() {
    let json: kompoz::http::ContentType = ktor::json_type();
    assert_eq!(json.content_subtype, "json");
    assert_eq!(ktor::with_charset(json).charset(), Some("UTF-8"));
    assert_eq!(ktor::form_type().content_subtype, "x-www-form-urlencoded");
    assert_eq!(ktor::json_charset().as_deref(), Some("UTF-8"));
    assert!(ktor::parsed_type("text/plain").is_some());
    let cookie = kompoz::http::plugins::cookies::Cookie::new("session", "abc");
    assert_eq!(ktor::kept(cookie.clone()).name, "session");
    assert_eq!(ktor::kept_or_null(Some(cookie)).map(|c| c.value).as_deref(), Some("abc"));
}

fn ktor_fields_read_and_written() {
    let cookie = kompoz::http::plugins::cookies::Cookie::new("session", "abc");
    assert_eq!(ktor_fields::cookie_name(cookie.clone()), "session");
    assert_eq!(ktor_fields::cookie_value(cookie.clone()), "abc");
    assert_eq!(ktor_fields::names(vec![cookie.clone()]), vec!["session".to_string()]);
    assert!(!ktor_fields::any_secure(vec![cookie]));
    assert_eq!(ktor_fields::form.with(|f| f.get("a").map(str::to_owned)).as_deref(), Some("1"));
    // (the client's blocks compile; nothing is sent)
    let _ = (|| ktor_fields::put("https://example.com"), ktor_fields::submit, ktor_fields::chat, ktor_fields::events);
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

tests!(
    kotlin_bare_names_are_the_picks,
    kotlin_import_of_the_other_crates,
    ktor_names_of_two_files_of_one_module,
    ktor_fields_read_and_written,
    rust_prelude_means_the_same
);
