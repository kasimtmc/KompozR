//! (stage 20) The Kotlin packages of the index's crates: KompozR's own by their names (`kompoz_material3` →
//! `dev.kompozr.material3`), another library's the ones its fragment declares (`kotlin-package`: its crate's,
//! `com.example.charts`, and each module's that is a package of its own, `com.example.charts.axis`) — the rules and
//! the naming are kompoz-api-index's `packages`. What [`crate::names`] answers by, and the errors of two libraries of
//! one build with the same package or the same fully-qualified name.

use super::{Index, Kind, flags};
use kompoz_api_index::packages;

impl Index {
    /// The packages `krate`'s fragment declares: (package, module — empty for the crate's own).
    pub fn declared(&self, krate: &str) -> impl Iterator<Item = (&'static str, &'static str)> + use<'_> {
        let krate = krate.to_string();
        self.kotlin_packages.iter().filter(move |(_, k, _)| *k == krate).map(|(p, _, m)| (*p, *m))
    }

    /// Kotlin's package of a crate's names: the one its fragment declares for the crate, else KompozR's rule
    /// (`kompoz_material3_adaptive` → `dev.kompozr.material3.adaptive`).
    pub fn package_of(&self, krate: &str) -> String {
        match self.declared(krate).find(|(_, module)| module.is_empty()) {
            Some((package, _)) => package.to_string(),
            None => packages::own_package(krate),
        }
    }

    /// The module of `krate` that is a declared package of its own and that `module` is, or is under (the longest
    /// such), with its package: `axis::ticks` → (`com.example.charts.axis`, `axis`).
    fn sub_package(&self, krate: &str, module: &str) -> Option<(&'static str, &'static str)> {
        self.declared(krate).filter(|(_, d)| !d.is_empty() && under(module, d)).max_by_key(|(_, d)| d.len())
    }

    /// Kotlin's package of the module `module` (`::`-separated) of a crate: the one declared for it, else its
    /// nearest parent's with the modules below it by their Rust names (`dev.kompozr.ui.platform`;
    /// `com.example.charts.axis.ticks` for `axis::ticks` under a declared `com.example.charts.axis`).
    pub fn package_at(&self, krate: &str, module: &str) -> String {
        if module.is_empty() {
            return self.package_of(krate);
        }
        match self.sub_package(krate, module) {
            Some((package, declared)) if declared.len() == module.len() => package.to_string(),
            Some((package, declared)) => format!("{package}.{}", module[declared.len() + 2..].replace("::", ".")),
            None => format!("{}.{}", self.package_of(krate), module.replace("::", ".")),
        }
    }

    /// The crate and module whose package `package` is: a crate's own (the module empty; KompozR's by its name,
    /// another library's declared), or a module's declared one. The crate is one whose fragment was read, or a
    /// library's the build has that the crate being compiled doesn't depend on.
    pub fn package_named(&self, package: &str) -> Option<(&'static str, &'static str)> {
        if let Some((_, krate, module)) = self.kotlin_packages.iter().find(|(p, _, _)| *p == package) {
            return Some((krate, module));
        }
        let krate = packages::own_crate_named(package)?;
        let at = self.packages.iter().find(|(_, k)| *k == krate)?;
        Some((at.1, ""))
    }

    /// The Rust modules of `krate` the index records `name` in, `::`-separated, sorted: an `outside` or `module`
    /// record's, and a free function's or value's that a public path reaches.
    pub fn modules_of(&self, name: &str, krate: &str) -> Vec<&'static str> {
        let records = || self.outside.iter().chain(self.modules.iter());
        let mut out: Vec<&'static str> =
            records().filter(|(n, k, _)| *n == name && *k == krate).map(|(_, _, m)| *m).collect();
        let start = self.items.partition_point(|i| i.kotlin < name);
        for i in self.items[start..].iter().take_while(|i| i.kotlin == name).filter(|i| {
            i.krate == krate
                && i.owner.is_empty()
                && matches!(i.kind, Kind::Function | Kind::Value | Kind::Overload | Kind::FunInterface)
        }) {
            if i.has(flags::REACHABLE) {
                out.push(i.module);
            }
            out.extend(records().filter(|(n, k, _)| *n == i.rust && *k == krate).map(|(_, _, m)| *m));
        }
        out.retain(|m| !m.is_empty());
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Whether the crate's own package has `name` of it: every name of a crate's is in its package, whatever its
    /// module — but one all of whose modules are in sub-packages the library declares (`AxisStyle` of
    /// `com.example.charts.axis` isn't `com.example.charts`'s).
    pub fn in_crate_package(&self, name: &str, krate: &str) -> bool {
        if !self.declared(krate).any(|(_, module)| !module.is_empty()) {
            return true;
        }
        let modules = self.modules_of(name, krate);
        modules.is_empty() || modules.iter().any(|m| self.sub_package(krate, m).is_none())
    }

    /// The packages a name of `krate`'s is imported by: its crate's ([`Self::in_crate_package`]) first, then each
    /// module's the index records it in.
    pub fn packages_of(&self, name: &str, krate: &str) -> Vec<String> {
        let mut out = Vec::new();
        if self.in_crate_package(name, krate) {
            out.push(self.package_of(krate));
        }
        for module in self.modules_of(name, krate) {
            let package = self.package_at(krate, module);
            if !out.contains(&package) {
                out.push(package);
            }
        }
        out
    }

    /// The library a crate is, as its package names it (`example-charts`); the crate's name where it isn't known.
    pub fn library_name<'a>(&self, krate: &'a str) -> &'a str {
        self.library_names.iter().find(|(k, _)| *k == krate).map_or(krate, |(_, name)| *name)
    }

    /// The errors of the libraries of the build that have the same Kotlin package, or the same fully-qualified
    /// name, each naming both (kompoz-api-index's `packages::clashes` and `name_clashes`). Only libraries declaring
    /// their packages can: KompozR's own are told apart by their crates' names.
    pub(super) fn package_clashes(&self) -> Vec<String> {
        let mut crates: Vec<&'static str> = self.kotlin_packages.iter().map(|(_, k, _)| *k).collect();
        crates.sort_unstable();
        crates.dedup();
        if crates.len() < 2 {
            return Vec::new();
        }
        let mut all = Vec::new();
        let mut names: Vec<(String, &str)> = Vec::new();
        for &krate in &crates {
            let library = self.library_name(krate);
            let package = |package: String| packages::Package { package, library };
            all.extend(self.declared(krate).map(|(p, _)| package(p.to_string())));
            let modules = self.importable.iter().filter(|(k, _)| *k == krate);
            all.extend(modules.map(|(_, m)| package(self.package_at(krate, m))));
            for (name, _) in self.packages.iter().chain(&self.catalog).filter(|(_, k)| *k == krate) {
                names.extend(self.packages_of(name, krate).into_iter().map(|p| (format!("{p}.{name}"), library)));
            }
        }
        let mut errors = packages::clashes(&all);
        errors.extend(packages::name_clashes(names.iter().map(|(n, l)| (n.as_str(), *l))));
        errors
    }
}

