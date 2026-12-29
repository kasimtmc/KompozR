//! (stage 16 KN) KompozR's own names in the Kotlin syntax: its packages and its names for what Compose calls
//! Compose or Composable.
//!
//! - Imports are of KompozR's packages, one per crate under the root package `dev.kompozr`: the crate's name without
//!   `kompoz-`, `-` becoming `.` (`kompoz-graphics` → `dev.kompozr.graphics`, `kompoz-material3-adaptive` →
//!   `dev.kompozr.material3.adaptive`), every public name of the crate in it whatever Rust module it is in (Kotlin's
//!   `import dev.kompozr.graphics.Color`, `import dev.kompozr.material3.*`). What each package has is the API
//!   index's [`PACKAGES`](crate::index::PACKAGES). Kotlin's own packages stay as they are (`kotlin.*`, `kotlinx.*`,
//!   and the JVM's and Android's classes the kt shims are: `java.*`, `javax.*`, `android.*`), as do the crate's own.
//!   (stage 20) A name may also be imported by its Rust module under the package, as its Rust path is, where the
//!   index records the module ([`modules_of`]: the types outside the prelude, the free functions and values):
//!   `import dev.kompozr.ui.platform.ClipboardManager`; another module is an error naming the right imports.
//! - (stage 20) The old root package, [`LEGACY_ROOT`] (KompozR's root until 0.4.0), is deprecated: an import of it is
//!   read as the same import of `dev.kompozr`, with a warning naming the new import ([`legacy_imports`]). A later
//!   release removes it.
//! - Only KompozR's names: an import of Compose's packages (`androidx.*`), or of the original library a KompozR crate
//!   ports (`org.jetbrains.compose.resources.stringResource`, `io.github.vinceglb.filekit.*`), is an error naming
//!   KompozR's import; so is a name imported from the wrong KompozR package. (stage 20 K2) But for an original
//!   library its crate answers as written (Ktor's `io.ktor.client.*`, kompoz-http's: [`answered_crate`]): its
//!   imports are accepted, and mean that crate's names where another library has one of the same name. The annotations and API names that say
//!   Compose or Composable say Kompoz and Kompozable (`@Kompozable`, `createKompozRule()`): Compose's are errors naming
//!   KompozR's ([`kompoz_form`]).
//! - (stage 20) A library that isn't KompozR's own has the packages its index fragment declares (`kotlin-package`:
//!   `com.example.charts`, and a module's that is a package of its own, `com.example.charts.axis`; the rules:
//!   kompoz-api-index's `packages`), checked as KompozR's are: `import com.example.charts.LineChart`, `import
//!   com.example.charts.*`, a name the package hasn't an error naming the import that has it. A name in a module
//!   that is a declared package is that package's, not the crate's ([`crate::index::Index::in_crate_package`]).
//! - (stage 19) No opt-in markers: KompozR's APIs need none, an API experimental in Compose is used as is. What a
//!   ported file still says of them is accepted and ignored, Compose's names as written: an `@OptIn(…)` annotation
//!   whatever its classes (`@OptIn(ExperimentalComposeUiApi::class)`, `@file:OptIn(…)`), a marker annotating a
//!   declaration (`@ExperimentalMaterial3Api`, `@InternalComposeApi`), and an import of one or of `OptIn`
//!   ([`opt_in_marker`]).

use crate::ast::{File, Import};
use crate::diag::{Diagnostic, Diagnostics};
use crate::lexer::{StringPiece, Token, TokenKind};
use crate::pos::Loc;

/// KompozR's root package (stage 20; until then [`LEGACY_ROOT`]).
pub const ROOT: &str = kompoz_api_index::packages::KOMPOZR;

/// (stage 20) KompozR's old root package, deprecated: its imports are read as [`ROOT`]'s, each with a warning
/// ([`legacy_imports`]). A later release removes it.
pub const LEGACY_ROOT: &str = kompoz_api_index::packages::LEGACY;

/// The root package of KompozR's own APIs, those that are no port's (Compose's or a library's). Since stage 20 every
/// crate's package is under it: the same as [`ROOT`].
pub const OWN_ROOT: &str = ROOT;

/// KompozR's own APIs' crates and their packages, under [`OWN_ROOT`] when the others' were under [`LEGACY_ROOT`]
/// (`kompoz_motion` → `dev.kompozr.motion`). Since stage 20 every crate's package is under [`ROOT`]: what these say
/// is what [`package_of`]'s rule gives.
pub const OWN_PACKAGES: &[(&str, &str)] = &[("kompoz_motion", "dev.kompozr.motion")];

/// The packages that are Kotlin's, the JVM's and Android's own (the kt shims'): what the Kotlin syntax leaves as
/// written.
const OWN_ROOTS: &[&str] = kompoz_api_index::packages::KOTLIN_ROOTS;

/// The root of Compose's and AndroidX's packages.
const COMPOSE_ROOT: &str = kompoz_api_index::packages::COMPOSE_ROOT;

/// How an import of an original library's package is read ([`ORIGINAL_ROOTS`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Original {
    /// An error naming KompozR's import: the crate's names are imported by its own package (`import coil3.*` →
    /// `import dev.kompozr.coil.*`).
    Renamed,
    /// (stage 20 K2) Accepted as written, meaning the crate's names: the crate answers the original's own imports,
    /// as kompoz-json answers kotlinx.serialization's (Ktor's `import io.ktor.client.statement.*`, kompoz-http's).
    /// A name the crate's package has, imported by one of these packages (`import
    /// io.ktor.client.statement.HttpResponse`) or by a wildcard of one, is the crate's where another library has
    /// one of that name too, whichever of the original's packages has it there ([`answered_crate`]).
    Answered,
}
use Original::{Answered, Renamed};

