//! (stage 20) What a bare name can mean: every item of KompozR's packages a Kotlin text may mean by `name` written
//! alone, each with its crate, its package, whether the name means it without an import, and whether its library
//! is among the crate's ([`of`]). The one answer to "which `Image`?": the generator's error of a name several items
//! have ([`Candidates::several`], "`MediaInfo` is more than one item's name in KompozR: import the one meant, …")
//! lists them, and the language server's completion and its import quick fixes offer them, the same ones in the same
//! order.
//!
//! Where the candidates come from — the index's records, each what `cargo xtask kotlin-index` wrote from the sources
//! and from the umbrella's table (crates/core/kompoz/libraries.txt: `pick`, `only`, `none`, `by-import`):
//!
//! - a name the table picks ([`PRELUDE_PICKS`](crate::index::PRELUDE_PICKS): `Image`, foundation's): every crate
//!   whose package has it ([`PACKAGES`](crate::index::PACKAGES)), the pick the default — the others by their imports
//!   (`import dev.kompozr.coil.Image`), as Kotlin's explicit import wins;
//! - else a name the prelude doesn't bring into scope ([`OUTSIDE`](crate::index::OUTSIDE): the table's `by-import`
//!   names, `MediaInfo`): each record's item, by its crate's package, or by its module under it where the crate has
//!   more than one (`dev.kompozr.media.engine.streaming.Container`); one alone is the default (Kotlin names it bare,
//!   the generated Rust by its path), several have none: the bare name is the generator's error;
//! - else the crates whose package has it as a name written alone — a free function, a value, a type
//!   ([`bare_item`], [`MODULES`](crate::index::MODULES)) —, one alone the default; where several have it, the one
//!   whose name the prelude brings into scope ([`prelude_holders`]) the default and the others — a library's that
//!   isn't KompozR's own, `com.example.charts.Badge` beside Material 3's `Badge` — by their imports;
//! - a class a crate's package has under a name another's means (the index's `type` records of a whole name,
//!   `dev.kompozr.material3.WindowSizeClass`: the table's `only` names, Vico's `Fill`): by its import, never the
//!   default;
//! - the same name in the packages of the libraries the crate doesn't depend on (the umbrella's catalog; another
//!   library of the build, by its fragment): each saying the library it needs ([`Candidate::absent`]), last.
//!
//! A library that isn't KompozR's own is one of these as KompozR's are: its names are outside the prelude (its
//! fragment's `outside` records), in the packages it declares (`com.example.charts`; a module's own,
//! `com.example.charts.axis`, where it declares one: [`Candidate::module`]).
//!
//! (stage 20 K2) A file's import by name says which candidate it means; so may its wildcard imports
//! ([`Candidates::by_wildcard`]): Ktor's packages (`import io.ktor.client.statement.*`) kompoz-http's, before the
//! default, and one of KompozR's packages its crate's where none is the default.
//!
//! A Material icon's name is never one (`Icons.Filled.Image`, a member: [`icon_only`]), nor a method's or a
//! variant's (`MenuScope::Item`: the table's `none` names have no candidate).

use crate::index::{self, Item, Kind, Library};
use crate::names::package_at;

/// One item a bare name can mean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// The crate whose package has it (`kompoz_media_engine`).
    pub krate: &'static str,
    /// The module of the crate its import names it by, `::`-separated (`streaming`), where the crate's package alone
    /// doesn't say which of its items is meant, or hasn't the name (a module a library declares a package of its own
    /// for, `axis` of `com.example.charts.axis`); else empty.
    pub module: &'static str,
    /// The name written alone means this one: no import needed.
    pub default: bool,
    /// The library it needs, where its crate isn't one the crate being compiled depends on.
    pub absent: Option<&'static Library>,
}

impl Candidate {
    /// Its Kotlin package: `dev.kompozr.material3`, `dev.kompozr.media.engine.streaming`.
    pub fn package(&self) -> String {
        package_at(self.krate, self.module)
    }

