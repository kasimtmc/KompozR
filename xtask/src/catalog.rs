//! `cargo xtask catalog [--check]`: `docs/catalog.md` and `docs/catalog.tr.md`, the catalog of KompozR's core and
//! libraries, written only from data the repository already has, so it can't say what isn't there:
//!
//! - the umbrella's table of libraries (`crates/core/kompoz/libraries.txt`: each library's feature and crates);
//! - Cargo's metadata (`cargo metadata --no-deps`): the umbrella's features and what each turns on, each crate's
//!   description and its `[package.metadata.kompoz]` (its Android module, its JavaScript on the web, the system
//!   libraries it loads), and each Android module's manifest (the permissions it declares);
//! - the umbrella's `src/lib.rs`: each crate's path through it (`kompoz::material3`), and what its prelude takes of
//!   each crate;
//! - each crate's `src/lib.rs`: its public submodules (`pub mod pulltorefresh`);
//! - the Kotlin syntax's API index (each crate's `kompoz-index/kotlin.txt`): whether the crate has a Kotlin package,
//!   and which submodules a Kotlin import may name (kompoz-kotlin's `names::module_known`: a module the index
//!   records a free name or a type outside the prelude in);
//! - the components list's counterparts (components_list.rs's `GROUPS`), and a small table here of the guide's
//!   chapters and sections that cover each library ([`CHAPTERS`], checked against the pages' headings).
//!
//! A field a crate doesn't record is left out. `--check` (CI) fails when a committed file differs from what the data
//! makes, or when the data is inconsistent (a feature that is neither a library nor an extra feature of one, a
//! chapter's heading that isn't there).

