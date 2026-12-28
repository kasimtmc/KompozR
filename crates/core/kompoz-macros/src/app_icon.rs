//! `app_icon!()`: the crate's app icon at build time — one of the PNGs its manifest's `[package.metadata.kompoz]`
//! `icons` names (what `kompoz package` makes the app's packages' icons of; by default `icons/*.png`, else
//! `windows/icon-*.png`), embedded in the program — so that the running app has the icon its packages have before any
//! window is drawn, with none (a notification of an app run from its build folder, started in the background).

use proc_macro2::TokenStream as Ts;
use quote::quote;
use std::path::{Path, PathBuf};

/// The size a notification shows an app's icon at most (the one chosen: the smallest at least this big, else the
/// biggest).
const WANTED: u32 = 128;

/// The expansion: the chosen PNG's bytes as a `&'static [u8]` (empty where the app declares no icon), the manifest
/// and the file tracked (a change of either rebuilds the crate).
pub(crate) fn expand() -> Result<Ts, String> {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").map_err(|_| "no CARGO_MANIFEST_DIR")?);
    let manifest = dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let paths = match metadata_icons(&text) {
        Some(paths) => paths,
        None => default_icons(&dir),
    };
    let mut icons = Vec::new();
    for path in paths {
        let full = dir.join(&path);
        let bytes = std::fs::read(&full).map_err(|e| format!("{}: {e} (an icon)", full.display()))?;
        let (width, _) = png_size(&bytes).ok_or_else(|| format!("{}: not a PNG", full.display()))?;
        icons.push((width, full));
    }
    let tracked = manifest.to_string_lossy().into_owned();
    Ok(match chosen(&icons) {
        Some(icon) => {
            let icon = icon.to_string_lossy().into_owned();
            quote!({
                const _: &[u8] = include_bytes!(#tracked);
                let icon: &'static [u8] = include_bytes!(#icon);
                icon
            })
        }
        None => quote!({
            const _: &[u8] = include_bytes!(#tracked);
            let icon: &'static [u8] = &[];
            icon
        }),
    })
}

/// The icon a notification shows best: the smallest at least [`WANTED`] pixels wide, else the biggest.
fn chosen(icons: &[(u32, PathBuf)]) -> Option<&Path> {
    let big = icons.iter().filter(|(w, _)| *w >= WANTED).min_by_key(|(w, _)| *w);
    big.or_else(|| icons.iter().max_by_key(|(w, _)| *w)).map(|(_, p)| p.as_path())
}

/// The `icons = [ … ]` of a manifest's `[package.metadata.kompoz]` table (its strings; over several lines too); none
/// where it names none.
pub(crate) fn metadata_icons(manifest: &str) -> Option<Vec<String>> {
    let mut in_table = false;
    let mut value: Option<String> = None;
    for line in manifest.lines() {
        if let Some(v) = &mut value {
            v.push('\n');
            v.push_str(line);
            if closed(v) {
                break;
            }
            continue;
        }
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            let header: String =
                trimmed.trim_matches(|c| c == '[' || c == ']').chars().filter(|c| !c.is_whitespace()).collect();
            in_table = header == "package.metadata.kompoz";
            continue;
        }
        if !in_table {
            continue;
        }
        let Some((key, rest)) = trimmed.split_once('=') else { continue };
        if key.trim() != "icons" {
            continue;
        }
        let rest = rest.trim().to_string();
        if !rest.starts_with('[') {
            return None;
        }
        let done = closed(&rest);
        value = Some(rest);
        if done {
            break;
        }
    }
    value.map(|v| strings(&v))
}

/// Whether an array's text has come to its closing `]` (outside its strings and comments).
fn closed(text: &str) -> bool {
    let mut quote: Option<char> = None;
    let mut comment = false;
    for c in text.chars() {
        match (quote, c) {
            (_, '\n') if comment => comment = false,
            _ if comment => {}
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => comment = true,
            (None, ']') => return true,
            _ => {}
        }
    }
    false
}

/// The strings of an array's text (its comments left out).
fn strings(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut quote: Option<char> = None;
    let mut comment = false;
    let mut current = String::new();
    for c in text.chars() {
        match (quote, c) {
            (_, '\n') if comment => comment = false,
            _ if comment => {}
            (Some(q), c) if c == q => {
                found.push(std::mem::take(&mut current));
                quote = None;
            }
            (Some(_), c) => current.push(c),
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => comment = true,
            (None, ']') => break,
            _ => {}
        }
    }
    found
}

/// The icons by convention where none are named (`kompoz package`'s): `icons/*.png`, else `windows/icon-*.png`.
fn default_icons(dir: &Path) -> Vec<String> {
    for (folder, prefix) in [("icons", ""), ("windows", "icon-")] {
        let Ok(entries) = std::fs::read_dir(dir.join(folder)) else { continue };
        let mut found: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with(prefix) && n.ends_with(".png"))
            .map(|n| format!("{folder}/{n}"))
            .collect();
        if !found.is_empty() {
            found.sort();
            return found;
        }
    }
    Vec::new()
}

/// A PNG's width and height (its IHDR).
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icons_are_read_from_the_kompoz_table() {
        let manifest = "[package]\nicons = [\"not/this.png\"]\n\n[package.metadata.kompoz]\nid = \"a.b.c\"\nicons = \
                        [\n  \"icons/icon-16.png\", # small\n  'icons/icon-256.png',\n]\n\n[dependencies]\n";
        assert_eq!(
            metadata_icons(manifest),
            Some(vec!["icons/icon-16.png".to_string(), "icons/icon-256.png".to_string()])
        );
        assert_eq!(
            metadata_icons("[package.metadata.kompoz]\nicons = [\"a.png\"] # [\"b.png\"]\n"),
            Some(vec!["a.png".to_string()])
        );
        assert_eq!(metadata_icons("[package.metadata.kompoz]\nid = \"a.b.c\"\n"), None);
    }

    #[test]
    fn the_smallest_icon_a_notification_shows_whole_is_chosen() {
        let icons = |sizes: &[u32]| -> Vec<(u32, PathBuf)> {
            sizes.iter().map(|s| (*s, PathBuf::from(format!("icon-{s}.png")))).collect()
        };
        assert_eq!(chosen(&icons(&[16, 32, 48, 256, 512])), Some(Path::new("icon-256.png")));
        assert_eq!(chosen(&icons(&[16, 128])), Some(Path::new("icon-128.png")));
        assert_eq!(chosen(&icons(&[16, 48, 32])), Some(Path::new("icon-48.png")));
        assert_eq!(chosen(&[]), None);
    }

    #[test]
    fn a_pngs_size_is_its_headers() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(256u32.to_be_bytes());
        png.extend(128u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((256, 128)));
        assert_eq!(png_size(b"GIF89a"), None);
    }
}
