//! (stage 20) The Kotlin packages of the libraries: what a Kotlin-syntax file imports a library's names by
//! (`import dev.kompozr.material3.Text`, `import com.example.charts.LineChart`), whose each is, and the rules a
//! package keeps. One place for them: the Kotlin front end reads a build's packages through here, `cargo xtask
//! kotlin-index` and the `kompoz` tool check a library's own.
//!
//! - **KompozR's own crates** (`kompoz`, `kompoz-*`, `kompozr*`: [`own_crate`]) never declare a package: it is the
//!   crate's name under [`KOMPOZR`], `kompoz-` left out and each `-` a `.` (`kompoz-material3-adaptive` →
//!   `dev.kompozr.material3.adaptive`: [`own_package`]). A name may also be imported by its Rust module under the
//!   package (`dev.kompozr.ui.platform.ClipboardManager`).
//! - **Any other library** declares its packages in its Kotlin fragment ([`crate::fragment`]), one `kotlin-package`
//!   record each: the crate's own (`kotlin-package com.example.charts`, the record's module empty: every name of the
//!   crate that no module's package has), and a module's where the library has sub-packages (`kotlin-package
//!   com.example.charts.axis axis`: the names of the Rust module `axis` and of the modules under it). A module without
//!   a record of its own is imported under its parent's package by its Rust name, as KompozR's are.
//!
//! The rules ([`check_fragment`] of one library, [`clashes`] and [`name_clashes`] of the libraries of one build):
//!
//! - a package is lowercase names joined by dots, two at least ([`valid`]): an import's first capitalized name is its
//!   class;
//! - no library claims a package that is, or is under, KompozR's (`dev.kompozr`, and its old root `plyg.kompozr`),
//!   Compose's and AndroidX's (`androidx`), Kotlin's (`kotlin`, `kotlinx`), the JVM's (`java`, `javax`) or Android's
//!   (`android`): [`reserved`];
//! - one of KompozR's own crates declares none; another library declares its crate's package, once, and each package
//!   and each module once;
//! - two libraries of one build can't have the same package (declared, or a module's under a declared one), nor the
//!   same fully-qualified name: an error naming both.

use std::collections::BTreeMap;

/// KompozR's root package: every crate of KompozR's own has its package under it.
pub const KOMPOZR: &str = "dev.kompozr";
/// KompozR's root package until 0.4.0, deprecated: its imports are read as [`KOMPOZR`]'s.
pub const LEGACY: &str = "plyg.kompozr";
/// The roots of Kotlin's, the JVM's and Android's own packages: what the Kotlin syntax leaves as written.
pub const KOTLIN_ROOTS: &[&str] = &["kotlin", "kotlinx", "java", "javax", "android"];
/// The root of Compose's and AndroidX's packages: an import of one names KompozR's.
pub const COMPOSE_ROOT: &str = "androidx";

