//! `app_id!()`: the crate's app id at build time — its manifest's `[package.metadata.kompoz]` `id` (what
//! `cargo xtask package` names the app's packages for: the desktop entry, the Flatpak, the bundle), else the package's
//! name — so the running app and its packages say the same id from one place.

use proc_macro2::TokenStream as Ts;
use quote::quote;
use std::path::PathBuf;

/// The expansion: the id as a string literal, the manifest tracked (its change rebuilds the crate).
pub(crate) fn expand() -> Result<Ts, String> {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").map_err(|_| "no CARGO_MANIFEST_DIR")?);
    let manifest = dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let id = match metadata_id(&text) {
        Some(id) => id,
        None => std::env::var("CARGO_PKG_NAME").map_err(|_| "no CARGO_PKG_NAME")?,
    };
    if id.is_empty() || id.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("{}: the app id {id:?} is empty or has spaces", manifest.display()));
    }
    let tracked = manifest.to_string_lossy().into_owned();
    Ok(quote!({
        const _: &[u8] = include_bytes!(#tracked);
        #id
    }))
}

/// The `id = "…"` of a manifest's `[package.metadata.kompoz]` table (the form `cargo xtask new` writes).
pub(crate) fn metadata_id(manifest: &str) -> Option<String> {
    let mut in_table = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            let header: String =
                line.trim_matches(|c| c == '[' || c == ']').chars().filter(|c| !c.is_whitespace()).collect();
            in_table = header == "package.metadata.kompoz";
            continue;
        }
        if !in_table {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() != "id" {
            continue;
        }
        let value = value.trim();
        let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let rest = &value[1..];
        return rest.find(quote).map(|end| rest[..end].to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::metadata_id;

    #[test]
    fn the_id_is_read_from_the_kompoz_table() {
        let manifest = "[package]\nname = \"showcase\"\nid = \"not.this\"\n\n[package.metadata.kompoz]\nname = \"KompozR \
                        Showcase\"\nid = \"dev.kompozr.showcase\"   # reverse DNS\n\n[dependencies]\nid = \"nor.this\"\n";
        assert_eq!(metadata_id(manifest).as_deref(), Some("dev.kompozr.showcase"));
        assert_eq!(metadata_id("[ package.metadata.kompoz ]\nid='a.b.c'\n").as_deref(), Some("a.b.c"));
        assert_eq!(metadata_id("[package]\nname = \"x\"\n"), None);
    }
}