/// The packages of the original libraries KompozR's crates port (their roots, by crate), and how an import of one
/// is read ([`Original`]): as KompozR's package's, an error naming it (a wildcard can't be told by its name), or as
/// written, meaning the crate's names.
const ORIGINAL_ROOTS: &[(&str, &str, Original)] = &[
    ("org.jetbrains.compose.resources", "kompoz_resources", Renamed),
    ("org.jetbrains.compose.ui.tooling.preview", "kompoz_preview", Renamed),
    ("org.jetbrains.compose.splitpane", "kompoz_splitpane", Renamed),
    ("org.jetbrains.jewel", "kompoz_jewel", Renamed),
    ("io.github.vinceglb.filekit", "kompoz_filekit", Renamed),
    ("com.multiplatform.webview", "kompoz_webview", Renamed),
    // (stage 18: Media3's Transformer and effects)
    ("androidx.media3.transformer", "kompoz_media_transformer", Renamed),
    ("androidx.media3.effect", "kompoz_media_effect", Renamed),
    // (stage 17 V6b: Nucleus's media-session and audio-player packages, under media-player's; media-control's)
    ("dev.nucleusframework.mediaplayer.session", "kompoz_media_session", Renamed),
    ("dev.nucleusframework.mediaplayer.audio", "kompoz_audio_player", Renamed),
    ("dev.nucleusframework.media.control", "kompoz_media_control", Renamed),
    // (stage 17 V6a: Nucleus's streaming modules, under media-player's package)
    ("dev.nucleusframework.mediaplayer.hls", "kompoz_media_hls", Renamed),
    ("dev.nucleusframework.mediaplayer.dash", "kompoz_media_dash", Renamed),
    ("dev.nucleusframework.mediaplayer.smoothstreaming", "kompoz_media_smoothstreaming", Renamed),
    // (stage 17: Nucleus's media-player and media-engine share one package; its player's names are the player's)
    ("dev.nucleusframework.mediaplayer", "kompoz_media_player", Renamed),
    ("coil3", "kompoz_coil", Renamed),
    ("coil", "kompoz_coil", Renamed),
    ("com.mohamedrejeb.richeditor", "kompoz_richtext", Renamed),
    ("com.mikepenz.markdown", "kompoz_markdown", Renamed),
    ("com.dokar.sonner", "kompoz_sonner", Renamed),
    ("com.dokar.chiptextfield", "kompoz_chiptextfield", Renamed),
    ("com.composables.core", "kompoz_unstyled", Renamed),
    ("com.eygraber.compose.placeholder", "kompoz_placeholder", Renamed),
    ("com.google.accompanist.placeholder", "kompoz_placeholder", Renamed),
    ("com.valentinilk.shimmer", "kompoz_shimmer", Renamed),
    ("sh.calvin.reorderable", "kompoz_reorderable", Renamed),
    ("me.saket.telephoto.zoomable", "kompoz_zoomable", Renamed),
    ("com.gowtham.ratingbar", "kompoz_ratingbar", Renamed),
    ("com.binayshaw7777.kotstep", "kompoz_kotstep", Renamed),
    ("com.konyaco.fluent", "kompoz_fluent", Renamed),
    ("com.github.skydoves.colorpicker.compose", "kompoz_colorpicker", Renamed),
    ("com.seanproctor.datatable", "kompoz_datatable", Renamed),
    ("com.patrykandpatrick.vico", "kompoz_vico", Renamed),
    ("io.github.alexzhirkevich.qrose", "kompoz_qr", Renamed),
    // (stage 20 K2: Ktor's client, kompoz-http's, answered as written — `import io.ktor.client.statement.*` —, as
    // kotlinx.serialization's packages are kompoz-json's)
    ("io.ktor.client", "kompoz_http", Answered),
    ("io.ktor.http", "kompoz_http", Answered),
    ("io.ktor.websocket", "kompoz_http", Answered),
    ("io.ktor.sse", "kompoz_http", Answered),
    ("io.ktor.serialization", "kompoz_http", Answered),
    ("io.ktor.utils.io", "kompoz_http", Answered),
    ("io.ktor.util", "kompoz_http", Answered),
];

/// Compose's packages and the crates whose packages are KompozR's for them, longest first: what a wildcard import of
/// one becomes, and which of the packages having a name an import of it means.
const COMPOSE_PACKAGES: &[(&str, &str)] = &[
    ("androidx.compose.material3.adaptive.navigationsuite", "kompoz_material3_adaptive_navigation_suite"),
    ("androidx.compose.material3.adaptive", "kompoz_material3_adaptive"),
    ("androidx.compose.material3.windowsizeclass", "kompoz_material3"),
    ("androidx.compose.material3", "kompoz_material3"),
    ("androidx.compose.material.icons.extended", "kompoz_material_icons_extended"),
    ("androidx.compose.material.icons", "kompoz_material_icons_core"),
    ("androidx.compose.material.ripple", "kompoz_material_ripple"),
    ("androidx.compose.animation.graphics", "kompoz_animation_graphics"),
    ("androidx.compose.animation", "kompoz_animation"),
    ("androidx.compose.foundation", "kompoz_foundation"),
    ("androidx.compose.ui.graphics", "kompoz_graphics"),
    ("androidx.compose.ui.text", "kompoz_text"),
    ("androidx.compose.ui.tooling.preview", "kompoz_preview"),
    ("androidx.compose.ui", "kompoz_ui"),
    ("androidx.compose.runtime", "kompoz_runtime"),
    ("androidx.navigation3", "kompoz_navigation3"),
    ("androidx.navigationevent", "kompoz_navigationevent"),
    ("androidx.navigation", "kompoz_navigation"),
    ("androidx.lifecycle", "kompoz_lifecycle"),
    ("androidx.savedstate", "kompoz_lifecycle"),
    ("androidx.activity", "kompoz_lifecycle"),
    ("androidx.annotation", "kompoz_resources"),
    ("androidx.compose.ui.test", "kompoz_test"),
];