use crate::components_list;
use crate::libraries::{self, Table};
use kompoz_api_index::json::{self, Json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const OUT_EN: &str = "docs/catalog.md";
const OUT_TR: &str = "docs/catalog.tr.md";
const UMBRELLA: &str = "kompoz";
const UMBRELLA_LIB: &str = "crates/core/kompoz/src/lib.rs";
const PRELUDE_PICKS: &str = "crates/core/kompoz/src/prelude_picks.rs";
/// Kotlin's root package (kompoz-kotlin's `names::ROOT`).
const KOTLIN_ROOT: &str = "dev.kompozr";

/// The guide's chapters and sections that cover a library: (feature, the chapter's file, the section's heading in
/// the English page, in the Turkish one; empty: the chapter as a whole). Checked against the pages.
const CHAPTERS: &[(&str, &str, &str, &str)] = &[
    ("material3", "07-material3.md", "", ""),
    ("material-ripple", "04-modifiers.md", "Order", "Sıra"),
    ("material3-adaptive", "07-material3.md", "", ""),
    ("icons", "07-material3.md", "A screen", "Bir ekran"),
    ("navigation", "08-navigation-lifecycle-viewmodel.md", "Navigation", "Gezinme"),
    ("navigation3", "08-navigation-lifecycle-viewmodel.md", "Navigation", "Gezinme"),
    ("resources", "09-resources.md", "", ""),
    (
        "coil",
        "06-graphics-and-animation.md",
        "Images: decoding, drawing offscreen, saving",
        "Resimler: çözme, ekran dışında çizme, kaydetme",
    ),
    ("vico", "15-charts.md", "", ""),
    ("scaling", "03-layout.md", "Smooth scaling", "Akıcı ölçekleme"),
    ("motion", "07-material3.md", "KompozR's own motion components", "KompozR'ın kendi hareketli bileşenleri"),
    ("webview", "10-platform-services.md", "WebView", "WebView"),
    ("filekit", "10-platform-services.md", "File dialogs", "Dosya pencereleri"),
    ("preview", "13-tools.md", "Previews", "Önizlemeler"),
    ("video", "10-platform-services.md", "Video and HDR", "Video ve HDR"),
    ("mpv", "10-platform-services.md", "mpv in the window", "Pencerenin içinde mpv"),
    ("media", "10-platform-services.md", "Video and HDR", "Video ve HDR"),
    ("media", "10-platform-services.md", "Editing and exporting video", "Video düzenleme ve dışa aktarma"),
    ("media-exoplayer", "10-platform-services.md", "Android's media engines", "Android'in medya motorları"),
    ("media-streaming", "10-platform-services.md", "Android's media engines", "Android'in medya motorları"),
    ("media-control", "10-platform-services.md", "Android's media engines", "Android'in medya motorları"),
    ("secrets", "10-platform-services.md", "The secret store", "Gizli bilgi deposu"),
    ("datastore", "10-platform-services.md", "Settings and data: DataStore", "Ayarlar ve veriler: DataStore"),
    (
        "folder-watch",
        "10-platform-services.md",
        "Folders watched, the user's folders, files shown, full screen",
        "İzlenen klasörler, kullanıcının klasörleri, gösterilen dosyalar, tam ekran",
    ),
    ("storage-volumes", "10-platform-services.md", "Storage volumes", "Depolama birimleri"),
    (
        "broadcast",
        "10-platform-services.md",
        "Answering a broadcast while on screen",
        "Ekrandayken bir yayını yanıtlamak",
    ),
    ("json", "10-platform-services.md", "JSON", "JSON"),
    ("mime", "10-platform-services.md", "Files' types and icons", "Dosyaların türleri ve simgeleri"),
    ("file-icons", "10-platform-services.md", "Files' types and icons", "Dosyaların türleri ve simgeleri"),
    ("textviewer", "10-platform-services.md", "Viewing huge text files", "Büyük metin dosyalarını görüntüleme"),
    ("pdf", "10-platform-services.md", "PDF pages", "PDF sayfaları"),
    ("audio-tags", "10-platform-services.md", "Audio tags", "Ses etiketleri"),
    ("audio-spectrum", "10-platform-services.md", "The spectrum of the sound playing", "Çalan sesin spektrumu"),
    ("hyphenation-patterns", "05-text-and-input.md", "Hyphenation patterns", "Heceleme örüntüleri"),
    (
        "authentication",
        "10-platform-services.md",
        "The authentication prompt and secure windows",
        "Kimlik doğrulama istemi ve güvenli pencereler",
    ),
    ("haptics", "10-platform-services.md", "Haptics", "Titreşim"),
    (
        "window-frame",
        "10-platform-services.md",
        "The desktop's own frame: Yurt",
        "Masaüstünün istediği kendi çerçeve: Yurt",
    ),
    ("camera", "10-platform-services.md", "QR codes and the camera", "QR kodları ve kamera"),
    ("qr", "10-platform-services.md", "QR codes and the camera", "QR kodları ve kamera"),
    ("single-instance", "10-platform-services.md", "A single instance", "Tek örnek"),
    (
        "notifications",
        "10-platform-services.md",
        "The app's notifications and long jobs",
        "Uygulamanın bildirimleri ve uzun işler",
    ),
    (
        "tray",
        "10-platform-services.md",
        "Windows, the tray and notifications",
        "Pencereler, sistem tepsisi ve bildirimler",
    ),
    (
        "gles",
        "10-platform-services.md",
        "OpenGL ES 3 and WebGL 2 for old hardware",
        "Eski donanım için OpenGL ES 3 ve WebGL 2",
    ),
    ("test", "12-testing.md", "", ""),
];

/// The catalog's words in a language.
struct Words {
    lang: &'static str,
    title: &'static str,
    intro: &'static str,
    index: &'static str,
    index_head: &'static str,
    core: &'static str,
    core_intro: &'static str,
    /// The versions' line: `{core}` the core's version, `{set}` the umbrella's (the set's number).
    core_version: &'static str,
    full: &'static str,
    full_text: &'static str,
    full_but: &'static str,
    full_extras: &'static str,
    libraries: &'static str,
    libraries_intro: &'static str,
    under: &'static str,
    under_intro: &'static str,
    turns_on: &'static str,
    extras: &'static str,
    guide: &'static str,
    follows: &'static str,
    /// A crate that is KompozR's own, following no library.
    own: &'static str,
    prelude: &'static str,
    prelude_own: &'static str,
    prelude_root: &'static str,
    prelude_names: &'static str,
    prelude_none: &'static str,
    prelude_module: &'static str,
    umbrella_modules: &'static str,
    submodules: &'static str,
    kotlin_in_package: &'static str,
    only_where: &'static str,
    also: &'static str,
    android: &'static str,
    gradle_module: &'static str,
    namespace: &'static str,
    min_sdk: &'static str,
    compile_sdk: &'static str,
    permissions: &'static str,
    maven: &'static str,
    web: &'static str,
    web_module: &'static str,
    web_files: &'static str,
    system: &'static str,
    required: &'static str,
    optional: &'static str,
    no_umbrella_path: &'static str,
}

const EN: Words = Words {
    lang: "en",
    title: "# KompozR's core and libraries",
    intro: "`kompoz`, the umbrella crate, is KompozR's core alone; each KompozR library is one of its features, which \
            an app turns on in its manifest (`kompoz = { …, features = [\"material3\", \"navigation\"] }`) or with \
            `kompoz add material3 navigation`. Nothing an app hasn't turned on is built, linked or packaged. Each \
            library below says its feature, its crates, where its names are in Rust (through the umbrella: \
            `kompoz::material3`) and in Kotlin (its package: `dev.kompozr.material3`), what it follows in Compose \
            or AndroidX, what else it turns on, whether `use kompoz::prelude::*` brings its names, its public \
            submodules, its Android module and permissions, the system libraries it loads, and the guide's chapter \
            on it. How to bring a library's names, a submodule's or one item into a file: the guide's [Bringing \
            names in](guide/en/01-getting-started.md#bringing-names-in). Each composable, modifier and state \
            function of every crate: [the components list](components.md).\n\nThis file is written by `cargo xtask \
            catalog` from the crates' manifests, the umbrella's table of libraries and its prelude, the crates' \
            sources and the API index (CI checks it), so it is what the crates have; what a crate doesn't record \
            isn't here. Türkçesi: [catalog.tr.md](catalog.tr.md).",
    index: "## The libraries at a glance",
    index_head: "| Feature | Version | Crates | Rust | Kotlin | Turns on |\n|---|---|---|---|---|---|",
    core: "## The core",
    core_intro: "`kompoz` with no feature: these crates, always there (in KompozR's repository under `crates/core/`). \
                 The macros' crates have no module of the umbrella: an app uses their attributes and macros \
                 (`#[kompozable]`, `kompoz!`, `kompoz_file!`, `app_id!`) from `kompoz` and its prelude.",
    core_version: "The core's version, every crate's of it: `{core}`. The set's, `kompoz`'s: `{set}` — the \
                   release's, its tag `v<version>`; like Compose's BOM it moves with every release, by the largest \
                   step of what the release changed. A library has a version of its own (the table above, its \
                   crates' one), and the core its own, each given anew only by a release that changed it; the tested \
                   set, `crates/core/kompoz/kompoz-set.txt` (published with `kompoz`), has every package's version of \
                   the release.",
    full: "## `full`",
    full_text: "`full` is a group, not a library: it",
    full_but: "but",
    full_extras: "and these extra features",
    libraries: "## The libraries",
    libraries_intro: "In the order of the umbrella's table (`crates/core/kompoz/libraries.txt`), each under its \
                      feature (in KompozR's repository under `crates/libs/`).",
    under: "## The crates under them",
    under_intro: "KompozR's crates the core and the libraries build on, which an app doesn't name itself:",
    turns_on: "Turns on",
    extras: "Its extra features",
    guide: "Guide",
    follows: "Counterpart",
    own: "none, KompozR's own",
    prelude: "In `kompoz::prelude`",
    prelude_own: "its prelude",
    prelude_root: "every name of its root",
    prelude_names: "these names",
    prelude_none: "none of its names (named by their paths)",
    prelude_module: "the umbrella's",
    umbrella_modules: "Modules of the umbrella",
    submodules: "Public submodules",
    kotlin_in_package: "in Kotlin its names are the package's",
    only_where: "only where",
    also: "also",
    android: "Android",
    gradle_module: "Gradle module",
    namespace: "namespace",
    min_sdk: "lowest SDK",
    compile_sdk: "compiled against SDK",
    permissions: "permissions",
    maven: "Maven artifacts",
    web: "Web",
    web_module: "its JavaScript module",
    web_files: "served beside it",
    system: "System libraries",
    required: "required",
    optional: "optional",
    no_umbrella_path: "no module of the umbrella",
};

const TR: Words = Words {
    lang: "tr",
    title: "# KompozR'ın çekirdeği ve kütüphaneleri",
    intro: "Şemsiye paket `kompoz`, tek başına KompozR'ın çekirdeğidir; KompozR'ın her kütüphanesi onun bir \
            özelliğidir ve uygulama onu bildirim dosyasında (`kompoz = { …, features = [\"material3\", \
            \"navigation\"] }`) ya da `kompoz add material3 navigation` ile açar. Uygulamanın açmadığı hiçbir şey \
            derlenmez, bağlanmaz, paketlenmez. Aşağıda her kütüphanenin özelliği, paketleri, adlarının Rust'ta \
            (şemsiyenin içinden: `kompoz::material3`) ve Kotlin'de (paketi: `dev.kompozr.material3`) nerede olduğu, \
            Compose'da ya da AndroidX'te karşılığı, başka neyi açtığı, `use kompoz::prelude::*` satırının adlarını \
            getirip getirmediği, herkese açık alt modülleri, Android modülü ve izinleri, yüklediği sistem \
            kütüphaneleri ve rehberde onu anlatan bölüm yazılıdır. Bir kütüphanenin, bir alt modülün ya da tek bir \
            ögenin adlarını bir dosyaya almak: rehberin [Adları almak](guide/tr/01-getting-started.md#adları-almak) \
            kısmı. Her paketin bütün oluşturulabilir işlevleri, değiştiricileri ve durum işlevleri: [bileşenler \
            listesi](components.tr.md).\n\nBu dosyayı `cargo xtask catalog`, paketlerin bildirim dosyalarından, \
            şemsiyenin kütüphane tablosundan ve ön yüklemesinden (`prelude`), paketlerin kaynaklarından ve API \
            dizininden yazar (sürekli tümleştirme denetler), yani paketlerde ne varsa odur; bir paketin kaydetmediği \
            bilgi burada yoktur. Paketlerin açıklamaları ve sistem kütüphanelerinin notları, bildirim dosyalarında yazıldığı \
            gibi, İngilizcedir. English: [catalog.md](catalog.md).",
    index: "## Kütüphanelere toplu bakış",
    index_head: "| Özellik | Sürüm | Paketler | Rust | Kotlin | Açtıkları |\n|---|---|---|---|---|---|",
    core: "## Çekirdek",
    core_intro: "Hiçbir özelliği açılmamış `kompoz`: her zaman var olan bu paketler (KompozR'ın deposunda \
                 `crates/core/` altında). Makroların paketlerinin şemsiyede modülü yoktur: uygulama onların \
                 niteliklerini ve makrolarını (`#[kompozable]`, `kompoz!`, `kompoz_file!`, `app_id!`) `kompoz`'dan ve \
                 onun ön yüklemesinden kullanır.",
    core_version: "Çekirdeğin sürümü, her paketininki: `{core}`. Takımın, `kompoz`'un sürümü: `{set}` — yayının \
                   sürümü, etiketi `v<sürüm>`; Compose'un BOM'u gibi her yayında, yayının değiştirdiklerinin en büyük \
                   adımıyla ilerler. Kütüphanenin kendi sürümü vardır (yukarıdaki tablo, paketlerinin tek sürümü), \
                   çekirdeğin de kendi sürümü; her biri yalnızca onu değiştiren bir yayında yenilenir; denenmiş takım, \
                   `crates/core/kompoz/kompoz-set.txt` (`kompoz`'la yayımlanır), yayının her paketinin sürümünü taşır.",
    full: "## `full`",
    full_text: "`full` bir kütüphane değil, bir topluluktur:",
    full_but: "dışındaki",
    full_extras: "ve şu ek özellikleri",
    libraries: "## Kütüphaneler",
    libraries_intro: "Şemsiyenin tablosundaki sırayla (`crates/core/kompoz/libraries.txt`), her biri kendi \
                      özelliğinin başlığı altında (KompozR'ın deposunda `crates/libs/` altında).",
    under: "## Bunların altındaki paketler",
    under_intro: "Çekirdeğin ve kütüphanelerin üstüne kurulduğu, uygulamanın kendisinin adını anmadığı KompozR \
                  paketleri:",
    turns_on: "Açtıkları",
    extras: "Ek özellikleri",
    guide: "Rehber",
    follows: "Karşılığı",
    own: "yok, KompozR'ın kendi",
    prelude: "`kompoz::prelude` içinde",
    prelude_own: "kendi ön yüklemesi",
    prelude_root: "kökündeki bütün adlar",
    prelude_names: "şu adlar",
    prelude_none: "adlarından hiçbiri (yollarıyla anılır)",
    prelude_module: "şemsiyenin",
    umbrella_modules: "Şemsiyedeki modülleri",
    submodules: "Herkese açık alt modülleri",
    kotlin_in_package: "Kotlin'de adları paketin adlarıdır",
    only_where: "yalnızca şu koşulda:",
    also: "ayrıca",
    android: "Android",
    gradle_module: "Gradle modülü",
    namespace: "ad alanı",
    min_sdk: "en düşük SDK",
    compile_sdk: "derlendiği SDK",
    permissions: "izinleri",
    maven: "Maven paketleri",
    web: "Web",
    web_module: "JavaScript modülü",
    web_files: "yanında sunulanlar",
    system: "Sistem kütüphaneleri",
    required: "gerekli",
    optional: "isteğe bağlı",
    no_umbrella_path: "şemsiyede modülü yok",
};

/// A crate as Cargo's metadata has it.
#[derive(Debug, Default, Clone)]
struct Package {
    /// Its name as Rust writes it (`kompoz_material3`).
    krate: String,
    version: String,
    description: String,
    dir: PathBuf,
    /// `[package.metadata.kompoz]`'s `part`: "core", "library", "tool"; empty for none.
    part: String,
    android: Option<Android>,
    web: Option<(String, Vec<String>)>,
    system: Vec<System>,
}

#[derive(Debug, Default, Clone, PartialEq)]
struct Android {
    /// The module's directory beside the manifest.
    module: String,
    namespace: String,
    min_sdk: String,
    compile_sdk: String,
    maven: Vec<String>,
    permissions: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq)]
