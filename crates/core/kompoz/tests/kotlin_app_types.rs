//! (stage 20) What an app's Kotlin met (Konrul's): the platform's types Kotlin names bare though the prelude
//! doesn't have them (`ClipboardManager`, the type of `LocalClipboardManager.current`, and every other one of a
//! `Local*`), a Kotlin list given where Rust lends a slice, varargs and iterables, a struct of the app's built,
//! copied and changed from Kotlin.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

/// The parts joined by commas (a slice of the app's Rust).
pub fn joined(parts: &[String]) -> String {
    parts.join(",")
}

/// An app's settings (Konrul's), its own `Default` written by hand.
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
#[kotlin(set)]
pub struct DeviceSettings {
    pub clipboard: bool,
    pub battery_alerts: bool,
    pub name: String,
}

impl Default for DeviceSettings {
    fn default() -> Self {
        DeviceSettings { clipboard: true, battery_alerts: true, name: "telefon".to_string() }
    }
}

/// The app's model (Konrul's `App`), a Rust type the Kotlin files take.
#[derive(Clone, Debug, PartialEq)]
pub struct AppModel {
    pub name: String,
}

impl AppModel {
    pub fn name(&self) -> String {
        self.name.clone()
    }
}

/// A struct without `Default`: every field given.
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
pub struct Pair2 {
    pub left: i32,
    pub right: i32,
}

kompoz! {
    // (the platform's types by their names alone: the generated Rust names them by their paths)
    @Kompozable
    fun Managers(
        clipboard: ClipboardManager,
        clips: Clipboard,
        focus: FocusManager,
        haptics: HapticFeedback,
        uris: UriHandler,
        window: WindowInfo,
    ) {
        Text("pano: ${clipboard.hasText()}")
        Text(if (window.isWindowFocused) "odakta" else "odakta değil")
    }

    fun forward(focus: FocusManager) = focus.moveFocus(FocusDirection.Next)

    // (a Kotlin list where the Rust lends a slice: a parameter's — a view —, a mutable one's, a local's of one)
    fun fromParameter(parts: List<String>): String = joined(parts)
    fun fromMutable(): String {
        val parts = mutableListOf("x", "y")
        parts.add("z")
        return joined(parts)
    }
    fun fromLocal(parts: List<String>): String {
        val same = parts
        return joined(same)
    }

    // (a vararg Rust takes as any iterable of a type converting to `String`: none given, a list as it is, values)
    fun noTypes(): FileKitType = FileKitType.File()
    fun listed(): FileKitType = FileKitType.File(listOf<String>())
    fun listedOf(extensions: List<String>): FileKitType = FileKitType.File(extensions)
    fun spread(vararg extensions: String): FileKitType = FileKitType.File(*extensions)
    fun given(): FileKitType = FileKitType.File("txt", "md")
    suspend fun pickManyDirect() = FileKit.openFilePicker(mode = FileKitMode.Multiple())
    suspend fun pickMany(): List<PlatformFile>? {
        val files = FileKit.openFilePicker(mode = FileKitMode.Multiple())
        return files
    }

    // (the app's struct: built with its fields named, the rest its `Default`'s; copied; a `val`'s property written)
    fun built(clipboard: Boolean): DeviceSettings = DeviceSettings(clipboard = clipboard, batteryAlerts = false)
    fun positional(): DeviceSettings = DeviceSettings(false, false, "tablet")
    fun copied(saved: DeviceSettings, clipboard: Boolean): DeviceSettings = saved.copy(clipboard = clipboard)
    fun changed(saved: DeviceSettings, clipboard: Boolean): DeviceSettings {
        val changed = saved
        changed.clipboard = clipboard
        changed.name = "değişti"
        return changed
    }
    fun pair(): Pair2 = Pair2(right = 2, left = 1)

    @Kompozable
    fun Platform() {
        val clipboard: ClipboardManager = LocalClipboardManager.current
        val newer: Clipboard = LocalClipboard.current
        Managers(
            clipboard = clipboard,
            clips = newer,
            focus = LocalFocusManager.current,
            haptics = LocalHapticFeedback.current,
            uris = LocalUriHandler.current,
            window = LocalWindowInfo.current,
        )
    }
}