/// Whether `module` is `parent` or a module under it.
pub(crate) fn under(module: &str, parent: &str) -> bool {
    module.strip_prefix(parent).is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

#[cfg(test)]
mod tests {
    use crate::index::Index;

    /// A library that isn't KompozR's own, as its fragment says it: its crate's package, its module `axis` a package
    /// of its own, a composable, a class, a function, and two names KompozR has too (`Badge`, the prelude's of
    /// Material 3; `Probe`, the UI's outside the prelude).
    const CHARTS: &str = "kompoz-kotlin-index 1.1\ncrate\texample_charts\n\
        kotlin-package\tcom.example.charts\t\nkotlin-package\tcom.example.charts.axis\taxis\n\
        item\tAxisStyle\tAxisStyle\tFunction\taxis\t\t\tNone\tAxisStyle\tNAMED|REACHABLE\n\
        param\tticks\tticks\ti32\trust\t5\t0\n\
        item\tBadge\tBadge\tFunction\tchart\t\t\tNone\t()\tKOMPOZABLE|NAMED\n\
        param\tcount\tcount\ti32\tnone\t\t0\n\
        item\tLineChart\tLineChart\tFunction\tchart\t\t\tNone\t()\tKOMPOZABLE|NAMED\n\
        param\tpoints\tpoints\tVec<f32>\tnone\t\t0\n\
        item\tniceStep\tnice_step\tFunction\tchart\t\t\tNone\tf32\t\n\
        param\trange\trange\tf32\tnone\t\t0\n\
        package\tAxisStyle\npackage\tBadge\npackage\tLineChart\npackage\tniceStep\npackage\tProbe\n\
        outside\tAxisStyle\taxis\noutside\tBadge\t\noutside\tLineChart\t\noutside\tnice_step\t\noutside\tProbe\t\n";

    const MATERIAL3: &str = "kompoz-kotlin-index 1.1\ncrate\tkompoz_material3\n\
        item\tBadge\tBadge\tFunction\tbadge\t\t\tNone\t()\tKOMPOZABLE|NAMED\n\
        param\tcontent\tcontent\tOption<Box<dyn Fn()>>\trust\tNone\t0\n\
        package\tBadge\n";

    const UI: &str = "kompoz-kotlin-index 1.1\ncrate\tkompoz_ui\n\
        package\tProbe\noutside\tProbe\tplatform\npackage\tClipboardManager\noutside\tClipboardManager\tplatform\n";

    const UMBRELLA: &str = "kompoz-umbrella-index 1\ncrate\tkompoz\n\
        library\tkompoz_ui\tcore\t-\t0\nlibrary\tkompoz_material3\tmaterial3\tmaterial3\t0\n";

    /// The index of an app with Material 3 and the UI, example-charts among its libraries (`present`) or a library
    /// of the build the crate doesn't depend on.
    fn index(present: bool) -> &'static Index {
        let mut ix = Index::default();
        ix.add_library(MATERIAL3, "kompoz-material3").unwrap();
        ix.add_library(UI, "kompoz-ui").unwrap();
        ix.add_umbrella(UMBRELLA).unwrap();
        if present {
            ix.add_library(CHARTS, "example-charts").unwrap();
        } else {
            ix.add_absent(CHARTS, "example-charts").unwrap();
        }
        ix.settle();
        assert_eq!(ix.errors, [] as [&str; 0]);
        Box::leak(Box::new(ix))
    }

    fn translate(ix: &'static Index, text: &str) -> crate::Translation {
        let kompoz = proc_macro2::Ident::new("kompoz", proc_macro2::Span::call_site());
        let opts = crate::Options { paths: crate::Paths::umbrella(&kompoz), ..crate::Options::default() };
        crate::index::with_index(ix, || {
            crate::translate(text, crate::Pos::start(1, 1), &crate::OneSpan::default(), &opts)
        })
    }

    fn messages(ix: &'static Index, text: &str) -> Vec<String> {
        translate(ix, text).diagnostics.iter().map(|d| d.message.clone()).collect()
    }

    fn rust(ix: &'static Index, text: &str) -> String {
        let t = translate(ix, text);
        assert!(t.diagnostics.is_empty(), "{:?}", t.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>());
        t.tokens.to_string().replace(' ', "")
    }

    #[test]
    fn a_librarys_packages_are_the_ones_it_declares() {
        let ix = index(true);
        assert_eq!(ix.package_of("example_charts"), "com.example.charts");
        assert_eq!(ix.package_of("kompoz_material3"), "dev.kompozr.material3");
        assert_eq!(ix.package_at("example_charts", "axis"), "com.example.charts.axis");
        // (a module below a declared one, and one that isn't declared: by their Rust names)
        assert_eq!(ix.package_at("example_charts", "axis::ticks"), "com.example.charts.axis.ticks");
        assert_eq!(ix.package_at("example_charts", "grid"), "com.example.charts.grid");
        assert_eq!(ix.package_at("kompoz_ui", "platform"), "dev.kompozr.ui.platform");
        assert_eq!(ix.package_named("com.example.charts"), Some(("example_charts", "")));
        assert_eq!(ix.package_named("com.example.charts.axis"), Some(("example_charts", "axis")));
        assert_eq!(ix.package_named("dev.kompozr.ui"), Some(("kompoz_ui", "")));
        assert_eq!(ix.package_named("dev.kompozr.example.charts"), None);
        // (a name of a declared sub-package is that package's, not the crate's)
        assert_eq!(ix.packages_of("AxisStyle", "example_charts"), ["com.example.charts.axis"]);
        assert_eq!(ix.packages_of("LineChart", "example_charts"), ["com.example.charts"]);
        assert_eq!(ix.packages_of("ClipboardManager", "kompoz_ui"), ["dev.kompozr.ui", "dev.kompozr.ui.platform"]);
        assert_eq!(ix.library_name("example_charts"), "example-charts");
        crate::index::with_index(ix, || {
            assert_eq!(crate::names::crate_of("com.example.charts"), Some("example_charts"));
            assert_eq!(crate::names::crate_of("com.example.charts.axis"), None, "a module's package, not a crate's");
            assert_eq!(crate::names::package_of("example_charts"), "com.example.charts");
        });
    }

    #[test]
    fn a_librarys_names_are_imported_by_its_packages() {
        let ix = index(true);
        for import in [
            "com.example.charts.LineChart",
            "com.example.charts.*",
            "com.example.charts.niceStep",
            "com.example.charts.axis.AxisStyle",
            "com.example.charts.axis.*",
            "com.example.charts.Badge",
        ] {
            assert_eq!(messages(ix, &format!("import {import}\nfun a() = 1")), [] as [&str; 0], "{import}");
        }
        let said = |import: &str| messages(ix, &format!("import {import}\nfun a() = 1")).join("; ");
        assert_eq!(
            said("com.example.charts.AxisStyle"),
            "`AxisStyle` isn't in `com.example.charts`: use `import com.example.charts.axis.AxisStyle`"
        );
        assert_eq!(
            said("com.example.charts.axis.LineChart"),
            "`LineChart` isn't in `com.example.charts.axis`: use `import com.example.charts.LineChart`"
        );
        assert_eq!(said("com.example.charts.Nope"), "`com.example.charts` has no `Nope`");
        assert_eq!(
            said("com.example.charts"),
            "`import com.example.charts` names a package: import its names (`com.example.charts.*`)"
        );
        // (the package KompozR's rule would have made of the crate's name isn't one)
        assert_eq!(
            said("dev.kompozr.example.charts.LineChart"),
            "`import dev.kompozr.example.charts.LineChart`: no such package of KompozR's: use `import \
             com.example.charts.LineChart`"
        );
        assert_eq!(
            said("androidx.compose.charts.LineChart"),
            "`import androidx.compose.charts.LineChart` is Compose's package: use `import com.example.charts.LineChart`"
        );
    }

    #[test]
    fn a_librarys_items_are_named_by_their_paths() {
        let ix = index(true);
        let chart = rust(ix, "import com.example.charts.LineChart\n@Kompozable fun A() { LineChart(listOf(1f)) }");
        assert!(chart.contains("::example_charts::LineChart"), "{chart}");
        // (no import needed where one item has the name, as a name of KompozR's outside the prelude)
        let bare = rust(ix, "fun a(): Float = niceStep(2f)");
        assert!(bare.contains("::example_charts::nice_step(2_f32)"), "{bare}");
        let axis = rust(ix, "import com.example.charts.axis.AxisStyle\nfun a(): AxisStyle = AxisStyle(ticks = 3)");
        assert!(axis.contains("->::example_charts::axis::AxisStyle"), "{axis}");
    }

    #[test]
    fn a_name_kompozr_has_too_is_the_librarys_by_its_import() {
        let ix = index(true);
        // (the prelude's: Material 3's, written alone — and with the library's wildcard import)
        for imports in ["", "import com.example.charts.*\n", "import dev.kompozr.material3.Badge\n"] {
            let own = rust(ix, &format!("{imports}@Kompozable fun A() {{ Badge() }}"));
            assert!(!own.contains("example_charts"), "{imports}: {own}");
        }
        let theirs = rust(ix, "import com.example.charts.Badge\n@Kompozable fun A() { Badge(3) }");
        assert!(theirs.contains("::example_charts::Badge"), "{theirs}");
        // (outside the prelude in both: the bare name says neither, the error lists both with their packages)
        assert_eq!(
            messages(ix, "fun a(p: Probe) = 1"),
            ["`Probe` is more than one item's name in KompozR: import the one meant, `import \
              com.example.charts.Probe` or `import dev.kompozr.ui.Probe`"]
        );
        assert_eq!(messages(ix, "import com.example.charts.Probe\nfun a(p: Probe) = 1"), [] as [&str; 0]);
        crate::index::with_index(ix, || {
            let said = |name: &str| {
                let all = crate::candidates::of(name);
                let one = |c: &crate::candidates::Candidate| {
                    format!("{}{}", c.import(name), if c.default { " default" } else { "" })
                };
                all.list.iter().map(one).collect::<Vec<_>>()
            };
            assert_eq!(said("Badge"), ["dev.kompozr.material3.Badge default", "com.example.charts.Badge"]);
            assert_eq!(said("LineChart"), ["com.example.charts.LineChart default"]);
            assert_eq!(said("niceStep"), ["com.example.charts.niceStep default"]);
            assert_eq!(said("AxisStyle"), ["com.example.charts.axis.AxisStyle default"]);
            assert_eq!(said("Probe"), ["com.example.charts.Probe", "dev.kompozr.ui.Probe"]);
            assert_eq!(crate::index::outside_prelude("Badge"), None);
            assert_eq!(crate::index::outside_prelude("LineChart"), Some(("example_charts", "")));
        });
    }

    #[test]
    fn a_library_the_crate_doesnt_depend_on_is_what_its_names_need() {
        let ix = index(false);
        let t = translate(ix, "@Kompozable fun A() { LineChart(listOf(1f)) }");
        let said: Vec<&str> = t.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(said, ["`LineChart` needs the `example-charts` library"]);
        assert!(t.diagnostics[0].notes.iter().any(|n| n.message.contains("`example-charts = …`")));
        assert_eq!(
            messages(ix, "import com.example.charts.LineChart\nfun a() = 1"),
            ["`import com.example.charts.LineChart`: `com.example.charts` needs the `example-charts` library"]
        );
        assert_eq!(
            messages(ix, "import com.example.charts.axis.*\nfun a() = 1"),
            ["`import com.example.charts.axis.*`: `com.example.charts.axis` needs the `example-charts` library"]
        );
        crate::index::with_index(ix, || {
            let all = crate::candidates::of("LineChart");
            let [one] = all.list.as_slice() else { panic!("{all:?}") };
            assert_eq!((one.import("LineChart").as_str(), one.default), ("com.example.charts.LineChart", false));
            assert_eq!(one.absent.map(|l| (l.library, l.third_party())), Some(("example-charts", true)));
            // (Material 3's `Badge` stays the name's)
            assert_eq!(crate::candidates::of("Badge").default().map(|c| c.krate), Some("kompoz_material3"));
        });
    }

    #[test]
    fn a_fragment_breaking_the_rules_is_an_error() {
        let refused = |fragment: &str| {
            let mut ix = Index::default();
            let text: &'static str = Box::leak(format!("kompoz-kotlin-index 1.1\n{fragment}").into_boxed_str());
            let e = ix.add_library(text, "").unwrap_err();
            assert!(ix.crates.is_empty() && ix.packages.is_empty() && ix.kotlin_packages.is_empty(), "{e}");
            e
        };
        // (KompozR's, Compose's, Kotlin's and Android's packages aren't another library's to claim)
        for (package, whose) in [
            ("dev.kompozr.charts", "KompozR's"),
            ("androidx.compose.charts", "Compose's"),
            ("kotlin.charts", "Kotlin's"),
            ("android.charts", "Android's"),
        ] {
            let e = refused(&format!("crate\texample_charts\nkotlin-package\t{package}\t\npackage\tA\n"));
            assert!(e.starts_with("line 3: ") && e.contains(package) && e.contains(whose), "{package}: {e}");
        }
        // (a library that isn't KompozR's own must say its package; KompozR's own never do)
        let none = refused("crate\texample_charts\npackage\tA\n");
        assert!(none.contains("kotlin-package"), "{none}");
        let own = refused("crate\tkompoz_charts\nkotlin-package\tcom.example.charts\t\n");
        assert!(own.starts_with("line 3: "), "{own}");
        let twice = refused(
            "crate\texample_charts\nkotlin-package\tcom.example.charts\t\nkotlin-package\tcom.example.charts\taxis\n",
        );
        assert!(twice.starts_with("line 4: "), "{twice}");
    }

    #[test]
    fn two_libraries_of_one_package_are_an_error_naming_both() {
        let other = "kompoz-kotlin-index 1.1\ncrate\tacme_plots\nkotlin-package\tcom.example.charts\t\n\
                     package\tPlot\noutside\tPlot\t\n";
        let mut ix = Index::default();
        ix.add_library(CHARTS, "example-charts").unwrap();
        ix.add_library(other, "acme-plots").unwrap();
        ix.settle();
        let [e] = ix.errors.as_slice() else { panic!("{:?}", ix.errors) };
        assert!(
            e.contains("`com.example.charts`") && e.contains("`acme-plots`") && e.contains("`example-charts`"),
            "{e}"
        );
        // (a library's package another's module is: the same)
        let under = "kompoz-kotlin-index 1.1\ncrate\tacme_plots\nkotlin-package\tcom.example.charts.axis\t\n\
                     package\tPlot\noutside\tPlot\t\n";
        let mut ix = Index::default();
        ix.add_library(CHARTS, "example-charts").unwrap();
        ix.add_library(under, "acme-plots").unwrap();
        ix.settle();
        assert!(
            ix.errors.iter().any(|e| e.contains("`com.example.charts.axis`") && e.contains("`acme-plots`")),
            "{:?}",
            ix.errors
        );
        // (one the crate doesn't depend on counts: the build has both)
        let mut ix = Index::default();
        ix.add_library(CHARTS, "example-charts").unwrap();
        ix.add_absent(other, "acme-plots").unwrap();
        ix.settle();
        assert_eq!(ix.errors.len(), 1, "{:?}", ix.errors);
        // (packages of their own beside each other, one under the other's name: no error)
        let beside = "kompoz-kotlin-index 1.1\ncrate\tacme_plots\nkotlin-package\tcom.example.charts.plots\t\n\
                      package\tPlot\noutside\tPlot\t\n";
        let mut ix = Index::default();
        ix.add_library(CHARTS, "example-charts").unwrap();
        ix.add_library(beside, "acme-plots").unwrap();
        ix.settle();
        assert_eq!(ix.errors, [] as [&str; 0]);
    }
}
