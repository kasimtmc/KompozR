//! (stage 16 KN) KompozR's own names: imports of its packages (`plyg.kompozr.<crate>`) resolve, wildcards too;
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
        "plyg.kompozr.material3.adaptive.navigation.suite"
    );
    assert_eq!(package_of("kompoz_material_icons_core"), "plyg.kompozr.material.icons.core");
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
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.Text
import plyg.kompozr.material3.FloatingToolbarDefaults.ScreenOffset
import plyg.kompozr.foundation.Arrangement.Absolute
import plyg.kompozr.foundation.padding
import plyg.kompozr.runtime.getValue
import plyg.kompozr.runtime.Kompozable
import plyg.kompozr.coroutines.LaunchedEffect
import plyg.kompozr.navigation.kompozable
import plyg.kompozr.material.icons.core.Icons
import plyg.kompozr.material.icons.extended.AccountBalance
import plyg.kompozr.material3.WindowWidthSizeClass as Width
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
import plyg.kompozr.foundation.Text
import plyg.kompozr.nothing.Thing
import plyg.kompozr.material3.NoSuchName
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
            "1:1: `import androidx.compose.ui.graphics.Color` is Compose's package: use `import plyg.kompozr.graphics.Color`",
            "2:1: `import androidx.compose.material3.*` is Compose's package: use `import plyg.kompozr.material3.*`",
            "3:1: `import androidx.compose.runtime.Composable` is Compose's package: use `import plyg.kompozr.runtime.Kompozable`",
            "4:1: `Text` isn't in `plyg.kompozr.foundation`: use `import plyg.kompozr.material3.Text`",
            "5:1: `import plyg.kompozr.nothing.Thing`: no such package of KompozR's",
            "6:1: `plyg.kompozr.material3` has no `NoSuchName`",
            "7:1: `import org.jetbrains.compose.resources.stringResource` isn't KompozR's package: use `import plyg.kompozr.resources.stringResource`",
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
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.Kompozable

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

import plyg.kompozr.material3.*
import plyg.kompozr.runtime.Kompozable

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
fn kompozrs_own_apis_are_under_their_own_root() {
    // (stage 19) KompozR's own APIs, no port's, are under `dev.kompozr`: kompoz-motion's `dev.kompozr.motion`, its
    // names imported from there only.
    use kompoz_kotlin::names::crate_of;
    assert_eq!(package_of("kompoz_motion"), "dev.kompozr.motion");
    assert_eq!(package_of("kompoz-motion"), "dev.kompozr.motion");
    assert_eq!(crate_of("dev.kompozr.motion"), Some("kompoz_motion"));
    assert_eq!(crate_of("plyg.kompozr.motion"), None);
    assert!(crates().contains(&"kompoz_motion"));
    let text = "\
import dev.kompozr.motion.*
import dev.kompozr.motion.SunThumb
import dev.kompozr.motion.MarkedTrack
fun f() {}
";
    assert_eq!(diagnose(text), Vec::<String>::new());
    let text = "\
import plyg.kompozr.motion.SunThumb
import plyg.kompozr.material3.SunThumb
import dev.kompozr.motion.Text
import dev.kompozr.nothing.Thing
fun f() {}
";
    assert_eq!(
        diagnose(text),
        [
            "1:1: `import plyg.kompozr.motion.SunThumb`: no such package of KompozR's: use `import dev.kompozr.motion.SunThumb`",
            "2:1: `SunThumb` isn't in `plyg.kompozr.material3`: use `import dev.kompozr.motion.SunThumb`",
            "3:1: `Text` isn't in `dev.kompozr.motion`: use `import plyg.kompozr.material3.Text`",
            "4:1: `import dev.kompozr.nothing.Thing`: no such package of KompozR's",
        ]
    );
}