    /// What imports it as `name`: `dev.kompozr.material3.Icon`.
    pub fn import(&self, name: &str) -> String {
        format!("{}.{name}", self.package())
    }

    /// Whether the index's `item` is this candidate's (one of the items of its name: a function's overloads).
    pub fn has(&self, item: &Item) -> bool {
        item.krate == self.krate && (self.module.is_empty() || index::packages::under(item.module, self.module))
    }
}

/// The candidates of a name ([`of`]): those of the crate's libraries first — the default, then by their imports —,
/// then the absent libraries'.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidates {
    pub name: String,
    pub list: Vec<Candidate>,
    /// The name written alone is an error: several items outside the prelude have it and the table picks none
    /// (`by-import`), an import must say which.
    pub ambiguous: bool,
}

impl Candidates {
    /// Those of the libraries the crate has.
    pub fn present(&self) -> impl Iterator<Item = &Candidate> {
        self.list.iter().filter(|c| c.absent.is_none())
    }

    /// The one the name written alone means.
    pub fn default(&self) -> Option<&Candidate> {
        self.list.iter().find(|c| c.default)
    }

    /// The candidate the index's `item` is of.
    pub fn of_item(&self, item: &Item) -> Option<&Candidate> {
        self.present().find(|c| c.has(item))
    }

    /// (stage 20 K2) The one the file's wildcard imports mean, where the name isn't imported by itself (that import
    /// says which): the one of the crate that answers an original library's package a wildcard names (Ktor's
    /// `import io.ktor.client.statement.*`, kompoz-http's `HttpResponse`) before the default, as Kotlin's wildcard
    /// import comes before its default imports — Ktor's `Cookie` with `import io.ktor.http.*`, the prelude's
    /// compose-webview-multiplatform's without it —; else, where none is the default, the one whose package a
    /// wildcard of KompozR's (or another library's) names (`import dev.kompozr.media.engine.*`, its `MediaInfo`).
    /// A wildcard of KompozR's doesn't come before the default: its packages are one per crate, each with many more
    /// names than one of Compose's, and the umbrella's table decides between them as Compose's packages do. None:
    /// no such wildcard, or several candidates' (the bare name still the generator's error, Kotlin's ambiguity).
    pub fn by_wildcard(&self, wildcards: &Wildcards) -> Option<&Candidate> {
        let answered: Vec<&Candidate> = self.present().filter(|c| wildcards.answered.contains(&c.krate)).collect();
        if !answered.is_empty() {
            return match answered[..] {
                [one] => Some(one),
                _ => None,
            };
        }
        if self.default().is_some() {
            return None;
        }
        let named: Vec<&Candidate> = self.present().filter(|c| wildcards.packages.contains(&c.package())).collect();
        match named[..] {
            [one] => Some(one),
            _ => None,
        }
    }

    /// The generator's error of the name written alone where it is [`ambiguous`](Candidates::ambiguous): "`MediaInfo`
    /// is more than one item's name in KompozR: import the one meant, `import dev.kompozr.media.engine.MediaInfo` or
    /// `import dev.kompozr.ui.MediaInfo`". (The language server knows the error by this text, and offers each import
    /// as its quick fix.)
    pub fn several(&self) -> Option<String> {
        if !self.ambiguous {
            return None;
        }
        let imports: Vec<String> = self.present().map(|c| format!("`import {}`", c.import(&self.name))).collect();
        let (last, first) = imports.split_last()?;
        Some(format!(
            "`{}` is more than one item's name in KompozR: import the one meant, {} or {last}",
            self.name,
            first.join(", ")
        ))
    }
}

/// (stage 20 K2) What a file's wildcard imports name, as they choose among a name's candidates
/// ([`Candidates::by_wildcard`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wildcards {
    /// The packages of KompozR's and the other libraries' a wildcard names (`dev.kompozr.media.engine`,
    /// `dev.kompozr.media.engine.streaming`, `com.example.charts`), as written.
    pub packages: Vec<String>,
    /// The crates that answer an original library's packages a wildcard names (`import io.ktor.http.*`:
    /// `kompoz_http`; [`crate::names::answered_crate`]).
    pub answered: Vec<&'static str>,
}

