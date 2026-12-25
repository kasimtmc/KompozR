//! (stage 20) A name of a library the app doesn't have — "`Icons.Filled.Add` needs the `icons` library (feature
//! `icons` of `kompoz`)", the generator's error of a library that is no dependency, rustc's of the umbrella's marker
//! of a feature that is off, the deprecation of a prelude name without its feature — has a code of its own
//! ([`add::MISSING_LIBRARY`], where rustc gave it none) and a quick fix, *Add the `icons` library*, that edits the
//! app's `Cargo.toml` as `kompoz add icons` does: the feature in the `kompoz` dependency's `features`, or the
//! library's crates from where the app's KompozR comes, at the version that goes with the app's core. The rule and
//! the edit are the API index's ([`kompoz_api_index::add`]), which the `kompoz` tool uses too; here they are told as
//! LSP's.

use crate::json::Json;
use crate::text::Lines;
use kompoz_api_index::add::{self, Needed, Plan};
use kompoz_api_index::compat::graph::{App, Tested};
use kompoz_api_index::format::Mode;
use kompoz_api_index::libraries::Table;
use std::path::Path;

/// What a diagnostic says is needed, if it is one of these.
pub fn needed(diagnostic: &Json) -> Option<Needed> {
    Needed::of(diagnostic["message"].str())
}

/// The diagnostic with the code of a missing library, where it tells one and has no code (rustc's own stays).
pub fn mark(diagnostic: &mut Json) {
    if diagnostic["code"].is_null() && needed(diagnostic).is_some() {
        diagnostic.set("code", add::MISSING_LIBRARY);
    }
}

/// What the fix is called: the library, and the feature where it isn't the library's own name.
pub fn title(needed: &Needed, plan: &Plan) -> String {
    match plan {
        Plan::Feature(feature) if *feature != needed.library => {
            format!("Add the `{}` library (feature `{feature}`)", needed.library)
        }
        _ => format!("Add the `{}` library", needed.library),
    }
}

/// The quick fix of `diagnostics` (of one need): the manifest (`uri`, its text, the app's folder) edited as
/// `kompoz add` edits it; `app`: what is known of the app's KompozR (the table of libraries, the tested versions,
/// the core), which adding a feature doesn't need. None where the manifest has it already (the diagnostic is of
/// the build before); an error where it can't be added.
pub fn action(
    needed: &Needed,
    diagnostics: &[Json],
    uri: &str,
    text: &str,
    app_dir: &Path,
    app: Option<&App>,
) -> Result<Option<Json>, String> {
    let table = app.and_then(|a| a.umbrella.as_deref()).and_then(|dir| Table::of_umbrella(dir, Mode::Reader).ok());
    let none = Tested::default();
    let tested = app.map_or(&none, |a| &a.tested);
    let core = app.and_then(|a| a.core.as_ref());
    let plan = add::plan(text, needed, table.as_ref(), app_dir, tested, core)?;
    let edits = add::edits(text, &plan)?;
    if edits.is_empty() {
        return Ok(None);
    }
    let lines = Lines::new(text);
    let edits: Vec<Json> = edits
        .iter()
        .map(|e| {
            Json::object([("range", lines.range(text, e.span.start, e.span.end)), ("newText", e.text.as_str().into())])
        })
        .collect();
    Ok(Some(Json::object([
        ("title", title(needed, &plan).into()),
        ("kind", "quickfix".into()),
        ("diagnostics", Json::Array(diagnostics.to_vec())),
        ("isPreferred", true.into()),
        ("edit", Json::object([("changes", Json::object([(uri, Json::Array(edits))]))])),
    ])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagnostic(message: &str, code: Option<&str>) -> Json {
        let at = Json::object([("line", 3.into()), ("character", 4.into())]);
        let mut d = Json::object([
            ("range", Json::object([("start", at.clone()), ("end", at)])),
            ("severity", 1.into()),
            ("source", "rustc".into()),
            ("message", message.into()),
        ]);
        if let Some(code) = code {
            d.set("code", code);
        }
        d
    }

    #[test]
    fn a_missing_library_has_its_code_and_its_fix() {
        let mut d = diagnostic("`Icons.Filled.Add` needs the `icons` library (feature `icons` of `kompoz`)", None);
        mark(&mut d);
        assert_eq!(d["code"].str(), "missing-library");
        // (rustc's own code stays; another error has none of this)
        let mut deprecated = diagnostic("use of deprecated: `X` needs the `media` library", Some("deprecated"));
        mark(&mut deprecated);
        assert_eq!(deprecated["code"].str(), "deprecated");
        let mut other = diagnostic("mismatched types", None);
        mark(&mut other);
        assert!(other["code"].is_null() && needed(&other).is_none());

        let text = "[dependencies]\n# the umbrella\nkompoz = { version = \"0.4\", features = [\"material3\"] }\n";
        let n = needed(&d).unwrap();
        let fix = action(&n, std::slice::from_ref(&d), "file:///app/Cargo.toml", text, Path::new("/app"), None)
            .unwrap()
            .unwrap();
        assert_eq!(fix["title"].str(), "Add the `icons` library");
        assert_eq!((fix["kind"].str(), fix["isPreferred"].as_bool()), ("quickfix", Some(true)));
        assert_eq!(fix["diagnostics"][0], d);
        let edit = &fix["edit"]["changes"]["file:///app/Cargo.toml"][0];
        assert_eq!(edit["newText"].str(), ", \"icons\"");
        assert_eq!((edit["range"]["start"]["line"].int(), edit["range"]["start"]["character"].int()), (2, 51));
        assert_eq!(edit["range"]["start"], edit["range"]["end"]);
        // (a feature of another name; on already: no fix; no umbrella and nothing known of the app: an error)
        let outlined =
            needed(&diagnostic(&add::needs("Icons.Outlined.Add", "icons", Some("icons-outlined")), None)).unwrap();
        let fix = action(&outlined, &[], "u", text, Path::new("/app"), None).unwrap().unwrap();
        assert_eq!(fix["title"].str(), "Add the `icons` library (feature `icons-outlined`)");
        let on = text.replace("\"material3\"", "\"material3\", \"icons\"");
        assert_eq!(action(&n, &[], "u", &on, Path::new("/app"), None), Ok(None));
        assert!(action(&n, &[], "u", "[dependencies]\nkompoz-runtime = \"0.4\"\n", Path::new("/app"), None).is_err());
    }
}
