//! The fonts a system falls back to, in its own order, where fontique gives a family for a script only: what fills
//! in the symbols (arrows, dingbats, the characters Unicode shows as text unless U+FE0F asks for emoji: ↕ ☀ ❤).
//!
//! - Android: the families without a name of `/system/etc/font_fallback.xml` (Android 15; `fonts.xml` before it),
//!   in the order minikin asks them, the emoji font among them (↕ is in a symbol font before it, ☀ and ❤ only in one
//!   after it: those are in colour, as in Compose): each its files in `/system/fonts`, with their index in a collection. (fontique
//!   knows the scripts of those that name a PostScript name; its families are by name, where
//!   `NotoSansSymbols-Regular-Subsetted.ttf` and `…-Subsetted2.ttf`, two halves of the symbols, are one family of two
//!   regular faces, one of them never asked.)
//! - Windows and macOS: the symbol fonts they ship, by name, before the emoji font.
//! - Linux: none (fontconfig's generic families are all the system's fonts).

use std::path::{Path, PathBuf};

/// A font file of a family of the chain, and the font's index in it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct ChainFont {
    pub file: PathBuf,
    pub index: u32,
}

/// The symbol families the system ships, by name, in order.
pub(crate) const SYMBOL_FAMILIES: &[&str] = if cfg!(windows) {
    &["Segoe UI Symbol", "Cambria Math", "Lucida Sans Unicode"]
} else if cfg!(target_vendor = "apple") {
    &["Apple Symbols", "Zapf Dingbats", "Menlo", "STIX Two Math", "Arial Unicode MS"]
} else {
    &[]
};

/// Android's fallback families (none if neither file can be read; none on the other systems).
pub(crate) fn system_chain() -> Vec<Vec<ChainFont>> {
    if !cfg!(target_os = "android") {
        return Vec::new();
    }
    let root = std::env::var_os("ANDROID_ROOT").map_or_else(|| PathBuf::from("/system"), PathBuf::from);
    ["etc/font_fallback.xml", "etc/fonts.xml"]
        .iter()
        .filter_map(|name| std::fs::read_to_string(root.join(name)).ok())
        .map(|xml| fallback_chain(&xml, &root.join("fonts")))
        .find(|chain| !chain.is_empty())
        .unwrap_or_default()
}

/// The fallback families of a `fonts.xml`, their files in `dir`: the families without a name (the named ones are
/// asked for by name) the system doesn't ignore; of their fonts, those of every generic family (not `fallbackFor`
/// one: the serif Han).
pub(crate) fn fallback_chain(xml: &str, dir: &Path) -> Vec<Vec<ChainFont>> {
    let mut chain = Vec::new();
    let mut family: Option<Vec<ChainFont>> = None;
    // The font whose file name comes next (its index).
    let mut font: Option<u32> = None;
    let mut rest = xml;
    while let Some(open) = rest.find('<') {
        let text = rest[..open].trim();
        if !text.is_empty()
            && let Some(index) = font.take()
            && let Some(fonts) = &mut family
        {
            fonts.push(ChainFont { file: dir.join(text), index });
        }
        rest = &rest[open..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let Some(close) = rest.find('>') else { break };
        let tag = rest[1..close].trim();
        rest = &rest[close + 1..];
        match tag.split(char::is_whitespace).next().unwrap_or_default() {
            "family" => {
                let own = attribute(tag, "name").is_none() && attribute(tag, "ignore") != Some("true");
                family = (own && !tag.ends_with('/')).then(Vec::new);
            }
            "font" if attribute(tag, "fallbackFor").is_none() && !tag.ends_with('/') => {
                font = Some(attribute(tag, "index").and_then(|i| i.parse().ok()).unwrap_or(0));
            }
            "/font" => font = None,
            "/family" => chain.extend(family.take().filter(|fonts| !fonts.is_empty())),
            _ => {}
        }
    }
    chain
}

/// A tag's attribute.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find('=') {
        let key = rest[..at].trim_end().rsplit(char::is_whitespace).next().unwrap_or_default();
        let value = rest[at + 1..].trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let end = value[1..].find(quote)? + 1;
        if key == name {
            return Some(&value[1..end]);
        }
        rest = &value[end + 1..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn androids_fallback_families_are_read_in_order() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<familyset version="23">
    <!-- first font is default: <family><font>no.ttf</font></family> -->
    <family name="sans-serif">
        <font weight="400" style="normal">Roboto-Regular.ttf
          <axis tag="wght" stylevalue="400" />
        </font>
    </family>
    <alias name="arial" to="sans-serif" />
    <family lang="und-Arab" variant="elegant">
        <font weight="400" style="normal" postScriptName="NotoNaskhArabic">
            NotoNaskhArabic-Regular.ttf
        </font>
        <font weight="700" style="normal">NotoNaskhArabic-Bold.ttf</font>
    </family>
    <family>
        <font weight="400" style="normal">NotoSansSymbols-Regular-Subsetted.ttf</font>
    </family>
    <family lang="zh-Hans">
        <font weight="400" style="normal" index="2" supportedAxes="wght">NotoSansCJK-Regular.ttc<axis tag="wght" stylevalue="400"/></font>
        <font weight="400" style="normal" index="2" fallbackFor="serif">NotoSerifCJK-Regular.ttc</font>
    </family>
    <family lang="und-Zsye" ignore="true">
        <font weight="400" style="normal">NotoColorEmojiLegacy.ttf</font>
    </family>
    <family lang="und-Zsye"><font weight="400">NotoColorEmoji.ttf</font></family>
</familyset>"#;
        let chain = fallback_chain(xml, Path::new("fonts"));
        let font = |name: &str, index: u32| ChainFont { file: Path::new("fonts").join(name), index };
        assert_eq!(
            chain,
            [
                vec![font("NotoNaskhArabic-Regular.ttf", 0), font("NotoNaskhArabic-Bold.ttf", 0)],
                vec![font("NotoSansSymbols-Regular-Subsetted.ttf", 0)],
                vec![font("NotoSansCJK-Regular.ttc", 2)],
                vec![font("NotoColorEmoji.ttf", 0)],
            ]
        );
    }
}
