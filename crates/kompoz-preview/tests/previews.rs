//! The previews' registry (the linker's section read back: entries of this test's crate and of the fixture's, sorted)
//! and what a preview shows (its configuration over its content).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_preview::{
    PreviewContent, PreviewEntry, PreviewSize, find, in_file, preview, preview_font_scale, preview_light_dark, previews,
};
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::configuration::{Configuration, LocalConfiguration};
use kompoz_ui::platform::{LocalDensity, is_system_in_dark_theme};
use kompoz_ui::strings::LocalStrings;
use std::cell::RefCell;
use std::rc::Rc;

// (the fixture's previews are gathered only if its crate is linked: it is, through what the tests use of it)
use kompoz_preview_fixture as _;

tests!(
    entries_of_several_crates_are_found,
    entries_are_sorted_by_file_line_and_order,
    attributes_give_compose_s_parameters,
    queries_name_previews,
    multipreviews_stand_for_their_previews,
    a_preview_shows_its_configuration,
);

/// What the previews composed saw.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    dark: bool,
    font_scale: f32,
    locale: String,
    ui_mode: i32,
}

thread_local! {
    static SEEN: RefCell<Option<Seen>> = const { RefCell::new(None) };
}

#[kompozable]
fn Probe() {
    let seen = Seen {
        dark: is_system_in_dark_theme(),
        font_scale: LocalDensity.current().font_scale,
        locale: LocalStrings.current().locale.clone(),
        ui_mode: LocalConfiguration.current().ui_mode(),
    };
    SEEN.with(|s| *s.borrow_mut() = Some(seen));
    BasicText("probe");
}

#[preview(name = "Night", ui_mode = Configuration::UI_MODE_NIGHT_YES, font_scale = 2, locale = "fr-rCA")]
#[kompozable]
fn ProbePreview() {
    Probe();
}

#[preview_light_dark]
#[preview(name = "Wide", width_dp = 300, device = kompoz_preview::Devices::TABLET, background_color = 0xFF00FF00)]
#[kompozable]
fn Several() {
    Probe();
}

#[preview_font_scale]
fn PlainFunction() {}

/// This file's previews (`file!()` is the system's path: `crates\kompoz-preview\tests\previews.rs` on Windows).
fn ours() -> Vec<&'static PreviewEntry> {
    previews().into_iter().filter(|p| p.file.replace('\\', "/").ends_with("tests/previews.rs")).collect()
}

fn entries_of_several_crates_are_found() {
    // (for the log: where the linker put the section — on Windows, MSVC's link.exe or GNU ld)
    let (start, stop, slots) = kompoz_preview::registry::layout();
    println!("registry: {slots} slots from {start:#x} to {stop:#x}");
    let all = previews();
    // (each preview's slot between the bounds, and on ELF and Mach-O the registry's own; a linker's padding too)
    let own = usize::from(!cfg!(windows));
    assert!(slots >= all.len() + own, "{slots} slots for {} previews", all.len());
    let fixture: Vec<String> =
        all.iter().filter(|p| p.module.starts_with("kompoz_preview_fixture")).map(|p| p.id()).collect();
    assert_eq!(
        fixture,
        [
            "kompoz_preview_fixture::SwatchPreview",
            "kompoz_preview_fixture::SwatchPreview#1",
            "kompoz_preview_fixture::more::TurkishSwatch",
        ]
    );
    let functions: Vec<&str> = ours().iter().map(|p| p.function).collect();
    assert_eq!(
        functions,
        [
            "ProbePreview",
            "Several",
            "Several",
            "Several",
            "PlainFunction",
            "PlainFunction",
            "PlainFunction",
            "PlainFunction",
            "PlainFunction",
            "PlainFunction",
            "PlainFunction"
        ]
    );
    // (Nothing but those: no padding read as an entry.)
    assert_eq!(all.len(), fixture.len() + functions.len());
}

fn entries_are_sorted_by_file_line_and_order() {
    let all = previews();
    let keys: Vec<(&str, u32, u32)> = all.iter().map(|p| (p.file, p.line, p.index)).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    // The fixture's file comes before this one ("crates/kompoz-preview/fixture" < "crates/kompoz-preview/tests"):
    // the order isn't the linker's (crate by crate as it read them) but the sources'.
    assert!(all.first().unwrap().module.starts_with("kompoz_preview_fixture"));
    let several: Vec<u32> = ours().iter().filter(|p| p.function == "Several").map(|p| p.index).collect();
    assert_eq!(several, [0, 1, 2]);
}

