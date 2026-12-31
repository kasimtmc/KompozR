//! (stage 20) `cargo xtask fuzz list | run [<target>… | --group <group>… | --all] [--time <seconds>] [--sanitizer
//! <name>] [-- <libFuzzer's arguments>…] | --check`: the fuzz targets of fuzz/ (cargo-fuzz, libFuzzer), run one at a
//! time for a bounded time each, their seed corpora made from the repository's test fixtures first.
//!
//! - fuzz/ is a workspace of its own: no other build builds it. Its lock file is the workspace's own, copied in
//!   (and kept git-ignored), so the crates it fuzzes are built at the versions the workspace tests; cargo adds
//!   libfuzzer-sys to it.
//! - A target needs its group's feature (`required-features`): a group builds only the crates it fuzzes.
//! - The corpus of a target is fuzz/corpus/<target>/ (git-ignored; CI keeps it in its cache): the seeds of
//!   [`TARGETS`]' fixtures copied in where missing, then whatever the fuzzer finds. fuzz/seeds/<target>/ (committed,
//!   small) is read too. Crashes are written to fuzz/artifacts/<target>/.
//! - Runs on the CI's pinned nightly ([`TOOLCHAIN`], ci.yml's `RUST_NIGHTLY`; `KOMPOZ_FUZZ_TOOLCHAIN` names another,
//!   and where the pinned one isn't installed, `nightly`), with AddressSanitizer (`--sanitizer none` for speed) and
//!   debug assertions (overflow checks), each input at most 2 GB and 60 s (`-rss_limit_mb`, `-timeout`).
//! - A target that crashes doesn't stop the others; the command fails at the end, naming each crash's file
//!   (`cargo +<the nightly> fuzz run --fuzz-dir fuzz <target> --features <group> <file>` runs it again).

use std::path::{Path, PathBuf};
use std::process::Command;

/// The nightly the targets are built with: ci.yml's `RUST_NIGHTLY` (`cargo xtask affected --check` holds it to it).
pub(crate) const TOOLCHAIN: &str = "nightly-2026-11-13";

/// The toolchain fuzzing runs on: `KOMPOZ_FUZZ_TOOLCHAIN`, else [`TOOLCHAIN`] if installed, else `nightly`.
fn toolchain() -> String {
    crate::web_gpu_test::pinned_nightly("KOMPOZ_FUZZ_TOOLCHAIN", TOOLCHAIN)
}

/// A fuzz target: its name (fuzz/fuzz_targets/<name>.rs), its group (the fuzz crate's feature it needs) and the
/// fixtures its seeds are made from.
pub(crate) struct Target {
    pub name: &'static str,
    pub group: &'static str,
    pub seeds: &'static [Seeds],
}

/// Files under `dir` (relative to the workspace's root, searched through) whose names end with one of `suffixes`,
/// at most `max` bytes each.
pub(crate) struct Seeds {
    pub dir: &'static str,
    pub suffixes: &'static [&'static str],
    pub max: u64,
}