struct System {
    name: String,
    version: String,
    platforms: Vec<String>,
    required: Option<bool>,
    note: String,
}

/// What the umbrella's prelude takes of a crate.
#[derive(Debug, Default, Clone, PartialEq)]
struct PreludeUse {
    own_prelude: bool,
    root: bool,
    names: BTreeSet<String>,
}

/// What the umbrella's `src/lib.rs` says.
#[derive(Debug, Default)]
struct Umbrella {
    /// Each crate's paths through the umbrella (`kompoz::material3`; `kompoz::ui` for the module re-exporting all of
    /// kompoz-ui), in the order written.
    paths: BTreeMap<String, Vec<String>>,
    /// The umbrella's own top-level modules under a feature (`kompoz::Icons`): feature → modules.
    modules: BTreeMap<String, Vec<String>>,
    /// What its prelude takes of each crate.
    prelude: BTreeMap<String, PreludeUse>,
    /// The umbrella's own names its prelude has under a feature (`Icons`): feature → names.
    prelude_own: BTreeMap<String, BTreeSet<String>>,
}

/// A crate's public submodule.
#[derive(Debug, Clone, PartialEq)]
struct Submodule {
    name: String,
    /// Its `#[cfg(…)]` conditions, as written (`target_os = "linux"`).
    cfg: Vec<String>,
}

/// What a crate's Kotlin index says: whether it has a package, and the modules a Kotlin import may name.
#[derive(Debug, Default)]
struct KotlinIndex {
    has_package: bool,
    modules: BTreeSet<String>,
}

/// Everything the catalog is made of.
struct Data {
    table: Table,
    packages: BTreeMap<String, Package>,
    features: BTreeMap<String, Vec<String>>,
    umbrella: Umbrella,
    submodules: BTreeMap<String, Vec<Submodule>>,
    kotlin: BTreeMap<String, KotlinIndex>,
    /// The guide's pages: (language, file) → (its title, its headings).
    pages: BTreeMap<(String, String), (String, Vec<String>)>,
}

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let data = read(root)?;
    let mut stale = Vec::new();
    for (path, words) in [(OUT_EN, &EN), (OUT_TR, &TR)] {
        let text = render(&data, words)?;
        let file = root.join(path);
        let old = fs::read_to_string(&file).unwrap_or_default();
        if old != text {
            if check {
                stale.push(path);
            } else {
                fs::write(&file, &text).map_err(|e| format!("{path}: {e}"))?;
                println!("catalog: {path} written");
            }
        }
    }
    if check && !stale.is_empty() {
        return Err(format!(
            "catalog: {} differ(s) from what the crates record (run `cargo xtask catalog`)",
            stale.join(", ")
        ));
    }
    if check {
        println!("catalog: the catalog is what the crates record");
    }
    Ok(())
}

