//! `kompoz-lsp --kate`: KDE's Kate has no extension store; a language comes to it as a highlighting definition
//! (KSyntaxHighlighting's XML, in its data directory) and a language server in its LSP client's settings
//! (`kate/lspclient/settings.json` in its configuration directory). This writes both: `kate/kompoz-rust.xml` and
//! `kate/kompoz-kotlin.xml`, built into the binary, and a `"kompozr"` server, this `kompoz-lsp --lsp`, for the files
//! Kate highlights as KompozR (`.rs` files) or KompozR Kotlin (`.kr` files; a `.kt` file is JVM Kotlin, Kate's
//! Kotlin, not this server's); the settings' other servers and keys are kept (another
//! tool's `"kompoz"` among them). (stage 16 T1) And an external tool, *KompozR Preview* (Tools ▸ External Tools,
//! or the command line's `kompozr-preview`): Kate's LSP client has no panels of a server's, so the previews of the
//! document (its package's program drawing them: [`crate::preview`]) are drawn by `kompoz-lsp --preview`, the one
//! the cursor is in opened in the system's image viewer, the list of them in Kate's tool output pane. (stage 20) And
//! the kompoz tool's commands as external tools of the same category ([`kompoz_tools`]): New App (named by the
//! selected text, made in the document's folder), Add Library and Remove Library (the selected text's names, in the
//! document's crate), Doctor and Package (for the platform Kate runs on), their output in the tool output pane.
//! And a third definition, `kate/kompoz-cargo.xml` (KompozR Cargo: a `Cargo.toml`, highlighted as Kate's TOML), for
//! the server's compatibility warnings on a manifest's dependency lines ([`crate::compat`]): Kate gives a server
//! the documents of the highlighting modes its settings name, and its TOML is every `.toml`, `.ini` and `.conf`.

use crate::json::Json;
use std::path::{Path, PathBuf};

/// The highlighting definition: Kate's Rust, with Kotlin inside `kompoz! { … }`.
pub const SYNTAX: &str = include_str!("../kate/kompoz-rust.xml");

/// The highlighting definition of `.kr` files: Kate's Kotlin, under a name of its own (KompozR Kotlin), so that
/// the server is given `.kr` files and not JVM Kotlin's `.kt` ones.
pub const KOTLIN_SYNTAX: &str = include_str!("../kate/kompoz-kotlin.xml");

/// The highlighting definition of `Cargo.toml` files: Kate's TOML, under a name of its own (KompozR Cargo), so
/// that the server is given manifests and not every file Kate reads as TOML.
pub const CARGO_SYNTAX: &str = include_str!("../kate/kompoz-cargo.xml");

/// The highlighting modes whose documents Kate gives the server: the three definitions' names.
pub(crate) const MODES: &str = "^KompozR$|^KompozR Kotlin$|^KompozR Cargo$";

/// The server's key in Kate's settings. Not `"kompoz"` (another tool's server may be installed under it).
const SERVER: &str = "kompozr";

/// Where Kate (Qt's standard paths) looks: its highlighting definitions under the data directory, its settings
/// under the configuration one.
struct KatePaths {
    data: PathBuf,
    config: PathBuf,
}

/// An environment variable as a path, when set and not empty.
fn environment(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn kate_paths() -> Option<KatePaths> {
    if cfg!(windows) {
        let local = environment("LOCALAPPDATA")?;
        Some(KatePaths { data: local.clone(), config: local })
    } else if cfg!(target_os = "macos") {
        let home = environment("HOME")?;
        Some(KatePaths { data: home.join("Library/Application Support"), config: home.join("Library/Preferences") })
    } else {
        let home = environment("HOME");
        let data = environment("XDG_DATA_HOME").or_else(|| Some(home.as_ref()?.join(".local/share")))?;
        let config = environment("XDG_CONFIG_HOME").or_else(|| Some(home.as_ref()?.join(".config")))?;
        Some(KatePaths { data, config })
    }
}

/// Writes `text` to `file`, its directories made first.
fn write(file: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    }
    std::fs::write(file, text).map_err(|e| format!("can't write {}: {e}", file.display()))
}

/// Kate's LSP settings (`text`, the file's contents: `None` when there is none) with the `"kompozr"` server, for
/// the binary `exe`, set in its `"servers"`: everything else as it was, in its order. Settings that aren't a JSON
/// object (or whose `"servers"` isn't one) are an error, to be left as they are; an empty file is `{}`.
pub(crate) fn merge(text: Option<&str>, exe: &str) -> Result<String, String> {
    let mut config = match text {
        Some(text) if !text.trim().is_empty() => Json::parse(text).map_err(|e| format!("isn't JSON ({e})"))?,
        _ => Json::new_object(),
    };
    if !config.is_object() {
        return Err("isn't a JSON object".to_string());
    }
    if config.get("servers").is_some_and(|s| !s.is_object() && !s.is_null()) {
        return Err("has \"servers\" that isn't a JSON object".to_string());
    }
    let server = Json::object([
        ("command", Json::from(vec![Json::from(exe), Json::from("--lsp")])),
        // The .rs files Kate highlights with kate/kompoz-rust.xml, the .kr files with kate/kompoz-kotlin.xml, the
        // Cargo.toml files with kate/kompoz-cargo.xml.
        ("highlightingModeRegex", Json::from(MODES)),
        ("rootIndicationFileNames", Json::from(vec![Json::from("Cargo.lock"), Json::from("Cargo.toml")])),
        // The server tells a document's language by its URI; Kate's id would be its highlighting's name.
        ("documentLanguageId", Json::from(false)),
        ("url", Json::from("https://github.com/kasimtmc/KompozR")),
    ]);
    config.entry("servers").set(SERVER, server);
    Ok(config.pretty(2) + "\n")
}