/// Whether `package` is `root` or under it (`dev.kompozr.ui` under `dev.kompozr`; `dev.kompozrx` isn't).
pub fn within(package: &str, root: &str) -> bool {
    package.strip_prefix(root).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Whose a package no library may claim is, where `package` is one or under one: `KompozR's`, `Kotlin's` …
pub fn reserved(package: &str) -> Option<&'static str> {
    let roots: [(&[&str], &'static str); 5] = [
        (&[KOMPOZR], "KompozR's own"),
        (&[LEGACY], "KompozR's old root"),
        (&[COMPOSE_ROOT], "Compose's and AndroidX's"),
        (&["kotlin", "kotlinx"], "Kotlin's"),
        (&["java", "javax", "android"], "the JVM's and Android's"),
    ];
    roots.iter().find(|(names, _)| names.iter().any(|root| within(package, root))).map(|(_, whose)| *whose)
}

/// Whether a crate's name is one of KompozR's own (`kompoz`, `kompoz-ui`, `kompoz_ui`, `kompozr…`): the names a
/// third party's library never takes (the rules of docs/reference/en/libraries.md).
pub fn own_crate(krate: &str) -> bool {
    krate == "kompoz" || krate.starts_with("kompoz_") || krate.starts_with("kompoz-") || krate.starts_with("kompozr")
}

/// The package of one of KompozR's own crates, by its name: `kompoz_material3_adaptive` (or
/// `kompoz-material3-adaptive`) → `dev.kompozr.material3.adaptive`.
pub fn own_package(krate: &str) -> String {
    let rest = krate.strip_prefix("kompoz_").or_else(|| krate.strip_prefix("kompoz-")).unwrap_or(krate);
    format!("{KOMPOZR}.{}", rest.replace(['_', '-'], "."))
}

/// The crate of KompozR's whose package `package` would be ([`own_package`]'s inverse: `dev.kompozr.material3` →
/// `kompoz_material3`), whether there is such a crate or not; none for a package that isn't under [`KOMPOZR`].
pub fn own_crate_named(package: &str) -> Option<String> {
    let rest = package.strip_prefix(KOMPOZR)?.strip_prefix('.')?;
    Some(format!("kompoz_{}", rest.replace('.', "_")))
}

/// Whether `package` reads as a Kotlin package a library may have: lowercase names (letters, digits, `_`; not
/// starting with a digit) joined by dots, two at least.
pub fn valid(package: &str) -> Result<(), String> {
    let name = |s: &str| {
        s.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
            && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    let names: Vec<&str> = package.split('.').collect();
    if names.len() < 2 {
        return Err(format!(
            "`{package}` isn't a package of a library's own: a reverse domain of two names or more \
             (`com.example.charts`)"
        ));
    }
    if let Some(bad) = names.iter().find(|n| !name(n)) {
        return Err(format!(
            "`{package}` isn't a Kotlin package: `{bad}` isn't a lowercase name (an import's first capitalized name \
             is its class)"
        ));
    }
    Ok(())
}

/// Whether `module` reads as a Rust module's path in its crate (`axis`, `axis::ticks`).
fn valid_module(module: &str) -> bool {
    module.split("::").all(|s| {
        s.starts_with(|c: char| c.is_alphabetic() || c == '_') && s.chars().all(|c| c.is_alphanumeric() || c == '_')
    })
}

/// A package one fragment declares: its `kotlin-package` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declared<'a> {
    /// The record's line in the fragment, from 1.
    pub line: usize,
    pub package: &'a str,
    /// The module of the crate whose package it is (`::`-separated); empty for the crate's own.
    pub module: &'a str,
}

/// What is wrong with the packages one library's fragment declares (`krate`: the fragment's crate, as Rust names
/// it), each error starting with the line of its record (`line 5: …`); none when they keep the rules.
pub fn check_fragment(krate: &str, declared: &[Declared]) -> Vec<String> {
    let mut errors = Vec::new();
    if own_crate(krate) {
        if let Some(d) = declared.first() {
            errors.push(format!(
                "line {}: `{krate}` is one of KompozR's own crates' names (`kompoz`, `kompoz-*`, `kompozr*`): its \
                 Kotlin package is `{}`, it declares none (a third party's library takes another name)",
                d.line,
                own_package(krate)
            ));
        }
        return errors;
    }
    if !declared.iter().any(|d| d.module.is_empty()) {
        errors.push(format!(
            "the library `{krate}` declares no Kotlin package of its own: a `kotlin-package <package>` record \
             (`kotlin-package\\tcom.example.charts\\t`: your reverse domain; the names a Kotlin file imports it by)"
        ));
    }
    let mut packages: BTreeMap<&str, usize> = BTreeMap::new();
    let mut modules: BTreeMap<&str, usize> = BTreeMap::new();
    for d in declared {
        let line = d.line;
        if let Err(e) = valid(d.package) {
            errors.push(format!("line {line}: {e}"));
        } else if let Some(whose) = reserved(d.package) {
            errors.push(format!(
                "line {line}: `{}` is {whose} package: a library declares one of its own (its reverse domain, \
                 `com.example.charts`)",
                d.package
            ));
        }
        if !d.module.is_empty() && !valid_module(d.module) {
            errors.push(format!(
                "line {line}: `{}` isn't a module's path in the crate (`axis`, `axis::ticks`; empty for the crate's \
                 own package)",
                d.module
            ));
        }
        if let Some(other) = packages.insert(d.package, line) {
            errors.push(format!(
                "line {line}: the package `{}` is declared twice (line {other} too): a package is one module's",
                d.package
            ));
        }
        if let Some(other) = modules.insert(d.module, line) {
            let of = if d.module.is_empty() { "the crate".to_string() } else { format!("the module `{}`", d.module) };
            errors.push(format!("line {line}: {of} has two packages (line {other} too): it has one"));
        }
    }
    errors
}

/// A package of a library in a build: one it declares, or a module's under one (`com.example.charts.legend`, the
/// module `legend` of a library declaring `com.example.charts`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Package<'a> {
    pub package: String,
    /// The library having it, as its package names it (`example-charts`).
    pub library: &'a str,
}