fn read(root: &Path) -> Result<Data, String> {
    let table = libraries::table(root)?;
    let (packages, features) = metadata(root)?;
    let lib = fs::read_to_string(root.join(UMBRELLA_LIB)).map_err(|e| format!("{UMBRELLA_LIB}: {e}"))?;
    let picks = fs::read_to_string(root.join(PRELUDE_PICKS)).map_err(|e| format!("{PRELUDE_PICKS}: {e}"))?;
    let umbrella = parse_umbrella(&lib, &picks);
    let mut submodules = BTreeMap::new();
    let mut kotlin = BTreeMap::new();
    for p in packages.values() {
        let lib_rs = p.dir.join("src/lib.rs");
        if let Ok(text) = fs::read_to_string(&lib_rs) {
            submodules.insert(p.krate.clone(), parse_submodules(&text));
        }
        if let Ok(text) = fs::read_to_string(p.dir.join("kompoz-index/kotlin.txt")) {
            let index = parse_kotlin_index(&text).map_err(|e| format!("{}'s Kotlin index: {e}", p.krate))?;
            kotlin.insert(p.krate.clone(), index);
        }
    }
    let mut pages = BTreeMap::new();
    for lang in ["en", "tr"] {
        for (_, file, _, _) in CHAPTERS {
            let key = (lang.to_string(), file.to_string());
            if pages.contains_key(&key) {
                continue;
            }
            let path = format!("docs/guide/{lang}/{file}");
            let text = fs::read_to_string(root.join(&path)).map_err(|e| format!("catalog: {path}: {e}"))?;
            pages.insert(key, parse_page(&text));
        }
    }
    Ok(Data { table, packages, features, umbrella, submodules, kotlin, pages })
}

/// The workspace's crates (by Rust's name) and the umbrella's features, from `cargo metadata`.
fn metadata(root: &Path) -> Result<(BTreeMap<String, Package>, BTreeMap<String, Vec<String>>), String> {
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps", "--offline"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let meta = json::parse(&String::from_utf8_lossy(&out.stdout))?;
    let mut packages = BTreeMap::new();
    let mut features = BTreeMap::new();
    for p in meta.get("packages").as_array() {
        let name = p.get("name").as_str().unwrap_or_default();
        let dir = PathBuf::from(p.get("manifest_path").as_str().unwrap_or_default());
        let dir = dir.parent().map(Path::to_path_buf).unwrap_or_default();
        // (not the tests' stand-ins for other people's packages: the catalog is of KompozR's own)
        if dir.starts_with(root.join(crate::kotlin_index::THIRD_PARTY)) {
            continue;
        }
        let kompoz = p.get("metadata").get("kompoz");
        let text = |v: &Json| v.as_str().unwrap_or_default().to_string();
        let texts = |v: &Json| v.strings();
        let number = |v: &Json| match v {
            Json::Number(n) => n.clone(),
            Json::String(s) => s.clone(),
            _ => String::new(),
        };
        let table = |v: &'_ Json| matches!(v, Json::Object(_));
        let android = Some(kompoz.get("android")).filter(|a| table(a)).map(|a| {
            let module = text(a.get("module"));
            let manifest = dir.join(&module).join("src/main/AndroidManifest.xml");
            Android {
                permissions: fs::read_to_string(manifest).map(|m| permissions(&m)).unwrap_or_default(),
                module,
                namespace: text(a.get("namespace")),
                min_sdk: number(a.get("min-sdk")),
                compile_sdk: number(a.get("compile-sdk")),
                maven: texts(a.get("maven")),
            }
        });
        let web = Some(kompoz.get("web")).filter(|w| table(w)).map(|w| (text(w.get("module")), texts(w.get("files"))));
        let system = kompoz
            .get("system")
            .as_array()
            .iter()
            .map(|s| System {
                name: text(s.get("name")),
                version: text(s.get("version")),
                platforms: texts(s.get("platforms")),
                required: s.get("required").as_bool(),
                note: text(s.get("note")),
            })
            .collect();
        let krate = name.replace('-', "_");
        if name == UMBRELLA {
            for (f, implied) in p.get("features").members() {
                features.insert(f.clone(), texts(implied));
            }
        }
        packages.insert(
            krate.clone(),
            Package {
                krate,
                version: text(p.get("version")),
                description: text(p.get("description")),
                dir,
                part: text(kompoz.get("part")),
                android,
                web,
                system,
            },
        );
    }
    if features.is_empty() {
        return Err(format!("catalog: cargo metadata has no package `{UMBRELLA}` with features"));
    }
    Ok((packages, features))
}

/// The permissions an Android manifest declares (`<uses-permission android:name="android.permission.CAMERA" />`).
fn permissions(manifest: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in manifest.split("<uses-permission").skip(1) {
        let tag = part.split('>').next().unwrap_or_default();
        if let Some(rest) = tag.split("android:name=\"").nth(1)
            && let Some(name) = rest.split('"').next()
        {
            out.push(name.to_string());
        }
    }
    out
}

/// A line without its `//` comment (none inside strings in the files read here).
fn code(line: &str) -> &str {
    match line.find("//") {
        Some(i) => &line[..i],
        None => line,
    }
}

/// The feature a `#[cfg(feature = "…")]` line names.
fn cfg_feature(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("#[cfg(feature = \"")?;
    rest.split('"').next().map(String::from)
}

/// What the umbrella's `src/lib.rs` (with its prelude's picks, which it includes) says of each crate.
fn parse_umbrella(lib: &str, picks: &str) -> Umbrella {
    let mut u = Umbrella::default();
    // (the open braces: a module's name, or none for any other block)
    let mut stack: Vec<Option<String>> = Vec::new();
    let mut pending_feature: Option<String> = None;
    let mut pending_hidden = false;
    let mut statement = String::new();
    let picks_lines: Vec<&str> = picks.lines().collect();
    let mut lines: Vec<&str> = Vec::new();
    for line in lib.lines() {
        if line.trim() == "include!(\"prelude_picks.rs\");" {
            lines.extend(&picks_lines);
        } else {
            lines.push(line);
        }
    }
    for line in lines {
        let t = code(line).trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with("#[") {
            // ((stage 20 K1) a hidden re-export — what the Kotlin syntax's output names, `__KotlinSerializable` —
            // is no path of a library's)
            if t == "#[doc(hidden)]" {
                pending_hidden = true;
            }
            if let Some(f) = cfg_feature(t) {
                pending_feature = Some(f);
            } else if t.starts_with("#[cfg(") {
                // (`#[cfg(not(feature = …))]`: a placeholder's, not a library's)
                pending_feature = Some(String::from("!"));
            }
            continue;
        }
        let modules: Vec<&str> = stack.iter().flatten().map(String::as_str).collect();
        if !statement.is_empty() || t.starts_with("pub use ") {
            statement.push_str(t);
            statement.push(' ');
            if t.ends_with(';') {
                let s = std::mem::take(&mut statement);
                let feature = pending_feature.take();
                let hidden = std::mem::take(&mut pending_hidden);
                if feature.as_deref() != Some("!") && !hidden {
                    umbrella_use(&mut u, &modules, s.trim().trim_end_matches(';').trim(), feature);
                }
            }
            continue;
        }
        // (a statement over several lines is gathered above; a block's braces are counted below)
        let feature = pending_feature.take();
        pending_hidden = false;
        if let Some(rest) = t.strip_prefix("pub mod ")
            && let Some(name) = rest.strip_suffix('{').map(str::trim)
        {
            if modules.is_empty()
                && let Some(f) = feature
            {
                u.modules.entry(f).or_default().push(format!("kompoz::{name}"));
            }
            stack.push(Some(name.to_string()));
            continue;
        }
        for c in t.chars() {
            match c {
                '{' => stack.push(None),
                '}' => {
                    stack.pop();
                }
                _ => {}
            }
        }
    }
    // (a crate's own path first — `kompoz::camera` —, then the older ones in modules — `kompoz::ui::camera`)
    for paths in u.paths.values_mut() {
        paths.sort_by_key(|p| p.matches("::").count());
    }
    u
}

