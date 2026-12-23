//! (stage 20, the design's budgets) `cargo xtask budgets [--check | --size [--update]]`: what an app built on
//! KompozR costs, held to the numbers of `xtask/budgets.txt`.
//!
//! A `crates` line is a hard budget: the distinct crates a package builds (`cargo tree -p <package> -e normal,build
//! --prefix none`, the host's; its features after the package, `-` for none) — the counter example on the crates
//! directly, the umbrella's core. `--check` fails when one is over (a dependency added to the core, a default
//! feature leaking in), and says so when one is under (lower the number: a budget only goes down by a commit). Without
//! `--check` the file's numbers are written from what is measured.
//!
//! A `size` line is a hard budget too, per target: a package's release binary, stripped (`cargo build --release -p
//! <package>` for the host, `strip` on a copy), may be at most the recorded bytes plus the line's tolerance (a
//! percentage). `--size` builds and measures the host's lines, prints the size and its delta, and fails above the
//! tolerance; CI's linux job runs it and puts the numbers in the job's summary. The number is a measurement of one
//! toolchain and linker on one kind of machine, so each line says where it was measured (`ci-…` or `local-…`, and the
//! rustc): over the tolerance fails only where the line was measured (CI against a `ci-…` line, a machine of its own
//! against a `local-…` one); elsewhere it is a warning saying how to record that place's number.
//!
//! A `build-seconds` line holds the release build's time `--size` measured (a clean one, or less where a cache had
//! the dependencies) to the recorded seconds times the line's factor. A loaded runner's time is noise, so an excess
//! fails only when it is repeated: where the line was measured (CI), a run over it is a warning, and a failure when
//! the measurement before (this run's earlier attempt, or the branch's earlier run that measured it) was over too
//! (budget_history.rs: each run's measurement kept as a notice annotation of its job, read back through GitHub's API).
//! Elsewhere, and where the history can't be read, an excess is a warning.
//!
//! An `apk` line is a hard budget like `size`: an app's release APK for one ABI, built with Gradle or without it
//! (`kompoz package android -p <package> --abi <abi> --release --gradle|--no-gradle`, the tool's two ways), may be at
//! most the recorded bytes plus the line's tolerance, a failure only where the line was measured. `--apk` builds and
//! measures every `apk` line (CI's android job, where KompozR's prebuilt bridges and Gradle are; the bridges from
//! `target/android-bridges` when it is there, Gradle online on CI only); `--apk --update` writes them.
//!
//! `--size --update` writes the host's `size` and `build-seconds` lines from what it measured, where it runs (the
//! time only from a clean build, no `target/release` before it; an incremental build keeps the time's line): a
//! budget raised on purpose is such a commit, its reason in the commit message (CONTRIBUTING's "Budgets"). CI's number
//! is taken from the job summary, which prints the line to record.
//!
//! A `record` line is a measurement kept for comparison, not checked.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

const BUDGETS: &str = "xtask/budgets.txt";

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    match args {
        [] => crates(root, false),
        ["--check"] => crates(root, true),
        ["--size"] => size(root, false),
        ["--size", "--update"] | ["--update", "--size"] => size(root, true),
        ["--apk"] => apk(root, false),
        ["--apk", "--update"] | ["--update", "--apk"] => apk(root, true),
        _ => Err(format!(
            "budgets: unknown arguments {args:?} (--check, --size, --size --update, --apk, --apk --update)"
        )),
    }
}

fn read(root: &Path) -> Result<String, String> {
    fs::read_to_string(root.join(BUDGETS)).map_err(|e| format!("{BUDGETS}: {e}"))
}

fn write(root: &Path, text: &str) -> Result<(), String> {
    fs::write(root.join(BUDGETS), text).map_err(|e| format!("{BUDGETS}: {e}"))?;
    println!("wrote {BUDGETS}");
    Ok(())
}

