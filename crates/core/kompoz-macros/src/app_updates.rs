//! `app_updates!()`: the app's update configuration at build time — its manifest's
//! `[package.metadata.kompoz.updates]` (`github`, `prereleases`, `public_key`), its package's name and version and
//! its name (`[package.metadata.kompoz] name`, else the package's, capitalized) as the updater library's
//! `AppUpdateConfig` — so the running app updates itself from the releases its manifest names, checked by the same
//! rules as `kompoz check` and `kompoz package` check them (kompoz-api-index's `manifest`).

use kompoz_api_index::json::Json;
use kompoz_api_index::manifest::App;
use proc_macro2::TokenStream as Ts;
use quote::{format_ident, quote};
use std::path::PathBuf;

/// The expansion: an `AppUpdateConfig` of the manifest's values, the manifest tracked (its change rebuilds the
/// crate).
pub(crate) fn expand() -> Result<Ts, String> {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").map_err(|_| "no CARGO_MANIFEST_DIR")?);
    let manifest = dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let package = std::env::var("CARGO_PKG_NAME").map_err(|_| "no CARGO_PKG_NAME")?;
    let version = std::env::var("CARGO_PKG_VERSION").map_err(|_| "no CARGO_PKG_VERSION")?;
    let tracked = manifest.to_string_lossy().into_owned();
    expansion(&text, &tracked, &package, &version, &updater_path()).map_err(|e| format!("{}: {e}", manifest.display()))
}

