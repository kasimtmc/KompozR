//! `cargo xtask components-list [--check]`: `docs/components.md` and `docs/components.tr.md`, the list of every
//! composable, modifier and state function KompozR has, grouped as Compose groups them (runtime, ui, foundation,
//! animation, material3, …, the libraries' crates), written from the Kotlin syntax's API index
//! (every crate's `kompoz-index/kotlin.txt` fragment, written from the sources by `cargo xtask kotlin-index` and
//! checked in CI): the list can't name what isn't there or miss what is. `--check` (CI) fails when a committed file
//! differs from what the index makes.
//!
//! What it lists, per crate and module: the composables (`#[kompozable]` functions with a capitalized Kotlin name,
//! and those of objects: `MenuDefaults.DropdownMenuGroupLabel`), the modifiers (`Modifier`'s methods: Kotlin's
//! extension functions), and the composable functions that remember or read state (`rememberScrollState`,
//! `collectAsState`). Kotlin's names, as an app in either syntax finds them in Compose's documentation (the Rust
//! name is that name in snake case).
//!
//! Each is listed under the module a path from outside its crate names it by: an item defined in a private module
//! (`remember_notification` of kompoz-notifications' private `data`, re-exported at the crate's root) under the
//! public module that makes it public ([`crate::reachable::public_module_of`]), never under the private one.

use kompoz_api_index::fragment::{self, Kind, Record};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const OUT_EN: &str = "docs/components.md";
const OUT_TR: &str = "docs/components.tr.md";