/// The `crates` lines: checked (`--check`) or written from what is measured.
fn crates(root: &Path, check: bool) -> Result<(), String> {
    let text = read(root)?;
    let mut out = String::new();
    let mut over = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match Line::parse(line)? {
            Some(Line::Crates) => {
                let [_, package, features, most] = words[..] else { unreachable!() };
                let most: usize = most.parse().map_err(|_| format!("{BUDGETS}: {line}: not a number"))?;
                let n = crate_count(root, package, features)?;
                println!("budgets: {package} ({features}) builds {n} crates (budget {most})");
                if n > most {
                    over.push(format!("{package} ({features}) builds {n} crates, over its budget of {most}"));
                } else if n < most && check {
                    println!(
                        "budgets: {package} ({features}) is under its budget: lower it to {n} (`cargo xtask budgets`)"
                    );
                }
                let _ = writeln!(out, "crates {package} {features} {}", if check { most } else { n });
            }
            _ => {
                let _ = writeln!(out, "{line}");
            }
        }
    }
    if !check && out != text {
        write(root, &out)?;
    }
    if over.is_empty() { Ok(()) } else { Err(over.join("\n")) }
}

/// A line of the file, by its kind (its fields checked).
#[derive(Debug, PartialEq)]
enum Line {
    Crates,
    Size(Size),
    BuildSeconds(BuildSeconds),
    Apk(Apk),
}

/// `apk <package> <abi> <gradle|gradle-free> <bytes> <tolerance %> <where>`.
#[derive(Debug, PartialEq)]
struct Apk {
    package: String,
    abi: String,
    /// Built by Gradle (`gradle`) or by the tool alone (`gradle-free`).
    gradle: bool,
    bytes: u64,
    tolerance: f64,
    place: String,
}

impl Apk {
    fn builder(&self) -> &'static str {
        if self.gradle { "gradle" } else { "gradle-free" }
    }
}

/// `size <package> <target> <bytes> <tolerance %> <where>`.
#[derive(Debug, PartialEq)]
struct Size {
    package: String,
    target: String,
    bytes: u64,
    tolerance: f64,
    place: String,
}

/// `build-seconds <package> <target> <seconds> <warning factor> <where>`.
#[derive(Debug, PartialEq)]
struct BuildSeconds {
    package: String,
    target: String,
    seconds: u64,
    factor: f64,
    place: String,
}

impl Line {
    /// None for a comment, a blank line or a `record`.
    fn parse(line: &str) -> Result<Option<Line>, String> {
        let bad = |what: &str| format!("{BUDGETS}: {line}: {what}");
        let words: Vec<&str> = line.split_whitespace().collect();
        Ok(Some(match words[..] {
            [] => return Ok(None),
            [w, ..] if w.starts_with('#') || w == "record" => return Ok(None),
            ["crates", _, _, most] => {
                most.parse::<usize>().map_err(|_| bad("not a number"))?;
                Line::Crates
            }
            ["size", package, target, bytes, tolerance, place] => Line::Size(Size {
                package: package.to_string(),
                target: target.to_string(),
                bytes: bytes.parse().map_err(|_| bad("the bytes aren't a number"))?,
                tolerance: tolerance.parse().map_err(|_| bad("the tolerance isn't a number"))?,
                place: place.to_string(),
            }),
            ["build-seconds", package, target, seconds, factor, place] => Line::BuildSeconds(BuildSeconds {
                package: package.to_string(),
                target: target.to_string(),
                seconds: seconds.parse().map_err(|_| bad("the seconds aren't a number"))?,
                factor: factor.parse().map_err(|_| bad("the factor isn't a number"))?,
                place: place.to_string(),
            }),
            ["apk", package, abi, builder @ ("gradle" | "gradle-free"), bytes, tolerance, place] => Line::Apk(Apk {
                package: package.to_string(),
                abi: abi.to_string(),
                gradle: builder == "gradle",
                bytes: bytes.parse().map_err(|_| bad("the bytes aren't a number"))?,
                tolerance: tolerance.parse().map_err(|_| bad("the tolerance isn't a number"))?,
                place: place.to_string(),
            }),
            ["apk", ..] => return Err(bad("`apk <package> <abi> gradle|gradle-free <bytes> <tolerance> <where>`")),
            _ => return Err(bad("neither `crates …`, `size …`, `build-seconds …`, `apk …` nor `record …`")),
        }))
    }
}

