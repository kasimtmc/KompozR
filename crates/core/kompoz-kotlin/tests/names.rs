//! (stage 16 KN) KompozR's own names: imports of its packages (`dev.kompozr.<crate>`) resolve, wildcards too;
//! Compose's imports and names (`androidx.*`, `@Composable`, `createComposeRule`) are errors naming KompozR's.

use kompoz_kotlin::names::{crates, names_of, package_of};
use kompoz_kotlin::{OneSpan, Options, Pos, translate};

fn diagnose(text: &str) -> Vec<String> {
    let t = translate(text, Pos::start(1, 1), &OneSpan::default(), &Options::default());
    t.diagnostics.iter().map(|d| format!("{}: {}", d.loc.start, d.message)).collect()
}

#[test]
fn the_package_map_is_the_crates() {
    let all = crates();
    for krate in [
        "kompoz_runtime",
        "kompoz_coroutines",
        "kompoz_graphics",
        "kompoz_text",
        "kompoz_ui",
        "kompoz_animation",
        "kompoz_animation_graphics",
        "kompoz_foundation",
        "kompoz_material3",
        "kompoz_material3_adaptive",
        "kompoz_material3_adaptive_navigation_suite",
        "kompoz_material_icons_core",
        "kompoz_material_icons_extended",
        "kompoz_lifecycle",
        "kompoz_navigation",
        "kompoz_navigation3",
        "kompoz_navigationevent",
        "kompoz_resources",
        "kompoz_preview",
        "kompoz_coil",
        "kompoz_webview",
        "kompoz_filekit",
        "kompoz_richtext",
        "kompoz_markdown",
        "kompoz_test",
    ] {
        assert!(all.contains(&krate), "{krate} has no package");
    }
    assert_eq!(
        package_of("kompoz_material3_adaptive_navigation_suite"),
        "dev.kompozr.material3.adaptive.navigation.suite"
    );
    assert_eq!(package_of("kompoz_material_icons_core"), "dev.kompozr.material.icons.core");
}