/// The groups, in Compose's order: their crates (as the index names them, `kompoz_ui`) and the library each
/// follows.
const GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "runtime",
        &[
            ("kompoz_runtime", "androidx.compose.runtime (+ runtime-saveable, runtime-retain)"),
            ("kompoz_coroutines", "kotlinx.coroutines (Flow, Job, delay)"),
        ],
    ),
    (
        "ui",
        &[
            ("kompoz_ui", "androidx.compose.ui"),
            ("kompoz_graphics", "androidx.compose.ui.graphics, ui.geometry, ui.unit"),
            ("kompoz_text", "androidx.compose.ui.text"),
            ("kompoz_platform", "Compose for Desktop's application, Window"),
            ("kompoz_preview", "androidx.compose.ui.tooling.preview (@Preview)"),
        ],
    ),
    ("foundation", &[("kompoz_foundation", "androidx.compose.foundation")]),
    (
        "animation",
        &[
            ("kompoz_animation", "androidx.compose.animation, animation-core"),
            ("kompoz_animation_graphics", "androidx.compose.animation.graphics"),
        ],
    ),
    (
        "material3",
        &[
            ("kompoz_material3", "androidx.compose.material3"),
            ("kompoz_material3_ripple", "androidx.compose.material3 (ripple)"),
            ("kompoz_material_ripple", "androidx.compose.material.ripple"),
            ("kompoz_material_icons_core", "androidx.compose.material.icons"),
            ("kompoz_material_icons_extended", "androidx.compose.material.icons (material-icons-extended)"),
        ],
    ),
    (
        "adaptive",
        &[
            ("kompoz_material3_adaptive", "androidx.compose.material3.adaptive"),
            ("kompoz_material3_adaptive_navigation_suite", "androidx.compose.material3.adaptive.navigationsuite"),
            ("kompoz_scaling", "KompozR's own smooth scaling"),
        ],
    ),
    (
        "navigation",
        &[
            ("kompoz_navigation", "androidx.navigation (navigation-compose)"),
            ("kompoz_navigation3", "androidx.navigation3"),
            ("kompoz_navigationevent", "androidx.navigationevent, activity-compose's BackHandler"),
        ],
    ),
    ("lifecycle", &[("kompoz_lifecycle", "androidx.lifecycle (+ viewmodel, savedstate)")]),
    ("resources", &[("kompoz_resources", "Compose Multiplatform's resources")]),
    ("testing", &[("kompoz_test", "androidx.compose.ui.test")]),
    (
        "libraries",
        &[
            ("kompoz_coil", "Coil 3 (coil-compose)"),
            ("kompoz_webview", "compose-webview-multiplatform"),
            ("kompoz_filekit", "FileKit"),
            ("kompoz_media_player", "Nucleus's media-player"),
            ("kompoz_media_engine", "Nucleus's media-engine"),
            ("kompoz_media_transformer", "Media3's transformer"),
            ("kompoz_media_effect", "Media3's effect"),
            ("kompoz_media_session", "Nucleus's media-session"),
            ("kompoz_media_exoplayer", "Media3's ExoPlayer"),
            ("kompoz_media_control", "Nucleus's media-control"),
            ("kompoz_audio_player", "Nucleus's audio-player"),
            // (stage 20: the spectrum of the sound playing, KompozR's own)
            ("kompoz_audio_spectrum", ""),
            ("kompoz_media_hls", "Nucleus's media-hls"),
            ("kompoz_media_dash", "Nucleus's media-dash"),
            ("kompoz_media_smoothstreaming", "Nucleus's media-smoothstreaming"),
            ("kompoz_mpv", "libmpv (mpv's client and render API)"),
            ("kompoz_richtext", "Compose Rich Editor"),
            ("kompoz_markdown", "multiplatform-markdown-renderer"),
            ("kompoz_colorpicker", "colorpicker-compose"),
            ("kompoz_qr", "qrose"),
            ("kompoz_reorderable", "Reorderable"),
            ("kompoz_splitpane", "Compose Multiplatform's SplitPane"),
            ("kompoz_jewel", "Jewel's LazyTree"),
            ("kompoz_datatable", "compose-data-table"),
            ("kompoz_vico", "Vico"),
            ("kompoz_zoomable", "telephoto (zoomable)"),
            ("kompoz_ratingbar", "compose-ratingbar"),
            ("kompoz_kotstep", "KotStep"),
            ("kompoz_fluent", "compose-fluent-ui's BreadcrumbBar"),
            ("kompoz_chiptextfield", "ChipTextField"),
            ("kompoz_sonner", "compose-sonner"),
            ("kompoz_placeholder", "compose-placeholder"),
            ("kompoz_shimmer", "compose-shimmer"),
            ("kompoz_unstyled", "Compose Unstyled"),
        ],
    ),
    // (KompozR's own, no port's: their library is none, "")
    ("motion", &[("kompoz_motion", "")]),
    // (stage 20: a window's own frame where the desktop asks for one, its title bar: KompozR's own)
    ("window frame", &[("kompoz_window_frame", "")]),
    // (stage 20 WP4: the system services, each a KompozR library of its own: KompozR's own, no port's)
    (
        "services",
        &[
            ("kompoz_secrets", ""),
            ("kompoz_datastore", "Jetpack DataStore"),
            ("kompoz_json", "kotlinx.serialization.json"),
            ("kompoz_http", "Ktor's client"),
            ("kompoz_updater", "Play's in-app updates"),
            ("kompoz_folder_watch", ""),
            ("kompoz_storage_volumes", ""),
            ("kompoz_open_with", ""),
            ("kompoz_share", ""),
            ("kompoz_trash", ""),
            ("kompoz_icon_theme", ""),
            ("kompoz_thumbnails", ""),
            ("kompoz_privileged", ""),
            ("kompoz_installer", ""),
            ("kompoz_apk", ""),
            ("kompoz_content_picker", ""),
            ("kompoz_shortcuts", ""),
            ("kompoz_file_manager_service", ""),
            ("kompoz_terminal", ""),
            ("kompoz_wallpaper", ""),
            ("kompoz_wake_lock", ""),
            ("kompoz_recent_files", ""),
            ("kompoz_file_permissions", ""),
            ("kompoz_file_links", ""),
            ("kompoz_broadcast", ""),
            ("kompoz_intent", ""),
            ("kompoz_authentication", ""),
            ("kompoz_haptics", ""),
            ("kompoz_camera", ""),
            ("kompoz_single_instance", ""),
            ("kompoz_notifications", ""),
            ("kompoz_tray", ""),
            ("kompoz_wallpaper_color_scheme", ""),
            ("kompoz_pip", ""),
            ("kompoz_audio", ""),
        ],
    ),
    // (stage 20: files — their MIME types, Android's MimeTypeMap's; a file type's Material icon; a huge text or code
    // file viewed; PDF pages, Android's PdfRenderer's; a music file's tags, KompozR's own)
    (
        "files",
        &[
            ("kompoz_mime", "Android's MimeTypeMap"),
            ("kompoz_file_icons", ""),
            ("kompoz_textviewer", ""),
            ("kompoz_pdf", "Android's PdfRenderer"),
            ("kompoz_audio_tags", ""),
        ],
    ),
];