fn attributes_give_compose_s_parameters() {
    let p = find("ProbePreview")[0];
    assert_eq!((p.name, p.ui_mode, p.font_scale, p.locale), ("Night", 0x20, 2.0, "fr-rCA"));
    assert_eq!((p.width_dp, p.height_dp, p.api_level, p.wallpaper, p.show_background), (-1, -1, -1, -1, false));
    assert_eq!(p.module, "previews");
    let wide = find("Wide")[0];
    assert_eq!(
        (wide.width_dp, wide.background_color, wide.device),
        (300, 0xFF00FF00, "spec:width=1280dp,height=800dp,dpi=240")
    );
    assert_eq!((wide.device().width_dp, wide.device().density()), (1280.0, 1.5));
    let fixture = find("kompoz_preview_fixture::SwatchPreview")[0];
    assert_eq!((fixture.name, fixture.width_dp, fixture.height_dp, fixture.show_background), ("Fixed", 120, 80, true));
    let turkish = find("TurkishSwatch")[0];
    assert_eq!(
        (turkish.locale, turkish.group, turkish.file_stem()),
        ("tr-rTR", "locales", "kompoz_preview_fixture.more.TurkishSwatch".to_string())
    );
}

fn queries_name_previews() {
    let ids = |q: &str| find(q).iter().map(|p| p.id()).collect::<Vec<_>>();
    assert_eq!(ids("Several - Dark"), ["previews::Several#1"]);
    assert_eq!(ids("previews::Several#2"), ["previews::Several#2"]);
    assert_eq!(ids("Several").len(), 3);
    assert_eq!(ids("Dark"), ["kompoz_preview_fixture::SwatchPreview#1", "previews::Several#1"]);
    assert!(ids("").is_empty() && ids("Nothing").is_empty());
    assert_eq!(in_file("/home/someone/work/crates/kompoz-preview/fixture/src/lib.rs").len(), 3);
    assert_eq!(in_file("crates\\kompoz-preview\\tests\\previews.rs").len(), ours().len());
    assert!(in_file("lib.rs").is_empty());
    let listing = kompoz_preview::listing();
    assert!(listing.lines().any(|l| l.starts_with("kompoz_preview_fixture::SwatchPreview\tSwatchPreview - Fixed\t\t")));
}

fn multipreviews_stand_for_their_previews() {
    let several: Vec<(&str, i32)> =
        ours().iter().filter(|p| p.function == "Several").map(|p| (p.name, p.ui_mode)).collect();
    assert_eq!(several, [("Light", 0), ("Dark", 0x21), ("Wide", 0)]);
    let scales: Vec<(&str, f32)> =
        ours().iter().filter(|p| p.function == "PlainFunction").map(|p| (p.name, p.font_scale)).collect();
    assert_eq!(scales[0], ("85%", 0.85));
    assert_eq!(scales[6], ("200%", 2.0));
}

fn a_preview_shows_its_configuration() {
    let shown = |entry: &'static PreviewEntry| {
        SEEN.with(|s| s.borrow_mut().take());
        let size = Rc::new(RefCell::new(None));
        let told = size.clone();
        let on_size: Rc<dyn Fn(kompoz_graphics::IntSize)> = Rc::new(move |s| *told.borrow_mut() = Some(s));
        let rule = KompozTestRule::new(kompozable_lambda!(move || {
            PreviewContent(PreviewSize(entry), Some(on_size.clone()));
        }));
        rule.wait_for_idle();
        let seen = SEEN.with(|s| s.borrow().clone()).expect("the preview composed");
        let size = *size.borrow();
        (seen, size)
    };
    let (night, _) = shown(find("ProbePreview")[0]);
    assert_eq!(night, Seen { dark: true, font_scale: 2.0, locale: "fr-CA".into(), ui_mode: 0x20 });
    let (light, _) = shown(find("Several - Light")[0]);
    assert!(!light.dark && light.font_scale == 1.0);
    // It tells its size (what a PNG of it is cut to).
    let (_, size) = shown(find("Wide")[0]);
    assert!(size.is_some_and(|s| s.width > 0), "{size:?}");
}