/// Kate's external tool running `exe --preview` on the document, at its cursor's line (Kate's is 0-based): the file
/// Kate reads from its `externaltools` directory.
pub(crate) fn preview_tool(exe: &str) -> String {
    format!(
        "[General]\n\
         actionName=externaltool_KompozRPreview\n\
         arguments=--preview %{{Document:FilePath}} --line0 %{{Document:Cursor:Line}}\n\
         category=KompozR\n\
         cmdname=kompozr-preview\n\
         executable={exe}\n\
         icon=view-preview\n\
         input=\n\
         mimetypes=text/x-rust;text/x-kompozr-kotlin\n\
         name=KompozR Preview\n\
         output=DisplayInPane\n\
         reload=false\n\
         save=CurrentDocument\n\
         trigger=None\n\
         workingDir=%{{Document:Path}}\n"
    )
}

/// An external tool of KompozR's category running `exe arguments` in `working_dir`, its output in Kate's pane.
fn external_tool(name: &str, cmdname: &str, icon: &str, exe: &str, arguments: &str, working_dir: &str) -> String {
    let action = name.replace(' ', "");
    format!(
        "[General]\n\
         actionName=externaltool_{action}\n\
         arguments={arguments}\n\
         category=KompozR\n\
         cmdname={cmdname}\n\
         executable={exe}\n\
         icon={icon}\n\
         input=\n\
         mimetypes=\n\
         name={name}\n\
         output=DisplayInPane\n\
         reload=false\n\
         save=None\n\
         trigger=None\n\
         workingDir={working_dir}\n"
    )
}

/// The platform `kompoz package` makes packages for where Kate runs.
const PACKAGE_PLATFORM: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "macos"
} else {
    "linux"
};

/// The kompoz tool's commands as Kate's external tools (file name, contents): `kompoz` is `tool` (KOMPOZ_TOOL's
/// when it was set at install, else the name, found on Kate's PATH). Kate asks nothing of the user, so the names come
/// from the selected text; `add` fetches no prebuilt parts (`--no-fetch`: `kompoz packages install` does, asking).
pub(crate) fn kompoz_tools(tool: &str) -> Vec<(String, String)> {
    let doc = "%{Document:Path}";
    let selected = "%{Document:Selection:Text}";
    [
        ("KompozR New App", "kompozr-new", "document-new", format!("new {selected}"), doc),
        ("KompozR Add Library", "kompozr-add", "list-add", format!("add {selected} --no-fetch"), doc),
        ("KompozR Remove Library", "kompozr-remove", "list-remove", format!("remove {selected}"), doc),
        ("KompozR Doctor", "kompozr-doctor", "tools-report-bug", "doctor".to_string(), doc),
        ("KompozR Package", "kompozr-package", "package-x-generic", format!("package {PACKAGE_PLATFORM}"), doc),
    ]
    .into_iter()
    .map(|(name, cmd, icon, args, dir)| {
        (format!("{}.ini", name.replace(' ', "%20")), external_tool(name, cmd, icon, tool, &args, dir))
    })
    .collect()
}

