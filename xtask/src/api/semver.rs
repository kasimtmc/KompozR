//! (stage 20) `cargo xtask semver [--base <tag>] [--list]`: cargo-semver-checks' lints on every KompozR package
//! against the last release, beside `cargo xtask api` (CI's api job runs both).
//!
//! The api check compares each public path's signature; cargo-semver-checks knows what a signature doesn't say: an
//! auto trait (`Send`, `Sync`, `Unpin` …) or a trait impl a type lost, an exhaustive struct or enum that gained a
//! field or a variant (or lost `#[non_exhaustive]`'s absence), a trait that gained a required item or became sealed,
//! a `#[must_use]`, `#[repr]` or a function's `const` and `unsafe`, a method moved to a trait … (`cargo semver-checks
//! --list`). Both read the same documentation: the api check's rustdoc JSON of both trees (this one, and the
//! release's extracted from its tag: the baseline revision), under the same feature sets, given to the tool as
//! `--current-rustdoc` and `--baseline-rustdoc` per package configuration. Nothing is built again (its own
//! `--baseline-rev` would build each package's rustdoc of both trees once per configuration, on the stable
//! toolchain), and the feature sets are the umbrella's matrix's, as the packages resolve them.
//!
//! Each failure of a lint is a break, judged as the api check judges its own: a lint saying a path is gone
//! (`*_missing`) is `removed` (`gated` when the path is there with `full`), any other `changed`; one of a path that
//! was `#[deprecated]` in the release is allowed (the break its deprecation announced); any other is acknowledged by `xtask/api-breaks.txt`'s entries of that class, `any`, or one
//! for the lint itself, `semver:<lint> <path pattern> <why>` (which the api check leaves to this task). A lint's
//! warning (not a break) is reported, not judged. A package new since the release has nothing to compare; one with
//! breaks takes a breaking version as with the api check. The report is `target/api/semver-report.txt`, each
//! configuration's output of the tool under `target/api/semver/`.

use super::*;

/// The class of an entry for one of cargo-semver-checks' lints: `semver:<lint>`.
pub const CLASS: &str = "semver:";
/// The cargo-semver-checks CI installs (ci.yml's `CARGO_SEMVER_CHECKS_VERSION`): one that reads the JSON format of
/// [`TOOLCHAIN`]'s rustdoc ([`FORMAT`]). Moving the pinned nightly may need a newer one.
pub const VERSION: &str = "0.52.0";

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let installed = tool_version()?;
    if installed != VERSION {
        println!("semver: cargo-semver-checks {installed} here, {VERSION} in CI (its lints may differ)");
    }
    let Some(p) = Prepared::new(root, args, "semver")? else { return Ok(()) };
    let (pairs, findings, warnings) = lint(root, &p)?;
    finish(root, &p, &pairs, findings, warnings)
}

/// (`cargo xtask versions --propose`) Each package's breaks by the lints: every failure but those `kept` (a
/// deprecated path's break counted: it needs a breaking version too); and how many of them are of paths deprecated
/// in the release.
pub(super) type Counts = BTreeMap<String, usize>;

pub(super) fn breaks(root: &Path, p: &Prepared) -> Result<(Counts, Counts), String> {
    tool_version()?;
    let (_, findings, _) = lint(root, p)?;
    let (mut all, mut deprecated) = (Counts::new(), Counts::new());
    for f in findings.keys().filter(|f| f.class != "kept") {
        let package = f.path[0].replace('_', "-");
        if f.class == "deprecated" {
            *deprecated.entry(package.clone()).or_default() += 1;
        }
        *all.entry(package).or_default() += 1;
    }
    Ok((all, deprecated))
}

/// The package configurations compared (each with the feature sets it is in), the lints' failures and warnings.
type Linted = (
    BTreeMap<(String, String, String), BTreeSet<usize>>,
    BTreeMap<Finding, BTreeSet<usize>>,
    BTreeMap<(String, String), BTreeSet<usize>>,
);