/// Kotlin's package of a crate's names: `kompoz_material3_adaptive` → `dev.kompozr.material3.adaptive`,
/// `kompoz_motion` → `dev.kompozr.motion`; (stage 20) the one a library that isn't KompozR's own declares
/// (`example_charts` → `com.example.charts`).
pub fn package_of(krate: &str) -> String {
    crate::index::index().package_of(krate)
}

/// (stage 20) Kotlin's package of a module of a crate (`::`-separated; empty: the crate's): the module's Rust path
/// under the crate's package (`dev.kompozr.ui.platform`), or the one a library declares for it
/// (`com.example.charts.axis`).
pub fn package_at(krate: &str, module: &str) -> String {
    crate::index::index().package_at(krate, module)
}

/// The crate whose package `package` is (`dev.kompozr.material3` → `kompoz_material3`, `dev.kompozr.motion` →
/// `kompoz_motion`, `com.example.charts` → `example_charts`), one with names that the crate being compiled depends
/// on.
pub fn crate_of(package: &str) -> Option<&'static str> {
    let (krate, module) = crate::index::index().package_named(package)?;
    (module.is_empty() && crate::index::has_crate(krate)).then_some(krate)
}

/// The crate of KompozR's a package's name is of, whether the index has it or not.
fn crate_named(package: &str) -> Option<String> {
    kompoz_api_index::packages::own_crate_named(package)
}

/// (stage 20) The package an import's path starts with — the longest of its prefixes that is one, of a crate the
/// crate being compiled depends on —: where the path goes on (`at`), the crate, and the module of it whose declared
/// package it is (`base`; empty for the crate's own package).
struct Named {
    at: usize,
    krate: &'static str,
    base: &'static str,
}

fn named_package(segs: &[&str]) -> Option<Named> {
    let index = crate::index::index();
    (2..=segs.len()).rev().find_map(|n| {
        let (krate, base) = index.package_named(&segs[..n].join("."))?;
        crate::index::has_crate(krate).then_some(Named { at: n, krate, base })
    })
}

/// (stage 20) The package an import's path starts with where it is a library's the crate being compiled doesn't
/// depend on (one of the umbrella's, `dev.kompozr.media.player`; another library of the build, `com.example.charts`):
/// how many of the path's names it is, and the library.
fn absent_package(segs: &[&str]) -> Option<(usize, &'static crate::index::Library)> {
    let index = crate::index::index();
    (2..=segs.len()).rev().find_map(|n| {
        let package = segs[..n].join(".");
        let krate = match index.kotlin_packages.iter().find(|(p, _, _)| *p == package) {
            Some((_, krate, _)) => krate.to_string(),
            None => crate_named(&package)?,
        };
        crate::index::absent_crate(&krate).map(|lib| (n, lib))
    })
}

/// (stage 20) Whether `name` of `krate` is in the package of its module `base` (empty: the crate's own package,
/// [`crate::index::Index::in_crate_package`]): a module the index records the name in is `base` or under it.
fn in_package(name: &str, krate: &str, base: &str) -> bool {
    if base.is_empty() {
        return crate::index::index().in_crate_package(name, krate);
    }
    modules_of(name, krate).iter().any(|m| crate::index::packages::under(m, base))
}

/// (stage 20) The package to import `krate`'s `name` by: the crate's where that has it, else its module's
/// (`com.example.charts.axis` for a name of a declared sub-package).
pub fn import_package(krate: &str, name: &str) -> String {
    let index = crate::index::index();
    index.packages_of(name, krate).into_iter().next().unwrap_or_else(|| index.package_of(krate))
}

/// Every crate with a package, once, in name order.
pub fn crates() -> Vec<&'static str> {
    let mut all: Vec<&'static str> = crate::index::PACKAGES.iter().map(|(_, k)| *k).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The crates whose packages have `name` (its importable entries of [`PACKAGES`](crate::index::PACKAGES)).
pub fn crates_of(name: &str) -> impl Iterator<Item = &'static str> + use<'_> {
    let all = crate::index::PACKAGES.get();
    let start = all.partition_point(|(n, _)| *n < name);
    all[start..].iter().take_while(move |(n, _)| *n == name).map(|(_, k)| *k)
}

/// The names of a crate's package (all of them, in name order).
pub fn names_of(krate: &str) -> impl Iterator<Item = &'static str> + use<'_> {
    crate::index::PACKAGES.iter().filter(move |(_, k)| *k == krate).map(|(n, _)| *n)
}

/// Whether `name` is an opt-in marker's, Compose's or a library's (`ExperimentalMaterial3Api`,
/// `ExperimentalComposeUiApi`, `InternalComposeApi`), or Kotlin's and AndroidX's `OptIn`/`RequiresOptIn`: KompozR has
/// none, what a ported file says of them is ignored.
pub fn opt_in_marker(name: &str) -> bool {
    let marker = |prefix: &str| name.len() > prefix.len() + 3 && name.starts_with(prefix) && name.ends_with("Api");
    marker("Experimental") || marker("Internal") || matches!(name, "OptIn" | "RequiresOptIn")
}