/// Installs Kate's support: the highlighting definition where Kate reads it and the `"kompozr"` server, `exe`
/// (this binary) `--lsp`, in its LSP client's settings. Gives what to print, or what went wrong (with nothing
/// written when the settings can't be read as an object).
pub fn install(exe: &Path) -> Result<String, String> {
    let paths = kate_paths().ok_or("no home directory to find Kate's in")?;
    let syntax_dir = paths.data.join("org.kde.syntax-highlighting").join("syntax");
    let syntax = syntax_dir.join("kompoz-rust.xml");
    let kotlin_syntax = syntax_dir.join("kompoz-kotlin.xml");
    let cargo_syntax = syntax_dir.join("kompoz-cargo.xml");
    let settings = paths.config.join("kate").join("lspclient").join("settings.json");
    // (a tool's file is named by its name, percent-encoded, as Kate names those it writes)
    let tool = paths.config.join("kate").join("externaltools").join("KompozR%20Preview.ini");

    // The settings as they are (the user's own servers in them).
    let text = match std::fs::read_to_string(&settings) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("can't read {}: {e}", settings.display())),
    };
    let exe = std::path::absolute(exe).map_err(|e| format!("can't find {}: {e}", exe.display()))?;
    // (links resolved; on Windows the plain path, as a user would write it in Kate's settings)
    let exe = exe.canonicalize().map(|p| crate::doc::plain_path(&p)).unwrap_or(exe);
    let exe = exe.to_string_lossy();
    let merged = merge(text.as_deref(), &exe).map_err(|e| format!("{} {e}; left as it is", settings.display()))?;

    write(&syntax, SYNTAX)?;
    write(&kotlin_syntax, KOTLIN_SYNTAX)?;
    write(&cargo_syntax, CARGO_SYNTAX)?;
    write(&settings, &merged)?;
    write(&tool, &preview_tool(&exe))?;
    let kompoz = std::env::var("KOMPOZ_TOOL").ok().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "kompoz".into());
    let tools = paths.config.join("kate").join("externaltools");
    for (file, ini) in kompoz_tools(&kompoz) {
        write(&tools.join(file), &ini)?;
    }
    Ok(format!(
        "Kate's highlighting for KompozR (.rs files): {}\n\
         and for KompozR Kotlin (.kr files): {}\n\
         and for KompozR Cargo (Cargo.toml files, as TOML): {}\n\
         KompozR's language server, {exe} --lsp, for them (a Cargo.toml's: the compatibility of its KompozR \
         libraries, with quick fixes): {}\n\
         The previews' command, Tools > External Tools > KompozR > KompozR Preview: {}\n\
         The kompoz tool's commands ({kompoz}), Tools > External Tools > KompozR: New App, Add Library, Remove \
         Library (the selected text's names), Doctor, Package\n\
         Restart Kate; it asks once whether to start the server.\n",
        syntax.display(),
        kotlin_syntax.display(),
        cargo_syntax.display(),
        settings.display(),
        tool.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_settings_or_empty_ones_are_an_object() {
        for text in [None, Some(""), Some(" \n\t")] {
            let config = Json::parse(&merge(text, "/bin/kompoz-lsp").unwrap()).unwrap();
            let server = &config["servers"][SERVER];
            assert_eq!(server["command"][0].str(), "/bin/kompoz-lsp");
            assert_eq!(server["command"][1].str(), "--lsp");
            assert_eq!(server["highlightingModeRegex"].str(), "^KompozR$|^KompozR Kotlin$|^KompozR Cargo$");
            assert_eq!(server["documentLanguageId"].as_bool(), Some(false));
            assert_eq!(server["rootIndicationFileNames"][1].str(), "Cargo.toml");
        }
    }

    #[test]
    fn the_rest_kept_in_its_order() {
        let text =
            r#"{"a": 1, "servers": {"mine": {"command": ["x"]}, "kompoz": {"command": ["kompozc"]}}, "z": [true]}"#;
        let merged = merge(Some(text), "/bin/kompoz-lsp").unwrap();
        assert!(merged.ends_with("}\n"));
        assert!(merged.contains("\n  \"a\": 1,\n"), "2-space indentation: {merged}");
        let config = Json::parse(&merged).unwrap();
        let keys: Vec<&str> = config.members().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["a", "servers", "z"]);
        let servers: Vec<&str> = config["servers"].members().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(servers, ["mine", "kompoz", SERVER]);
        assert_eq!(config["servers"]["kompoz"]["command"][0].str(), "kompozc");
        // Again: the server replaced in its place.
        let again = Json::parse(&merge(Some(&merged), "/other").unwrap()).unwrap();
        let servers: Vec<&str> = again["servers"].members().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(servers, ["mine", "kompoz", SERVER]);
        assert_eq!(again["servers"][SERVER]["command"][0].str(), "/other");
    }

    #[test]
    fn the_kompoz_tools_run_the_tool() {
        let tools = kompoz_tools("/bin/kompoz");
        let names: Vec<&str> = tools.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(
            names,
            [
                "KompozR%20New%20App.ini",
                "KompozR%20Add%20Library.ini",
                "KompozR%20Remove%20Library.ini",
                "KompozR%20Doctor.ini",
                "KompozR%20Package.ini"
            ]
        );
        let add = &tools[1].1;
        assert!(add.contains("\nexecutable=/bin/kompoz\n"), "{add}");
        assert!(add.contains("\narguments=add %{Document:Selection:Text} --no-fetch\n"), "{add}");
        assert!(add.contains("\ncategory=KompozR\n") && add.contains("\nactionName=externaltool_KompozRAddLibrary\n"));
        assert!(tools[4].1.contains(&format!("arguments=package {PACKAGE_PLATFORM}\n")));
    }

    #[test]
    fn not_an_object_is_an_error() {
        for text in ["{ not JSON", "[1, 2]", "\"text\"", r#"{"servers": [1]}"#] {
            assert!(merge(Some(text), "/bin/kompoz-lsp").is_err(), "{text}");
        }
    }
}