/// The tool on each package configuration of this tree against the release's, its findings judged.
fn lint(root: &Path, p: &Prepared) -> Result<Linted, String> {
    let mut fc = Flattener::new(&p.cur, &p.head);
    let mut fo = Flattener::new(&p.old, &p.release);
    let full = p.cur.graphs.last().cloned().unwrap_or_default();

    // (each package configuration of this tree against the release's, and the feature sets it is in)
    let mut pairs: BTreeMap<(String, String, String), BTreeSet<usize>> = BTreeMap::new();
    let mut new = BTreeSet::new();
    for (i, (gc, go)) in p.cur.graphs.iter().zip(&p.old.graphs).enumerate() {
        for (name, f) in gc {
            match go.get(name) {
                Some(of) => {
                    pairs.entry((name.clone(), f.clone(), of.clone())).or_default().insert(i);
                }
                None if !p.release.pkgs.get(name).is_some_and(|r| r.api) => {
                    new.insert(name.clone());
                }
                None => {}
            }
        }
    }
    if !new.is_empty() {
        println!(
            "semver: new since {}, nothing to compare: {}",
            p.release.label,
            new.iter().cloned().collect::<Vec<_>>().join(", ")
        );
    }
    let out_dir = root.join("target/api/semver");
    let _ = fs::remove_dir_all(&out_dir);
    fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    println!("semver: {} package configurations against {}", pairs.len(), p.release.label);

    let mut findings: BTreeMap<Finding, BTreeSet<usize>> = BTreeMap::new();
    let mut warnings: BTreeMap<(String, String), BTreeSet<usize>> = BTreeMap::new();
    for ((name, f, of), sets) in &pairs {
        let first = *sets.first().expect("a pair has a feature set");
        let (gc, go) = (&p.cur.graphs[first], &p.old.graphs[first]);
        let current = &p.cur.files[&(name.clone(), f.clone())];
        let baseline = &p.old.files[&(name.clone(), of.clone())];
        let output = check(current, baseline)?;
        let file = out_dir.join(format!("{name}@{:016x}.txt", fnv(&format!("{f}|{of}"))));
        fs::write(&file, &output).map_err(|e| format!("{}: {e}", file.display()))?;
        let lints = parse(&output).map_err(|e| format!("semver: {name} ({}): {e}", file.display()))?;
        if lints.is_empty() {
            continue;
        }
        let krate = name.replace('-', "_");
        let o = fo.flatten(name, go, &mut Vec::new());
        let c = fc.flatten(name, gc, &mut Vec::new());
        let all = fc.flatten(name, if full.contains_key(name) { &full } else { gc }, &mut Vec::new());
        for l in lints {
            for line in &l.lines {
                if !l.failure {
                    warnings.entry((l.lint.clone(), format!("{krate}: {line}"))).or_default().extend(sets);
                    continue;
                }
                let gone = l.lint.ends_with("_missing");
                let path = path_of(&krate, line, &if gone { [&*o, &*c] } else { [&*c, &*o] });
                let rel = &path[1..];
                let class = if gone {
                    match (lookup(&o, rel), lookup(&c, rel)) {
                        // (still there, as it was: another package's item re-exported now, which the tool doesn't
                        // follow; there as something else: the api check's `changed`)
                        (Some(was), Some(is)) if was.kind == is.kind && was.sig == is.sig => "kept",
                        _ if deprecated(&o, rel) => "deprecated",
                        (Some(_), Some(_)) => "changed",
                        _ if present(&all, rel) => "gated",
                        _ => "removed",
                    }
                } else if deprecated(&o, rel) {
                    "deprecated"
                } else {
                    "changed"
                };
                let finding = Finding { path, lint: l.lint.clone(), class, line: line.clone() };
                findings.entry(finding).or_default().extend(sets);
            }
        }
    }
    Ok((pairs, findings, warnings))
}

/// A failure of a lint at a path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Finding {
    path: Vec<String>,
    lint: String,
    /// `removed`, `gated`, `changed`; allowed: `deprecated` (a break of a path `#[deprecated]` in the release),
    /// `kept` (the tool sees a path gone that is there as it was: another package's item re-exported now).
    class: &'static str,
    /// The tool's line.
    line: String,
}