/// kompoz-updater's path in the calling crate: the crate as it depends on it, or through the umbrella crate
/// (`::kompoz::updater`); itself `::kompoz_updater` (its `extern crate self`).
fn updater_path() -> Ts {
    use proc_macro_crate::{FoundCrate, crate_name};
    match crate_name("kompoz-updater") {
        Ok(FoundCrate::Itself) => return quote!(::kompoz_updater),
        Ok(FoundCrate::Name(n)) => {
            let i = format_ident!("{n}");
            return quote!(::#i);
        }
        Err(_) => {}
    }
    match crate_name("kompoz") {
        Ok(FoundCrate::Name(n)) => {
            let i = format_ident!("{n}");
            quote!(::#i::updater)
        }
        Ok(FoundCrate::Itself) | Err(_) => quote!(::kompoz::updater),
    }
}

/// The expansion of the manifest `text` (at `tracked`) of the package `package` at `version`, `AppUpdateConfig` at
/// `updater`. The fields a manifest doesn't give (when the first check runs, how often) are the type's defaults.
pub(crate) fn expansion(text: &str, tracked: &str, package: &str, version: &str, updater: &Ts) -> Result<Ts, String> {
    let table = kompoz_table(text)?;
    // (the keys' types and values as `kompoz check` has them: the table read is the keys the macro reads)
    let problems = kompoz_api_index::manifest::check(package, &table);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let app = App::read(package, &table)?;
    let Some(updates) = app.updates else {
        return Err("no [package.metadata.kompoz.updates] `github`: the GitHub repository (`owner/repo`) of the \
                    releases the app updates itself from"
            .into());
    };
    let app_name = app.name.unwrap_or_else(|| capitalized(package));
    let repository = updates.github;
    let prereleases = updates.prereleases;
    let public_key = match updates.public_key {
        Some(key) => quote!(::core::option::Option::Some(::std::string::String::from(#key))),
        None => quote!(::core::option::Option::None),
    };
    Ok(quote!({
        const _: &[u8] = include_bytes!(#tracked);
        #updater::AppUpdateConfig {
            repository: ::std::string::String::from(#repository),
            current_version: ::std::string::String::from(#version),
            package: ::std::string::String::from(#package),
            app_name: ::std::string::String::from(#app_name),
            prereleases: #prereleases,
            public_key: #public_key,
            ..::core::default::Default::default()
        }
    }))
}

/// The package's name as the app's (`raf` → `Raf`), as the packages name an app without `name`.
fn capitalized(package: &str) -> String {
    let mut chars = package.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The keys of a manifest's `[package.metadata.kompoz]` the macro reads (`name` and `updates.*`) as cargo metadata
/// gives the table (JSON), from the TOML forms a manifest writes them in: `[package.metadata.kompoz.updates]`'s
/// lines, dotted keys (`updates.github = …` under `[package.metadata.kompoz]`), an inline table (`updates = { … }`).
/// The table's other keys are left to `kompoz check`; a value the macro reads that isn't a one-line string, a
/// boolean or an integer is an error naming its key.
pub(crate) fn kompoz_table(text: &str) -> Result<Json, String> {
    let mut name: Option<Json> = None;
    let mut updates: Option<Vec<(String, Json)>> = None;
    let mut table: Vec<String> = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            // (`[[…]]`, an array of tables, is none of the macro's)
            table = match line.strip_prefix('[').filter(|l| !l.starts_with('[')) {
                Some(inner) => {
                    let (path, rest) = key_path(inner).ok_or_else(|| format!("can't read the table {line:?}"))?;
                    if !rest.trim_start().starts_with(']') {
                        return Err(format!("can't read the table {line:?}"));
                    }
                    path
                }
                None => vec!["[".into()],
            };
            continue;
        }
        let Some((key, rest)) = key_path(line) else { continue };
        let Some(value) = rest.strip_prefix('=') else { continue };
        let value = value.trim_start();
        let path: Vec<&str> = table.iter().chain(&key).map(String::as_str).collect();
        let inner = match path.as_slice() {
            ["package", "metadata", "kompoz", rest @ ..] => rest,
            _ => {
                skip_value(value, &mut lines);
                continue;
            }
        };
        match inner {
            ["name"] => name = Some(scalar(value, "name")?.0),
            ["updates"] => {
                let members = updates.get_or_insert_with(Vec::new);
                members.extend(inline_table(value)?);
            }
            ["updates", leaf] => {
                let (v, _) = scalar(value, &format!("updates.{leaf}"))?;
                updates.get_or_insert_with(Vec::new).push(((*leaf).to_string(), v));
            }
            ["updates", ..] => {
                // (a key under one of `updates`' values: `check`'s error, the type's)
                let shown = inner.join(".");
                return Err(format!("`{shown}` isn't a key of [package.metadata.kompoz.updates]"));
            }
            _ => skip_value(value, &mut lines),
        }
    }
    let mut members = Vec::new();
    if let Some(n) = name {
        members.push(("name".to_string(), n));
    }
    if let Some(u) = updates {
        members.push(("updates".to_string(), Json::Object(u)));
    }
    Ok(Json::Object(members))
}

/// A TOML key's dotted segments (bare, `"…"` or `'…'`), and what follows them.
fn key_path(s: &str) -> Option<(Vec<String>, &str)> {
    let mut parts = Vec::new();
    let mut rest = s.trim_start();
    loop {
        let (part, after) = match rest.chars().next()? {
            q @ ('"' | '\'') => {
                let end = rest[1..].find(q)? + 1;
                (rest[1..end].to_string(), &rest[end + 1..])
            }
            _ => {
                let end =
                    rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(rest.len());
                if end == 0 {
                    return None;
                }
                (rest[..end].to_string(), &rest[end..])
            }
        };
        parts.push(part);
        rest = after.trim_start();
        match rest.strip_prefix('.') {
            Some(r) => rest = r.trim_start(),
            None => return Some((parts, rest)),
        }
    }
}

/// A one-line TOML value the macro reads — a string (basic, with its escapes, or literal), `true`/`false`, an
/// integer — as JSON, and what follows it.
fn scalar<'a>(value: &'a str, key: &str) -> Result<(Json, &'a str), String> {
    let unreadable =
        || format!("`{key}` = {value}: the macro reads a string on one line (\"…\" or '…'), true, false or a number");
    if value.starts_with("\"\"\"") || value.starts_with("'''") {
        return Err(unreadable());
    }
    if let Some(rest) = value.strip_prefix('\'') {
        let end = rest.find('\'').ok_or_else(unreadable)?;
        return Ok((Json::String(rest[..end].to_string()), &rest[end + 1..]));
    }
    if let Some(rest) = value.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => return Ok((Json::String(out), &rest[i + 1..])),
                '\\' => {
                    let (_, e) = chars.next().ok_or_else(unreadable)?;
                    match e {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'e' => out.push('\u{1b}'),
                        'u' | 'U' => {
                            let n = if e == 'u' { 4 } else { 8 };
                            let hex: String = (0..n).filter_map(|_| chars.next().map(|(_, h)| h)).collect();
                            let code = u32::from_str_radix(&hex, 16).ok().filter(|_| hex.len() == n);
                            out.push(code.and_then(char::from_u32).ok_or_else(unreadable)?);
                        }
                        _ => return Err(unreadable()),
                    }
                }
                c => out.push(c),
            }
        }
        return Err(unreadable());
    }
    let end = value.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-'))).unwrap_or(value.len());
    let (word, rest) = value.split_at(end);
    match word {
        "true" => Ok((Json::Bool(true), rest)),
        "false" => Ok((Json::Bool(false), rest)),
        w if !w.is_empty() && w.trim_start_matches(['+', '-']).chars().all(|c| c.is_ascii_digit() || c == '_') => {
            Ok((Json::Number(w.replace(['_', '+'], "")), rest))
        }
        _ => Err(unreadable()),
    }
}

/// `updates = { github = "…", … }`'s members (one line, as TOML's inline tables are).
fn inline_table(value: &str) -> Result<Vec<(String, Json)>, String> {
    let unreadable = || format!("`updates` = {value}: a table (`{{ github = \"owner/repo\", … }}`)");
    let mut rest = value.strip_prefix('{').ok_or_else(unreadable)?.trim_start();
    let mut members = Vec::new();
    loop {
        if let Some(after) = rest.strip_prefix('}') {
            let after = after.trim_start();
            return if after.is_empty() || after.starts_with('#') { Ok(members) } else { Err(unreadable()) };
        }
        let (key, after) = key_path(rest).ok_or_else(unreadable)?;
        let after = after.strip_prefix('=').ok_or_else(unreadable)?.trim_start();
        let shown = format!("updates.{}", key.join("."));
        let [leaf] = key.as_slice() else {
            return Err(format!("`{shown}` isn't a key of [package.metadata.kompoz.updates]"));
        };
        let (v, after) = scalar(after, &shown)?;
        members.push((leaf.clone(), v));
        rest = after.trim_start();
        if let Some(after) = rest.strip_prefix(',') {
            rest = after.trim_start();
        } else if !rest.starts_with('}') {
            return Err(unreadable());
        }
    }
}

/// Past a value the macro doesn't read: an array or table over several lines, a multi-line string.
fn skip_value<'a>(value: &str, lines: &mut impl Iterator<Item = &'a str>) {
    for (open, close) in [("\"\"\"", "\"\"\""), ("'''", "'''")] {
        if let Some(rest) = value.strip_prefix(open) {
            if !rest.contains(close) {
                for line in lines.by_ref() {
                    if line.contains(close) {
                        break;
                    }
                }
            }
            return;
        }
    }
    if !value.starts_with(['[', '{']) {
        return;
    }
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut count = |line: &str| {
        let mut escaped = false;
        for c in line.chars() {
            match (quote, c) {
                (Some('"'), '\\') if !escaped => {
                    escaped = true;
                    continue;
                }
                (Some(q), c) if c == q && !escaped => quote = None,
                (None, '"' | '\'') => quote = Some(c),
                (None, '#') => break,
                (None, '[' | '{') => depth += 1,
                (None, ']' | '}') => depth -= 1,
                _ => {}
            }
            escaped = false;
        }
        depth <= 0
    };
    if count(value) {
        return;
    }
    for line in lines.by_ref() {
        if count(line) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";

    fn expanded(manifest: &str) -> Result<String, String> {
        let ts = expansion(manifest, "/app/Cargo.toml", "raf", "0.1.0", &quote!(::kompoz::updater))?;
        // (an expression, as the macro's call is one)
        syn::parse2::<syn::Expr>(ts.clone()).map_err(|e| e.to_string())?;
        Ok(ts.to_string())
    }

    fn table(manifest: &str) -> Json {
        kompoz_table(manifest).unwrap()
    }

    #[test]
    fn the_config_is_the_manifests() {
        let manifest = format!(
            "[package]\nname = \"raf\"\nversion = \"0.1.0\"\n\n[package.metadata.kompoz]\nid = \"com.plyg.raf\"\nname \
             = \"Raf\"\nicons = [\n  \"icons/a.png\",\n  \"icons/b.png\",\n]\n\n[package.metadata.kompoz.updates]\n\
             github = \"kasimtmc/Raf\"   # the releases\nprereleases = true\npublic_key = \"{KEY}\"\n\n\
             [dependencies]\nkompoz = \"0.5\"\n"
        );
        let want = quote!({
            const _: &[u8] = include_bytes!("/app/Cargo.toml");
            ::kompoz::updater::AppUpdateConfig {
                repository: ::std::string::String::from("kasimtmc/Raf"),
                current_version: ::std::string::String::from("0.1.0"),
                package: ::std::string::String::from("raf"),
                app_name: ::std::string::String::from("Raf"),
                prereleases: true,
                public_key: ::core::option::Option::Some(::std::string::String::from(#KEY)),
                ..::core::default::Default::default()
            }
        });
        assert_eq!(expanded(&manifest).unwrap(), want.to_string());
        // Only `github`: no pre-releases, no key; the name the package's, capitalized.
        let e = expanded("[package.metadata.kompoz.updates]\ngithub = 'kasimtmc/Raf'\n").unwrap();
        for want in [
            "app_name : :: std :: string :: String :: from (\"Raf\")",
            "prereleases : false",
            "public_key : :: core :: option :: Option :: None",
        ] {
            assert!(e.contains(want), "{want} in {e}");
        }
        // The path it is given (the crate's own, or the umbrella's).
        let ts = expansion(
            "[package.metadata.kompoz]\nupdates.github = \"a/b\"\n",
            "/m",
            "x",
            "1.0.0",
            &quote!(::kompoz_updater),
        )
        .unwrap();
        assert!(ts.to_string().contains(":: kompoz_updater :: AppUpdateConfig {"), "{ts}");
    }

    #[test]
    fn the_updates_table_is_read_in_tomls_forms() {
        let want = table("[package.metadata.kompoz.updates]\ngithub = \"a/b\"\nprereleases = true\n");
        for form in [
            "[package.metadata.kompoz]\nupdates.github = \"a/b\"\nupdates.prereleases = true\n",
            "[package.metadata.kompoz]\nupdates = { github = \"a/b\", prereleases = true }  # inline\n",
            "[ package . metadata . kompoz ]\n\"updates\".'github' = \"a\\u002Fb\"\nupdates.prereleases=true\n",
            "[package]\nmetadata.kompoz.updates.github = \"a/b\"\nmetadata.kompoz.updates.prereleases = true\n",
            "[\"package\".metadata]\nkompoz.updates = {github='a/b',prereleases=true}\n",
        ] {
            assert_eq!(table(form), want, "{form}");
        }
        assert_eq!(App::read("x", &want).unwrap().updates.unwrap().github, "a/b");
        // Other tables' keys of the same names aren't the app's; values over lines are passed over.
        let other = "[package]\nname = \"x\"\n[package.metadata.kompoz]\ninclude = [\n  \"updates = 1\",\n  # \
                     ]\n]\nsummary = \"\"\"\nname = \"no\"\n\"\"\"\nname = 'Yes'\n[package.metadata.other]\nupdates.\
                     github = \"c/d\"\n[[bin]]\nname = \"y\"\n[workspace.metadata.kompoz.updates]\ngithub = \"e/f\"\n";
        assert_eq!(table(other), Json::Object(vec![("name".into(), Json::String("Yes".into()))]));
        assert_eq!(table("[package]\nname = \"x\"\n"), Json::Object(vec![]));
    }

    #[test]
    fn what_a_manifest_gets_wrong_fails_the_build() {
        for (manifest, want) in [
            ("[package]\nname = \"raf\"\n", "no [package.metadata.kompoz.updates] `github`"),
            ("[package.metadata.kompoz.updates]\nprereleases = true\n", "has no `github`"),
            ("[package.metadata.kompoz.updates]\ngithub = \"Raf\"\n", "`updates.github` = \"Raf\" isn't a GitHub"),
            ("[package.metadata.kompoz.updates]\ngithub = \"a/b\"\npublic_key = \"RWQ\"\n", "not base64"),
            ("[package.metadata.kompoz.updates]\ngithub = \"a/b\"\npublic_key = \"untrusted comment: x\"\n", "comment"),
            ("[package.metadata.kompoz.updates]\ngithub = \"a/b\"\nprereleases = \"yes\"\n", "prereleases"),
            ("[package.metadata.kompoz.updates]\ngithub = [\"a/b\"]\n", "`updates.github` = [\"a/b\"]: the macro"),
            ("[package.metadata.kompoz.updates]\ngithub = \"\"\"a/b\"\"\"\n", "a string on one line"),
            ("[package.metadata.kompoz.updates]\ngithub = \"a/b\n", "a string on one line"),
            ("[package.metadata.kompoz]\nupdates = \"a/b\"\n", "`updates` = \"a/b\": a table"),
            ("[package.metadata.kompoz]\nupdates = { github = \"a/b\" \n", "a table"),
            ("[package.metadata.kompoz]\nupdates = { github.x = \"a/b\" }\n", "`updates.github.x` isn't a key"),
            ("[package.metadata.kompoz.updates.github]\nx = 1\n", "`updates.github.x` isn't a key"),
        ] {
            let e = expanded(manifest).unwrap_err();
            assert!(e.contains(want), "{manifest}: {e}");
        }
    }

    #[test]
    fn the_package_name_is_capitalized() {
        assert_eq!(capitalized("raf"), "Raf");
        assert_eq!(capitalized("ırmak"), "Irmak");
        assert_eq!(capitalized("my-app"), "My-app");
        assert_eq!(capitalized(""), "");
    }
}