const KOTLIN: &[Seeds] = &[
    Seeds { dir: "crates/core/kompoz-kotlin/tests", suffixes: &[".kr"], max: 32 << 10 },
    Seeds { dir: "examples", suffixes: &[".kr"], max: 32 << 10 },
    Seeds { dir: "docs/guide/examples", suffixes: &[".kr"], max: 32 << 10 },
];
const XML: &[Seeds] = &[
    Seeds { dir: "crates/libs/kompoz-resources/tests", suffixes: &[".xml", ".svg"], max: 32 << 10 },
    Seeds { dir: "crates/libs/kompoz-animation-graphics/tests", suffixes: &[".xml"], max: 32 << 10 },
];
const SVG: &[Seeds] = &[
    Seeds { dir: "crates/libs/kompoz-resources/tests", suffixes: &[".svg"], max: 32 << 10 },
    Seeds { dir: "examples", suffixes: &[".svg"], max: 32 << 10 },
];
const IMAGES: &[Seeds] = &[
    Seeds {
        dir: "crates/core/kompoz-graphics/tests",
        suffixes: &[".png", ".jpg", ".gif", ".bmp", ".webp", ".heic", ".avif"],
        max: 16 << 10,
    },
    Seeds { dir: "crates/libs/kompoz-coil/tests", suffixes: &[".png", ".jpg", ".gif", ".webp"], max: 16 << 10 },
];
const MEDIA: &str = "crates/libs/kompoz-media/tests/media";
const CONTAINERS: &[Seeds] = &[Seeds {
    dir: MEDIA,
    suffixes: &[
        ".mp4", ".mkv", ".webm", ".m4s", ".ts", ".mpg", ".flv", ".wmv", ".avi", ".ogg", ".ogv", ".wav", ".flac",
        ".mp3", ".ivf", ".ape",
    ],
    max: 64 << 10,
}];

/// The fuzz targets, as fuzz/Cargo.toml's `[[bin]]`s (`--check` holds them to it).
pub(crate) const TARGETS: &[Target] = &[
    Target { name: "kotlin_parse", group: "kotlin", seeds: KOTLIN },
    Target { name: "kotlin_translate", group: "kotlin", seeds: KOTLIN },
    // (stage 20; fuzz/seeds/json: documents of every kind of value, escapes, numbers' edges)
    Target { name: "json", group: "json", seeds: &[] },
    // (fuzz/seeds/dbus_message: a few messages as the bus sends them)
    Target { name: "dbus_message", group: "linux", seeds: &[] },
    Target { name: "wayland_events", group: "linux", seeds: &[] },
    Target { name: "xml", group: "graphics", seeds: XML },
    Target { name: "vector_drawable", group: "graphics", seeds: XML },
    Target { name: "svg", group: "graphics", seeds: SVG },
    // (fuzz/seeds/path_data: path data of every command)
    Target { name: "path_data", group: "graphics", seeds: &[] },
    Target { name: "image", group: "graphics", seeds: IMAGES },
    Target { name: "image_size", group: "graphics", seeds: IMAGES },
    Target {
        name: "av1",
        group: "codecs",
        seeds: &[Seeds { dir: "crates/libs/kompoz-av1/tests/data", suffixes: &[".ivf", ".obu"], max: 16 << 10 }],
    },
    Target {
        name: "vp8",
        group: "codecs",
        seeds: &[Seeds { dir: "crates/libs/kompoz-vpx/tests/data", suffixes: &[".ivf"], max: 64 << 10 }],
    },
    Target {
        name: "vp9",
        group: "codecs",
        seeds: &[Seeds { dir: "crates/libs/kompoz-vpx/tests/data", suffixes: &[".ivf"], max: 64 << 10 }],
    },
    Target {
        name: "theora",
        group: "codecs",
        seeds: &[
            Seeds { dir: "crates/libs/kompoz-theora/tests/data", suffixes: &[".ogv"], max: 64 << 10 },
            Seeds { dir: MEDIA, suffixes: &[".ogv"], max: 64 << 10 },
        ],
    },
    // (fuzz/seeds/opus: an OpusHead and packets of each mode)
    Target { name: "opus", group: "codecs", seeds: &[] },
    Target { name: "vorbis", group: "codecs", seeds: &[Seeds { dir: MEDIA, suffixes: &[".ogg"], max: 64 << 10 }] },
    Target { name: "mp3", group: "codecs", seeds: &[Seeds { dir: MEDIA, suffixes: &[".mp3"], max: 64 << 10 }] },
    Target { name: "flac", group: "codecs", seeds: &[Seeds { dir: MEDIA, suffixes: &[".flac"], max: 64 << 10 }] },
    // (stage 21) ALAC, WavPack, Monkey's Audio, DSD: no seed files of their raw packets (the fuzzer builds them from
    // the targets' own layout); the containers' files seed media_demux
    Target { name: "alac", group: "codecs", seeds: &[] },
    Target {
        name: "wavpack",
        group: "codecs",
        seeds: &[Seeds { dir: "crates/libs/kompoz-audio-tags/tests/data", suffixes: &[".wv"], max: 64 << 10 }],
    },
    Target { name: "ape", group: "codecs", seeds: &[] },
    Target { name: "dsd", group: "codecs", seeds: &[] },
    Target { name: "media_probe", group: "media", seeds: CONTAINERS },
    Target { name: "media_demux", group: "media", seeds: CONTAINERS },
    // (stage 20) A music file's tags read, changed and written: the tag reader's samples, the media's sound files.
    Target {
        name: "audio_tags",
        group: "media",
        seeds: &[
            Seeds {
                dir: "crates/libs/kompoz-audio-tags/tests/data",
                suffixes: &[".flac", ".mp3", ".m4a", ".ogg", ".opus", ".wav", ".aiff", ".wv", ".caf"],
                max: 64 << 10,
            },
            Seeds { dir: MEDIA, suffixes: &[".mp3", ".flac", ".ogg", ".wav", ".mp4"], max: 64 << 10 },
        ],
    },
    Target {
        name: "manifests",
        group: "media",
        seeds: &[Seeds { dir: MEDIA, suffixes: &[".m3u8", ".mpd", "Manifest"], max: 64 << 10 }],
    },
    // (stage 21) The archives' decompressors: the reference files the system's zstd and xz made.
    Target { name: "zstd", group: "archive", seeds: &[Seeds { dir: ARCHIVE, suffixes: &[".zst"], max: 64 << 10 }] },
    Target { name: "xz", group: "archive", seeds: &[Seeds { dir: ARCHIVE, suffixes: &[".xz"], max: 64 << 10 }] },
];