/// What a crate follows (its Compose, AndroidX or other library's counterpart, `GROUPS`' second field): `None` for a
/// crate `GROUPS` doesn't have, `Some("")` for one that is KompozR's own (the catalog's counterparts too).
pub fn follows(krate: &str) -> Option<&'static str> {
    GROUPS.iter().flat_map(|(_, cs)| cs.iter()).find(|(c, _)| *c == krate).map(|(_, f)| *f)
}

/// An item of the index, the fields the list needs.
#[derive(Debug, PartialEq)]
struct Item {
    kotlin: String,
    kind: Kind,
    krate: String,
    module: String,
    owner: String,
    /// Its Rust name, and the trait its method is of (an extension's: `PaddingModifiers`), as the index has them.
    rust: String,
    via: String,
    kompozable: bool,
    /// Every module on the way to it is public (`REACHABLE`): `module` is where a path names it.
    reachable: bool,
}

/// The list's words in a language.
struct Words {
    title: &'static str,
    intro: &'static str,
    totals: &'static str,
    composables: &'static str,
    modifiers: &'static str,
    state: &'static str,
    follows: &'static str,
    root: &'static str,
    /// A crate that is KompozR's own, following no library.
    own: &'static str,
    elsewhere: &'static str,
}

const EN: Words = Words {
    title: "# KompozR's components",
    intro: "Every composable, modifier and state function of KompozR, grouped as Compose groups them, by crate and \
            module. Names are Kotlin's, as Compose's documentation has them; in Rust a function's name is the same \
            and a parameter's, a method's or a modifier's is in snake case (`fillMaxSize` → `fill_max_size`). This \
            file is written by `cargo xtask components-list` from the API index (CI checks it), so it is what the \
            crates have. Türkçesi: [components.tr.md](components.tr.md).",
    totals: "In all",
    composables: "Composables",
    modifiers: "Modifiers",
    state: "State and effects",
    follows: "follows",
    root: "(root)",
    own: "KompozR's own",
    elsewhere: "Besides these, in no index: `kompoz-gpu` (the renderer: Vulkan, Metal, WebGPU), `kompoz-platform`'s \
                platforms (Wayland, X11, Win32, AppKit, Android, web, headless), `kompoz-preview` (`#[preview]`, \
                `@Preview`), `kompoz-material-icons-extended` (the extended icons, `Icons.Filled.Tune`), the \
                Kotlin syntax (`kompoz-kotlin`, `kompoz-kotlin-macro`) and the language server (`kompoz-lsp`).",
};

