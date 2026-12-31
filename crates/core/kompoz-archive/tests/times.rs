//! A zip entry's time: its MS-DOS time read as the local time it is (APPNOTE's), in the zone of the machine reading
//! it, summer time and its ambiguous hours included; a UTC extra field taken before it; and the zips `create`
//! writes read back with their local time by Python's `zipfile` and Info-ZIP's `zipinfo` (the kompoz tool's
//! reproducible ones with their UTC calendar time, the same bytes in every zone).
//!
//! The zone is the C library's (`TZ`), so each zone's checks run in a child process of this test binary with its
//! `TZ` set (`zone_child`, ignored when run by itself): Europe/Istanbul (+3 all year since 2016; +2/+3 in 2015, with
//! its autumn change moved to 8 November) and America/New_York (−5/−4). Windows' zone isn't `TZ`'s, so these run
//! on Unix; the zips are made by Python's `zipfile` where python3 is installed, else the checks say so and stop.

#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use kompoz_archive::ops::Silent;
use kompoz_archive::zip::ZipReader;
use kompoz_archive::{CreateOptions, Format, create, write};

const CHILD: &str = "KOMPOZ_ARCHIVE_ZONE_CHILD";

type Civil = (u16, u8, u8, u8, u8, u8);

/// Each zone's local times (Python's `date_time`), the instants they are there and the local time the clocks showed
/// at that instant: an ordinary summer and winter time, then a time in the hour clocks skip (moved later by the gap:
/// the offset before it; the clocks showed an hour later) and one in the hour they repeat (the earlier instant), as
/// `java.time` and Python's `fold=0` resolve them.
fn cases(zone: &str) -> Vec<(Civil, i64, Civil)> {
    match zone {
        "Europe/Istanbul" => vec![
            ((2025, 7, 10, 15, 18, 30), 1_752_149_910, (2025, 7, 10, 15, 18, 30)),
            ((2025, 1, 10, 15, 18, 30), 1_736_511_510, (2025, 1, 10, 15, 18, 30)),
            ((2015, 3, 29, 3, 30, 0), 1_427_592_600, (2015, 3, 29, 4, 30, 0)),
            ((2015, 11, 8, 3, 30, 0), 1_446_942_600, (2015, 11, 8, 3, 30, 0)),
        ],
        "America/New_York" => vec![
            ((2025, 7, 10, 15, 18, 30), 1_752_175_110, (2025, 7, 10, 15, 18, 30)),
            ((2025, 1, 10, 15, 18, 30), 1_736_540_310, (2025, 1, 10, 15, 18, 30)),
            ((2025, 3, 9, 2, 30, 0), 1_741_505_400, (2025, 3, 9, 3, 30, 0)),
            ((2025, 11, 2, 1, 30, 0), 1_762_061_400, (2025, 11, 2, 1, 30, 0)),
        ],
        _ => unreachable!("{zone}"),
    }
}

/// A new, empty folder of the test's own.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-archive-times").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Python's output for `script` (its arguments after it), none where python3 isn't installed.
fn python(script: &str, args: &[&Path]) -> Option<String> {
    let out = Command::new("python3").arg("-I").arg("-c").arg(script).args(args).output().ok()?;
    assert!(out.status.success(), "python3: {}", String::from_utf8_lossy(&out.stderr));
    Some(String::from_utf8(out.stdout).unwrap())
}

/// The modification time of `path`, in seconds since 1970.
fn mtime(path: &Path) -> i64 {
    fs::metadata(path).unwrap().modified().unwrap().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
}

#[test]
fn dos_times_are_read_in_the_readers_zone() {
    for zone in ["Europe/Istanbul", "America/New_York"] {
        if !Path::new("/usr/share/zoneinfo").join(zone).exists() && std::env::var_os("TZDIR").is_none() {
            eprintln!("{zone}: no zoneinfo file for it here, not checked");
            continue;
        }
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "zone_child", "--ignored", "--nocapture", "--test-threads=1"])
            .env("TZ", zone)
            .env(CHILD, zone)
            .output()
            .unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{zone}:\n{text}");
        assert!(text.contains("1 passed"), "{zone}: the child ran nothing:\n{text}");
        eprintln!("{zone}:\n{text}");
    }
}