/// The host's target triple and rustc's version (`rustc -vV`).
fn host() -> Result<(String, String), String> {
    let out = Command::new(std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into()))
        .arg("-vV")
        .output()
        .map_err(|e| format!("rustc -vV: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let field = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)).map(|v| v.trim().to_string());
    Ok((field("host:").ok_or("rustc -vV: no host")?, field("release:").ok_or("rustc -vV: no release")?))
}

/// Where this runs: `ci` on GitHub's runners, else `local`.
fn place_kind() -> &'static str {
    if std::env::var_os("GITHUB_ACTIONS").is_some() { "ci" } else { "local" }
}

/// What `--size` measured for a package.
struct Measured {
    bytes: u64,
    seconds: u64,
    /// The build was a clean one (no release directory before it): its time is comparable to the recorded one.
    clean: bool,
}

/// The release build of `package` for the host, timed; its binary stripped (a copy) and measured.
fn measure(root: &Path, package: &str) -> Result<Measured, String> {
    let target_dir = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), Into::into);
    let clean = !target_dir.join("release").exists();
    let start = Instant::now();
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["build", "--release", "-p", package])
        .current_dir(root)
        .status()
        .map_err(|e| format!("cargo build: {e}"))?;
    let seconds = start.elapsed().as_secs();
    if !status.success() {
        return Err(format!("cargo build --release -p {package} failed"));
    }
    let binary = target_dir.join("release").join(format!("{package}{}", std::env::consts::EXE_SUFFIX));
    let stripped = target_dir.join("release").join(format!("{package}.budget-stripped"));
    let status =
        Command::new("strip").arg("-o").arg(&stripped).arg(&binary).status().map_err(|e| format!("strip: {e}"))?;
    if !status.success() {
        return Err(format!("strip {} failed", binary.display()));
    }
    let bytes = fs::metadata(&stripped).map_err(|e| format!("{}: {e}", stripped.display()))?.len();
    let _ = fs::remove_file(&stripped);
    Ok(Measured { bytes, seconds, clean })
}

/// A size in bytes and MiB.
fn shown(bytes: u64) -> String {
    format!("{bytes} B ({:.2} MiB)", bytes as f64 / (1024.0 * 1024.0))
}

