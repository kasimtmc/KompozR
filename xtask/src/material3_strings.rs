//! `cargo xtask material3-strings [--check]`: material3's texts in every language Compose for desktop translates
//! them to (CMP material3-desktop 1.11.0-alpha07's skikoMain: `internal/Strings.skiko.kt`'s ids and
//! `l10n/*.kt`'s translations, `l10n/Translations.kt`'s locale tags), with the texts material3 1.6.0-alpha01 added
//! that Compose for desktop's l10n doesn't have yet taken from the material3-android 1.6.0-alpha01 aar's
//! `res/values*/values*.xml` (the same languages: the l10n is made of Android's resources), converted to Rust data
//! into `crates/libs/kompoz-material3/src/internal/l10n/` (committed): `mod.rs` with the ids
//! (`Strings::NavigationMenu`…) and `translation_for(tag)`, a file per Kotlin file, each translation an array of the
//! texts by id.
//!
//! It reads the sources jar and the aar from Gradle's cache or `~/.cache/compose-src/` (crate::compose_sources); `--check`
//! converts and compares where they are, and says it skipped where they aren't (a failure with
//! `KOMPOZ_COMPOSE_SOURCES_REQUIRED=1`, as on CI).

use crate::compose_l10n::{Extra, Spec, convert};
use crate::compose_ui_strings::{flatten, unquote};
use kompoz_api_index::xml;
use kompoz_archive::zip::ZipReader;
use std::collections::BTreeMap;
use std::path::Path;

const OUT: &str = "crates/libs/kompoz-material3/src/internal/l10n";
const GROUP: &str = "org.jetbrains.compose.material3";
const ARTIFACT: &str = "material3-desktop";
const VERSION: &str = "1.11.0-alpha07";
const AAR_GROUP: &str = "androidx.compose.material3";
const AAR_ARTIFACT: &str = "material3-android";
const AAR_VERSION: &str = "1.6.0-alpha01";

/// The texts material3 1.6.0-alpha01 added that the l10n lacks: their `Strings` names (internal/Strings.kt) and
/// their Android resources' names (Strings.android.kt), in the order they get their ids after the l10n's.
const EXTRA: [(&str, &str); 2] = [
    ("TimeScrollDialogTitle", "m3c_time_scroll_dialog_title"),
    ("TimePickerToggleScroll", "m3c_time_picker_toggle_scroll"),
];

/// material3's texts (the converter is shared with `adaptive-strings`: crate::compose_l10n).
const SPEC: Spec = Spec {
    task: "material3-strings",
    strings: "skikoMain/androidx/compose/material3/internal/Strings.skiko.kt",
    l10n: "skikoMain/androidx/compose/material3/l10n/",
    what: "material3's texts",
    module_source: "CMP material3-desktop 1.11.0-alpha07's skikoMain (internal/Strings.skiko.kt, l10n/*.kt) and \
                    material3-android 1.6.0-alpha01's aar (res/values*: the texts 1.6 added)",
    file_source: "Compose for desktop's material3 1.11.0-alpha07 and material3-android 1.6.0-alpha01's resources",
};

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let jar = crate::compose_sources::find(GROUP, ARTIFACT, VERSION, "-sources.jar");
    let aar = crate::compose_sources::find(AAR_GROUP, AAR_ARTIFACT, AAR_VERSION, ".aar");
    let (Some(jar), Some(aar)) = (jar, aar) else {
        let missing = format!(
            "no {GROUP}:{ARTIFACT}:{VERSION} sources jar or {AAR_GROUP}:{AAR_ARTIFACT}:{AAR_VERSION} aar in Gradle's \
             cache or ~/.cache/compose-src"
        );
        return crate::compose_sources::missing("material3-strings", &missing, check);
    };
    let jar = ZipReader::open(&jar)?;
    let extra = extra_texts(&ZipReader::open(&aar)?)?;
    let files = convert(&jar, &SPEC, &extra)?;
    crate::write_generated(root, OUT, &files, check, "material3-strings")
}

/// [`EXTRA`]'s texts from the aar's resources, by the l10n's locale tags: `values` → `""`, `values-tr` → `"tr"`,
/// `values-pt-rBR` → `"pt_BR"` (the qualifiers the l10n has no tag for — `b+sr+Latn`, the `en-rXC` pseudo-locale —
/// find no translation to go into).
fn extra_texts(aar: &ZipReader) -> Result<Extra, String> {
    let mut extra: Extra = EXTRA.iter().map(|(name, _)| (name.to_string(), BTreeMap::new())).collect();
    for name in aar.names("res/values", ".xml") {
        let Some((dir, _file)) = name.strip_prefix("res/values").and_then(|rest| rest.split_once('/')) else {
            continue;
        };
        let tag = match dir.strip_prefix('-') {
            Some(qualifier) => qualifier.replacen("-r", "_", 1),
            None if dir.is_empty() => String::new(),
            None => continue,
        };
        let root_element = xml::parse(&aar.text(&name)?).map_err(|e| format!("{name}: {e}"))?;
        for s in root_element.elements_named("string") {
            if let Some(k) = EXTRA.iter().position(|(_, resource)| s.attribute("name") == Some(*resource)) {
                extra[k].1.insert(tag.clone(), unquote(&flatten(s)));
            }
        }
    }
    for (name, texts) in &extra {
        if !texts.contains_key("") {
            return Err(format!("the aar's default values have no text for {name}"));
        }
    }
    Ok(extra)
}