// (every place a Kotlin file writes a type, a type the prelude doesn't have in each; a file importing them by their
// module paths)
kompoz_file!("tests/kr/app_types_devices.kr");
kompoz_file!("tests/kr/app_types_home.kr");

fn platform_types_by_their_names() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| Platform()));
    rule.on_node_with_text("pano: false").assert_exists();
}

fn platform_types_everywhere() {
    use kompoz::ui::focus::FocusDirection;
    let app = AppModel { name: "telefon".into() };
    let rule = KompozTestRule::new(kompozable_lambda!(move || Home(app.clone())));
    rule.on_node_with_text("telefon: false").assert_exists();
    rule.on_node_with_text("yön: true").assert_exists();
    assert_eq!(next_of(FocusDirection::Next), FocusDirection::Previous);
    assert_eq!(first_direction.with(|d| *d), FocusDirection::Next);
    assert_eq!(directions(), vec![FocusDirection::Next, FocusDirection::Up]);
    assert_eq!(state_of(FocusDirection::Left).value(), FocusDirection::Left);
    assert_eq!(read(state_of(FocusDirection::Up).into()), FocusDirection::Up);
    assert_eq!(no_directions(), Vec::<FocusDirection>::new());
    assert_eq!(applied(FocusDirection::Next, |d| d), FocusDirection::Next);
    assert_eq!(lambdas(), FocusDirection::Next);
    assert_eq!(as_direction(::std::rc::Rc::new(FocusDirection::Up)), Some(FocusDirection::Up));
    assert!(!is_direction(::std::rc::Rc::new(1)));
    assert_eq!(cast_direction(::std::rc::Rc::new(FocusDirection::Down)), FocusDirection::Down);
    assert_eq!(Turner(FocusDirection::Next).turned(FocusDirection::Next), FocusDirection::Previous);
    assert_eq!(DirectionPath(vec![FocusDirection::Up]).more(), vec![FocusDirection::Down]);
    assert_eq!(kept_direction().value(), FocusDirection::Left);
}

fn lists_where_rust_lends_a_slice() {
    let parts = vec!["a".to_string(), "b".to_string()];
    assert_eq!(from_parameter(parts.clone()), "a,b");
    assert_eq!(from_mutable(), "x,y,z");
    assert_eq!(from_local(parts), "a,b");
}

fn varargs_of_iterables() {
    assert_eq!(no_types(), FileKitType::File(Vec::<String>::new()));
    assert_eq!(listed(), no_types());
    assert_eq!(listed_of(vec!["png".to_string()]).extensions, ["png"]);
    assert_eq!(spread(vec!["png".to_string(), "jpg".to_string()]).extensions, ["png", "jpg"]);
    assert_eq!(given().extensions, ["txt", "md"]);
    drop(pick_many());
    // (of the overloads, the one taking `FileKitModeMultiple`: its result a list)
    drop(async { pick_many_direct().await.map(|files: Vec<PlatformFile>| files.len()) });
}

fn the_apps_struct_from_kotlin() {
    let defaults = DeviceSettings::default();
    assert_eq!(built(false), DeviceSettings { clipboard: false, battery_alerts: false, ..defaults.clone() });
    assert_eq!(positional(), DeviceSettings { clipboard: false, battery_alerts: false, name: "tablet".into() });
    let copy = copied(defaults.clone(), false);
    assert_eq!(copy, DeviceSettings { clipboard: false, ..defaults.clone() });
    // (a value: the `val` a copy, what it was copied from as it was)
    let saved = defaults.clone();
    let after = changed(saved.clone(), false);
    assert_eq!(after, DeviceSettings { clipboard: false, name: "değişti".into(), ..defaults });
    assert!(saved.clipboard);
    assert_eq!(pair(), Pair2 { left: 1, right: 2 });
}

tests!(
    platform_types_by_their_names,
    platform_types_everywhere,
    lists_where_rust_lends_a_slice,
    varargs_of_iterables,
    the_apps_struct_from_kotlin
);
