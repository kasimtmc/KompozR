//! `cargo xtask tzdata [--check]`: the web's time zone database (the web has no zoneinfo files; kompoz-web embeds
//! this one): every zone of the system's /usr/share/zoneinfo (`TZDIR` instead), its TZif file as it is, in one bundle
//! of Android's tzdata format (a header with the database's version and where the index and the data are; the
//! index's 52-byte entries, a zone's name and where its bytes are) — the zones that are links of another sharing its
//! bytes —, written to crates/core/kompoz-web/tzdata/tzdata. With `--check`: built and compared with what is committed
//! (skipped where there is no zoneinfo, or another version of it than the committed one's).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where the bundle is.
const BUNDLE: &str = "crates/core/kompoz-web/tzdata/tzdata";

pub fn run(workspace: &Path, check: bool) -> Result<(), String> {
    let dir = std::env::var_os("TZDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/usr/share/zoneinfo"));
    let path = workspace.join(BUNDLE);
    if check && !dir.join("tzdata.zi").is_file() {
        println!("tzdata: no zoneinfo at {} (skipped)", dir.display());
        return Ok(());
    }
    let bundle = build(&dir)?;
    if check {
        let committed = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if committed.get(..12) != bundle.get(..12) {
            println!(
                "tzdata: the system's zoneinfo is {}, the committed bundle's {} (skipped)",
                version_of(&bundle),
                version_of(&committed)
            );
            return Ok(());
        }
        if committed != bundle {
            // (the same release built by another system's zic — Ubuntu's "fat" files against Arch's "slim" ones, say
            // — differs in bytes, not in time: the zones are compared by what they say)
            let differ = differences(&committed, &bundle)?;
            if !differ.is_empty() {
                return Err(format!(
                    "tzdata: {BUNDLE} isn't what `cargo xtask tzdata` makes of {}: {}",
                    dir.display(),
                    differ.join("; ")
                ));
            }
            println!(
                "tzdata: {BUNDLE} says what {} does ({}; its files built otherwise)",
                dir.display(),
                version_of(&bundle)
            );
            return Ok(());
        }
        println!("tzdata: {BUNDLE} up to date ({})", version_of(&bundle));
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&path, &bundle).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("tzdata: wrote {BUNDLE} ({}, {} bytes)", version_of(&bundle), bundle.len());
    Ok(())
}

fn version_of(bundle: &[u8]) -> String {
    let v = &bundle[..12.min(bundle.len())];
    String::from_utf8_lossy(&v[..v.iter().position(|&b| b == 0).unwrap_or(v.len())]).into_owned()
}