/// The installed cargo-semver-checks' version.
fn tool_version() -> Result<String, String> {
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["semver-checks", "--version"])
        .output()
        .map_err(|e| format!("cargo: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    match text.trim().strip_prefix("cargo-semver-checks ") {
        Some(v) if out.status.success() => Ok(v.trim().to_string()),
        _ => Err(format!(
            "semver: cargo-semver-checks isn't installed: `cargo install cargo-semver-checks --version {VERSION} \
             --locked`"
        )),
    }
}

/// The tool on one package configuration: its output (it fails when a lint fails; that is read, not an error).
fn check(current: &Path, baseline: &Path) -> Result<String, String> {
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["semver-checks", "check-release", "--color", "never"])
        // (every break reported whatever the package's version says: the version is judged apart, as the api check
        // judges it)
        .args(["--release-type", "minor"])
        .arg("--current-rustdoc")
        .arg(current)
        .arg("--baseline-rustdoc")
        .arg(baseline)
        .output()
        .map_err(|e| format!("cargo semver-checks: {e}"))?;
    Ok(format!("{}{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout)))
}

/// A lint that failed (or warned) and its lines (`Failed in:`).
#[derive(Debug, PartialEq, Eq)]
struct Lint {
    lint: String,
    failure: bool,
    lines: Vec<String>,
}

/// The tool's output read: `--- failure <lint>: … ---` (or `warning`), then the lines after `Failed in:` up to an
/// empty line. An output without its summary is the tool failing.
fn parse(output: &str) -> Result<Vec<Lint>, String> {
    if !output.lines().any(|l| l.trim_start().starts_with("Summary ")) {
        return Err(format!("cargo semver-checks failed:\n{}", output.trim()));
    }
    let mut lints: Vec<Lint> = Vec::new();
    let mut in_lines = false;
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("--- ") {
            in_lines = false;
            let (level, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            let lint = rest.split(':').next().unwrap_or_default().trim().to_string();
            if matches!(level, "failure" | "warning") && !lint.is_empty() {
                lints.push(Lint { lint, failure: level == "failure", lines: Vec::new() });
            }
        } else if line.trim() == "Failed in:" {
            in_lines = true;
        } else if line.trim().is_empty() {
            in_lines = false;
        } else if in_lines && let Some(l) = lints.last_mut() {
            l.lines.push(line.trim().to_string());
        }
    }
    Ok(lints)
}

/// What a line of a lint names: the package's path, when the tool writes it (`enum kompoz::Icons::Outlined,
/// previously in file …`), or the last segments of one (`field Surface.gpu_only in …`, `field hlsl of struct
/// ShaderCode, …`, `method m of trait T, …`, `variant E::V 3 -> 4 in …`, `variant E:V in …`, `NAME in file …`); a
/// trait impl a type lost (`type T is no longer Sync, …`, `type T no longer derives Copy, …`) as the api check names
/// it, the type's `impl Sync` member.
#[derive(Debug, PartialEq, Eq)]
enum Named {
    Path(Vec<String>),
    Tail(Vec<String>),
}

fn named(krate: &str, line: &str) -> Named {
    // (the place cut off: `, previously in file <file>`, ` in file <file>`, ` in <file>`)
    let text = line.split(", previously in file").next().unwrap_or(line);
    let text = text.rfind(" in ").map_or(text, |i| &text[..i]);
    let words: Vec<&str> = text.split_whitespace().map(|w| w.trim_matches(|c| c == ',' || c == ':')).collect();
    let own = format!("{krate}::");
    let segments = |w: &str| -> Vec<String> {
        // (`a::b`, `Type.field`, and the tool's `Enum:Variant` alike)
        w.split([':', '.']).filter(|s| !s.is_empty()).map(String::from).collect()
    };
    // (`type T is no longer Send`, `type T no longer derives Copy`: T's impl of the trait, as the api check names a
    // trait impl, `impl Send`)
    if let Some(i) = words.iter().position(|w| *w == "longer")
        && i >= 2
        && words[i - 1] == "no"
        && words.first() == Some(&"type")
    {
        let rest = &words[i + 1..];
        let rest = if matches!(rest.first(), Some(&("derives" | "implements"))) { &rest[1..] } else { rest };
        if let Some(t) = rest.first() {
            let ty = words[1];
            let mut path = segments(ty);
            path.push(format!("impl {t}"));
            return if ty.starts_with(&own) { Named::Path(path) } else { Named::Tail(path) };
        }
    }
    if let Some(w) = words.iter().find(|w| w.starts_with(&own)) {
        return Named::Path(w.split("::").map(String::from).collect());
    }
    // (`<kind> <member> of <kind> <owner>`; not `T::m now takes 1 instead of 3 parameters`)
    const KINDS: [&str; 9] = ["struct", "enum", "union", "trait", "type", "impl", "function", "method", "variant"];
    if let Some(i) = words.iter().position(|w| *w == "of")
        && i >= 1
        && words.get(i + 1).is_some_and(|k| KINDS.contains(k))
        && let Some(owner) = words.get(i + 2)
    {
        let mut tail = segments(owner);
        tail.push(words[i - 1].to_string());
        return Named::Tail(tail);
    }
    let word = words.iter().find(|w| w.contains(':') || w.contains('.')).or(words.last()).copied().unwrap_or_default();
    Named::Tail(segments(word))
}

/// A line's path in the package: the one it names, or the shortest path of these flattened ones (the api check's:
/// the release's for a lint saying a path is gone, this tree's for another) that ends with its segments (an item's,
/// or an item's and its member's); the segments under the package where none does.
fn path_of(krate: &str, line: &str, flats: &[&Flat]) -> Vec<String> {
    let tail = match named(krate, line) {
        Named::Path(p) => return p,
        Named::Tail(t) => t,
    };
    let found = flats.iter().find_map(|flat| {
        let mut best: Option<Vec<String>> = None;
        for (k, (n, _)) in flat.iter() {
            let candidate = if k.ends_with(&tail) {
                Some(k.clone())
            } else if let Some((last, owner)) = tail.split_last()
                && !owner.is_empty()
                && k.ends_with(owner)
                && n.members.contains_key(last)
            {
                Some([k.clone(), vec![last.clone()]].concat())
            } else {
                None
            };
            if let Some(c) = candidate
                && best.as_ref().is_none_or(|b| (c.len(), &c) < (b.len(), b))
            {
                best = Some(c);
            }
        }
        best
    });
    // (else the member under its owner's path, where the owner is found without it: an impl neither tree's
    // documentation lists)
    let found = found.or_else(|| {
        let (last, owner) = tail.split_last()?;
        let owner = flats.iter().find_map(|flat| {
            flat.keys().filter(|k| !owner.is_empty() && k.ends_with(owner)).min_by_key(|k| (k.len(), *k)).cloned()
        })?;
        Some([owner, vec![last.clone()]].concat())
    });
    let mut path = vec![krate.to_string()];
    path.extend(found.unwrap_or(tail));
    path
}

/// The node at a package's path, or the member (a field, a variant, a method) its last segment names.
fn lookup<'a>(flat: &'a Flat, path: &[String]) -> Option<&'a Entry> {
    if let Some((n, _)) = flat.get(path) {
        return Some(&n.entry);
    }
    let (last, parent) = path.split_last()?;
    flat.get(parent).and_then(|(n, _)| n.members.get(last))
}