impl Wildcards {
    /// Those of a file's imports.
    pub fn of(imports: &[crate::ast::Import]) -> Self {
        let mut out = Wildcards::default();
        for import in imports.iter().filter(|i| i.star) {
            let package = import.path.dotted();
            if let Some(krate) = crate::names::answered_crate(&package) {
                if !out.answered.contains(&krate) {
                    out.answered.push(krate);
                }
            } else {
                out.packages.push(package);
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.packages.is_empty() && self.answered.is_empty()
    }
}

/// Whether a name of `krate`'s package is only a Material icon's (`Icons.Filled.Image`, a member of its theme: never
/// written alone; `Icons` itself is the icons' object).
pub fn icon_only(krate: &str, name: &str) -> bool {
    krate.starts_with("kompoz_material_icons") && name != "Icons"
}

/// Whether an item of the index is one of Kotlin's own names (a kt shim's: `listOf`, `String.trim`): no package's —
/// but the state delegates' `getValue`/`setValue`, which Kotlin imports as Compose's runtime's.
pub fn kotlin_own(i: &Item) -> bool {
    let delegate = matches!(i.kotlin, "getValue" | "setValue");
    i.krate == "kompoz_runtime" && i.module.starts_with("kt") && !delegate
}

/// Whether an item of the index is of the form a name written alone means: a free function, a value, a fun
/// interface, or a type (its value or constructor) — not a member. (Kotlin's own too, `listOf`: [`kotlin_own`].)
pub fn bare_form(i: &Item) -> bool {
    let free = i.owner.is_empty() && matches!(i.kind, Kind::Function | Kind::Value | Kind::FunInterface);
    let ty = i.kind == Kind::Value && !i.owner.is_empty() && i.owner == i.rust;
    (free || ty) && !i.kotlin.contains('.')
}

/// Whether an item of the index is what its Kotlin name written alone means in a crate's package ([`bare_form`],
/// not Kotlin's own).
pub fn bare_item(i: &Item) -> bool {
    bare_form(i) && !kotlin_own(i)
}

/// The records of a table sorted by name that are `name`'s.
fn named<'a, T>(all: &'a [T], name: &str, key: impl Fn(&T) -> &str) -> &'a [T] {
    let start = all.partition_point(|x| key(x) < name);
    let len = all[start..].iter().take_while(|x| key(x) == name).count();
    &all[start..start + len]
}

/// The crates whose package has `name` as a name written alone ([`bare_item`], a `module` record's), each with
/// whether the prelude doesn't bring it into scope there (an `outside` record of the crate names it, or the Rust item
/// its Kotlin name is of: `niceStep`, `nice_step`).
fn bare_holders(name: &str) -> Vec<(&'static str, bool)> {
    let items = index::lookup(name);
    let modules = named(index::MODULES.get(), name, |x| x.0);
    let outside = index::OUTSIDE.get();
    let mut out = Vec::new();
    for krate in crate::names::crates_of(name).filter(|k| !icon_only(k, name)) {
        let mut own = items.iter().filter(|i| i.krate == krate && bare_item(i)).peekable();
        if own.peek().is_none() && !modules.iter().any(|(_, c, _)| *c == krate) {
            continue;
        }
        let is_outside = |n: &str| named(outside, n, |x| x.0).iter().any(|(_, c, _)| *c == krate);
        out.push((krate, is_outside(name) || own.any(|i| is_outside(i.rust))));
    }
    out
}

/// The crates whose `name`, written alone, the umbrella's prelude brings into scope: what the generated Rust's bare
/// name means. Where there is one, a name of that spelling outside the prelude — another library's — is reached by
/// its import only ([`of`], and [`index::outside_prelude`]: the generator's path of a bare name).
pub fn prelude_holders(name: &str) -> Vec<&'static str> {
    bare_holders(name).into_iter().filter(|(_, outside)| !outside).map(|(k, _)| k).collect()
}