/// KompozR's form of a name that says Compose or Composable (`Composable` → `Kompozable`, `createComposeRule` →
/// `createKompozRule`, `COMPOSE_X` → `KOMPOZ_X`), or none:
/// `Compose` as a word of a camel-case name (`Composer`, `Composition`, `recompose` are other words).
pub fn kompoz_form(name: &str) -> Option<String> {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    let mut changed = false;
    let mut at_start = true;
    while !rest.is_empty() {
        let word_start = at_start || out.ends_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        let next_is_word = |len: usize| rest[len..].chars().next().is_none_or(|c| !c.is_ascii_lowercase());
        let found = if rest.starts_with("Composable") && next_is_word(10) {
            Some(("Kompozable", 10))
        } else if at_start && rest.starts_with("composable") && next_is_word(10) {
            Some(("kompozable", 10))
        } else if rest.starts_with("Compose") && next_is_word(7) && word_start {
            Some(("Kompoz", 7))
        } else if at_start && rest.starts_with("compose") && rest.len() > 7 && next_is_word(7) {
            Some(("kompoz", 7))
        } else if rest.starts_with("COMPOSE") && (at_start || out.ends_with('_')) {
            let after = rest[7..].chars().next();
            after.is_none_or(|c| c == '_').then_some(("KOMPOZ", 7))
        } else {
            None
        };
        match found {
            Some((with, len)) => {
                out.push_str(with);
                rest = &rest[len..];
                changed = true;
            }
            None => {
                let c = rest.chars().next().expect("not empty");
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        at_start = false;
    }
    changed.then_some(out)
}

/// Whether `name` is one of KompozR's Kotlin names: an item of the API index, a type of it, a name of a package.
pub(crate) fn known(name: &str) -> bool {
    crates_of(name).next().is_some()
        || !crate::index::lookup(name).is_empty()
        || crate::index::rust_type(name).is_some()
}

/// The errors of Compose's names in the tokens: an annotation saying Compose or Composable (`@Composable`,
/// `@ReadOnlyComposable`, a class an annotation's arguments name), an API name of Compose's that KompozR names
/// otherwise (`createComposeRule`, a NavGraphBuilder's `composable`). A name the text declares is its own; an
/// `@OptIn(…)`'s classes and an opt-in marker's annotation (`@ExperimentalComposeUiApi`) are ignored, as written.
pub fn check_tokens(tokens: &[Token], diags: &mut Diagnostics) {
    // (an import's or the package's names are the imports' check's)
    let mut header = false;
    for k in 0..tokens.len() {
        let t = &tokens[k];
        let line_start = k == 0 || tokens[k - 1].kind == TokenKind::Newline;
        if line_start {
            header = t.is_word("import") || t.is_word("package");
        }
        if header {
            continue;
        }
        if let TokenKind::String { pieces, .. } = &t.kind {
            for p in pieces {
                if let StringPiece::Expr { tokens, .. } = p {
                    check_tokens(tokens, diags);
                }
            }
            continue;
        }
        if t.kind != (TokenKind::Ident { backticked: false }) {
            continue;
        }
        let Some(new) = kompoz_form(&t.text) else { continue };
        let declared = k > 0
            && ["fun", "val", "var", "class", "object", "interface", "typealias"]
                .iter()
                .any(|w| tokens[k - 1].is_word(w));
        if declared {
            continue;
        }
        let class = tokens.get(k + 1).is_some_and(|n| n.is_op("::"));
        let annotation = annotation_name(tokens, k);
        if annotation && (opt_in_marker(&t.text) || opt_in_argument(tokens, k)) {
            continue;
        }
        if annotation && !class {
            diags.push(Diagnostic::error(t.loc, format!("`@{}` is Compose's name: use `@{new}`", t.text)));
        } else if annotation || (known(&new) && !known(&t.text)) {
            let what = if class { "Compose's class" } else { "Compose's name" };
            diags.push(Diagnostic::error(t.loc, format!("`{}` is {what}: use `{new}`", t.text)));
        }
    }
}

/// Whether the name at `k` is an annotation's (`@Name`, `@a.b.Name`, `@get:Name`), or a class an annotation's
/// arguments name (`@Ann(X::class)`).
fn annotation_name(tokens: &[Token], k: usize) -> bool {
    let mut i = k;
    // (back over the qualifier, `a.b.`)
    while i >= 2 && tokens[i - 1].is_op(".") && tokens[i - 2].is_ident() {
        i -= 2;
    }
    let at = |j: usize| j >= 1 && tokens[j - 1].is_op("@") && !tokens[j].space_before;
    if at(i) || (i >= 3 && tokens[i - 1].is_op(":") && tokens[i - 2].is_ident() && at(i - 2)) {
        return true;
    }
    enclosing_annotation(tokens, k).is_some()
}

/// The index of the annotation's name whose arguments name the class at `k` (`@Ann(…X::class…)`: inside its
/// parentheses).
fn enclosing_annotation(tokens: &[Token], k: usize) -> Option<usize> {
    if !tokens.get(k + 1).is_some_and(|t| t.is_op("::")) {
        return None;
    }
    let mut depth = 0i32;
    let mut j = k;
    while j > 0 {
        j -= 1;
        let t = &tokens[j];
        if t.is_op(")") {
            depth += 1;
        } else if t.is_op("(") {
            if depth == 0 {
                return (j >= 1 && tokens[j - 1].is_ident() && annotation_name(tokens, j - 1)).then_some(j - 1);
            }
            depth -= 1;
        } else if t.kind == TokenKind::Newline && depth == 0 {
            return None;
        }
    }
    None
}

/// Whether the class at `k` is one an `@OptIn(…)` names (`@OptIn(ExperimentalComposeUiApi::class)`,
/// `@kotlin.OptIn(…)`, `@file:OptIn(…)`): ignored, whatever it is.
fn opt_in_argument(tokens: &[Token], k: usize) -> bool {
    enclosing_annotation(tokens, k).is_some_and(|a| tokens[a].text == "OptIn")
}

/// (stage 20) The imports of KompozR's old root package, [`LEGACY_ROOT`] (`import plyg.kompozr.material3.Text`),
/// read as the same imports of [`ROOT`] (`import dev.kompozr.material3.Text`): their tokens renamed before the
/// file is parsed, everything after sees the new names. Each such import line has one warning naming its new
/// import (`` … : use `import dev.kompozr.material3.Text` ``, a quick fix in an editor); a later release removes
/// the old root. Only imports: a `package` line or a name elsewhere is the text's own.
pub fn legacy_imports(tokens: &mut [Token], diags: &mut Diagnostics) {
    let (old_first, old_second) = LEGACY_ROOT.split_once('.').expect("two names");
    let new_first = ROOT.split_once('.').expect("two names").0;
    let ident = |tokens: &[Token], i: usize, text: &str| tokens.get(i).is_some_and(|t| t.is_ident() && t.text == text);
    let dot = |tokens: &[Token], i: usize| tokens.get(i).is_some_and(|t| t.is_op("."));
    for k in 0..tokens.len() {
        let line_start = k == 0 || tokens[k - 1].kind == TokenKind::Newline;
        if !line_start
            || !tokens[k].is_word("import")
            || !ident(tokens, k + 1, old_first)
            || !dot(tokens, k + 2)
            || !ident(tokens, k + 3, old_second)
        {
            continue;
        }
        // (the path's names, and a wildcard's `.*`)
        let mut segs: Vec<String> = Vec::new();
        let mut j = k + 1;
        while let Some(t) = tokens.get(j).filter(|t| t.is_ident()) {
            segs.push(t.text.clone());
            if dot(tokens, j + 1) && tokens.get(j + 2).is_some_and(|t| t.is_ident()) {
                j += 2;
            } else {
                break;
            }
        }
        let star = dot(tokens, j + 1) && tokens.get(j + 2).is_some_and(|t| t.is_op("*"));
        let end = if star { tokens[j + 2].loc.end } else { tokens[j].loc.end };
        tokens[k + 1].text = new_first.to_string();
        segs[0] = new_first.to_string();
        // (the package named: the longest prefix that is one, else the old root itself)
        let at = (3..=segs.len()).rev().find(|&n| crate_named(&segs[..n].join(".")).is_some_and(|k| has_package(&k)));
        let (old, new) = match at {
            Some(n) => {
                let new = segs[..n].join(".");
                (format!("{LEGACY_ROOT}{}", &new[ROOT.len()..]), new)
            }
            None => (LEGACY_ROOT.to_string(), ROOT.to_string()),
        };
        let import = format!("{}{}", segs.join("."), if star { ".*" } else { "" });
        diags.push(Diagnostic::warning(
            Loc::new(tokens[k].loc.start, end),
            format!(
                "`{old}` is now `{new}` (`{LEGACY_ROOT}` imports are deprecated and removed in a later release): use \
                 `import {import}`"
            ),
        ));
    }
}

/// Whether a crate has a package: one with names, or a library's the crate hasn't (`kompoz_media_player`).
fn has_package(krate: &str) -> bool {
    crate::index::PACKAGES.iter().any(|(_, k)| *k == krate) || crate::index::absent_crate(krate).is_some()
}

/// What a file's imports must be: each checked against KompozR's packages. `declared`: whether the file or its
/// crate's other Kotlin sources declare a name (theirs, not the API's); `packages`: their packages (imports of them
/// are the crate's own).
pub fn check_imports(file: &File, declared: &dyn Fn(&str) -> bool, packages: &[String], diags: &mut Diagnostics) {
    for import in &file.imports {
        if let Some(d) = check_import(import, declared, packages) {
            diags.push(d);
        }
    }
}

fn check_import(import: &Import, declared: &dyn Fn(&str) -> bool, packages: &[String]) -> Option<Diagnostic> {
    let segs: Vec<&str> = import.path.segments.iter().map(|s| s.name.as_str()).collect();
    let dotted = segs.join(".");
    let written = if import.star { format!("{dotted}.*") } else { dotted.clone() };
    let own = |p: &str| dotted == p || dotted.starts_with(&format!("{p}."));
    if OWN_ROOTS.contains(&segs[0]) || packages.iter().any(|p| !p.is_empty() && own(p)) {
        return None;
    }
    // (an opt-in marker's or `OptIn`'s, of Compose's packages or KompozR's: ignored, KompozR has none)
    if !import.star && segs.last().is_some_and(|n| opt_in_marker(n)) && (segs[0] == COMPOSE_ROOT || own(ROOT)) {
        return None;
    }
    let loc = import.loc;
    // (KompozR's packages, and (stage 20) the ones the build's other libraries declare)
    let of_library = crate::index::index().kotlin_packages.iter().any(|(p, _, _)| own(p));
    if own(ROOT) || of_library {
        return check_package(import, &segs, loc);
    }
    let compose = segs[0] == COMPOSE_ROOT;
    // ((stage 20 K2) an original library's package its crate answers, `io.ktor.client.statement.*`: as written)
    let original = ORIGINAL_ROOTS.iter().find(|(root, _, _)| own(root));
    if original.is_some_and(|(_, _, how)| *how == Answered) {
        return None;
    }
    let original = original.map(|(_, k, _)| *k);
    // (the importable name: the first class's, or the last name)
    let name_at = segs.iter().position(|s| s.starts_with(|c: char| c.is_ascii_uppercase()));
    let name = match (name_at, import.star) {
        (Some(i), _) => Some(segs[i]),
        (None, false) => segs.last().copied(),
        (None, true) => None,
    };
    let suggestion = match name {
        Some(n) if !declared(n) || compose => {
            let rest = renamed(&name_at.map(|i| segs[i..].join(".")).unwrap_or_else(|| n.to_string()));
            let star = if import.star { ".*" } else { "" };
            let hint = original.or_else(|| compose_crate(&dotted));
            choose(n, hint).map(|ks| {
                let imports = ks.iter().map(|k| format!("`import {}.{rest}{star}`", import_package(k, n)));
                imports.collect::<Vec<_>>().join(" or ")
            })
        }
        Some(_) => return None,
        None => original
            .or_else(|| if compose { compose_crate(&dotted) } else { None })
            .map(|k| format!("`import {}.*`", package_of(k))),
    };
    if compose {
        let message = match suggestion {
            Some(s) => format!("`import {written}` is Compose's package: use {s}"),
            None if name.is_some_and(kotlin_own) => format!(
                "`import {written}` is Compose's package: `{}` is Kotlin's own in KompozR, it needs no import",
                name.expect("a name")
            ),
            None => format!(
                "`import {written}` is Compose's package: KompozR's are under `{ROOT}`{}",
                name.map(|n| format!(" (it has no `{n}`)")).unwrap_or_default()
            ),
        };
        return Some(Diagnostic::error(loc, message));
    }
    // (another library's: an error where KompozR has the name and the crate doesn't declare it)
    let s = suggestion?;
    Some(Diagnostic::error(loc, format!("`import {written}` isn't KompozR's package: use {s}")))
}

/// An import of KompozR's packages, or (stage 20) of a package another library of the build declares: its package
/// must be one, and have the name.
fn check_package(import: &Import, segs: &[&str], loc: Loc) -> Option<Diagnostic> {
    let written = format!("{}{}", segs.join("."), if import.star { ".*" } else { "" });
    // (the longest prefix that is a package: what follows is the name, then its members)
    let named = named_package(segs);
    // ((stage 20 WP-IDX) a package of a library the crate hasn't — the umbrella's, or another library of the
    // build —: what it needs)
    if named.is_none()
        && let Some((n, lib)) = absent_package(segs)
    {
        let package = segs[..n].join(".");
        let mut d = Diagnostic::error(loc, format!("`import {written}`: {}", crate::index::needs(&package, lib)));
        if let Some(note) = crate::index::needs_note(lib) {
            d = d.note(note, None);
        }
        return Some(d);
    }
    let Some(Named { at, krate, base }) = named else {
        let packages = crates().iter().map(|k| format!("`{}`", package_of(k))).collect::<Vec<_>>();
        let named = (!import.star).then(|| segs.iter().position(|s| s.starts_with(|c: char| c.is_ascii_uppercase())));
        let name = named.flatten().map(|i| segs[i]).or_else(|| (!import.star).then(|| *segs.last().expect("a name")));
        if let Some(name) = name
            && let Some(ks) = choose(name, None)
        {
            let i = segs.iter().position(|s| *s == name).expect("in the path");
            let rest = renamed(&segs[i..].join("."));
            let imports = ks.iter().map(|k| format!("`import {}.{rest}`", import_package(k, name)));
            let s = imports.collect::<Vec<_>>().join(" or ");
            return Some(Diagnostic::error(loc, format!("`import {written}`: no such package of KompozR's: use {s}")));
        }
        return Some(
            Diagnostic::error(loc, format!("`import {written}`: no such package of KompozR's"))
                .note(format!("KompozR's packages: {}", packages.join(", ")), None),
        );
    };
    let package = segs[..at].join(".");
    if at == segs.len() {
        // (`import dev.kompozr.material3.*`; the package itself isn't a name)
        return (!import.star).then(|| {
            Diagnostic::error(loc, format!("`import {written}` names a package: import its names (`{package}.*`)"))
        });
    }
    let name = segs[at];
    let has = crates_of(name).any(|k| k == krate);
    if has && in_package(name, krate, base) {
        // ((stage 20) a lowercase name with more after it — `window` of `dev.kompozr.ui.window.Dialog`, a method's
        // name too —: the module path it is, where it is one, checked)
        if segs.len() > at + 1
            && !name.starts_with(|c: char| c.is_ascii_uppercase())
            && let Some(d) = check_module_path(import, segs, at, krate, base, loc)
        {
            return d;
        }
        return None;
    }
    // ((stage 20) a name by its Rust module in the crate: `dev.kompozr.ui.platform.ClipboardManager`)
    if let Some(d) = check_module_path(import, segs, at, krate, base, loc) {
        return d;
    }
    let rest = renamed(&segs[at..].join("."));
    let star = if import.star { ".*" } else { "" };
    // ((stage 20) the crate's name, of another of its packages: `AxisStyle` of `com.example.charts.axis`)
    let ks = if has { Some(vec![krate]) } else { choose(name, None) };
    if let Some(ks) = ks {
        let imports = ks.iter().map(|k| format!("`import {}.{rest}{star}`", import_package(k, name)));
        let s = imports.collect::<Vec<_>>().join(" or ");
        return Some(Diagnostic::error(loc, format!("`{name}` isn't in `{package}`: use {s}")));
    }
    if crate::index::lookup(name).iter().any(|i| i.krate == "kompoz_runtime" && i.module.starts_with("kt")) {
        return Some(Diagnostic::error(
            loc,
            format!("`{name}` is Kotlin's own (a `kotlin.*`, `java.*` or `android.*` name), not in `{package}`"),
        ));
    }
    Some(Diagnostic::error(loc, format!("`{package}` has no `{name}`")))
}

/// (stage 20) The Rust modules of `krate` the index records `name` in, `::`-separated (`platform`), sorted: an
/// `outside` record's — a type the prelude doesn't bring into scope, `ClipboardManager` — and a free function's or
/// value's (`LocalClipboardManager`). An import may name it by one of them, as its Rust path does
/// (`dev.kompozr.ui.platform.ClipboardManager`, `kompoz_ui::platform::ClipboardManager`).
pub fn modules_of(name: &str, krate: &str) -> Vec<&'static str> {
    // ((stage 20) the outside records', and the `module` records' of names the prelude does bring into scope:
    // `dev.kompozr.ui.focus.FocusRequester`, `dev.kompozr.ui.input.PointerEventType`; a free function's or value's
    // module where a path reaches it — every module on the way public —, else the public module its `outside` record
    // names, `window` of `Dialog` defined in the private `window::dialog`)
    crate::index::index().modules_of(name, krate)
}

/// (stage 20) Whether `module` (`::`-separated) of `krate` has a name [`modules_of`] knows: a wildcard import of it
/// (`dev.kompozr.ui.platform.*`) is one of KompozR's. The rule is `kompoz_api_index::importable_module`'s, which
/// the catalog's lists of a library's importable submodules follow too.
fn module_known(krate: &str, module: &str) -> bool {
    crate::index::IMPORTABLE.get().iter().any(|(k, m)| *k == krate && *m == module)
}

/// (stage 20) What an import of a package's names: the crate, the module of it the import says (`::`-separated,
/// empty for none) and the index of the name in `segs` — by the crate's package (`dev.kompozr.ui.ClipboardManager`),
/// by a Rust module of the crate [`modules_of`] knows (`dev.kompozr.ui.platform.ClipboardManager`), or by a package
/// a library declares for a module (`com.example.charts.axis.AxisStyle`: the module `axis`, the name's own being it
/// or under it); (stage 20 K2) or by a package of an original library its crate answers
/// (`io.ktor.client.statement.HttpResponse`, kompoz-http's `HttpResponse`: [`answered_crate`]). None: not one of the
/// packages' names (a wildcard too).
pub fn import_target(segs: &[&str]) -> Option<(&'static str, String, usize)> {
    let Some(Named { at, krate, base }) = named_package(segs) else {
        // (the name: the first capitalized one, else the last)
        let last = segs.len().checked_sub(1)?;
        let ni = segs.iter().position(|s| s.starts_with(|c: char| c.is_ascii_uppercase())).unwrap_or(last);
        let krate = answered_crate(&segs[..ni].join("."))?;
        return crates_of(segs[ni]).any(|k| k == krate).then(|| (krate, String::new(), ni));
    };
    let name = *segs.get(at)?;
    // (the name: the first capitalized one — a type's, a composable's, a member's after it —, else the last, a
    // function's or value's, `dev.kompozr.ui.strings.isRtlLanguage`)
    let ni = segs[at..]
        .iter()
        .position(|s| s.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|i| at + i)
        .or_else(|| (segs.len() > at + 1).then(|| segs.len() - 1));
    if let Some(ni) = ni.filter(|&ni| ni > at) {
        let module = module_written(base, &segs[at..ni]);
        if module_names(krate, &module, segs[ni], &segs[..ni]) {
            return Some((krate, module, ni));
        }
    }
    (crates_of(name).any(|k| k == krate) && in_package(name, krate, base)).then(|| (krate, base.to_string(), at))
}

/// (stage 20) The module of a crate an import's path names after a package: the package's own (`base`) and the
/// names after it.
fn module_written(base: &str, names: &[&str]) -> String {
    let below = names.join("::");
    if base.is_empty() { below } else { format!("{base}::{below}") }
}

/// (stage 20) Whether the index records `name` of `krate` in `module` and `written` (the import's path before the
/// name) is that module's package: a module a library declares another package for isn't named by its Rust path.
fn module_names(krate: &str, module: &str, name: &str, written: &[&str]) -> bool {
    modules_of(name, krate).contains(&module) && package_at(krate, module) == written.join(".")
}

/// (stage 20) An import naming a name of the package by its Rust module (`segs[at..]` past the package of `krate`'s
/// module `base`, the first not one of its names): `Some(None)` where the module is the one the index records
/// (`dev.kompozr.ui.platform.ClipboardManager`, a wildcard of such a module), `Some(error)` naming the right imports
/// where it isn't (`dev.kompozr.ui.focus.ClipboardManager`), none where the path isn't a name after a module.
fn check_module_path(
    import: &Import,
    segs: &[&str],
    at: usize,
    krate: &'static str,
    base: &str,
    loc: Loc,
) -> Option<Option<Diagnostic>> {
    let capital = segs[at..].iter().position(|s| s.starts_with(|c: char| c.is_ascii_uppercase())).map(|i| at + i);
    let ni = match capital {
        Some(i) => i,
        None if import.star => segs.len(),
        None => segs.len() - 1,
    };
    if ni == at {
        return None;
    }
    let module = module_written(base, &segs[at..ni]);
    if ni == segs.len() {
        let known = module_known(krate, &module) && package_at(krate, &module) == segs.join(".");
        return known.then_some(None);
    }
    let name = segs[ni];
    if module_names(krate, &module, name, &segs[..ni]) {
        return Some(None);
    }
    let known = modules_of(name, krate);
    let ks: Vec<&'static str> =
        if !known.is_empty() || crates_of(name).any(|k| k == krate) { vec![krate] } else { choose(name, None)? };
    let rest = format!("{}{}", renamed(&segs[ni..].join(".")), if import.star { ".*" } else { "" });
    let mut uses = Vec::new();
    let index = crate::index::index();
    for k in ks {
        for m in modules_of(name, k) {
            uses.push(format!("`import {}.{rest}`", package_at(k, m)));
        }
        if crates_of(name).any(|c| c == k) && index.in_crate_package(name, k) {
            uses.push(format!("`import {}.{rest}`", package_of(k)));
        }
    }
    let mut seen = std::collections::HashSet::new();
    uses.retain(|u| seen.insert(u.clone()));
    if uses.is_empty() {
        return None;
    }
    let written = segs[..ni].join(".");
    Some(Some(Diagnostic::error(loc, format!("`{name}` isn't in `{written}`: use {}", uses.join(" or ")))))
}

/// A dotted name with its first name in KompozR's form (`Composable` → `Kompozable`).
fn renamed(dotted: &str) -> String {
    let (first, rest) = dotted.split_once('.').map_or((dotted, None), |(f, r)| (f, Some(r)));
    let first = kompoz_form(first).filter(|n| known(n)).unwrap_or_else(|| first.to_string());
    rest.map_or_else(|| first.clone(), |r| format!("{first}.{r}"))
}

/// The crate of the Compose package an import names, by its longest known prefix.
fn compose_crate(dotted: &str) -> Option<&'static str> {
    COMPOSE_PACKAGES
        .iter()
        .filter(|(p, _)| dotted == *p || dotted.starts_with(&format!("{p}.")))
        .max_by_key(|(p, _)| p.len())
        .map(|(_, k)| *k)
}