/// One zone's checks (`TZ` and the variable [`CHILD`] set by [`dos_times_are_read_in_the_readers_zone`]).
#[test]
#[ignore = "run by dos_times_are_read_in_the_readers_zone, in a zone of its choosing"]
fn zone_child() {
    let Ok(zone) = std::env::var(CHILD) else { return };
    let dir = scratch(&zone.replace('/', "-"));
    let cases = cases(&zone);

    // (a zip of Python's zipfile: MS-DOS times only)
    let dos_only = dir.join("python.zip");
    let script = "import sys, zipfile\n\
        with zipfile.ZipFile(sys.argv[1], 'w') as z:\n\
        \x20   for i, t in enumerate(eval(sys.argv[2])):\n\
        \x20       z.writestr(zipfile.ZipInfo(f'f{i}.txt', date_time=t), b'x')\n";
    let times: Vec<String> = cases.iter().map(|(t, _, _)| format!("{t:?}")).collect();
    let list = format!("[{}]", times.join(", "));
    let Some(_) = python(script, &[&dos_only, Path::new(&list)]) else {
        eprintln!("no python3: not checked");
        return;
    };
    let zip = ZipReader::open(&dos_only).unwrap();
    for (i, (local, utc, _)) in cases.iter().enumerate() {
        let entry = zip.entries().iter().find(|e| e.path == format!("f{i}.txt")).unwrap();
        assert_eq!(entry.mtime as i64, *utc, "{zone}: {local:?}");
    }
    // (unpacked, each file has that instant: written at 15:18 local, unpacked at 15:18 local)
    zip.extract(&dir.join("out")).unwrap();
    for (i, (local, utc, _)) in cases.iter().enumerate() {
        assert_eq!(mtime(&dir.join(format!("out/f{i}.txt"))), *utc, "{zone}: {local:?} unpacked");
    }

    // (the UTC extra fields, whatever the zone, each before the MS-DOS time beside it: the extended timestamp, NTFS's
    // (after another attribute), Info-ZIP's older Unix field)
    let with_utc = dir.join("utc.zip");
    let script = "import sys, struct, zipfile\n\
        ft = (1700000000 + 11644473600) * 10000000\n\
        extras = {\n\
        \x20   'ut.txt': struct.pack('<HHBi', 0x5455, 5, 1, 1700000000),\n\
        \x20   'ntfs.txt': struct.pack('<HHIHHIHHQQQ', 0x000a, 40, 0, 9, 4, 0, 1, 24, ft, ft, ft),\n\
        \x20   'ux.txt': struct.pack('<HHii', 0x5855, 8, 1, 1700000000),\n\
        }\n\
        with zipfile.ZipFile(sys.argv[1], 'w') as z:\n\
        \x20   for name, extra in extras.items():\n\
        \x20       i = zipfile.ZipInfo(name, date_time=(1999, 1, 1, 0, 0, 0))\n\
        \x20       i.extra = extra\n\
        \x20       z.writestr(i, b'x')\n";
    python(script, &[&with_utc]).unwrap();
    let zip = ZipReader::open(&with_utc).unwrap();
    for name in ["ut.txt", "ntfs.txt", "ux.txt"] {
        let entry = zip.entries().iter().find(|e| e.path == name).unwrap();
        assert_eq!(entry.mtime, 1_700_000_000, "{zone}: {name}");
    }

    // (a zip `create` writes: its MS-DOS times this zone's local time, which Python's zipfile (that reads only them)
    // shows; the exact instant through UT, ours and Info-ZIP's)
    let source = dir.join("source");
    fs::create_dir_all(&source).unwrap();
    for (i, (_, utc, _)) in cases.iter().enumerate() {
        let file = source.join(format!("f{i}.txt"));
        fs::write(&file, b"x").unwrap();
        let file = fs::File::options().write(true).open(&file).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(*utc as u64)).unwrap();
    }
    let ours = dir.join("ours.zip");
    create(std::slice::from_ref(&source), &ours, Format::Zip, &CreateOptions::default(), &Silent).unwrap();
    let script = "import sys, zipfile\n\
        for i in zipfile.ZipFile(sys.argv[1]).infolist():\n\
        \x20   print(i.filename, tuple(i.date_time))\n";
    let listed = python(script, &[&ours]).unwrap();
    let ours_read = ZipReader::open(&ours).unwrap();
    for (i, (_, utc, shown)) in cases.iter().enumerate() {
        assert!(listed.contains(&format!("source/f{i}.txt {shown:?}")), "{zone}: {shown:?} in\n{listed}");
        let entry = ours_read.entries().iter().find(|e| e.path == format!("source/f{i}.txt")).unwrap();
        assert_eq!(entry.mtime as i64, *utc, "{zone}: {shown:?} read back");
    }
    // (Info-ZIP's zipinfo: `-T` gives each entry's local time as yyyymmdd.hhmmss)
    match Command::new("zipinfo").arg("-T").arg(&ours).output() {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            for (i, (_, _, (y, mo, d, h, mi, s))) in cases.iter().enumerate() {
                let stamp = format!("{y:04}{mo:02}{d:02}.{h:02}{mi:02}{s:02}");
                let line = text.lines().find(|l| l.ends_with(&format!("source/f{i}.txt"))).unwrap();
                assert!(line.contains(&stamp), "{zone}: zipinfo's {line:?}, not {stamp}");
            }
        }
        _ => eprintln!("no zipinfo: not checked"),
    }

    // (the kompoz tool's reproducible zips: the same bytes in every zone, their MS-DOS time the UTC calendar time and
    // the instant in UT; 1700000000 is 2023-11-14 22:13:20 UTC)
    let package = dir.join("package.zip");
    let entry = write::Entry { path: "p.txt".into(), kind: write::Kind::Bytes { mode: 0o644, data: b"x".to_vec() } };
    fs::write(&package, write::zip_at(&[entry], 1_700_000_000).unwrap()).unwrap();
    let listed = python(script, &[&package]).unwrap();
    assert_eq!(listed.trim(), "p.txt (2023, 11, 14, 22, 13, 20)", "{zone}");
    assert_eq!(ZipReader::open(&package).unwrap().entries()[0].mtime, 1_700_000_000, "{zone}");
}