/// `--size`: the host's `size` lines measured, held to their tolerance; with `update` the file rewritten from what
/// was measured.
fn size(root: &Path, update: bool) -> Result<(), String> {
    let text = read(root)?;
    let (target, rustc) = host()?;
    let here = place_kind();
    let place = format!("{here}-rustc-{rustc}");
    let lines: Vec<Option<Line>> = text.lines().map(Line::parse).collect::<Result<_, _>>()?;
    let sizes: Vec<&Size> = lines
        .iter()
        .filter_map(|l| match l {
            Some(Line::Size(s)) if s.target == target => Some(s),
            _ => None,
        })
        .collect();
    if sizes.is_empty() {
        return Err(format!(
            "{BUDGETS}: no `size` line for {target}: add one (`size counter {target} 0 3 -`) and run \
             `cargo xtask budgets --size --update`"
        ));
    }
    let mut failures = Vec::new();
    let mut summary = String::from(
        "### Budgets: release binary size\n\n| package | target | stripped size | budget | delta | tolerance | \
         build time |\n|---|---|---|---|---|---|---|\n",
    );
    let mut measured = Vec::new();
    for s in sizes {
        let m = measure(root, &s.package)?;
        let delta = m.bytes as i64 - s.bytes as i64;
        let percent = if s.bytes == 0 { 0.0 } else { delta as f64 * 100.0 / s.bytes as f64 };
        let limit = (s.bytes as f64 * (1.0 + s.tolerance / 100.0)) as u64;
        println!(
            "budgets: {} ({target}) release, stripped: {} — budget {} ({}), delta {delta:+} B ({percent:+.2}%), \
             tolerance {}% (at most {limit} B)",
            s.package,
            shown(m.bytes),
            shown(s.bytes),
            s.place,
            s.tolerance
        );
        let seconds_line = lines.iter().find_map(|l| match l {
            Some(Line::BuildSeconds(b)) if b.package == s.package && b.target == target => Some(b),
            _ => None,
        });
        let kind = if m.clean { "clean" } else { "incremental: the dependencies built before" };
        let mut time = format!("{} s, {kind}", m.seconds);
        if let Some(b) = seconds_line.filter(|_| !update) {
            let most = (b.seconds as f64 * b.factor) as u64;
            println!(
                "budgets: {} ({target}) release build: {} s, {kind} (recorded {} s, {}; at most {most} s, a failure when \
                 repeated)",
                s.package, m.seconds, b.seconds, b.place
            );
            let _ = write!(time, " (recorded {} s, at most {most} s)", b.seconds);
            let what = format!(
                "{}'s release build took {} s, above {most} s ({} s recorded × {})",
                s.package, m.seconds, b.seconds, b.factor
            );
            if !b.place.starts_with(&format!("{here}-")) {
                if m.seconds > most {
                    warn(&format!("{what}; the time was measured at {}, this is {place}: not a failure here", b.place));
                }
            } else {
                let measure = crate::budget_history::Measure {
                    key: format!("build-seconds {} {target}", s.package),
                    value: m.seconds as f64,
                    limit: most as f64,
                };
                match crate::budget_history::judge(&measure) {
                    crate::budget_history::Verdict::Within => {}
                    crate::budget_history::Verdict::Warning(why) => warn(&format!("{what}: {why}")),
                    crate::budget_history::Verdict::Failure(why) => {
                        let _ = write!(time, " — over twice");
                        failures.push(format!("{what}, {why}: a repeated excess"));
                    }
                }
            }
        }
        let _ = writeln!(
            summary,
            "| {} | {target} | {} | {} ({}) | {delta:+} B ({percent:+.2}%) | {}% | {time} |",
            s.package,
            shown(m.bytes),
            shown(s.bytes),
            s.place,
            s.tolerance
        );
        if m.bytes > limit && !update {
            let what = format!(
                "{}'s release binary ({target}, stripped) is {} B, over its budget of {} B + {}% ({limit} B) by {} B",
                s.package,
                m.bytes,
                s.bytes,
                s.tolerance,
                m.bytes - limit
            );
            // (a number of another place — CI's on a machine of one's own, or the reverse —: a warning)
            if s.place.starts_with(&format!("{here}-")) {
                failures.push(what);
            } else {
                warn(&format!("{what}; the budget was measured at {}, this is {place}: not a failure here", s.place));
            }
        }
        measured.push((s.package.clone(), m));
    }
    let lines_to_record: Vec<String> = measured
        .iter()
        .flat_map(|(package, m)| {
            let tolerance = lines.iter().find_map(|l| match l {
                Some(Line::Size(s)) if &s.package == package && s.target == target => Some(s.tolerance),
                _ => None,
            });
            let old = lines.iter().find_map(|l| match l {
                Some(Line::BuildSeconds(b)) if &b.package == package && b.target == target => Some(b),
                _ => None,
            });
            let factor = old.map_or(1.5, |b| b.factor);
            // (a build's time is recorded from a clean build only: an incremental one's keeps the line)
            let seconds = match old {
                Some(b) if !m.clean => {
                    format!("build-seconds {package} {target} {} {factor} {}", b.seconds, b.place)
                }
                _ => format!("build-seconds {package} {target} {} {factor} {place}", m.seconds),
            };
            [format!("size {package} {target} {} {} {place}", m.bytes, tolerance.unwrap_or(3.0)), seconds]
        })
        .collect();
    let _ = writeln!(
        summary,
        "\nThe lines `cargo xtask budgets --size --update` would record here ({BUDGETS}):\n\n```\n{}\n```",
        lines_to_record.join("\n")
    );
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write as _;
        let mut f =
            fs::OpenOptions::new().append(true).create(true).open(&path).map_err(|e| format!("summary: {e}"))?;
        let _ = f.write_all(summary.as_bytes());
    }
    if update {
        let new = rewrite(&text, &target, &lines_to_record);
        if new != text {
            write(root, &new)?;
        }
        return Ok(());
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{}\n(a growth on purpose: `cargo xtask budgets --size --update` where the line was measured, or the line \
             the CI job's summary prints, its reason in the commit message)",
            failures.join("\n")
        ))
    }
}