/// One `pub use …` of the umbrella, in the modules `modules` (`["prelude"]`, `["ui"]`, none), under `feature`.
fn umbrella_use(u: &mut Umbrella, modules: &[&str], s: &str, feature: Option<String>) {
    let path = s.trim_start_matches("pub use ").trim();
    let target = path.split(" as ").next().unwrap_or(path).trim();
    let (head, rest) = target.split_once("::").unwrap_or((target, ""));
    if modules == ["prelude"] {
        if head == "crate" {
            if let Some(f) = feature {
                u.prelude_own.entry(f).or_default().insert(rest.to_string());
            }
            return;
        }
        if !head.starts_with("kompoz_") {
            return;
        }
        let entry = u.prelude.entry(head.to_string()).or_default();
        match rest {
            "*" => entry.root = true,
            "prelude::*" => entry.own_prelude = true,
            _ => {
                // (`{A, B}`, `draw::{A, B}`, `draw::A`)
                let names = rest.split_once('{').map_or(rest, |(_, n)| n);
                let names = names.trim().trim_end_matches('}');
                for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                    let name = name.rsplit("::").next().unwrap_or(name);
                    if name != "*" {
                        entry.names.insert(name.to_string());
                    }
                }
            }
        }
        return;
    }
    if !head.starts_with("kompoz_") || modules.first() == Some(&"Icons") {
        return;
    }
    let prefix = if modules.is_empty() { String::from("kompoz") } else { format!("kompoz::{}", modules.join("::")) };
    if let Some(alias) = path.split_once(" as ").map(|(_, a)| a.trim()) {
        u.paths.entry(head.to_string()).or_default().push(format!("{prefix}::{alias}"));
    } else if rest == "*" && !modules.is_empty() {
        u.paths.entry(head.to_string()).or_default().push(prefix);
    }
}

/// A crate's public submodules: its `src/lib.rs`'s top-level `pub mod`s, but `prelude` (said apart), the hidden
/// ones and those only tests have.
fn parse_submodules(lib: &str) -> Vec<Submodule> {
    let mut out = Vec::new();
    let mut attrs: Vec<String> = Vec::new();
    for line in lib.lines() {
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        let t = code(line).trim();
        if line.trim_start().starts_with("//") {
            continue;
        }
        if t.starts_with("#[") {
            attrs.push(t.to_string());
            continue;
        }
        if t.is_empty() {
            continue;
        }
        let taken = std::mem::take(&mut attrs);
        let Some(rest) = t.strip_prefix("pub mod ") else { continue };
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let hidden = taken.iter().any(|a| a.contains("doc(hidden)"));
        let test = taken.iter().any(|a| a == "#[cfg(test)]");
        if hidden || test || name.starts_with("__") || name == "prelude" || name.is_empty() {
            continue;
        }
        let cfg = taken
            .iter()
            .filter_map(|a| a.strip_prefix("#[cfg(").and_then(|r| r.strip_suffix(")]")))
            .map(String::from)
            .collect();
        out.push(Submodule { name, cfg });
    }
    out
}

/// What a crate's Kotlin index fragment says of its package and the modules an import may name: the rule
/// kompoz-kotlin's imports follow, shared (kompoz-api-index's `fragment::Record::importable_module`: a module an
/// `outside` or `module` record names, or one a free item reached by a public path is in), the fragment read by its
/// one parser.
fn parse_kotlin_index(text: &str) -> Result<KotlinIndex, String> {
    use kompoz_api_index::fragment::{Mode, Reader, Record};
    let mut k = KotlinIndex::default();
    for record in Reader::open(text, Mode::Strict)? {
        let (_, record) = record?;
        if matches!(record, Record::Package(_)) {
            k.has_package = true;
        }
        if let Some(m) = record.importable_module() {
            k.modules.insert(m.to_string());
        }
    }
    Ok(k)
}

/// A guide page's title (its `# ` line) and its section headings (`## `, `### `).
fn parse_page(text: &str) -> (String, Vec<String>) {
    let mut title = String::new();
    let mut headings = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(t) = line.strip_prefix("# ") {
            if title.is_empty() {
                title = t.trim().to_string();
            }
        } else if let Some(h) = line.strip_prefix("### ").or_else(|| line.strip_prefix("## ")) {
            headings.push(h.trim().to_string());
        }
    }
    (title, headings)
}

/// A heading's anchor as GitHub makes it: lower case, what is neither a letter, a digit, a space, `-` nor `_`
/// dropped, spaces made `-`.
fn anchor(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Kotlin's package of a crate (kompoz-kotlin's `names::package_of`).
fn kotlin_package(krate: &str) -> String {
    let rest = krate.strip_prefix("kompoz_").unwrap_or(krate);
    format!("{KOTLIN_ROOT}.{}", rest.replace('_', "."))
}

fn dashed(krate: &str) -> String {
    krate.replace('_', "-")
}

fn platform_name(p: &str) -> &str {
    match p {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        "android" => "Android",
        "web" => "web",
        other => other,
    }
}

fn ticked<S: AsRef<str>>(items: impl IntoIterator<Item = S>) -> String {
    items.into_iter().map(|s| format!("`{}`", s.as_ref())).collect::<Vec<_>>().join(", ")
}

/// The features a feature turns on (not its dependencies': `dep:…`, `crate/feature`).
fn turned_on(implied: &[String]) -> Vec<&str> {
    implied.iter().filter(|i| !i.contains(':') && !i.contains('/')).map(String::as_str).collect()
}