const ARCHIVE: &str = "crates/core/kompoz-archive/tests/fixtures";

/// libFuzzer's options a target needs beyond the common ones.
fn options(target: &str) -> &'static [&'static str] {
    match target {
        // (The Kotlin index is read once a process and kept for good, leaked on purpose: not a leak to report. The
        // whole translation of a 5 KB file takes seconds with AddressSanitizer and debug assertions: the inputs are
        // kept to their first 4 KB, a few declarations.)
        "kotlin_translate" => &["-detect_leaks=0", "-max_len=4096"],
        _ => &[],
    }
}

const USAGE: &str = "usage: cargo xtask fuzz list | cargo xtask fuzz run [<target>… | --group <group>… | --all] \
                     [--time <seconds>] [--sanitizer address|none|…] [-- <libFuzzer's arguments>…] | cargo xtask \
                     fuzz --check";

pub(crate) fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    match args {
        ["list"] => {
            for t in TARGETS {
                println!("{:<18} {}", t.name, t.group);
            }
            Ok(())
        }
        ["--check"] => check(root),
        ["run", rest @ ..] => run_targets(root, rest),
        _ => Err(USAGE.to_string()),
    }
}

fn run_targets(root: &Path, args: &[&str]) -> Result<(), String> {
    let (ours, libfuzzer) = match args.iter().position(|a| *a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[][..]),
    };
    let mut chosen: Vec<&Target> = Vec::new();
    let mut seconds = 60u64;
    let mut sanitizer = "address";
    let mut it = ours.iter();
    while let Some(&a) = it.next() {
        match a {
            "--all" => chosen.extend(TARGETS),
            "--group" => {
                let g = it.next().ok_or("--group needs a group")?;
                let before = chosen.len();
                chosen.extend(TARGETS.iter().filter(|t| t.group == *g));
                if chosen.len() == before {
                    return Err(format!("no fuzz target in group {g} (cargo xtask fuzz list)"));
                }
            }
            "--time" => {
                let t = it.next().ok_or("--time needs seconds")?;
                seconds = t.parse().map_err(|_| format!("--time {t}: not a number of seconds"))?;
            }
            "--sanitizer" => sanitizer = it.next().ok_or("--sanitizer needs a name")?,
            name => chosen.push(
                TARGETS
                    .iter()
                    .find(|t| t.name == name)
                    .ok_or_else(|| format!("no fuzz target {name} (cargo xtask fuzz list)"))?,
            ),
        }
    }
    if chosen.is_empty() {
        return Err(format!("which targets? (cargo xtask fuzz list)\n{USAGE}"));
    }
    let fuzz = root.join("fuzz");
    lock_file(root)?;
    let toolchain = toolchain();
    let mut crashed = Vec::new();
    for t in chosen {
        let corpus = fuzz.join("corpus").join(t.name);
        let seeded = seed(root, t, &corpus)?;
        let artifacts = fuzz.join("artifacts").join(t.name);
        std::fs::create_dir_all(&artifacts).map_err(|e| format!("{}: {e}", artifacts.display()))?;
        println!("fuzz {} ({} group, {seconds} s, {seeded} seeds added)", t.name, t.group);
        // (rustup's cargo for the toolchain: not the one running this task, which $CARGO names)
        let mut cmd = Command::new("cargo");
        cmd.current_dir(&fuzz)
            .env_remove("RUSTUP_TOOLCHAIN")
            .env_remove("CARGO")
            .arg(format!("+{toolchain}"))
            .args(["fuzz", "run", "--fuzz-dir", "."])
            .args(["--features", t.group, "--sanitizer", sanitizer, "--debug-assertions", t.name])
            .arg(&corpus);
        let committed = fuzz.join("seeds").join(t.name);
        if committed.is_dir() {
            cmd.arg(&committed);
        }
        cmd.arg("--")
            .arg(format!("-max_total_time={seconds}"))
            .args(["-rss_limit_mb=2048", "-timeout=60", "-print_final_stats=1"])
            .args(options(t.name));
        if options(t.name).contains(&"-detect_leaks=0") {
            // (and LeakSanitizer's own report at the exit, which libFuzzer's option doesn't stop)
            cmd.env("ASAN_OPTIONS", "detect_leaks=0");
        }
        cmd.args(libfuzzer);
        let status = cmd.status().map_err(|e| format!("cargo +{toolchain} fuzz (cargo install cargo-fuzz): {e}"))?;
        if !status.success() {
            crashed.push(t);
        }
    }
    if crashed.is_empty() {
        return Ok(());
    }
    let mut message = String::from("fuzzing found crashes:");
    for t in crashed {
        let dir = fuzz.join("artifacts").join(t.name);
        // (Its slow inputs, `slow-unit-…`, are kept beside them but aren't failures.)
        let files = std::fs::read_dir(&dir).map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("slow-unit-")))
                .collect::<Vec<_>>()
        });
        message += &format!("\n  {} ({}):", t.name, t.group);
        for f in files.unwrap_or_default() {
            message += &format!(
                "\n    cargo +{toolchain} fuzz run --fuzz-dir fuzz {} --features {} {}",
                t.name,
                t.group,
                f.display()
            );
        }
    }
    Err(message)
}

