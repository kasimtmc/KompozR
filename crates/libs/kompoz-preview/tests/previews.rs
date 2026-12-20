//! The previews' registry (the linker's section read back: entries of this test's crate and of the fixture's, sorted)
//! and what a preview shows (its configuration over its content).

#![allow(non_snake_case)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_preview::datasource::LoremIpsum;
use kompoz_preview::{
    Preview, PreviewContent, PreviewParameterProvider, PreviewValue, find, in_file, preview, preview_font_scale,
    preview_light_dark, previews,
};
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::configuration::{Configuration, LocalConfiguration};
use kompoz_ui::platform::{LocalDensity, is_system_in_dark_theme};
use kompoz_ui::strings::LocalStrings;
use std::cell::{Cell, RefCell};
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
    a_provider_s_values_are_previews_of_their_own,
    a_value_s_preview_composes_its_function_with_it,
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

/// A provider of three values, naming the second only (Compose's `getDisplayName`: the others get Android Studio's
/// names).
#[derive(Default)]
struct Steps;

impl PreviewParameterProvider<i32> for Steps {
    fn values(&self) -> Vec<i32> {
        vec![10, 20, 30]
    }

    fn get_display_name(&self, index: i32) -> Option<String> {
        (index == 1).then(|| format!("Step {}", index + 1))
    }
}

thread_local! {
    /// What the previews of values composed with.
    static STEP: Cell<Option<i32>> = const { Cell::new(None) };
}

/// Each of two previews for each value; another parameter, of a default, left to it.
#[preview]
#[preview(name = "Night", ui_mode = Configuration::UI_MODE_NIGHT_YES)]
#[kompozable]
fn StepPreview(#[preview_parameter(Steps)] step: i32, #[default(2)] factor: i32) {
    STEP.with(|s| s.set(Some(step * factor)));
    BasicText(format!("step {step}"));
}

/// After `#[kompozable]`, by Compose's argument names, its first two values.
#[kompozable]
#[preview(group = "first")]
fn FirstSteps(#[preview_parameter(provider = Steps, limit = 2)] step: i32) {
    STEP.with(|s| s.set(Some(step)));
}

/// Twelve values, of which eleven are shown: their names' indices of two digits (Android Studio's, so that they
/// sort).
#[derive(Default)]
struct Dozen;

impl PreviewParameterProvider<u8> for Dozen {
    fn values(&self) -> Vec<u8> {
        (0..12).collect()
    }
}

#[preview]
fn DozenPreview(#[preview_parameter(Dozen, limit = 11)] n: u8) {
    let _ = n;
}