/// The crates whose package to suggest for `name`: the one `hint` names when it has it, else every one having it.
fn choose(name: &str, hint: Option<&str>) -> Option<Vec<&'static str>> {
    let all: Vec<&'static str> = crates_of(name).collect();
    if all.is_empty()
        && let Some(new) = kompoz_form(name)
    {
        return choose(&new, hint);
    }
    if all.is_empty() {
        return None;
    }
    if let Some(h) = hint
        && let Some(k) = all.iter().find(|k| **k == h)
    {
        return Some(vec![k]);
    }
    // (Compose's runtime names that are KompozR's coroutines': `LaunchedEffect`; one crate of several by its
    // relation to the hint: `kompoz_material3` for `kompoz_material3_adaptive`'s)
    if let Some(h) = hint
        && let Some(k) = all.iter().find(|k| h.starts_with(**k) || k.starts_with(h))
    {
        return Some(vec![k]);
    }
    // (an icon of the same name as another crate's name, `LocalActivity`: the icon where the import is of the icons)
    let icons = |k: &&str| k.starts_with("kompoz_material_icons");
    if all.iter().any(|k| !icons(k)) {
        return Some(all.into_iter().filter(|k| !icons(k)).collect());
    }
    Some(all)
}

/// Whether `name` is Kotlin's own in KompozR, a name of the kt shims only (`isDigitsOnly`, `fastForEachIndexed`,
/// which Compose and AndroidX import from their utilities): it needs no import.
pub fn kotlin_own(name: &str) -> bool {
    let items = crate::index::lookup(name);
    crates_of(name).next().is_none()
        && !items.is_empty()
        && items.iter().all(|i| i.krate == "kompoz_runtime" && i.module.starts_with("kt"))
}