/// `--apk`: every `apk` line's APK built by the kompoz tool and measured, held to its tolerance; with `update` the
/// lines rewritten from what was measured.
fn apk(root: &Path, update: bool) -> Result<(), String> {
    let text = read(root)?;
    let (_, rustc) = host()?;
    let here = place_kind();
    let place = format!("{here}-rustc-{rustc}");
    let lines: Vec<Option<Line>> = text.lines().map(Line::parse).collect::<Result<_, _>>()?;
    let apks: Vec<&Apk> = lines
        .iter()
        .filter_map(|l| match l {
            Some(Line::Apk(a)) => Some(a),
            _ => None,
        })
        .collect();
    if apks.is_empty() {
        return Err(format!(
            "{BUDGETS}: no `apk` line: add one (`apk counter arm64-v8a gradle-free 0 3 -`) and run \
             `cargo xtask budgets --apk --update`"
        ));
    }
    let mut failures = Vec::new();
    let mut summary = String::from(
        "### Budgets: release APK size\n\n| package | ABI | built | APK | budget | delta | tolerance |\n\
         |---|---|---|---|---|---|---|\n",
    );
    let mut record = Vec::new();
    for a in apks {
        let bytes = build_apk(root, a)?;
        let delta = bytes as i64 - a.bytes as i64;
        let percent = if a.bytes == 0 { 0.0 } else { delta as f64 * 100.0 / a.bytes as f64 };
        let limit = (a.bytes as f64 * (1.0 + a.tolerance / 100.0)) as u64;
        let what = format!("{} ({}, {}, release)", a.package, a.abi, a.builder());
        println!(
            "budgets: {what} APK: {} — budget {} ({}), delta {delta:+} B ({percent:+.2}%), tolerance {}% (at most \
             {limit} B)",
            shown(bytes),
            shown(a.bytes),
            a.place,
            a.tolerance
        );
        let _ = writeln!(
            summary,
            "| {} | {} | {} | {} | {} ({}) | {delta:+} B ({percent:+.2}%) | {}% |",
            a.package,
            a.abi,
            a.builder(),
            shown(bytes),
            shown(a.bytes),
            a.place,
            a.tolerance
        );
        if bytes > limit && !update {
            let over = format!(
                "{what}'s APK is {bytes} B, over its budget of {} B + {}% ({limit} B) by {} B",
                a.bytes,
                a.tolerance,
                bytes - limit
            );
            if a.place.starts_with(&format!("{here}-")) {
                failures.push(over);
            } else {
                warn(&format!("{over}; the budget was measured at {}, this is {place}: not a failure here", a.place));
            }
        }
        record.push(format!("apk {} {} {} {bytes} {} {place}", a.package, a.abi, a.builder(), a.tolerance));
    }
    let _ = writeln!(
        summary,
        "\nThe lines `cargo xtask budgets --apk --update` would record here ({BUDGETS}):\n\n```\n{}\n```",
        record.join("\n")
    );
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write as _;
        let mut f =
            fs::OpenOptions::new().append(true).create(true).open(&path).map_err(|e| format!("summary: {e}"))?;
        let _ = f.write_all(summary.as_bytes());
    }
    println!("budgets: the lines measured here:\n{}", record.join("\n"));
    if update {
        let new = rewrite_apks(&text, &record);
        if new != text {
            write(root, &new)?;
        }
        return Ok(());
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{}\n(a growth on purpose: `cargo xtask budgets --apk --update` where the line was measured, or the line \
             the CI job's summary prints, its reason in the commit message)",
            failures.join("\n")
        ))
    }
}