thread_local! {
    static LOREM: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// As the Kotlin syntax writes one: an `impl Into<String>` parameter (its values' type the provider's), the provider
/// made by `constructor` (Kotlin's constructor call; here not `Default`'s 500 words).
#[preview]
#[kompozable]
fn LoremPreview(#[preview_parameter(LoremIpsum, constructor = LoremIpsum::new(3))] text: impl Into<String>) {
    LOREM.with(|l| *l.borrow_mut() = Some(text));
}

/// None at all: no previews.
#[derive(Default)]
struct Nothing;

impl PreviewParameterProvider<String> for Nothing {
    fn values(&self) -> Vec<String> {
        Vec::new()
    }
}

#[preview]
fn NothingPreview(#[preview_parameter(Nothing)] text: String) {
    let _ = text;
}

/// This file's previews (`file!()` is the system's path: `crates\kompoz-preview\tests\previews.rs` on Windows).
fn ours() -> Vec<Preview> {
    previews().into_iter().filter(|p| p.file.replace('\\', "/").ends_with("tests/previews.rs")).collect()
}

fn entries_of_several_crates_are_found() {
    // (for the log: where the linker put the section — on Windows, MSVC's link.exe or GNU ld)
    let (start, stop, slots) = kompoz_preview::registry::layout();
    println!("registry: {slots} slots from {start:#x} to {stop:#x}");
    let entries = kompoz_preview::registry::entries();
    // (each preview's slot between the bounds, and on ELF and Mach-O the registry's own; a linker's padding too)
    let own = usize::from(!cfg!(windows));
    assert!(slots >= entries.len() + own, "{slots} slots for {} entries", entries.len());
    let all = previews();
    let fixture: Vec<String> =
        all.iter().filter(|p| p.module.starts_with("kompoz_preview_fixture")).map(|p| p.id()).collect();
    assert_eq!(
        fixture,
        [
            "kompoz_preview_fixture::SwatchPreview",
            "kompoz_preview_fixture::SwatchPreview#1",
            "kompoz_preview_fixture::more::TurkishSwatch",
            "kompoz_preview_fixture::LabelledSwatch[0]",
            "kompoz_preview_fixture::LabelledSwatch[1]",
        ]
    );
    // (each function's previews, in a row: (function, how many))
    let mut functions: Vec<(&str, usize)> = Vec::new();
    for p in ours() {
        match functions.last_mut() {
            Some((f, n)) if *f == p.function => *n += 1,
            _ => functions.push((p.function, 1)),
        }
    }
    assert_eq!(
        functions,
        [
            ("ProbePreview", 1),
            ("Several", 3),
            ("PlainFunction", 7),
            ("StepPreview", 6),
            ("FirstSteps", 2),
            ("DozenPreview", 11),
            ("LoremPreview", 1)
        ]
    );
    // (Nothing but those: no padding read as an entry; NothingPreview's entry is there, of no previews.)
    let ours_count: usize = functions.iter().map(|(_, n)| n).sum();
    assert_eq!(all.len(), fixture.len() + ours_count);
    assert!(entries.iter().any(|e| e.function == "NothingPreview"));
}

fn entries_are_sorted_by_file_line_and_order() {
    let all = previews();
    let keys: Vec<(&str, u32, u32, Option<i32>)> =
        all.iter().map(|p| (p.file, p.line, p.index, p.value.map(|v| v.index))).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    // The fixture's file comes before this one ("crates/libs/kompoz-preview/fixture" <
    // "crates/libs/kompoz-preview/tests"): the order isn't the linker's (crate by crate as it read them) but the
    // sources'.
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
    assert_eq!(in_file("/home/someone/work/crates/libs/kompoz-preview/fixture/src/lib.rs").len(), 5);
    assert_eq!(in_file("crates\\libs\\kompoz-preview\\tests\\previews.rs").len(), ours().len());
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
    let shown = |preview: Preview| {
        SEEN.with(|s| s.borrow_mut().take());
        let size = Rc::new(RefCell::new(None));
        let told = size.clone();
        let on_size: Rc<dyn Fn(kompoz_graphics::IntSize)> = Rc::new(move |s| *told.borrow_mut() = Some(s));
        let rule = KompozTestRule::new(kompozable_lambda!(move || {
            PreviewContent(preview, Some(on_size.clone()));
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

fn a_provider_s_values_are_previews_of_their_own() {
    // Each preview of the function for each of the provider's values, in their order.
    let steps: Vec<(String, String)> =
        ours().iter().filter(|p| p.function == "StepPreview").map(|p| (p.id(), p.display_name())).collect();
    let id = |s: &str| format!("previews::StepPreview{s}");
    assert_eq!(
        steps,
        [
            (id("[0]"), "StepPreview (step 0)".to_string()),
            (id("[1]"), "StepPreview (Step 2)".to_string()),
            (id("[2]"), "StepPreview (step 2)".to_string()),
            (id("#1[0]"), "StepPreview - Night (step 0)".to_string()),
            (id("#1[1]"), "StepPreview - Night (Step 2)".to_string()),
            (id("#1[2]"), "StepPreview - Night (step 2)".to_string()),
        ]
    );
    let first = find("StepPreview")[0];
    assert_eq!(first.value, Some(PreviewValue { index: 0, of: 3 }));
    let parameter = first.parameter.expect("its parameter");
    assert_eq!((parameter.name, parameter.provider, parameter.limit), ("step", "Steps", i32::MAX));
    assert_eq!(((parameter.count)(), (parameter.display_name)(1)), (3, Some("Step 2".to_string())));
    // Their files' names: never one of a function without values.
    let stems: Vec<String> = find("StepPreview").iter().map(|p| p.file_stem()).collect();
    assert_eq!(stems[..2], ["previews.StepPreview.0.0", "previews.StepPreview.0.1"]);
    assert_eq!(stems[4], "previews.StepPreview.1.1");
    // `limit`: the first values only.
    let first_steps: Vec<String> = find("FirstSteps").iter().map(|p| p.display_name()).collect();
    assert_eq!(first_steps, ["FirstSteps (step 0)", "FirstSteps (Step 2)"]);
    assert_eq!(find("FirstSteps")[1].group, "first");
    // Eleven shown: their indices of the last one's digits.
    let dozen: Vec<String> = find("DozenPreview").iter().map(|p| p.display_name()).collect();
    assert_eq!(dozen.len(), 11);
    assert_eq!((dozen[0].as_str(), dozen[10].as_str()), ("DozenPreview (n 00)", "DozenPreview (n 10)"));
    // A provider of no values: no previews (Android Studio's).
    assert!(find("NothingPreview").is_empty());
    // A value's preview is named by its id and its display name; its function's names name them all.
    let ids = |q: &str| find(q).iter().map(|p| p.id()).collect::<Vec<_>>();
    assert_eq!(ids("previews::StepPreview#1[2]"), [id("#1[2]")]);
    assert_eq!(ids("StepPreview - Night (Step 2)"), [id("#1[1]")]);
    assert_eq!(ids("previews::StepPreview#1").len(), 3);
    assert_eq!(ids("Night").len(), 4, "ProbePreview's and StepPreview's three");
    // The listing has a line for each.
    let listing = kompoz_preview::listing();
    assert!(listing.lines().any(|l| l.starts_with("previews::StepPreview#1[1]\tStepPreview - Night (Step 2)\t\t")));
    assert!(
        listing
            .lines()
            .any(|l| l.starts_with("kompoz_preview_fixture::LabelledSwatch[1]\tLabelledSwatch - Labels (Second)\t"))
    );
}

fn a_value_s_preview_composes_its_function_with_it() {
    let composed = |preview: Preview| {
        STEP.with(|s| s.set(None));
        let rule = KompozTestRule::new(kompozable_lambda!(move || {
            PreviewContent(preview, None);
        }));
        rule.wait_for_idle();
        STEP.with(|s| s.get())
    };
    // (its other parameter its default: twice the value)
    let steps: Vec<Option<i32>> = find("StepPreview").into_iter().map(composed).collect();
    assert_eq!(steps, [Some(20), Some(40), Some(60), Some(20), Some(40), Some(60)]);
    assert_eq!(composed(find("FirstSteps")[1]), Some(20));
    // (the provider `constructor` made)
    let lorem = find("LoremPreview");
    assert_eq!((lorem.len(), lorem[0].display_name()), (1, "LoremPreview (text 0)".to_string()));
    composed(lorem[0]);
    assert_eq!(LOREM.with(|l| l.borrow().clone()).as_deref(), Some("Lorem ipsum dolor"));
    // Two previews of one entry are told apart (a composable given the other one composes again).
    assert_ne!(find("StepPreview")[0], find("StepPreview")[1]);
    assert_eq!(find("StepPreview")[1], find("previews::StepPreview[1]")[0]);
}