/// What the bare `name` can mean (see the module's doc).
pub fn of(name: &str) -> Candidates {
    let mut list: Vec<Candidate> = Vec::new();
    let mut ambiguous = false;
    let candidate = |krate, module, default| Candidate { krate, module, default, absent: None };
    let packages = || crate::names::crates_of(name).filter(|k| !icon_only(k, name));
    // ((stage 20) not a type Kotlin names otherwise, whose `outside` record is the generated Rust's path of its Kotlin
    // name, `TextFieldBuffer.ChangeList`: no name of Kotlin's)
    let outside = if index::kotlin_type(name) == name { named(index::OUTSIDE.get(), name, |x| x.0) } else { &[] };
    let holders = bare_holders(name);
    let in_prelude = holders.iter().any(|(_, outside)| !outside);
    if let Some(pick) = index::prelude_pick(name) {
        list.extend(packages().map(|k| candidate(k, "", k == pick)));
        // (the pick's library not the crate's: the name is the one other's, where one is)
        if let [only] = list.as_mut_slice() {
            only.default = true;
        }
    } else if !outside.is_empty() && !in_prelude {
        let alone = outside.len() == 1;
        ambiguous = !alone && name.starts_with(|c: char| c.is_ascii_uppercase());
        for &(_, krate, module) in outside {
            // (by the package where the crate has one such item, by its module where it has more)
            let by_module = outside.iter().filter(|(_, k, _)| *k == krate).count() > 1;
            list.push(candidate(krate, if by_module { module } else { "" }, alone));
        }
    } else {
        list.extend(holders.iter().map(|(k, _)| candidate(k, "", false)));
        // (one alone; else the prelude's one, the others — outside it — by their imports)
        let mut prelude = holders.iter().filter(|(_, outside)| !outside);
        let default = match (holders.as_slice(), prelude.next(), prelude.next()) {
            ([(only, _)], _, _) => Some(*only),
            (_, Some((one, _)), None) => Some(*one),
            _ => None,
        };
        for c in &mut list {
            c.default = Some(c.krate) == default;
        }
    }
    // (a class of a package by its whole name, `dev.kompozr.material3.WindowSizeClass`: by its import)
    let suffix = format!(".{name}");
    for (kotlin, _) in index::TYPES.iter() {
        if let Some(package) = kotlin.strip_suffix(&suffix)
            && let Some(krate) = crate::names::crate_of(package)
            && !list.iter().any(|c| c.krate == krate)
        {
            list.push(candidate(krate, "", false));
        }
    }
    // (the libraries the crate hasn't: the umbrella's catalog, and the build's other libraries' names)
    let ix = index::index();
    for &(_, krate) in named(&ix.catalog, name, |x| x.0) {
        if !icon_only(krate, name)
            && let Some(lib) = index::absent_crate(krate)
        {
            list.push(Candidate { krate, module: "", default: false, absent: Some(lib) });
        }
    }
    // (a name of a module a library declares a package of its own for: by that package)
    for c in list.iter_mut().filter(|c| c.module.is_empty() && c.absent.is_none()) {
        if !ix.in_crate_package(name, c.krate) {
            c.module = ix.modules_of(name, c.krate).first().copied().unwrap_or("");
        }
    }
    list.sort_by_cached_key(|c| (c.absent.is_some(), !c.default, c.import(name)));
    list.dedup();
    Candidates { name: name.to_string(), list, ambiguous }
}