/// Every TZif file under `dir` (not its `posix` and `right` copies), by its zone's name, in order.
fn zones(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let entries = std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.strip_prefix(dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
            if name == "posix" || name == "right" {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            if bytes.starts_with(b"TZif")
                && name.len() < 40
                && name != "posixrules"
                && name != "Factory"
                && name != "localtime"
            {
                out.push((name, bytes));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The bundle of `dir`'s zones.
fn build(dir: &Path) -> Result<Vec<u8>, String> {
    let zi = std::fs::read_to_string(dir.join("tzdata.zi")).map_err(|e| format!("tzdata.zi: {e}"))?;
    let version = zi
        .lines()
        .next()
        .and_then(|l| l.strip_prefix("# version "))
        .map(str::trim)
        .ok_or("tzdata.zi names no version")?;
    let zones = zones(dir)?;
    // The data: each file's bytes once.
    let mut data = Vec::new();
    let mut at: HashMap<&[u8], (u32, u32)> = HashMap::new();
    let mut index = Vec::new();
    for (name, bytes) in &zones {
        let (start, length) = *at.entry(bytes.as_slice()).or_insert_with(|| {
            let start = data.len() as u32;
            data.extend_from_slice(bytes);
            (start, bytes.len() as u32)
        });
        let mut entry = [0u8; 52];
        entry[..name.len()].copy_from_slice(name.as_bytes());
        entry[40..44].copy_from_slice(&start.to_be_bytes());
        entry[44..48].copy_from_slice(&length.to_be_bytes());
        index.extend_from_slice(&entry);
    }
    let mut header = [0u8; 24];
    let tag = format!("tzdata{version}");
    let tag = &tag.as_bytes()[..tag.len().min(11)];
    header[..tag.len()].copy_from_slice(tag);
    let index_at = header.len() as u32;
    let data_at = index_at + index.len() as u32;
    header[12..16].copy_from_slice(&index_at.to_be_bytes());
    header[16..20].copy_from_slice(&data_at.to_be_bytes());
    header[20..24].copy_from_slice(&(data_at + data.len() as u32).to_be_bytes());
    let mut bundle = header.to_vec();
    bundle.extend_from_slice(&index);
    bundle.extend_from_slice(&data);
    Ok(bundle)
}

/// A bundle's zones by name, each its TZif file.
fn zones_of(bundle: &[u8]) -> Result<Vec<(String, &[u8])>, String> {
    let u32_at = |i: usize| -> Result<usize, String> {
        bundle
            .get(i..i + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or("a short bundle".into())
    };
    let (index_at, data_at) = (u32_at(12)?, u32_at(16)?);
    let mut out = Vec::new();
    for entry in bundle.get(index_at..data_at).ok_or("a short bundle")?.as_chunks::<52>().0 {
        let name = String::from_utf8_lossy(&entry[..40]).trim_end_matches('\0').to_string();
        let start = data_at + u32::from_be_bytes([entry[40], entry[41], entry[42], entry[43]]) as usize;
        let length = u32::from_be_bytes([entry[44], entry[45], entry[46], entry[47]]) as usize;
        out.push((name, bundle.get(start..start + length).ok_or("a short bundle")?));
    }
    Ok(out)
}

/// What a TZif file says: its changes of local time (when, the offset, daylight saving or not, the abbreviation) —
/// those that change something — and the rule for after them (the footer).
type Said = (Vec<(i64, i32, bool, String)>, String);

fn said(file: &[u8]) -> Result<Said, String> {
    let counts = |at: usize| -> Result<[usize; 6], String> {
        let mut c = [0usize; 6];
        for (i, n) in c.iter_mut().enumerate() {
            let b = file.get(at + 20 + 4 * i..at + 24 + 4 * i).ok_or("a short TZif file")?;
            *n = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
        }
        Ok(c)
    };
    if !file.starts_with(b"TZif") || file.get(4).is_none_or(|&v| v < b'2') {
        return Err("not a TZif file of version 2 or later".into());
    }
    // (the first block, 32-bit, skipped: the second has the same in 64 bits)
    let [isut, isstd, leap, time, types, chars] = counts(0)?;
    let at = 44 + time * 5 + types * 6 + chars + leap * 8 + isstd + isut;
    let [isut, isstd, leap, time, types, chars] = counts(at)?;
    let mut p = at + 44;
    let mut take = |n: usize| -> Result<&[u8], String> {
        let b = file.get(p..p + n).ok_or("a short TZif file")?;
        p += n;
        Ok(b)
    };
    let times: Vec<i64> = take(time * 8)?.as_chunks::<8>().0.iter().map(|b| i64::from_be_bytes(*b)).collect();
    let indices = take(time)?.to_vec();
    let kinds = take(types * 6)?.to_vec();
    let names = take(chars)?.to_vec();
    take(leap * 12 + isstd + isut)?;
    let footer = String::from_utf8_lossy(file.get(p..).unwrap_or_default()).trim().to_string();
    let kind = |i: usize| -> (i32, bool, String) {
        let k = &kinds[i * 6..i * 6 + 6];
        let name = &names[(k[5] as usize).min(names.len())..];
        let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        (i32::from_be_bytes([k[0], k[1], k[2], k[3]]), k[4] != 0, String::from_utf8_lossy(&name[..end]).into_owned())
    };
    let mut changes: Vec<(i64, i32, bool, String)> = Vec::new();
    let mut last = if types > 0 { Some(kind(0)) } else { None };
    for (t, &i) in times.iter().zip(&indices) {
        let k = kind((i as usize).min(types.saturating_sub(1)));
        if last.as_ref() != Some(&k) {
            changes.push((*t, k.0, k.1, k.2.clone()));
            last = Some(k);
        }
    }
    Ok((changes, footer))
}

/// How the committed bundle `a` differs from the system's `b` in what their zones say since 1970 (none: the same
/// time everywhere). A "fat" file lists the changes its
/// footer's rule makes up to 2037 where a "slim" one leaves them to the rule: the changes are compared up to the
/// earlier of the two files' last.
fn differences(a: &[u8], b: &[u8]) -> Result<Vec<String>, String> {
    let (a, b) = (zones_of(a)?, zones_of(b)?);
    let names = |z: &[(String, &[u8])]| z.iter().map(|(n, _)| n.clone()).collect::<std::collections::BTreeSet<_>>();
    let (na, nb) = (names(&a), names(&b));
    // (a zone of the committed bundle the system lacks is fine: Ubuntu puts the old names — Asia/Calcutta, US/…,
    // CET — in a package of their own, tzdata-legacy, its runners don't install; one the system has and the bundle
    // lacks is not)
    let mut out: Vec<String> = nb.difference(&na).map(|n| format!("{n} missing")).collect();
    let b: HashMap<&str, &[u8]> = b.iter().map(|(n, f)| (n.as_str(), *f)).collect();
    for (name, fa) in &a {
        let Some(fb) = b.get(name.as_str()) else { continue };
        let ((ca, footer_a), (cb, footer_b)) = (said(fa)?, said(fb)?);
        let until = ca.last().map_or(i64::MIN, |c| c.0).min(cb.last().map_or(i64::MIN, |c| c.0));
        // (from 1970 on: before it, a system built with IANA's backzone — Ubuntu's — keeps the old history of zones
        // the main data has merged, Africa/Accra's as Abidjan's; the database promises the same time since 1970 only)
        let upto =
            |c: &[(i64, i32, bool, String)]| c.iter().filter(|x| x.0 >= 0 && x.0 <= until).cloned().collect::<Vec<_>>();
        if upto(&ca) != upto(&cb) || footer_a != footer_b {
            out.push(format!("{name} says otherwise"));
        }
        if out.len() > 20 {
            break;
        }
    }
    Ok(out)
}