fn present(flat: &Flat, path: &[String]) -> bool {
    lookup(flat, path).is_some()
}

/// `#[deprecated]` in the release: it, or the item it is a member of.
fn deprecated(flat: &Flat, path: &[String]) -> bool {
    lookup(flat, path).is_some_and(|e| e.deprecated)
        || path.split_last().is_some_and(|(_, parent)| flat.get(parent).is_some_and(|(n, _)| n.entry.deprecated))
}

/// The first entry acknowledging a finding: its class's, `any`, or its lint's. A path gone is acknowledged by a
/// `removed` or a `gated` entry alike: which one it is comes from finding the tool's path in the api check's, and a
/// path the tool writes another way (a member under its type's name) isn't found.
fn acknowledged(acks: &Acks, f: &Finding) -> Option<usize> {
    let lint = format!("{CLASS}{}", f.lint);
    acks.entries.iter().position(|a| {
        (a.class == "any"
            || a.class == f.class
            || (matches!(f.class, "removed" | "gated") && matches!(a.class.as_str(), "removed" | "gated"))
            || a.class == lint)
            && matches(&a.pattern, &f.path)
    })
}

fn finish(
    root: &Path,
    p: &Prepared,
    pairs: &BTreeMap<(String, String, String), BTreeSet<usize>>,
    findings: BTreeMap<Finding, BTreeSet<usize>>,
    warnings: BTreeMap<(String, String), BTreeSet<usize>>,
) -> Result<(), String> {
    let mut compared: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for ((name, _, _), sets) in pairs {
        compared.entry(name).or_default().extend(sets);
    }
    let where_ = |package: &str, sets: &BTreeSet<usize>| {
        if sets.len() >= compared.get(package).map(BTreeSet::len).unwrap_or(0) {
            return String::new();
        }
        let names: Vec<String> = sets.iter().take(4).map(|i| combo_name(&p.combos[*i])).collect();
        let more = if sets.len() > 4 { format!(" and {} more", sets.len() - 4) } else { String::new() };
        format!(" [with {}{more}]", names.join("; "))
    };
    let mut text = String::new();
    let mut used = vec![0usize; p.acks.entries.len()];
    let mut unacknowledged = Vec::new();
    let mut breaking: BTreeMap<String, usize> = BTreeMap::new();
    let mut deprecated_removals = 0;
    let mut kept = 0;
    for (f, sets) in &findings {
        let package = f.path[0].replace('_', "-");
        let line = format!("{} {} ({}): {}{}", f.path.join("::"), f.lint, f.class, f.line, where_(&package, sets));
        if f.class == "kept" {
            kept += 1;
            let _ = writeln!(
                text,
                "{line}    (there as it was: another package's item re-exported, not followed by the tool)"
            );
            continue;
        }
        *breaking.entry(package).or_default() += 1;
        let verdict = if f.class == "deprecated" {
            deprecated_removals += 1;
            "deprecated".to_string()
        } else if let Some(a) = acknowledged(&p.acks, f) {
            used[a] += 1;
            format!("{BREAKS}:{}", p.acks.entries[a].line)
        } else {
            unacknowledged.push(line.clone());
            "NOT ACKNOWLEDGED".to_string()
        };
        let _ = writeln!(text, "{line}    ({verdict})");
    }
    let _ = writeln!(text, "\nWarnings (not breaks):");
    for ((lint, line), sets) in &warnings {
        let package = line.split(':').next().unwrap_or_default().replace('_', "-");
        let _ = writeln!(text, "  {lint}: {line}{}", where_(&package, sets));
    }
    let out = root.join("target/api/semver-report.txt");
    fs::write(&out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
    let rel = out.strip_prefix(root).unwrap_or(&out).display().to_string();
    println!(
        "semver: {} breaks against {} ({} acknowledged, {} deprecated in the release and removed or changed, {} not \
         acknowledged; {kept} paths the tool saw gone are there as they were), {} warnings; every one in {rel}",
        findings.len() - kept,
        p.release.label,
        findings.len() - kept - unacknowledged.len() - deprecated_removals,
        deprecated_removals,
        unacknowledged.len(),
        warnings.len()
    );
    let mut errors = Vec::new();
    versions("semver", &breaking, &p.head, &p.release, "cargo-semver-checks breaks", &mut errors);
    for (a, n) in p.acks.entries.iter().zip(&used).filter(|(a, _)| a.class.starts_with(CLASS)) {
        if *n == 0 {
            errors.push(format!(
                "{BREAKS}:{}: `{} {}` acknowledges nothing: remove it ({})",
                a.line,
                a.class,
                a.pattern.join("::"),
                a.reason
            ));
        }
    }
    if !unacknowledged.is_empty() {
        let shown = 200.min(unacknowledged.len());
        errors.push(format!(
            "{} cargo-semver-checks breaks against {} not acknowledged: keep the API (deprecate first), or acknowledge \
             them in {BREAKS} (`<removed|gated|changed|any> <path pattern> <why>`, or for the lint alone \
             `{CLASS}<lint> <path pattern> <why>`) for a breaking release (`cargo semver-checks --explain <lint>` \
             says what each means):\n  {}{}",
            unacknowledged.len(),
            p.release.label,
            unacknowledged[..shown].join("\n  "),
            if shown < unacknowledged.len() {
                format!("\n  … and {} more ({rel})", unacknowledged.len() - shown)
            } else {
                String::new()
            }
        ));
    }
    if errors.is_empty() { Ok(()) } else { Err(format!("semver:\n{}", errors.join("\n"))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = "    Checking <unknown> v0.3.0 -> v0.3.0 (assume minor change)
     Checked [   0.008s] 208 checks: 206 pass, 2 fail, 1 warn, 71 skip

--- failure enum_missing: pub enum removed or renamed ---

Description:
A publicly-visible enum cannot be imported by its prior path.
        ref: https://doc.rust-lang.org/cargo/reference/semver.html#item-remove
       impl: https://github.com/obi1kenobi/cargo-semver-checks/tree/v0.52.0/src/lints/enum_missing.ron

Failed in:
  enum kompoz::Icons::Outlined, previously in file crates/core/kompoz/src/lib.rs:353
  enum kompoz::prelude::Icons::Rounded, previously in file crates/core/kompoz/src/lib.rs:364

--- failure auto_trait_impl_removed: auto trait no longer implemented ---

Failed in:
  type Modifier is no longer Send, in crates/core/kompoz-ui/src/modifier.rs:10

--- warning function_marked_deprecated: function #[deprecated] added ---

Failed in:
  function kompoz::old in file crates/core/kompoz/src/lib.rs:5

     Summary semver requires new major version: 2 major and 0 minor checks failed
";

    #[test]
    fn the_tools_output_is_read() {
        let lints = parse(OUTPUT).unwrap();
        assert_eq!(lints.len(), 3);
        assert_eq!(lints[0].lint, "enum_missing");
        assert!(lints[0].failure);
        assert_eq!(lints[0].lines.len(), 2);
        assert_eq!(lints[1].lines, ["type Modifier is no longer Send, in crates/core/kompoz-ui/src/modifier.rs:10"]);
        assert!(!lints[2].failure);
        assert!(parse("error: the rustdoc JSON's format isn't supported").is_err(), "no summary: the tool failed");
    }

    #[test]
    fn a_lines_path_is_found() {
        let p = |s: &str| s.split("::").map(String::from).collect::<Vec<_>>();
        let t = |s: &str| Named::Tail(p(s));
        assert_eq!(
            named(
                "kompoz",
                "enum kompoz::prelude::Icons::Rounded, previously in file crates/core/kompoz/src/lib.rs:364"
            ),
            Named::Path(p("kompoz::prelude::Icons::Rounded"))
        );
        assert_eq!(
            named(
                "kompoz_gpu",
                "function kompoz_gpu::device::has_backend in file crates/core/kompoz-gpu/src/device/mod.rs:94"
            ),
            Named::Path(p("kompoz_gpu::device::has_backend"))
        );
        assert_eq!(
            named("kompoz_gpu", "field Surface.gpu_only in crates/core/kompoz-gpu/src/device/mod.rs:675"),
            t("Surface::gpu_only")
        );
        assert_eq!(
            named("kompoz_gpu", "field hlsl of struct ShaderCode, previously in file x.rs:222"),
            t("ShaderCode::hlsl")
        );
        assert_eq!(
            named("kompoz_ui", "method camera of trait PlatformCallbacks, previously in file x.rs:612"),
            t("PlatformCallbacks::camera")
        );
        assert_eq!(
            named(
                "kompoz_gpu",
                "variant GpuBackend::Software 3 -> 4 in crates/core/kompoz-gpu/src/device/choice.rs:35"
            ),
            t("GpuBackend::Software")
        );
        assert_eq!(named("kompoz_ui", "LocalCamera in file crates/kompoz-ui/src/camera.rs:195"), t("LocalCamera"));
        // (cargo-semver-checks 0.52's other forms: an enum's variant with one colon, a method's parameters, an impl)
        assert_eq!(named("kompoz_ui", "variant PointerIcon:Hidden in crates/x.rs:189"), t("PointerIcon::Hidden"));
        assert_eq!(
            named("kompoz_ui", "Painter::on_draw now takes 1 instead of 3 parameters, in file crates/x.rs:50"),
            t("Painter::on_draw")
        );
        let imp = |ty: &str, tr: &str| Named::Tail(vec![ty.to_string(), format!("impl {tr}")]);
        assert_eq!(named("kompoz_ui", "type Modifier is no longer Send, in crates/x.rs:10"), imp("Modifier", "Send"));
        assert_eq!(
            named("kompoz_ui", "type ColorPainter no longer derives Copy, in crates/x.rs:269"),
            imp("ColorPainter", "Copy")
        );

        let node = |members: &[&str]| {
            let entry = |kind| Entry { kind, sig: String::new(), deprecated: false };
            (
                Rc::new(Node {
                    entry: entry("struct"),
                    members: members.iter().map(|m| (m.to_string(), entry("field"))).collect(),
                }),
                false,
            )
        };
        let mut flat = Flat::new();
        flat.insert(p("device::Surface"), node(&["gpu_only"]));
        flat.insert(p("Surface"), node(&["gpu_only"]));
        flat.insert(p("camera::LocalCamera"), node(&[]));
        let line = "field Surface.gpu_only in crates/core/kompoz-gpu/src/device/mod.rs:675";
        assert_eq!(path_of("kompoz_gpu", line, &[&flat]), p("kompoz_gpu::Surface::gpu_only"), "the shortest");
        assert_eq!(path_of("kompoz_ui", "LocalCamera in file x.rs:1", &[&flat]), p("kompoz_ui::camera::LocalCamera"));
        assert_eq!(path_of("kompoz_ui", "Gone in file x.rs:1", &[&flat]), p("kompoz_ui::Gone"));
        let line = "type Surface is no longer Sync, in x.rs:1";
        let mut with_impl = flat.clone();
        with_impl.insert(p("Surface"), node(&["gpu_only", "impl Sync"]));
        assert_eq!(
            path_of("kompoz_gpu", line, &[&flat, &with_impl]),
            p("kompoz_gpu::Surface::impl Sync"),
            "the release's"
        );
        assert_eq!(path_of("kompoz_gpu", line, &[&flat]), p("kompoz_gpu::Surface::impl Sync"), "its owner's");
    }

    #[test]
    fn findings_are_acknowledged_by_class_or_lint() {
        let acks = Acks::parse(
            "base v0.3.0\nremoved kompoz::Icons::** the themes are features\n\
             semver:auto_trait_impl_removed kompoz_ui::Modifier it holds a callback now\n",
        )
        .unwrap();
        let f = |path: &str, lint: &str, class| Finding {
            path: path.split("::").map(String::from).collect(),
            lint: lint.into(),
            class,
            line: String::new(),
        };
        assert_eq!(acknowledged(&acks, &f("kompoz::Icons::Outlined", "enum_missing", "removed")), Some(0));
        assert_eq!(acknowledged(&acks, &f("kompoz::Icons::Outlined", "enum_missing", "gated")), Some(0));
        assert_eq!(acknowledged(&acks, &f("kompoz::Icons::Outlined", "struct_marked_non_exhaustive", "changed")), None);
        assert_eq!(acknowledged(&acks, &f("kompoz_ui::Modifier", "auto_trait_impl_removed", "changed")), Some(1));
        assert!(Acks::parse("base v1\nsemver: a::b why\n").is_err(), "a lint is named");
    }

    #[test]
    fn ci_installs_this_version() {
        let ci = include_str!("../../../.github/workflows/ci.yml");
        assert!(
            ci.contains(&format!("CARGO_SEMVER_CHECKS_VERSION: \"{VERSION}\"")),
            "ci.yml's CARGO_SEMVER_CHECKS_VERSION is {VERSION}"
        );
    }
}