const TR: Words = Words {
    title: "# KompozR'ın bileşenleri",
    intro: "KompozR'ın bütün oluşturulabilir işlevleri, değiştiricileri ve durum işlevleri; Compose'daki gibi \
            gruplanmış, paket ve modüle göre. Adlar Kotlin'deki gibi, Compose'un belgelerinde yazıldığı gibidir; \
            Rust'ta işlev adı aynıdır, parametre, yöntem ve değiştirici adları ise alt çizgilidir (`fillMaxSize` → \
            `fill_max_size`). Bu dosyayı `cargo xtask components-list` API dizininden yazar (sürekli tümleştirme \
            denetler), yani paketlerde ne varsa odur. English: [components.md](components.md).",
    totals: "Toplam",
    composables: "Oluşturulabilirler",
    modifiers: "Değiştiriciler",
    state: "Durum ve etkiler",
    follows: "karşılığı",
    root: "(kök)",
    own: "KompozR'ın kendi",
    elsewhere: "Bunların dışında, dizinde olmayanlar: `kompoz-gpu` (çizici: Vulkan, Metal, WebGPU), \
                `kompoz-platform`'un platformları (Wayland, X11, Win32, AppKit, Android, web, başsız), \
                `kompoz-preview` (`#[preview]`, `@Preview`), `kompoz-material-icons-extended` (geniş simge takımı, \
                `Icons.Filled.Tune`), Kotlin yazımı (`kompoz-kotlin`, `kompoz-kotlin-macro`) ve dil sunucusu \
                (`kompoz-lsp`).",
};

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let mut items = Vec::new();
    for found in kompoz_api_index::discover::in_tree(root) {
        if let Some(path) = found.fragment(kompoz_api_index::KOTLIN) {
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            items.extend(parse(&text).map_err(|e| format!("{}: {e}", path.display()))?);
        }
    }
    let mut public = BTreeMap::new();
    for krate in items.iter().filter(|i| !i.reachable).map(|i| i.krate.clone()).collect::<BTreeSet<_>>() {
        public.insert(krate.clone(), crate::reachable::public_modules(root, &krate)?);
    }
    to_public_places(&mut items, &public);
    if items.is_empty() {
        return Err("components-list: no Kotlin index fragments found (run `cargo xtask kotlin-index`)".into());
    }
    let mut stale = Vec::new();
    for (path, words) in [(OUT_EN, &EN), (OUT_TR, &TR)] {
        let text = render(&items, words)?;
        let file = root.join(path);
        let old = fs::read_to_string(&file).unwrap_or_default();
        if old != text {
            if check {
                stale.push(path);
            } else {
                fs::write(&file, &text).map_err(|e| format!("{path}: {e}"))?;
                println!("components-list: {path} written");
            }
        }
    }
    if check && !stale.is_empty() {
        return Err(format!(
            "components-list: {} differ(s) from the API index (run `cargo xtask components-list`)",
            stale.join(", ")
        ));
    }
    if check {
        println!("components-list: the lists are the API index's");
    }
    Ok(())
}

/// A fragment's items (its `item` records; the other records aren't kept), read by the fragments' one parser.
fn parse(text: &str) -> Result<Vec<Item>, String> {
    let mut reader = fragment::Reader::open(text, fragment::Mode::Strict)?;
    let krate = reader.krate.to_string();
    let mut items = Vec::new();
    for record in reader.by_ref() {
        if let (_, Record::Item { kotlin, rust, kind, module, owner, via, flags, .. }) = record? {
            items.push(Item {
                kotlin: kotlin.into_owned(),
                kind,
                krate: krate.clone(),
                module: module.into_owned(),
                owner: owner.into_owned(),
                rust: rust.into_owned(),
                via: via.into_owned(),
                kompozable: flags & fragment::flags::KOMPOZABLE != 0,
                reachable: flags & fragment::flags::REACHABLE != 0,
            });
        }
    }
    Ok(items)
}

/// The items no public path of modules reaches moved to the public module that names them (`public`: each crate's
/// public modules and the names each makes public, [`crate::reachable::public_modules`]) — a function by its name,
/// a method by its trait's (an extension's) or its type's. One no public module names stays where it is.
fn to_public_places(items: &mut [Item], public: &BTreeMap<String, Vec<(String, BTreeSet<String>)>>) {
    for item in items.iter_mut().filter(|i| !i.reachable) {
        let Some(modules) = public.get(&item.krate) else { continue };
        let name = match (item.owner.is_empty(), item.via.is_empty()) {
            (true, _) => item.rust.as_str(),
            (false, false) => item.via.as_str(),
            (false, true) => item.owner.as_str(),
        };
        if let Some(module) = crate::reachable::public_module_of(name, &item.module, modules) {
            item.module = module.to_string();
            item.reachable = true;
        }
    }
}

/// What a crate has, by module.
#[derive(Default)]
struct CrateList {
    composables: BTreeMap<String, BTreeSet<String>>,
    modifiers: BTreeMap<String, BTreeSet<String>>,
    state: BTreeMap<String, BTreeSet<String>>,
}