/// Every name a candidate may be of, once, in order: the packages' names and the catalog's.
pub fn names() -> Vec<&'static str> {
    let mut all: Vec<&'static str> =
        index::PACKAGES.iter().map(|(n, _)| *n).chain(index::index().catalog.iter().map(|(n, _)| *n)).collect();
    all.sort_unstable();
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Index;

    fn index() -> &'static Index {
        let mut ix = Index::default();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_foundation\n\
             item\tImage\tImage\tFunction\timage\t\t\tNone\t()\tKOMPOZABLE|NAMED\npackage\tImage\n\
             item\tColumn\tColumn\tFunction\tlayout\t\t\tNone\t()\tKOMPOZABLE|NAMED\npackage\tColumn\n\
             item\tItem\tItem\tVariant\ttext\tMenuComponent\t\tNone\tMenuComponent\t\npackage\tItem\n\
             package\tInsets\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_ui\n\
             package\tMediaInfo\noutside\tMediaInfo\tmedia_query\npackage\tClipboardManager\n\
             outside\tClipboardManager\tplatform\npackage\tItem\npackage\tInsets\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_media_engine\n\
             package\tMediaInfo\noutside\tMediaInfo\tengine\npackage\tContainer\noutside\tContainer\tstreaming\n\
             outside\tContainer\tsoftware_video::demux\npackage\tHttpResponse\noutside\tHttpResponse\thttp\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_http\npackage\tHttpResponse\noutside\tHttpResponse\t\n\
             package\tCookie\n",
            false,
        )
        .unwrap();
        ix.add("kompoz-kotlin-index 1\ncrate\tkompoz_webview\npackage\tCookie\n", false).unwrap();
        ix.add("kompoz-kotlin-index 1\ncrate\tkompoz_material_icons_extended\npackage\tImage\npackage\tIcons\n", false)
            .unwrap();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_material3_adaptive\n\
             item\tWindowSizeClass\tWindowSizeClass\tFunction\twindow_core\t\t\tNone\tWindowSizeClass\t\n\
             package\tWindowSizeClass\nmodule\tWindowSizeClass\twindow_core\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_material3\n\
             type\tdev.kompozr.material3.WindowSizeClass\tMaterial3WindowSizeClass\npackage\tWindowSizeClass\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-umbrella-index 1\ncrate\tkompoz\n\
             library\tkompoz_foundation\tcore\t-\t0\nlibrary\tkompoz_ui\tcore\t-\t0\n\
             library\tkompoz_media_engine\tmedia\tmedia\t1\nlibrary\tkompoz_coil\tcoil\tcoil\t1\n\
             library\tkompoz_material3\tmaterial3\tmaterial3\t1\n\
             library\tkompoz_material3_adaptive\tmaterial3-adaptive\tmaterial3-adaptive\t1\n\
             library\tkompoz_material_icons_extended\ticons\ticons\t1\n\
             pick\tImage\tkompoz_foundation\npick\tCookie\tkompoz_webview\n\
             catalog\tImage\tkompoz_coil\ncatalog\tImage\tkompoz_foundation\n\
             catalog\tImage\tkompoz_material_icons_extended\ncatalog\tAsyncImage\tkompoz_coil\n",
            true,
        )
        .unwrap();
        ix.settle();
        Box::leak(Box::new(ix))
    }

    /// (a candidate as text: its import, `default` or the library it needs after it)
    fn said(name: &str) -> Vec<String> {
        of(name)
            .list
            .iter()
            .map(|c| {
                let mark = match (c.default, c.absent) {
                    (true, _) => " default".to_string(),
                    (_, Some(l)) => format!(" needs {}", l.library),
                    _ => String::new(),
                };
                format!("{}{mark}", c.import(name))
            })
            .collect()
    }

    #[test]
    fn the_candidates_of_a_name() {
        crate::index::with_index(index(), || {
            // (the table's pick first; an icon's name is no candidate; the library the crate hasn't last)
            assert_eq!(said("Image"), ["dev.kompozr.foundation.Image default", "dev.kompozr.coil.Image needs coil"]);
            assert!(!of("Image").ambiguous);
            // (outside the prelude, several: none the default, the bare name an error listing them in this order)
            assert_eq!(said("MediaInfo"), ["dev.kompozr.media.engine.MediaInfo", "dev.kompozr.ui.MediaInfo"]);
            assert_eq!(
                of("MediaInfo").several().as_deref(),
                Some(
                    "`MediaInfo` is more than one item's name in KompozR: import the one meant, \
                     `import dev.kompozr.media.engine.MediaInfo` or `import dev.kompozr.ui.MediaInfo`"
                )
            );
            // (two of one crate's modules: by the module)
            assert_eq!(
                said("Container"),
                [
                    "dev.kompozr.media.engine.software_video.demux.Container",
                    "dev.kompozr.media.engine.streaming.Container"
                ]
            );
            // (one item's name: the default, in the prelude or outside it)
            assert_eq!(said("Column"), ["dev.kompozr.foundation.Column default"]);
            assert_eq!(said("ClipboardManager"), ["dev.kompozr.ui.ClipboardManager default"]);
            assert_eq!(of("Column").several(), None);
            // (a class by its whole name: by its import, the other the default)
            assert_eq!(
                said("WindowSizeClass"),
                ["dev.kompozr.material3.adaptive.WindowSizeClass default", "dev.kompozr.material3.WindowSizeClass"]
            );
            // (a name only a library the crate hasn't has)
            assert_eq!(said("AsyncImage"), ["dev.kompozr.coil.AsyncImage needs coil"]);
            // (a variant's name, a name no item is reachable by, an icon's: none)
            assert_eq!(said("Item"), [] as [&str; 0]);
            assert_eq!(said("Insets"), [] as [&str; 0]);
            assert_eq!(said("Nothing"), [] as [&str; 0]);
            assert!(names().contains(&"AsyncImage") && names().contains(&"Column"));
        });
    }

    /// (stage 20 K2) A wildcard import says which: one of Ktor's packages kompoz-http's, before the default too; one
    /// of KompozR's packages its crate's, where none is the default; several, or none, nothing.
    #[test]
    fn a_wildcard_import_says_which() {
        crate::index::with_index(index(), || {
            let w = |packages: &[&str], answered: &[&'static str]| Wildcards {
                packages: packages.iter().map(|p| p.to_string()).collect(),
                answered: answered.to_vec(),
            };
            let chosen = |name: &str, w: &Wildcards| of(name).by_wildcard(w).map(|c| c.import(name));
            assert_eq!(crate::names::answered_crate("io.ktor.client.statement"), Some("kompoz_http"));
            assert_eq!(crate::names::answered_crate("io.ktor.http"), Some("kompoz_http"));
            assert_eq!(crate::names::answered_crate("io.ktor.server.routing"), None);
            assert_eq!(crate::names::answered_crate("io.ktor.utilsx"), None);
            assert_eq!(crate::names::answered_crate("dev.kompozr.http"), None);
            // (none: the bare name the error still)
            assert!(of("HttpResponse").ambiguous);
            assert_eq!(chosen("HttpResponse", &w(&[], &[])), None);
            // (Ktor's: kompoz-http's, before the table's pick too)
            let ktor = w(&[], &["kompoz_http"]);
            assert_eq!(chosen("HttpResponse", &ktor).as_deref(), Some("dev.kompozr.http.HttpResponse"));
            assert_eq!(chosen("Cookie", &ktor).as_deref(), Some("dev.kompozr.http.Cookie"));
            assert_eq!(chosen("MediaInfo", &ktor), None);
            // (KompozR's package: where none is the default)
            let engine = w(&["dev.kompozr.media.engine"], &[]);
            assert_eq!(chosen("HttpResponse", &engine).as_deref(), Some("dev.kompozr.media.engine.HttpResponse"));
            assert_eq!(chosen("Cookie", &w(&["dev.kompozr.http"], &[])), None);
            assert_eq!(chosen("HttpResponse", &w(&["dev.kompozr.media.engine", "dev.kompozr.http"], &[])), None);
            // (a crate's package that has the name only by its modules: not by the package's wildcard)
            assert_eq!(chosen("Container", &engine), None);
            let streaming = w(&["dev.kompozr.media.engine.streaming"], &[]);
            assert_eq!(
                chosen("Container", &streaming).as_deref(),
                Some("dev.kompozr.media.engine.streaming.Container")
            );
        });
    }
}