/// The umbrella's features that aren't libraries, each with the library it adds to (`icons-outlined` → `icons`,
/// `media-codecs-av1` → `media`, `media-codecs` → `media`), in name order; `full` and `default` apart.
fn extras(data: &Data) -> Result<BTreeMap<String, String>, String> {
    let libraries: BTreeSet<&str> = data.table.libraries.iter().filter_map(|l| l.feature.as_deref()).collect();
    for f in &libraries {
        if !data.features.contains_key(*f) {
            return Err(format!("catalog: {}'s feature `{f}` isn't a feature of `{UMBRELLA}`", libraries::TABLE));
        }
    }
    let mut out = BTreeMap::new();
    let others: Vec<&String> =
        data.features.keys().filter(|f| !libraries.contains(f.as_str()) && *f != "full" && *f != "default").collect();
    // (an extra feature building on another extra one takes its library: a few rounds settle it)
    for _ in 0..4 {
        for f in &others {
            if out.contains_key(*f) {
                continue;
            }
            let on = turned_on(&data.features[*f]);
            let library = on
                .iter()
                .find(|o| libraries.contains(*o))
                .map(|o| o.to_string())
                .or_else(|| on.iter().find_map(|o| out.get(*o).cloned()));
            if let Some(l) = library {
                out.insert(f.to_string(), l);
            }
        }
    }
    for f in others {
        if !out.contains_key(f) {
            return Err(format!(
                "catalog: `{UMBRELLA}`'s feature `{f}` is neither a library ({}) nor turns one on",
                libraries::TABLE
            ));
        }
    }
    Ok(out)
}

fn render(data: &Data, w: &Words) -> Result<String, String> {
    let extras = extras(data)?;
    for (feature, _, _, _) in CHAPTERS {
        if !data.table.libraries.iter().any(|l| l.feature.as_deref() == Some(*feature)) {
            return Err(format!("catalog: CHAPTERS names `{feature}`, which isn't a library's feature"));
        }
    }
    let mut out = String::new();
    let o = &mut out;
    let _ = writeln!(o, "{}\n", w.title);
    let _ = writeln!(
        o,
        "<!-- Written by `cargo xtask catalog` from the crates' manifests and sources: don't edit by hand. -->\n"
    );
    let _ = writeln!(o, "{}\n", w.intro);

    // (the index)
    let _ = writeln!(o, "{}\n", w.index);
    let _ = writeln!(o, "{}", w.index_head);
    for l in data.table.libraries.iter() {
        let Some(feature) = &l.feature else { continue };
        let rust: Vec<String> = l.crates.iter().filter_map(|k| first_path(data, k)).collect();
        let kotlin: Vec<String> = l.crates.iter().filter(|k| has_package(data, k)).map(|k| kotlin_package(k)).collect();
        let on = turned_on(&data.features[feature]);
        // (a library's crates have one version: `cargo xtask versions --check`)
        let version = l.crates.iter().find_map(|k| data.packages.get(k)).map_or("", |p| p.version.as_str());
        let _ = writeln!(
            o,
            "| [`{feature}`](#{}) | {version} | {} | {} | {} | {} |",
            anchor(&format!("`{feature}`")),
            ticked(l.crates.iter().map(|k| dashed(k))),
            ticked(&rust),
            ticked(&kotlin),
            ticked(&on)
        );
    }
    let _ = writeln!(o);

    // (the core)
    let _ = writeln!(o, "{}\n", w.core);
    let _ = writeln!(o, "{}\n", w.core_intro);
    let core = data.table.libraries.iter().find(|l| l.feature.is_none()).ok_or("catalog: the table has no core")?;
    let version = |k: &str| data.packages.get(k).map_or("", |p| p.version.as_str());
    let line = w.core_version.replace("{core}", version("kompoz_runtime")).replace("{set}", version(UMBRELLA));
    let _ = writeln!(o, "{line}\n");
    for k in &core.crates {
        render_crate(o, data, w, k, None)?;
    }

    // (`full`)
    let _ = writeln!(o, "{}\n", w.full);
    let full = data.features.get("full").map(Vec::as_slice).unwrap_or_default();
    let full_on: BTreeSet<&str> = turned_on(full).into_iter().collect();
    let left: Vec<&str> =
        data.table.libraries.iter().filter_map(|l| l.feature.as_deref()).filter(|f| !full_on.contains(f)).collect();
    let full_extras: Vec<&str> = full_on.iter().copied().filter(|f| extras.contains_key(*f)).collect();
    let _ = writeln!(o, "{}.\n", full_line(w, &left, &full_extras));

    // (the libraries)
    let _ = writeln!(o, "{}\n", w.libraries);
    let _ = writeln!(o, "{}\n", w.libraries_intro);
    for l in data.table.libraries.iter() {
        let Some(feature) = &l.feature else { continue };
        let _ = writeln!(o, "### `{feature}`\n");
        let on = turned_on(&data.features[feature]);
        if !on.is_empty() {
            let _ = writeln!(o, "- **{}:** {}", w.turns_on, ticked(&on));
        }
        let mine: Vec<(&String, &String)> = extras.iter().filter(|(_, lib)| *lib == feature).collect();
        if !mine.is_empty() {
            let _ = writeln!(o, "- **{}:**", w.extras);
            for (extra, _) in mine {
                let _ = writeln!(o, "  - `{extra}`: {}", extra_text(&data.features[extra], w));
            }
        }
        let chapters: Vec<String> = CHAPTERS
            .iter()
            .filter(|(f, _, _, _)| f == feature)
            .map(|(_, file, en, tr)| chapter_link(data, w, file, if w.lang == "tr" { tr } else { en }))
            .collect::<Result<_, _>>()?;
        if !chapters.is_empty() {
            let _ = writeln!(o, "- **{}:** {}", w.guide, chapters.join(", "));
        }
        if let Some(modules) = data.umbrella.modules.get(feature) {
            let _ = writeln!(o, "- **{}:** {}", w.umbrella_modules, ticked(modules));
        }
        if let Some(names) = data.umbrella.prelude_own.get(feature) {
            let _ = writeln!(o, "- **{}:** {} {}", w.prelude, w.prelude_module, ticked(names));
        }
        if !o.ends_with("\n\n") {
            let _ = writeln!(o);
        }
        for k in &l.crates {
            render_crate(o, data, w, k, Some(feature))?;
        }
    }

    // (the crates under them)
    let listed: BTreeSet<&str> =
        data.table.libraries.iter().flat_map(|l| l.crates.iter().map(String::as_str)).collect();
    let under: Vec<&Package> = data
        .packages
        .values()
        .filter(|p| {
            (p.part == "core" || p.part == "library") && p.krate != UMBRELLA && !listed.contains(p.krate.as_str())
        })
        .collect();
    if !under.is_empty() {
        let _ = writeln!(o, "{}\n", w.under);
        let _ = writeln!(o, "{}\n", w.under_intro);
        for p in under {
            let _ = writeln!(o, "- `{}`: {}", dashed(&p.krate), p.description);
        }
        let _ = writeln!(o);
    }
    Ok(out.trim_end().to_string() + "\n")
}

/// What `full` turns on: every library but those `left` out, and the extra features `extras`.
fn full_line(w: &Words, left: &[&str], extras: &[&str]) -> String {
    let mut line = String::from(w.full_text);
    if w.lang == "tr" {
        if !left.is_empty() {
            let _ = write!(line, " {} {}", ticked(left), w.full_but);
        }
        line.push_str(" bütün kütüphaneleri");
        if extras.is_empty() {
            line.push_str(" açar");
        } else {
            let _ = write!(line, " {} açar: {}", w.full_extras, ticked(extras));
        }
    } else {
        line.push_str(" turns on every library");
        if !left.is_empty() {
            let _ = write!(line, " {} {}", w.full_but, ticked(left));
        }
        if !extras.is_empty() {
            let _ = write!(line, ", {}: {}", w.full_extras, ticked(extras));
        }
    }
    line
}