fn capitalized(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

fn lists(items: &[Item]) -> BTreeMap<&str, CrateList> {
    let mut crates: BTreeMap<&str, CrateList> = BTreeMap::new();
    for item in items {
        let list = crates.entry(item.krate.as_str()).or_default();
        // (the module's first segment: a crate's file, as its documentation groups it)
        let module = item.module.split("::").next().unwrap_or_default().to_string();
        match (item.kind, item.owner.as_str()) {
            (Kind::Function, "") if item.kompozable && capitalized(&item.kotlin) => {
                list.composables.entry(module).or_default().insert(item.kotlin.clone());
            }
            (Kind::Function, "") if item.kompozable => {
                list.state.entry(module).or_default().insert(item.kotlin.clone());
            }
            (Kind::Method | Kind::Function, owner)
                if item.kompozable && capitalized(&item.kotlin) && owner != "Modifier" =>
            {
                list.composables.entry(module).or_default().insert(format!("{owner}.{}", item.kotlin));
            }
            (Kind::Method, "Modifier") => {
                list.modifiers.entry(module).or_default().insert(item.kotlin.clone());
            }
            _ => {}
        }
    }
    crates
}

fn render(items: &[Item], words: &Words) -> Result<String, String> {
    let crates = lists(items);
    let known: BTreeSet<&str> = GROUPS.iter().flat_map(|(_, cs)| cs.iter().map(|(c, _)| *c)).collect();
    // (a crate with something to list must have its group: a new crate is placed by hand, once)
    for (krate, list) in &crates {
        let listed = !list.composables.is_empty() || !list.modifiers.is_empty() || !list.state.is_empty();
        if listed && !known.contains(krate) {
            return Err(format!(
                "components-list: {krate} has no group: add it to GROUPS (xtask/src/components_list.rs)"
            ));
        }
    }
    let count = |f: fn(&CrateList) -> &BTreeMap<String, BTreeSet<String>>| -> usize {
        crates.values().map(|l| f(l).values().map(BTreeSet::len).sum::<usize>()).sum()
    };
    let mut out = String::new();
    let w = &mut out;
    let _ = writeln!(w, "{}\n", words.title);
    let _ = writeln!(w, "<!-- Written by `cargo xtask components-list` from the API index: don't edit by hand. -->\n");
    let _ = writeln!(w, "{}\n", words.intro);
    let _ = writeln!(
        w,
        "{}: {} {}, {} {}, {} {}.\n",
        words.totals,
        count(|l| &l.composables),
        words.composables.to_lowercase(),
        count(|l| &l.modifiers),
        words.modifiers.to_lowercase(),
        count(|l| &l.state),
        words.state.to_lowercase()
    );
    for (group, group_crates) in GROUPS {
        // (a group's heading once one of its crates has something to list)
        let mut heading = Some(group);
        for (krate, follows) in *group_crates {
            let Some(list) = crates.get(krate) else { continue };
            if list.composables.is_empty() && list.modifiers.is_empty() && list.state.is_empty() {
                continue;
            }
            if let Some(group) = heading.take() {
                let _ = writeln!(w, "## {group}\n");
            }
            if follows.is_empty() {
                let _ = writeln!(w, "### {} — {}\n", krate.replace('_', "-"), words.own);
            } else {
                let _ = writeln!(w, "### {} — {} {}\n", krate.replace('_', "-"), words.follows, follows);
            }
            for (title, by_module) in
                [(words.composables, &list.composables), (words.modifiers, &list.modifiers), (words.state, &list.state)]
            {
                if by_module.is_empty() {
                    continue;
                }
                let _ = writeln!(w, "**{title}**\n");
                for (module, names) in by_module {
                    let module = if module.is_empty() { words.root } else { module.as_str() };
                    let names: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
                    let _ = writeln!(w, "- *{module}*: {}", names.join(", "));
                }
                let _ = writeln!(w);
            }
        }
    }
    let _ = writeln!(w, "---\n\n{}", words.elsewhere);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAGMENTS: [&str; 3] = [
        "kompoz-kotlin-index 1.3
crate\tkompoz_material3
item\tButton\tButton\tFunction\tbutton\t\t\tNone\t()\tKOMPOZABLE|NAMED
param\ton_click\tonClick\timpl Fn() + 'static\tnone\t\t0
",
        "kompoz-kotlin-index 1.3
crate\tkompoz_foundation
item\tpadding\tpadding\tMethod\tlayout::padding\tModifier\tPaddingModifiers\tValue\tModifier\t
item\trememberScrollState\tremember_scroll_state\tFunction\tscroll\t\t\tNone\tScrollState\tKOMPOZABLE|NAMED|REACHABLE
",
        "kompoz-kotlin-index 1.3
crate\tkompoz_graphics
item\tRed\tRed\tConstant\tcolor\tColor\t\tNone\tColor\t
",
    ];

    fn items() -> Vec<Item> {
        FRAGMENTS.iter().flat_map(|f| parse(f).unwrap()).collect()
    }

    #[test]
    fn the_index_lines_are_read() {
        let items = items();
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].kotlin, "Button");
        assert!(items[0].kompozable);
        assert_eq!(items[1].owner, "Modifier");
        assert_eq!(items[1].module, "layout::padding");
        assert!(!items[3].kompozable);
    }

    #[test]
    fn each_kind_goes_to_its_list() {
        let text = render(&items(), &EN).unwrap();
        assert!(text.contains("### kompoz-material3 — follows androidx.compose.material3\n"));
        assert!(text.contains("- *button*: `Button`\n"));
        assert!(text.contains("- *layout*: `padding`\n"));
        assert!(text.contains("- *scroll*: `rememberScrollState`\n"));
        assert!(!text.contains("`Red`"));
        assert!(text.contains("In all: 1 composables, 1 modifiers, 1 state and effects."));
    }

    /// An item of a private module (not `REACHABLE`) is listed under the public module that makes it public: the
    /// crate's root for `rememberNotification` of kompoz-notifications' `data`, re-exported there; a method under
    /// its trait's; one that no public module names stays where it is.
    #[test]
    fn an_item_of_a_private_module_is_listed_where_its_public_path_is() {
        let fragment = "kompoz-kotlin-index 1.3
crate\tkompoz_notifications
item\trememberNotification\tremember_notification\tFunction\tdata\t\t\tNone\tNotification\tKOMPOZABLE|NAMED
item\tNavHost\tNavHost\tFunction\tcompose::host\t\t\tNone\t()\tKOMPOZABLE|NAMED
item\ttinted\ttinted\tMethod\tlook::tint\tModifier\tTintModifiers\tValue\tModifier\t
item\tHidden\tHidden\tFunction\tsecret\t\t\tNone\t()\tKOMPOZABLE
";
        let mut items = parse(fragment).unwrap();
        assert!(!items[0].reachable);
        let modules = vec![
            (String::new(), BTreeSet::from(["remember_notification".to_string()])),
            ("compose".to_string(), BTreeSet::from(["NavHost".to_string()])),
            ("look".to_string(), BTreeSet::from(["TintModifiers".to_string()])),
        ];
        let public = BTreeMap::from([("kompoz_notifications".to_string(), modules)]);
        to_public_places(&mut items, &public);
        let places: Vec<&str> = items.iter().map(|i| i.module.as_str()).collect();
        assert_eq!(places, ["", "compose", "look", "secret"]);
        let lists = lists(&items);
        let list = &lists["kompoz_notifications"];
        assert!(list.state[""].contains("rememberNotification"));
        assert!(!list.state.contains_key("data"));
        assert!(list.composables["compose"].contains("NavHost"));
        assert!(list.modifiers["look"].contains("tinted"));
    }

    /// The real crate: `rememberNotification` under kompoz-notifications' root, not its private `data`.
    #[test]
    fn remember_notification_is_listed_at_its_crates_root() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let modules = crate::reachable::public_modules(root, "kompoz_notifications").unwrap();
        assert_eq!(crate::reachable::public_module_of("remember_notification", "data", &modules), Some(""));
    }
}