#[test]
fn every_packages_names_and_wildcards_resolve() {
    // (each crate's package: a wildcard, and a name of it imported by itself)
    for krate in crates() {
        let package = package_of(krate);
        let name = names_of(krate).find(|n| n.chars().all(|c| c.is_ascii_alphanumeric())).expect("a name");
        let text = format!("import {package}.*\nimport {package}.{name}\nfun f() {{}}\n");
        assert_eq!(diagnose(&text), Vec::<String>::new(), "{text}");
    }
    let text = "\
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.dp
import dev.kompozr.material3.Text
import dev.kompozr.material3.FloatingToolbarDefaults.ScreenOffset
import dev.kompozr.foundation.Arrangement.Absolute
import dev.kompozr.foundation.padding
import dev.kompozr.runtime.getValue
import dev.kompozr.runtime.Kompozable
import dev.kompozr.coroutines.LaunchedEffect
import dev.kompozr.navigation.kompozable
import dev.kompozr.material.icons.core.Icons
import dev.kompozr.material.icons.extended.AccountBalance
import dev.kompozr.material3.WindowWidthSizeClass as Width
import kotlinx.coroutines.launch
import kotlin.math.roundToInt
import java.util.Locale
import android.os.Build
import com.example.mine.Thing
@Kompozable
fun A() { Text(\"a\") }
";
    assert_eq!(diagnose(text), Vec::<String>::new());
}

#[test]
fn composes_names_are_errors_naming_kompozrs() {
    let text = "\
import androidx.compose.ui.graphics.Color
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import dev.kompozr.foundation.Text
import dev.kompozr.nothing.Thing
import dev.kompozr.material3.NoSuchName
import org.jetbrains.compose.resources.stringResource
import androidx.compose.ui.util.fastForEachIndexed

@Composable
fun A(content: @Composable () -> Unit) { Text(\"a\") }

@ReadOnlyComposable
@OptIn(ExperimentalComposeUiApi::class)
fun B() { createComposeRule() }
";
    assert_eq!(
        diagnose(text),
        [
            "10:2: `@Composable` is Compose's name: use `@Kompozable`",
            "11:17: `@Composable` is Compose's name: use `@Kompozable`",
            "13:2: `@ReadOnlyComposable` is Compose's name: use `@ReadOnlyKompozable`",
            "15:11: `createComposeRule` is Compose's name: use `createKompozRule`",
            "1:1: `import androidx.compose.ui.graphics.Color` is Compose's package: use `import dev.kompozr.graphics.Color`",
            "2:1: `import androidx.compose.material3.*` is Compose's package: use `import dev.kompozr.material3.*`",
            "3:1: `import androidx.compose.runtime.Composable` is Compose's package: use `import dev.kompozr.runtime.Kompozable`",
            "4:1: `Text` isn't in `dev.kompozr.foundation`: use `import dev.kompozr.material3.Text`",
            "5:1: `import dev.kompozr.nothing.Thing`: no such package of KompozR's",
            "6:1: `dev.kompozr.material3` has no `NoSuchName`",
            "7:1: `import org.jetbrains.compose.resources.stringResource` isn't KompozR's package: use `import dev.kompozr.resources.stringResource`",
            "8:1: `import androidx.compose.ui.util.fastForEachIndexed` is Compose's package: `fastForEachIndexed` is Kotlin's own in KompozR, it needs no import",
        ]
    );
}

#[test]
fn opt_ins_are_accepted_and_ignored() {
    // (stage 19) KompozR has no opt-in markers: a ported file's `@OptIn(…)` (Compose's classes as written, Material's
    // or UI's), `@file:OptIn(…)`, a marker annotating a declaration and the markers' imports are no errors, and the
    // file translates as it does without them.
    fn translated(text: &str) -> (String, Vec<String>) {
        let t = translate(text, Pos::start(1, 1), &OneSpan::default(), &Options::default());
        (t.tokens.to_string(), t.diagnostics.iter().map(|d| format!("{}: {}", d.loc.start, d.message)).collect())
    }
    let ported = "\
@file:OptIn(ExperimentalMaterial3Api::class)

package com.example.ported

import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.runtime.InternalComposeApi
import androidx.annotation.OptIn
import kotlin.OptIn
import dev.kompozr.material3.*
import dev.kompozr.runtime.Kompozable

@OptIn(ExperimentalMaterial3Api::class)
@Kompozable
fun Notes() {
    Scaffold(topBar = { TopAppBar(title = { Text(\"Notes\") }) }) { _ -> Text(\"a\") }
}

@OptIn(ExperimentalComposeUiApi::class, ExperimentalMaterial3ExpressiveApi::class)
@Kompozable
fun B() { Text(\"b\") }

@kotlin.OptIn(ExperimentalComposeUiApi::class)
@ExperimentalMaterial3Api
@ExperimentalComposeUiApi
@InternalComposeApi
@Kompozable
fun C() { Text(\"c\") }
";
    let plain = "\
package com.example.ported

import dev.kompozr.material3.*
import dev.kompozr.runtime.Kompozable

@Kompozable
fun Notes() {
    Scaffold(topBar = { TopAppBar(title = { Text(\"Notes\") }) }) { _ -> Text(\"a\") }
}

@Kompozable
fun B() { Text(\"b\") }

@Kompozable
fun C() { Text(\"c\") }
";
    let (ported_rust, ported_diags) = translated(ported);
    let (plain_rust, plain_diags) = translated(plain);
    assert_eq!(ported_diags, Vec::<String>::new());
    assert_eq!(plain_diags, Vec::<String>::new());
    assert_eq!(ported_rust, plain_rust);
}

#[test]
fn kompozrs_apis_are_under_one_root() {
    // (stage 20) Every crate's package is under `dev.kompozr`, KompozR's own APIs' (kompoz-motion's, under it since
    // stage 19) as the ports'. The old root, `plyg.kompozr`, is no package's: its imports are read as the new
    // root's (below).
    use kompoz_kotlin::names::{LEGACY_ROOT, ROOT, crate_of};
    assert_eq!((ROOT, LEGACY_ROOT), ("dev.kompozr", "plyg.kompozr"));
    assert_eq!(package_of("kompoz_motion"), "dev.kompozr.motion");
    assert_eq!(package_of("kompoz-motion"), "dev.kompozr.motion");
    assert_eq!(package_of("kompoz-media-player"), "dev.kompozr.media.player");
    assert_eq!(crate_of("dev.kompozr.motion"), Some("kompoz_motion"));
    assert_eq!(crate_of("dev.kompozr.material3"), Some("kompoz_material3"));
    assert_eq!(crate_of("plyg.kompozr.motion"), None);
    assert_eq!(crate_of("plyg.kompozr.material3"), None);
    assert!(crates().contains(&"kompoz_motion"));
    let text = "\
import dev.kompozr.motion.*
import dev.kompozr.motion.SunThumb
import dev.kompozr.motion.MarkedTrack
fun f() {}
";
    assert_eq!(diagnose(text), Vec::<String>::new());
    let text = "\
import dev.kompozr.material3.SunThumb
import dev.kompozr.motion.Text
import dev.kompozr.nothing.Thing
fun f() {}
";
    assert_eq!(
        diagnose(text),
        [
            "1:1: `SunThumb` isn't in `dev.kompozr.material3`: use `import dev.kompozr.motion.SunThumb`",
            "2:1: `Text` isn't in `dev.kompozr.motion`: use `import dev.kompozr.material3.Text`",
            "3:1: `import dev.kompozr.nothing.Thing`: no such package of KompozR's",
        ]
    );
}

/// Each diagnostic as `line:column: warning|error: message`.
fn diagnose_all(text: &str) -> Vec<String> {
    let t = translate(text, Pos::start(1, 1), &OneSpan::default(), &Options::default());
    t.diagnostics
        .iter()
        .map(|d| format!("{}: {}: {}", d.loc.start, if d.is_error() { "error" } else { "warning" }, d.message))
        .collect()
}

#[test]
fn the_old_root_still_translates_with_one_warning_per_import() {
    // (stage 20) `plyg.kompozr` imports, deprecated: the same Rust as `dev.kompozr`'s, one warning on each import
    // line naming its new import (an editor's quick fix), none for the new ones
    let old = "\
import plyg.kompozr.material3.Text
import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.Color as Tint
import plyg.kompozr.runtime.Kompozable
import dev.kompozr.motion.SunThumb

@Kompozable
fun A() { Column { Text(\"a\", color = Tint.Red) } }
";
    let new = old.replace("plyg.kompozr", "dev.kompozr");
    let translated = |text: &str| translate(text, Pos::start(1, 1), &OneSpan::default(), &Options::default());
    let (o, n) = (translated(old), translated(&new));
    assert_eq!(diagnose_all(&new), Vec::<String>::new());
    assert_eq!(o.tokens.to_string(), n.tokens.to_string());
    let deprecated = "(`plyg.kompozr` imports are deprecated and removed in a later release)";
    assert_eq!(
        diagnose_all(old),
        [
            format!(
                "1:1: warning: `plyg.kompozr.material3` is now `dev.kompozr.material3` {deprecated}: use \
                 `import dev.kompozr.material3.Text`"
            ),
            format!(
                "2:1: warning: `plyg.kompozr.foundation` is now `dev.kompozr.foundation` {deprecated}: use \
                 `import dev.kompozr.foundation.*`"
            ),
            format!(
                "3:1: warning: `plyg.kompozr.graphics` is now `dev.kompozr.graphics` {deprecated}: use \
                 `import dev.kompozr.graphics.Color`"
            ),
            format!(
                "4:1: warning: `plyg.kompozr.runtime` is now `dev.kompozr.runtime` {deprecated}: use \
                 `import dev.kompozr.runtime.Kompozable`"
            ),
        ]
    );
    // (the warning's stretch is the import without its alias: a quick fix replacing it keeps `as Tint`)
    let w = &o.diagnostics[2];
    assert_eq!(&old[w.loc.start.offset..w.loc.end.offset], "import plyg.kompozr.graphics.Color");
    let w = &o.diagnostics[1];
    assert_eq!(&old[w.loc.start.offset..w.loc.end.offset], "import plyg.kompozr.foundation.*");
}

#[test]
fn an_old_import_is_checked_as_the_new_one() {
    // (stage 20) the warning, then what the new import's check says: a name not in the package, a package that
    // isn't one; a `package` line and names elsewhere are the text's own, never renamed or warned about
    let deprecated = "(`plyg.kompozr` imports are deprecated and removed in a later release)";
    let text = "\
package plyg.kompozr.app

import plyg.kompozr.material3.SunThumb
import plyg.kompozr.nothing.Thing
    import plyg.kompozr.motion.*
fun f() { val plyg = 1 }
";
    assert_eq!(
        diagnose_all(text),
        [
            format!(
                "3:1: warning: `plyg.kompozr.material3` is now `dev.kompozr.material3` {deprecated}: use \
                 `import dev.kompozr.material3.SunThumb`"
            ),
            format!(
                "4:1: warning: `plyg.kompozr` is now `dev.kompozr` {deprecated}: use `import dev.kompozr.nothing.Thing`"
            ),
            format!(
                "5:5: warning: `plyg.kompozr.motion` is now `dev.kompozr.motion` {deprecated}: use \
                 `import dev.kompozr.motion.*`"
            ),
            "3:1: error: `SunThumb` isn't in `dev.kompozr.material3`: use `import dev.kompozr.motion.SunThumb`"
                .to_string(),
            "4:1: error: `import dev.kompozr.nothing.Thing`: no such package of KompozR's".to_string(),
        ]
    );
}

/// (stage 20, Konrul's) A name of a package by its Rust module in the crate, as its Rust path is: every type the
/// prelude doesn't bring into scope (the index's `outside` records), the free functions and values; a module path
/// that isn't the name's is an error naming the right imports.
#[test]
fn a_name_by_its_module_path() {
    let text = "\
import dev.kompozr.ui.platform.ClipboardManager
import dev.kompozr.ui.focus.FocusDirection
import dev.kompozr.ui.platform.LocalClipboardManager
import dev.kompozr.ui.platform.*
import dev.kompozr.ui.ClipboardManager
fun f(c: ClipboardManager): FocusDirection = FocusDirection.Next
";
    assert_eq!(diagnose(text), Vec::<String>::new());
    // (every outside record of the index, by its module path; one at its crate's root by the package)
    // ((stage 20) a free function or value by its Kotlin name: `isRtlLanguage` of `is_rtl_language`)
    for (name, krate, module) in kompoz_kotlin::index::OUTSIDE.iter() {
        // ((stage 20) not a type Kotlin names otherwise: its record is the generated Rust's path of its Kotlin name,
        // `TextFieldBuffer.ChangeList`, no import)
        if kompoz_kotlin::index::kotlin_type(name) != *name {
            continue;
        }
        let item =
            kompoz_kotlin::index::ITEMS.iter().find(|i| i.rust == *name && i.krate == *krate && i.owner.is_empty());
        // (a layout scope's extension, `RowScope.AnimatedVisibility`: imported by its own name, not this test's)
        let kotlin = item.map_or(*name, |i| i.kotlin);
        // (and a Kotlin keyword, `var` of `kompoz_runtime::environment`: an import writes it in backticks)
        const KEYWORDS: [&str; 12] =
            ["var", "val", "fun", "in", "is", "as", "object", "when", "do", "try", "typeof", "this"];
        if kotlin.contains('.') || KEYWORDS.contains(&kotlin) {
            continue;
        }
        let path = [package_of(krate), module.replace("::", "."), kotlin.to_string()];
        let text = format!(
            "import {}\nfun f() {{}}\n",
            path.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(".")
        );
        assert_eq!(diagnose(&text), Vec::<String>::new(), "{text}");
    }
    // (another module: the name's, and its package)
    assert_eq!(
        diagnose("import dev.kompozr.ui.focus.ClipboardManager\nfun f() {}\n"),
        [
            "1:1: `ClipboardManager` isn't in `dev.kompozr.ui.focus`: use `import dev.kompozr.ui.platform.ClipboardManager` \
          or `import dev.kompozr.ui.ClipboardManager`"
        ]
    );
    // (another crate's package: the name's crate)
    assert_eq!(
        diagnose("import dev.kompozr.foundation.platform.ClipboardManager\nfun f() {}\n"),
        ["1:1: `ClipboardManager` isn't in `dev.kompozr.foundation.platform`: use \
          `import dev.kompozr.ui.platform.ClipboardManager` or `import dev.kompozr.ui.ClipboardManager`"]
    );
    // (a name two modules have outside the prelude: the one the import's path names is the one written; its package
    // alone, the crate's first)
    let rust = |text: &str| {
        let opts = Options {
            paths: kompoz_kotlin::Paths::umbrella(&proc_macro2::Ident::new("kompoz", proc_macro2::Span::call_site())),
            ..Default::default()
        };
        translate(text, Pos::start(1, 1), &OneSpan::default(), &opts).tokens.to_string().replace(' ', "")
    };
    let undo = ["text::input::internal::undo", "text::undo_manager"];
    for module in undo {
        let r = rust(&format!(
            "import dev.kompozr.foundation.{}.UndoManager\nfun f(u: UndoManager?): UndoManager? = u\n",
            module.replace("::", ".")
        ));
        assert!(r.contains(&format!("u:::core::option::Option<::kompoz::foundation::{module}::UndoManager>")), "{r}");
    }
    // (and a type inferred, an API type outside the prelude its argument: by its path too)
    let r = rust("class Kept<T>(val value: T)\nfun kept(c: ClipboardManager) = Kept(c)\n");
    assert!(r.contains("->Kept<::kompoz::ui::platform::ClipboardManager>"), "{r}");
    // (a module the crate hasn't, and a name no package has: as before)
    assert_eq!(diagnose("import dev.kompozr.ui.nowhere.*\nfun f() {}\n"), ["1:1: `dev.kompozr.ui` has no `nowhere`"]);
    assert_eq!(
        diagnose("import dev.kompozr.ui.platform.NoSuchThing\nfun f() {}\n"),
        ["1:1: `dev.kompozr.ui` has no `platform`"]
    );
}

#[test]
fn functions_and_values_outside_the_prelude_by_their_paths() {
    // (stage 20) window's Dialog (defined in the private `window::dialog`, re-exported by `window`), a plain function,
    // a value: by their names alone or imported by their module paths, written by their paths; a private module isn't
    // one an import names
    let rust = |text: &str| {
        let opts = Options {
            paths: kompoz_kotlin::Paths::umbrella(&proc_macro2::Ident::new("kompoz", proc_macro2::Span::call_site())),
            ..Default::default()
        };
        let t = translate(text, Pos::start(1, 1), &OneSpan::default(), &opts);
        let d: Vec<String> = t.diagnostics.iter().map(|d| format!("{}: {}", d.loc.start, d.message)).collect();
        (t.tokens.to_string().replace(' ', ""), d)
    };
    for imports in ["", "import dev.kompozr.ui.window.Dialog\nimport dev.kompozr.ui.strings.isRtlLanguage\n"] {
        let (r, d) = rust(&format!(
            "{imports}@Kompozable\nfun Card(show: Boolean) {{\n    if (show) Dialog(onDismissRequest = {{}}) {{ Text(\"x\") }}\n}}\n\
             fun rtl(): Boolean = isRtlLanguage(\"ar\")\nfun plain(): String = MIMETYPE_TEXT_PLAIN\n"
        ));
        assert_eq!(d, Vec::<String>::new(), "{imports}");
        assert!(r.contains("::kompoz::ui::window::Dialog("), "{r}");
        assert!(r.contains("::kompoz::ui::strings::is_rtl_language("), "{r}");
        assert!(r.contains("::kompoz::ui::clipboard::MIMETYPE_TEXT_PLAIN"), "{r}");
    }
    let d = diagnose("import dev.kompozr.ui.window.dialog.Dialog\nfun f() {}\n");
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].starts_with("1:1: `Dialog` isn't in `dev.kompozr.ui.window.dialog`: use"), "{d:?}");
    assert!(d[0].contains("`import dev.kompozr.ui.window.Dialog`"), "{d:?}");
}

/// (stage 20) An import names a type by the public module its Rust path reaches it by, whether the prelude brings it
/// into scope or not (`PointerEventType` is `kompoz::ui::input`'s, `FocusRequester` `kompoz::ui::focus`'s); a wrong
/// module's hint names the defining crate's module.
#[test]
fn types_by_their_module_paths_whether_the_prelude_reaches_them_or_not() {
    for import in ["dev.kompozr.ui.input.PointerEventType", "dev.kompozr.ui.focus.FocusRequester"] {
        let d = diagnose(&format!("import {import}\nfun f() {{}}\n"));
        assert!(d.is_empty(), "{import}: {d:?}");
    }
    let d = diagnose("import dev.kompozr.ui.gesture.PointerEventType\nfun f() {}\n");
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].contains("`import dev.kompozr.ui.input.PointerEventType`"), "{d:?}");
}

/// (stage 20 K2) Ktor's own imports, which kompoz-http answers as written: a name another library has too
/// (`HttpResponse`, the media engine's own HTTP answer beside Ktor's) is kompoz-http's by a wildcard of Ktor's package
/// or by its import by name, and still the error naming the imports without one; a wildcard of KompozR's package says
/// which where nothing else does. A name the umbrella's table picks another library's item of (`Cookie`,
/// compose-webview-multiplatform's) is kompoz-http's by a Ktor wildcard too, an import by name coming before it.
#[test]
fn ktors_imports_say_which_item_a_name_is() {
    let rust = |text: &str| {
        let opts = Options {
            paths: kompoz_kotlin::Paths::umbrella(&proc_macro2::Ident::new("kompoz", proc_macro2::Span::call_site())),
            ..Default::default()
        };
        let t = translate(text, Pos::start(1, 1), &OneSpan::default(), &opts);
        let d: Vec<String> = t.diagnostics.iter().map(|d| format!("{}: {}", d.loc.start, d.message)).collect();
        (t.tokens.to_string().replace(' ', ""), d)
    };
    let answer = "fun f(r: HttpResponse): HttpResponse = r\n";
    // (no import: the error, naming the imports)
    let (_, d) = rust(answer);
    assert_eq!(
        d,
        ["1:10: `HttpResponse` is more than one item's name in KompozR: import the one meant, \
          `import dev.kompozr.http.HttpResponse` or `import dev.kompozr.media.engine.HttpResponse`"]
    );
    // (Ktor's wildcards — the package Ktor has it in, and another of Ktor's — and its import by name)
    for import in ["io.ktor.client.statement.*", "io.ktor.client.*", "io.ktor.client.statement.HttpResponse"] {
        let (r, d) = rust(&format!("import {import}\n{answer}"));
        assert_eq!(d, Vec::<String>::new(), "{import}");
        assert!(r.contains("r:::kompoz::http::HttpResponse)->::kompoz::http::HttpResponse"), "{import}: {r}");
    }
    // (a wildcard of KompozR's package: the one it has; Ktor's before it)
    let (r, d) = rust(&format!("import dev.kompozr.media.engine.*\n{answer}"));
    assert_eq!(d, Vec::<String>::new());
    assert!(r.contains("r:::kompoz::media_engine::http::HttpResponse)"), "{r}");
    let (r, d) = rust(&format!("import dev.kompozr.media.engine.*\nimport io.ktor.client.statement.*\n{answer}"));
    assert_eq!(d, Vec::<String>::new());
    assert!(r.contains("r:::kompoz::http::HttpResponse)"), "{r}");
    // (an import by name before a wildcard)
    let (r, d) =
        rust(&format!("import io.ktor.client.statement.*\nimport dev.kompozr.media.engine.HttpResponse\n{answer}"));
    assert_eq!(d, Vec::<String>::new());
    assert!(r.contains("r:::kompoz::media_engine::http::HttpResponse)"), "{r}");
    // (the table's pick, compose-webview-multiplatform's `Cookie`: Ktor's by its wildcard or import by name; an import
    // by name of the pick's before the wildcard; ((updater K3) written by its path, no `use` of the file's)
    let cookie = "fun c(c: Cookie): Cookie = c\n";
    let http = "c:::kompoz::http::plugins::cookies::Cookie)->::kompoz::http::plugins::cookies::Cookie";
    assert!(!rust(cookie).0.contains(http));
    for import in ["io.ktor.http.*", "io.ktor.http.Cookie"] {
        let (r, d) = rust(&format!("import {import}\n{cookie}"));
        assert_eq!(d, Vec::<String>::new(), "{import}");
        assert!(r.contains(http), "{import}: {r}");
    }
    let (r, d) = rust(&format!("import io.ktor.http.*\nimport dev.kompozr.webview.Cookie\n{cookie}"));
    assert_eq!(d, Vec::<String>::new());
    assert!(!r.contains(http), "{r}");
    // (Ktor's imports are accepted as written, a name kompoz-http hasn't too, as kotlinx.serialization's are)
    let d = diagnose(
        "import io.ktor.client.engine.cio.CIO\nimport io.ktor.http.ContentType\nimport io.ktor.utils.io.*\nfun f() {}\n",
    );
    assert_eq!(d, Vec::<String>::new());
}