/// What an extra feature does: the crates it adds, its dependencies' features it turns on, the features it turns on.
fn extra_text(implied: &[String], w: &Words) -> String {
    let tr = w.lang == "tr";
    let mut parts = Vec::new();
    let added: Vec<String> = implied.iter().filter_map(|i| i.strip_prefix("dep:")).map(String::from).collect();
    if !added.is_empty() {
        parts.push(if tr {
            format!("{} {}", ticked(&added), if added.len() > 1 { "paketlerini ekler" } else { "paketini ekler" })
        } else {
            format!("adds {}", ticked(&added))
        });
    }
    let mut by_crate: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for i in implied.iter().filter(|i| !i.starts_with("dep:")) {
        if let Some((k, f)) = i.split_once('/') {
            by_crate.entry(k).or_default().push(f);
        }
    }
    for (k, fs) in by_crate {
        parts.push(if tr {
            let what = if fs.len() > 1 { "özelliklerini" } else { "özelliğini" };
            format!("`{k}` paketinin {} {what} açar", ticked(&fs))
        } else {
            format!("turns on `{k}`'s {} {}", if fs.len() > 1 { "features" } else { "feature" }, ticked(&fs))
        });
    }
    let on = turned_on(implied);
    if !on.is_empty() {
        parts.push(if tr {
            format!("{} {} açar", ticked(&on), if on.len() > 1 { "özelliklerini" } else { "özelliğini" })
        } else {
            format!("turns on {}", ticked(&on))
        });
    }
    parts.join("; ")
}

fn chapter_link(data: &Data, w: &Words, file: &str, heading: &str) -> Result<String, String> {
    let (title, headings) = data
        .pages
        .get(&(w.lang.to_string(), file.to_string()))
        .ok_or_else(|| format!("catalog: docs/guide/{}/{file} not read", w.lang))?;
    if heading.is_empty() {
        return Ok(format!("[{title}](guide/{}/{file})", w.lang));
    }
    if !headings.iter().any(|h| h == heading) {
        return Err(format!(
            "catalog: docs/guide/{}/{file} has no section \"{heading}\" (CHAPTERS in xtask/src/catalog.rs)",
            w.lang
        ));
    }
    Ok(format!("[{title}: {heading}](guide/{}/{file}#{})", w.lang, anchor(heading)))
}

fn first_path(data: &Data, krate: &str) -> Option<String> {
    data.umbrella.paths.get(krate).and_then(|p| p.first()).cloned()
}

fn has_package(data: &Data, krate: &str) -> bool {
    data.kotlin.get(krate).is_some_and(|k| k.has_package)
}