/// The packages two libraries of one build both have, as errors naming both libraries; none when every package is
/// one library's.
pub fn clashes(packages: &[Package]) -> Vec<String> {
    both(packages.iter().map(|p| (p.package.as_str(), p.library)), |package, a, b| {
        format!(
            "the Kotlin package `{package}` is two libraries': `{a}` and `{b}` both have it (their fragments' \
             `kotlin-package`): an app can have only one of them, until one takes a package of its own"
        )
    })
}

/// The fully-qualified names (`com.example.charts.LineChart`: (name, library)) two libraries of one build both have,
/// as errors naming both.
pub fn name_clashes<'a>(names: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<String> {
    both(names, |name, a, b| {
        format!(
            "`{name}` is two libraries' name: `{a}` and `{b}` both have it in their Kotlin packages: an app can \
             have only one of them, until one renames it or takes a package of its own"
        )
    })
}

/// `said` of each key two different libraries have, once per pair.
fn both<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>, said: impl Fn(&str, &str, &str) -> String) -> Vec<String> {
    let mut all: Vec<(&str, &str)> = pairs.collect();
    all.sort_unstable();
    all.dedup();
    let mut errors = Vec::new();
    for pair in all.windows(2) {
        let ((key, a), (other, b)) = (pair[0], pair[1]);
        if key == other {
            errors.push(said(key, a, b));
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared<'a>(records: &[(&'a str, &'a str)]) -> Vec<Declared<'a>> {
        records.iter().enumerate().map(|(i, (package, module))| Declared { line: i + 3, package, module }).collect()
    }

    #[test]
    fn kompozrs_own_packages_are_their_crates_names() {
        assert!(own_crate("kompoz") && own_crate("kompoz_ui") && own_crate("kompoz-ui") && own_crate("kompozr-x"));
        assert!(!own_crate("example_charts") && !own_crate("calendar_kompoz") && !own_crate("kompozed"));
        assert_eq!(own_package("kompoz_material3_adaptive"), "dev.kompozr.material3.adaptive");
        assert_eq!(own_package("kompoz-graphics"), "dev.kompozr.graphics");
        assert_eq!(own_crate_named("dev.kompozr.material3.adaptive").as_deref(), Some("kompoz_material3_adaptive"));
        assert_eq!(own_crate_named("dev.kompozr"), None);
        assert_eq!(own_crate_named("com.example.charts"), None);
    }

    #[test]
    fn a_package_is_lowercase_names_of_a_domain() {
        for good in ["com.example.charts", "io.github.someone.calendar_view", "org.x2", "_a.b"] {
            assert_eq!(valid(good), Ok(()), "{good}");
        }
        assert!(valid("charts").unwrap_err().contains("two names or more"));
        for bad in ["com.Example", "com..charts", "com.example.", ".com.example", "com.2x", "com.ex-ample", "com.é"] {
            assert!(valid(bad).unwrap_err().contains("isn't a lowercase name"), "{bad}");
        }
    }

    #[test]
    fn nobody_claims_kompozrs_composes_kotlins_or_androids() {
        assert_eq!(reserved("dev.kompozr"), Some("KompozR's own"));
        assert_eq!(reserved("dev.kompozr.charts"), Some("KompozR's own"));
        assert_eq!(reserved("plyg.kompozr.charts"), Some("KompozR's old root"));
        assert_eq!(reserved("androidx.compose.charts"), Some("Compose's and AndroidX's"));
        assert_eq!(reserved("kotlin.charts"), Some("Kotlin's"));
        assert_eq!(reserved("kotlinx.coroutines"), Some("Kotlin's"));
        assert_eq!(reserved("java.util"), Some("the JVM's and Android's"));
        assert_eq!(reserved("android.graphics"), Some("the JVM's and Android's"));
        for free in ["dev.kompozrx.charts", "dev.other", "androidy.x", "kotliny.x", "com.android.charts"] {
            assert_eq!(reserved(free), None, "{free}");
        }
        let errors = check_fragment(
            "example_charts",
            &declared(&[("com.example.charts", ""), ("dev.kompozr.charts", "a"), ("androidx.charts", "b")]),
        );
        assert_eq!(
            errors,
            [
                "line 4: `dev.kompozr.charts` is KompozR's own package: a library declares one of its own (its \
                 reverse domain, `com.example.charts`)",
                "line 5: `androidx.charts` is Compose's and AndroidX's package: a library declares one of its own \
                 (its reverse domain, `com.example.charts`)"
            ]
        );
    }

    #[test]
    fn a_library_declares_its_package_once_and_each_modules_once() {
        assert!(check_fragment("example_charts", &declared(&[("com.example.charts", "")])).is_empty());
        let subs = declared(&[("com.example.charts", ""), ("com.example.charts.axis", "axis"), ("com.other", "x::y")]);
        assert!(check_fragment("example_charts", &subs).is_empty());
        // (none of its own; a module's only)
        let none = check_fragment("example_charts", &[]);
        assert!(none[0].starts_with("the library `example_charts` declares no Kotlin package of its own"), "{none:?}");
        assert_eq!(check_fragment("example_charts", &declared(&[("com.example.axis", "axis")])).len(), 1);
        // (twice)
        let twice = declared(&[("com.example.charts", ""), ("com.example.charts", "axis"), ("com.example.b", "")]);
        assert_eq!(
            check_fragment("example_charts", &twice),
            [
                "line 4: the package `com.example.charts` is declared twice (line 3 too): a package is one module's",
                "line 5: the crate has two packages (line 3 too): it has one"
            ]
        );
        let module = declared(&[("com.example.charts", ""), ("com.example.a", "axis"), ("com.example.b", "axis")]);
        assert_eq!(
            check_fragment("example_charts", &module),
            ["line 5: the module `axis` has two packages (line 4 too): it has one"]
        );
        // (what doesn't read)
        let bad = declared(&[("com.example.charts", ""), ("com.Example", "axis"), ("com.example.t", "axis.ticks")]);
        let errors = check_fragment("example_charts", &bad);
        assert!(errors[0].starts_with("line 4: `com.Example` isn't a Kotlin package"), "{errors:?}");
        assert!(errors[1].starts_with("line 5: `axis.ticks` isn't a module's path in the crate"), "{errors:?}");
    }

    #[test]
    fn kompozrs_own_crates_declare_none() {
        assert!(check_fragment("kompoz_ui", &[]).is_empty());
        assert_eq!(
            check_fragment("kompoz_charts", &declared(&[("com.example.charts", "")])),
            ["line 3: `kompoz_charts` is one of KompozR's own crates' names (`kompoz`, `kompoz-*`, `kompozr*`): its \
              Kotlin package is `dev.kompozr.charts`, it declares none (a third party's library takes another name)"]
        );
    }

    #[test]
    fn two_libraries_with_one_package_or_one_name_are_named_both() {
        let package = |package: &str, library| Package { package: package.to_string(), library };
        let packages = [
            package("com.example.charts", "example-charts"),
            package("com.example.charts.axis", "example-charts"),
            package("com.example.charts", "other-charts"),
            package("com.example.maps", "example-maps"),
            package("com.example.charts", "example-charts"),
        ];
        assert_eq!(
            clashes(&packages),
            ["the Kotlin package `com.example.charts` is two libraries': `example-charts` and `other-charts` both \
              have it (their fragments' `kotlin-package`): an app can have only one of them, until one takes a \
              package of its own"]
        );
        assert!(clashes(&packages[..2]).is_empty());
        let names = [
            ("com.example.charts.LineChart", "example-charts"),
            ("com.example.charts.axis.Style", "example-charts"),
            ("com.example.charts.axis.Style", "example-axes"),
            ("com.example.charts.LineChart", "example-charts"),
        ];
        assert_eq!(
            name_clashes(names.into_iter()),
            ["`com.example.charts.axis.Style` is two libraries' name: `example-axes` and `example-charts` both \
              have it in their Kotlin packages: an app can have only one of them, until one renames it or takes a \
              package of its own"]
        );
    }
}