/// (stage 20 K2) The crate that answers an original library's `package` as written ([`Original::Answered`]:
/// `io.ktor.client.statement` and every package under Ktor's roots → `kompoz_http`), where the crate being compiled
/// depends on it: an import of the package (a wildcard too) means its names.
pub fn answered_crate(package: &str) -> Option<&'static str> {
    let own = |p: &str| package == p || package.starts_with(&format!("{p}."));
    ORIGINAL_ROOTS
        .iter()
        .find(|(root, _, how)| *how == Answered && own(root))
        .map(|(_, krate, _)| *krate)
        .filter(|krate| crate::index::has_crate(krate))
}

/// Whether an import's path is Compose's (`androidx.…`) or an original library's a KompozR crate ports: what
/// [`suggested_import`] has KompozR's import for (not one its crate answers as written, Ktor's).
pub fn is_foreign(path: &str) -> bool {
    let own = |p: &str| path == p || path.starts_with(&format!("{p}."));
    own(COMPOSE_ROOT) || ORIGINAL_ROOTS.iter().any(|(r, _, how)| *how == Renamed && own(r))
}

/// The suggested import for a Compose import (`androidx.compose.material3.Text` → `dev.kompozr.material3.Text`):
/// what the error names, for a tool to apply. None where KompozR has no such name.
pub fn suggested_import(path: &str, star: bool) -> Option<String> {
    let segs: Vec<&str> = path.split('.').collect();
    let name_at = segs.iter().position(|s| s.starts_with(|c: char| c.is_ascii_uppercase()));
    let hint = ORIGINAL_ROOTS
        .iter()
        .find(|(r, _, how)| *how == Renamed && (path == *r || path.starts_with(&format!("{r}."))))
        .map(|(_, k, _)| *k)
        .or_else(|| compose_crate(path));
    let star_text = if star { ".*" } else { "" };
    match (name_at, star) {
        (None, true) => hint.map(|k| format!("{}.*", package_of(k))),
        (i, _) => {
            let i = i.unwrap_or(segs.len() - 1);
            let ks = choose(segs[i], hint)?;
            (ks.len() == 1)
                .then(|| format!("{}.{}{star_text}", import_package(ks[0], segs[i]), renamed(&segs[i..].join("."))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kompoz_forms() {
        let f = |n: &str| kompoz_form(n);
        assert_eq!(f("Composable").as_deref(), Some("Kompozable"));
        assert_eq!(f("ReadOnlyComposable").as_deref(), Some("ReadOnlyKompozable"));
        assert_eq!(f("DisallowComposableCalls").as_deref(), Some("DisallowKompozableCalls"));
        assert_eq!(f("ComposableTarget").as_deref(), Some("KompozableTarget"));
        assert_eq!(f("createComposeRule").as_deref(), Some("createKompozRule"));
        assert_eq!(f("composable").as_deref(), Some("kompozable"));
        assert_eq!(f("COMPOSE_RESOURCE_FILES").as_deref(), Some("KOMPOZ_RESOURCE_FILES"));
        assert_eq!(f("LocalComposeEnvironment").as_deref(), Some("LocalKompozEnvironment"));
        for same in ["Composer", "Composition", "recompose", "SubcomposeLayout", "compose", "Kompozable", "Text"] {
            assert_eq!(f(same), None, "{same}");
        }
    }

    #[test]
    fn packages() {
        assert_eq!(package_of("kompoz_material3_adaptive"), "dev.kompozr.material3.adaptive");
        assert_eq!(crate_of("dev.kompozr.graphics"), Some("kompoz_graphics"));
        assert_eq!(crate_of("dev.kompozr.nothing"), None);
        assert!(crates_of("Color").any(|k| k == "kompoz_graphics"));
        assert!(crates_of("Kompozable").any(|k| k == "kompoz_runtime"));
        assert_eq!(
            suggested_import("androidx.compose.material3.Text", false).as_deref(),
            Some("dev.kompozr.material3.Text")
        );
        assert_eq!(
            suggested_import("androidx.compose.ui.graphics.Color", false).as_deref(),
            Some("dev.kompozr.graphics.Color")
        );
        assert_eq!(
            suggested_import("androidx.compose.foundation.layout.*", true).as_deref(),
            Some("dev.kompozr.foundation.*")
        );
        assert_eq!(
            suggested_import("androidx.compose.runtime.Composable", false).as_deref(),
            Some("dev.kompozr.runtime.Kompozable")
        );
        assert_eq!(suggested_import("androidx.compose.runtime.NoSuchThing", false), None);
    }
}