fn render_crate(o: &mut String, data: &Data, w: &Words, krate: &str, feature: Option<&str>) -> Result<(), String> {
    let p = data.packages.get(krate).ok_or_else(|| format!("catalog: {krate} isn't a package of the workspace"))?;
    let heading = if feature.is_some() { "####" } else { "###" };
    let _ = writeln!(o, "{heading} {}\n", dashed(krate));
    if !p.description.is_empty() {
        let _ = writeln!(o, "*{}*\n", p.description.replace('*', "\\*"));
    }
    let paths = data.umbrella.paths.get(krate).cloned().unwrap_or_default();
    let mut where_ = Vec::new();
    match paths.split_first() {
        Some((first, rest)) => {
            let mut s = format!("Rust `{first}`");
            if !rest.is_empty() {
                let _ = write!(s, " ({} {})", w.also, ticked(rest));
            }
            where_.push(s);
        }
        None => where_.push(format!("Rust `{krate}` ({})", w.no_umbrella_path)),
    }
    if has_package(data, krate) {
        where_.push(format!("Kotlin `{}`", kotlin_package(krate)));
    }
    let _ = writeln!(o, "- {}", where_.join(" · "));
    match components_list::follows(krate) {
        Some("") => {
            let _ = writeln!(o, "- **{}:** {}", w.follows, w.own);
        }
        Some(follows) => {
            let _ = writeln!(o, "- **{}:** {follows}", w.follows);
        }
        None => {}
    }
    let prelude = match data.umbrella.prelude.get(krate) {
        Some(u) if u.own_prelude => format!("{}, `{krate}::prelude`", w.prelude_own),
        Some(u) if u.root => w.prelude_root.to_string(),
        Some(u) if !u.names.is_empty() => format!("{}: {}", w.prelude_names, ticked(&u.names)),
        _ => w.prelude_none.to_string(),
    };
    let _ = writeln!(o, "- **{}:** {prelude}", w.prelude);
    let subs = data.submodules.get(krate).cloned().unwrap_or_default();
    if !subs.is_empty() {
        let base = paths.first().cloned().unwrap_or_else(|| krate.to_string());
        let kotlin = data.kotlin.get(krate);
        let items: Vec<String> = subs
            .iter()
            .map(|s| {
                let mut forms = vec![format!("`{base}::{}`", s.name)];
                match kotlin {
                    Some(k) if k.has_package && k.modules.contains(&s.name) => {
                        forms.push(format!("`{}.{}`", kotlin_package(krate), s.name))
                    }
                    Some(k) if k.has_package => forms.push(w.kotlin_in_package.to_string()),
                    _ => {}
                }
                let cfg = if s.cfg.is_empty() {
                    String::new()
                } else {
                    format!("; {} `{}`", w.only_where, s.cfg.join("`, `"))
                };
                format!("`{}` ({}{cfg})", s.name, forms.join(", "))
            })
            .collect();
        let _ = writeln!(o, "- **{}:** {}", w.submodules, items.join("; "));
    }
    if let Some(a) = &p.android {
        // (the module's Gradle path as an app's settings.gradle.kts includes it: kompoz-platform's `:kompoz`, every
        // other under its crate's name)
        let gradle = if krate == "kompoz_platform" { String::from("kompoz") } else { dashed(krate) };
        let mut parts = vec![format!(
            "{} `:{gradle}` (`{}/`)",
            w.gradle_module,
            if a.module.is_empty() { "android" } else { &a.module }
        )];
        if !a.namespace.is_empty() {
            parts.push(format!("{} `{}`", w.namespace, a.namespace));
        }
        if !a.min_sdk.is_empty() {
            parts.push(format!("{} {}", w.min_sdk, a.min_sdk));
        }
        if !a.compile_sdk.is_empty() {
            parts.push(format!("{} {}", w.compile_sdk, a.compile_sdk));
        }
        if !a.permissions.is_empty() {
            let short: Vec<&str> =
                a.permissions.iter().map(|p| p.strip_prefix("android.permission.").unwrap_or(p)).collect();
            parts.push(format!("{} {}", w.permissions, ticked(short)));
        }
        if !a.maven.is_empty() {
            parts.push(format!("{} {}", w.maven, ticked(&a.maven)));
        }
        let _ = writeln!(o, "- **{}:** {}", w.android, parts.join("; "));
    }
    if let Some((module, files)) = &p.web
        && !module.is_empty()
    {
        let mut s = format!("{} `{module}`", w.web_module);
        if !files.is_empty() {
            let _ = write!(s, "; {} {}", w.web_files, ticked(files));
        }
        let _ = writeln!(o, "- **{}:** {s}", w.web);
    }
    if !p.system.is_empty() {
        let _ = writeln!(o, "- **{}:**", w.system);
        for s in &p.system {
            let mut line = s.name.clone();
            if !s.version.is_empty() {
                let _ = write!(line, " `{}`", s.version);
            }
            let mut tags: Vec<String> = Vec::new();
            if !s.platforms.is_empty() {
                tags.push(s.platforms.iter().map(|p| platform_name(p)).collect::<Vec<_>>().join(", "));
            }
            if let Some(r) = s.required {
                tags.push(if r { w.required } else { w.optional }.to_string());
            }
            if !tags.is_empty() {
                let _ = write!(line, " ({})", tags.join("; "));
            }
            if !s.note.is_empty() {
                let _ = write!(line, ": {}", s.note);
            }
            let _ = writeln!(o, "  - {line}");
        }
    }
    let _ = writeln!(o);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_umbrella_is_read() {
        let lib = "pub use kompoz_animation as animation;
#[cfg(feature = \"material3\")]
pub use kompoz_material3 as material3;
pub mod ui {
    #[cfg(feature = \"secrets\")]
    pub use kompoz_secrets as secret_store;
    pub use kompoz_ui::*;
    pub mod window {
        pub use kompoz_tray as tray;
    }
}
#[cfg(feature = \"icons\")]
pub mod Icons {
    pub mod Filled {
        pub use kompoz_material_icons_core::Icons::Filled::*;
    }
}
pub mod prelude {
    pub use kompoz_animation::*;
    #[cfg(feature = \"material3\")]
    pub use kompoz_material3::prelude::*;
    #[cfg(feature = \"icons\")]
    pub use crate::Icons;
    pub use kompoz_platform::{
        App, GpuApi,
    };
    include!(\"prelude_picks.rs\");
}
";
        let picks = "#[cfg(feature = \"media\")]\n#[allow(deprecated)]\npub use kompoz_media_effect::Contrast;\n\
                     #[cfg(not(feature = \"media\"))]\n#[allow(deprecated)]\npub use crate::__unavailable::Contrast;\n";
        let u = parse_umbrella(lib, picks);
        assert_eq!(u.paths["kompoz_material3"], vec!["kompoz::material3"]);
        assert_eq!(u.paths["kompoz_secrets"], vec!["kompoz::ui::secret_store"]);
        assert_eq!(u.paths["kompoz_ui"], vec!["kompoz::ui"]);
        assert_eq!(u.paths["kompoz_tray"], vec!["kompoz::ui::window::tray"]);
        assert!(!u.paths.contains_key("kompoz_material_icons_core"));
        assert_eq!(u.modules["icons"], vec!["kompoz::Icons"]);
        assert!(u.prelude["kompoz_animation"].root);
        assert!(u.prelude["kompoz_material3"].own_prelude);
        assert_eq!(u.prelude["kompoz_platform"].names, BTreeSet::from(["App".into(), "GpuApi".into()]));
        assert_eq!(u.prelude["kompoz_media_effect"].names, BTreeSet::from(["Contrast".into()]));
        assert_eq!(u.prelude_own["icons"], BTreeSet::from(["Icons".into()]));
        assert!(!u.prelude_own.contains_key("!"));
    }

    #[test]
    fn submodules_are_the_public_ones() {
        let lib = "mod chip;\npub mod pulltorefresh;\n/// Doc.\n#[doc(hidden)]\npub mod testing {\n}\n\
                   #[cfg(target_os = \"linux\")]\npub mod linux;\n#[cfg(test)]\npub mod tests;\npub mod prelude {\n    \
                   pub mod inner;\n}\npub mod __private;\n";
        assert_eq!(
            parse_submodules(lib),
            vec![
                Submodule { name: "pulltorefresh".into(), cfg: vec![] },
                Submodule { name: "linux".into(), cfg: vec!["target_os = \"linux\"".into()] },
            ]
        );
    }

    #[test]
    fn kotlin_modules_are_those_an_import_may_name() {
        let text = "kompoz-kotlin-index 1.3
crate\tkompoz_material3
item\tPullToRefreshBox\tPullToRefreshBox\tFunction\tpulltorefresh\t\t\tNone\t()\tKOMPOZABLE|REACHABLE
item\tHorizontalMultiBrowseCarousel\tHorizontalMultiBrowseCarousel\tFunction\tcarousel::carousel\t\t\tNone\t()\t
item\tshape\tshape\tMethod\tchip\tChipDefaults\t\tRef\tShape\tREACHABLE
outside\tClipboardManager\tplatform
module\tFocusRequester\tfocus
package\tPullToRefreshBox
";
        let k = parse_kotlin_index(text).unwrap();
        assert!(k.has_package);
        assert!(k.modules.contains("pulltorefresh"));
        assert!(k.modules.contains("platform"));
        assert!(k.modules.contains("focus"));
        assert!(!k.modules.contains("carousel"));
        assert!(!k.modules.contains("chip"));
    }

    #[test]
    fn anchors_are_githubs() {
        assert_eq!(anchor("Bringing names in"), "bringing-names-in");
        assert_eq!(anchor("KompozR's own motion components"), "kompozrs-own-motion-components");
        assert_eq!(anchor("Adları almak"), "adları-almak");
        assert_eq!(anchor("`material3`"), "material3");
        assert_eq!(anchor("Images: decoding, drawing offscreen, saving"), "images-decoding-drawing-offscreen-saving");
    }

    #[test]
    fn packages_and_permissions() {
        assert_eq!(kotlin_package("kompoz_material3_adaptive"), "dev.kompozr.material3.adaptive");
        let m = "<manifest>\n<uses-permission android:name=\"android.permission.CAMERA\" />\n<uses-feature \
                 android:name=\"android.hardware.camera.any\" />\n<uses-permission\n    \
                 android:name=\"android.permission.VIBRATE\" /></manifest>";
        assert_eq!(permissions(m), vec!["android.permission.CAMERA", "android.permission.VIBRATE"]);
    }

    #[test]
    fn an_extra_feature_says_what_it_adds() {
        let implied: Vec<String> =
            ["icons", "dep:kompoz-material-icons-extended", "kompoz-material-icons-extended/outlined"]
                .map(String::from)
                .to_vec();
        assert_eq!(
            extra_text(&implied, &EN),
            "adds `kompoz-material-icons-extended`; turns on `kompoz-material-icons-extended`'s feature `outlined`; \
             turns on `icons`"
        );
        assert_eq!(
            extra_text(&implied, &TR),
            "`kompoz-material-icons-extended` paketini ekler; `kompoz-material-icons-extended` paketinin `outlined` \
             özelliğini açar; `icons` özelliğini açar"
        );
    }
}