/// An `apk` line's APK built (`kompoz package android`, into its own folder of `target/budgets`): its bytes.
fn build_apk(root: &Path, a: &Apk) -> Result<u64, String> {
    let out = root.join("target/budgets").join(format!("{}-{}-{}", a.package, a.abi, a.builder()));
    let _ = fs::remove_dir_all(&out);
    let out_arg = out.to_string_lossy().into_owned();
    let bridges = root.join("target/android-bridges").to_string_lossy().into_owned();
    let mut args = vec!["android", "-p", &a.package, "--abi", &a.abi, "--release", "--out", &out_arg];
    if a.gradle {
        args.push("--gradle");
        // (Gradle's dependencies fetched on CI; a machine of one's own builds from its caches, offline)
        if place_kind() == "ci" {
            args.push("--online");
        }
    } else {
        args.push("--no-gradle");
        if root.join("target/android-bridges").is_dir() {
            args.extend(["--bridges", &bridges]);
        }
    }
    // (the tool's Gradle project for an app of this workspace takes the app's folder for the workspace: the target
    // directory named, the workspace's, where cargo-ndk puts the library)
    let target_dir = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), Into::into);
    crate::tool::run_with(root, "package", &args, &[("CARGO_TARGET_DIR", target_dir.as_os_str())])?;
    let apks: Vec<_> = fs::read_dir(&out)
        .map_err(|e| format!("{}: {e}", out.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "apk"))
        .collect();
    let [apk] = apks.as_slice() else {
        return Err(format!("{}: {} APKs, one expected", out.display(), apks.len()));
    };
    Ok(fs::metadata(apk).map_err(|e| format!("{}: {e}", apk.display()))?.len())
}

/// `text` with the target's `size` and `build-seconds` lines of the measured packages replaced by `new` (each kind
/// where its old line was; a missing one at the end).
fn rewrite(text: &str, target: &str, new: &[String]) -> String {
    rewrite_keyed(text, new, |l: &str| {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w[..] {
            [kind @ ("size" | "build-seconds"), package, t, ..] if t == target => Some(format!("{kind} {package}")),
            _ => None,
        }
    })
}

/// `text` with the `apk` lines of `new` in place of the old lines of the same package, ABI and builder.
fn rewrite_apks(text: &str, new: &[String]) -> String {
    rewrite_keyed(text, new, |l: &str| {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w[..] {
            ["apk", package, abi, builder, ..] => Some(format!("apk {package} {abi} {builder}")),
            _ => None,
        }
    })
}

/// `text` with each line of `new` in place of the old line of the same key (a missing one at the end).
fn rewrite_keyed(text: &str, new: &[String], key: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut placed = std::collections::BTreeSet::new();
    for line in text.lines() {
        match key(line).and_then(|k| new.iter().find(|n| key(n).as_deref() == Some(k.as_str())).map(|n| (k, n))) {
            Some((k, n)) => {
                placed.insert(k);
                let _ = writeln!(out, "{n}");
            }
            None => {
                let _ = writeln!(out, "{line}");
            }
        }
    }
    for n in new {
        if !placed.contains(&key(n).unwrap_or_default()) {
            let _ = writeln!(out, "{n}");
        }
    }
    out
}

/// A warning: GitHub's annotation on CI, a line elsewhere.
fn warn(what: &str) {
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        println!("::warning title=budgets::{what}");
    } else {
        println!("budgets: warning: {what}");
    }
}

/// The distinct crates `cargo tree` lists for a package (normal and build dependencies, the host's).
fn crate_count(root: &Path, package: &str, features: &str) -> Result<usize, String> {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cmd.args(["tree", "-p", package, "-e", "normal,build", "--prefix", "none"]).current_dir(root);
    if features != "-" {
        cmd.args(["--features", features]);
    }
    let out = cmd.output().map_err(|e| format!("cargo tree: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo tree -p {package}: {}", String::from_utf8_lossy(&out.stderr)));
    }
    Ok(count(&String::from_utf8_lossy(&out.stdout)))
}