/// fuzz/Cargo.lock: the workspace's, copied in where missing or older (cargo adds what fuzzing needs).
fn lock_file(root: &Path) -> Result<(), String> {
    let (ours, theirs) = (root.join("Cargo.lock"), root.join("fuzz/Cargo.lock"));
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if modified(&theirs).is_none() || modified(&theirs) < modified(&ours) {
        std::fs::copy(&ours, &theirs).map_err(|e| format!("{}: {e}", theirs.display()))?;
    }
    Ok(())
}

/// The fixtures `t`'s seeds are made from copied into `corpus` where missing; how many were.
fn seed(root: &Path, t: &Target, corpus: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(corpus).map_err(|e| format!("{}: {e}", corpus.display()))?;
    let mut added = 0;
    for s in t.seeds {
        for file in seed_files(&root.join(s.dir), s) {
            let rel = file.strip_prefix(root).unwrap_or(&file).to_string_lossy().replace(['/', '\\'], "_");
            let to = corpus.join(format!("seed-{rel}"));
            if !to.exists() {
                std::fs::copy(&file, &to).map_err(|e| format!("{}: {e}", file.display()))?;
                added += 1;
            }
        }
    }
    Ok(added)
}

/// The files under `dir` that `s` takes, sorted.
fn seed_files(dir: &Path, s: &Seeds) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for e in entries.filter_map(|e| e.ok()) {
        let path = e.path();
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            if e.file_name() != "target" {
                out.extend(seed_files(&path, s));
            }
        } else if meta.len() <= s.max {
            let name = path.to_string_lossy().replace('\\', "/");
            if s.suffixes.iter().any(|x| name.ends_with(x)) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// `--check`: [`TARGETS`] are fuzz/Cargo.toml's `[[bin]]`s (name, file, group) and the groups its features; every
/// seed folder exists.
fn check(root: &Path) -> Result<(), String> {
    let manifest = root.join("fuzz/Cargo.toml");
    let text = std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let bins = bins(&text);
    let mut errors = Vec::new();
    for t in TARGETS {
        match bins.iter().find(|b| b.0 == t.name) {
            None => errors.push(format!("fuzz target {} has no [[bin]] in fuzz/Cargo.toml", t.name)),
            Some((_, path, group)) => {
                if *path != format!("fuzz_targets/{}.rs", t.name) {
                    errors.push(format!("fuzz target {}: its path is {path}", t.name));
                }
                if *group != t.group {
                    errors.push(format!("fuzz target {}: required-features {group}, xtask says {}", t.name, t.group));
                }
                if !root.join("fuzz").join(path).is_file() {
                    errors.push(format!("fuzz target {}: fuzz/{path} is missing", t.name));
                }
            }
        }
        for s in t.seeds {
            if !root.join(s.dir).is_dir() {
                errors.push(format!("fuzz target {}: its seeds' folder {} is missing", t.name, s.dir));
            }
        }
    }
    for (name, ..) in &bins {
        if !TARGETS.iter().any(|t| t.name == name) {
            errors.push(format!("fuzz/Cargo.toml's [[bin]] {name} isn't in xtask/src/fuzz.rs's TARGETS"));
        }
    }
    for t in TARGETS {
        if !text.contains(&format!("\n{} = [", t.group)) {
            errors.push(format!("fuzz/Cargo.toml has no feature {} (fuzz target {})", t.group, t.name));
        }
    }
    if errors.is_empty() {
        println!("fuzz: {} targets, as fuzz/Cargo.toml says", TARGETS.len());
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// fuzz/Cargo.toml's `[[bin]]`s: (name, path, the one required feature).
fn bins(manifest: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for block in manifest.split("[[bin]]").skip(1) {
        let block = block.split("\n[").next().unwrap_or(block);
        let value = |key: &str| {
            block.lines().find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == key).then(|| v.trim().trim_matches(['[', ']', '"']).to_string())
            })
        };
        out.push((
            value("name").unwrap_or_default(),
            value("path").unwrap_or_default(),
            value("required-features").unwrap_or_default(),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_targets_are_the_fuzz_crates() {
        check(&crate::workspace()).unwrap();
    }

    #[test]
    fn bins_are_read_from_the_manifest() {
        let text = "[package]\nname = \"x\"\n\n[[bin]]\nname = \"a\"\npath = \"fuzz_targets/a.rs\"\n\
                    required-features = [\"g\"]\ntest = false\n\n[[bin]]\nname = \"b\"\npath = \"p\"\n";
        assert_eq!(
            bins(text),
            [("a".into(), "fuzz_targets/a.rs".into(), "g".into()), ("b".into(), "p".into(), String::new())]
        );
    }
}