fn count(tree: &str) -> usize {
    let names: std::collections::BTreeSet<&str> = tree.lines().filter_map(|l| l.split_whitespace().next()).collect();
    names.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crates_are_counted_once() {
        let tree = "counter v0.3.0 (/w/examples/counter)\nlibc v0.2.1\nkompoz-ui v0.3.0 (/w/crates/core/kompoz-ui)\n\
                    libc v0.2.1\nlibc v0.2.1 (*)\n";
        assert_eq!(count(tree), 3);
    }

    #[test]
    fn the_lines_read() {
        assert_eq!(Line::parse("# a comment").unwrap(), None);
        assert_eq!(Line::parse("record x 1 y").unwrap(), None);
        assert_eq!(Line::parse("crates counter - 106").unwrap(), Some(Line::Crates));
        assert_eq!(
            Line::parse("size counter x86_64-unknown-linux-gnu 15935568 3 ci-rustc-1.99.0").unwrap(),
            Some(Line::Size(Size {
                package: "counter".into(),
                target: "x86_64-unknown-linux-gnu".into(),
                bytes: 15935568,
                tolerance: 3.0,
                place: "ci-rustc-1.99.0".into(),
            }))
        );
        assert!(matches!(
            Line::parse("build-seconds counter x86_64-unknown-linux-gnu 186 1.5 local-rustc-1.99.0").unwrap(),
            Some(Line::BuildSeconds(BuildSeconds { seconds: 186, .. }))
        ));
        assert!(Line::parse("size counter x86_64-unknown-linux-gnu many 3 ci").unwrap_err().contains("bytes"));
        assert!(Line::parse("crate counter - 1").is_err());
        assert_eq!(
            Line::parse("apk counter arm64-v8a gradle-free 9000000 3 ci-rustc-1.100.1").unwrap(),
            Some(Line::Apk(Apk {
                package: "counter".into(),
                abi: "arm64-v8a".into(),
                gradle: false,
                bytes: 9000000,
                tolerance: 3.0,
                place: "ci-rustc-1.100.1".into(),
            }))
        );
        assert!(Line::parse("apk counter arm64-v8a maven 1 3 ci").unwrap_err().contains("gradle|gradle-free"));
    }

    #[test]
    fn update_rewrites_the_targets_lines_in_place() {
        let text = "# x\nsize counter x86_64-unknown-linux-gnu 1 3 local-rustc-1\n\
                    size counter aarch64-apple-darwin 7 3 ci-rustc-1\nbuild-seconds counter x86_64-unknown-linux-gnu \
                    10 1.5 local-rustc-1\n";
        let new = [
            "size counter x86_64-unknown-linux-gnu 2 3 ci-rustc-2".to_string(),
            "build-seconds counter x86_64-unknown-linux-gnu 20 1.5 ci-rustc-2".to_string(),
        ];
        assert_eq!(
            rewrite(text, "x86_64-unknown-linux-gnu", &new),
            "# x\nsize counter x86_64-unknown-linux-gnu 2 3 ci-rustc-2\nsize counter aarch64-apple-darwin 7 3 \
             ci-rustc-1\nbuild-seconds counter x86_64-unknown-linux-gnu 20 1.5 ci-rustc-2\n"
        );
        // (a line missing: added)
        let text = "size counter x86_64-unknown-linux-gnu 1 3 local-rustc-1\n";
        assert!(rewrite(text, "x86_64-unknown-linux-gnu", &new).ends_with("20 1.5 ci-rustc-2\n"));
        // (the APKs' lines, by package, ABI and builder)
        let text = "apk counter arm64-v8a gradle 1 3 -\n# x\napk counter arm64-v8a gradle-free 2 3 -\n";
        let new = ["apk counter arm64-v8a gradle-free 5 3 ci-rustc-2".to_string()];
        assert_eq!(
            rewrite_apks(text, &new),
            "apk counter arm64-v8a gradle 1 3 -\n# x\napk counter arm64-v8a gradle-free 5 3 ci-rustc-2\n"
        );
    }
}
