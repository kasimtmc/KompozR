//! (stage 20) `web test`'s hands: what the page asks of its browser as a user does it (`POST /drive`, app.js's
//! `ime`, `realkey`, `realclick`, `realtoolbarclick`, `outsidecopy`, `newtab`), done through the browser's own input
//! pipeline — Chrome's DevTools protocol (devtools.rs), Firefox's WebDriver BiDi (bidi.rs) —, not the page's script:
//! an input method's composition events, keys whose shortcuts the browser runs (Ctrl+C's copy event, Ctrl+V's paste
//! with the clipboard's data), clicks that are a user's gesture (the clipboard read within it), the clipboard's
//! permission, a new tab (a top-level one: its sessionStorage its own).
//!
//! A line each, its words between spaces, a text last (whatever it holds):
//!
//! - `compose <text>` or `compose <start> <end> <text>`: the input method's composing text, its caret (or its
//!   selection: UTF-16 offsets in the text) at its end or there; `commit <text>`: the composition committed as that
//!   text; `cancel`: the composition called off;
//! - `key <key>`: a key pressed and let go, `ctrl+`, `shift+`, `alt+`, `meta+` before it (a letter, a digit, Enter,
//!   Backspace, Escape, ArrowLeft, ArrowRight, Home, End);
//! - `click <x> <y>`: a mouse's click (CSS pixels from the viewport's top left);
//! - `permit-clipboard <origin>`: the clipboard read and written by the origin's pages without asking (Chrome's
//!   permissions; Firefox's prefs, set as it opens: bidi.rs);
//! - `newtab <url>`: the address opened in a new tab.

use std::path::Path;

/// What the page asks done.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Drive {
    Compose { text: String, selection: Option<(usize, usize)> },
    Commit(String),
    Cancel,
    Key { key: String, ctrl: bool, shift: bool, alt: bool, meta: bool },
    Click { x: f64, y: f64 },
    PermitClipboard { origin: String },
    NewTab { url: String },
}

impl Drive {
    /// A line read (module docs).
    pub(crate) fn parse(line: &str) -> Result<Drive, String> {
        let line = line.trim_end_matches(['\r', '\n']);
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let number = |w: Option<&str>| -> Result<f64, String> {
            w.and_then(|w| w.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("drive: {line:?}: a number?"))
        };
        Ok(match word {
            "compose" => {
                let mut words = rest.splitn(3, ' ');
                let (a, b) = (words.next().unwrap_or(""), words.next());
                match (a.parse::<usize>(), b.map(str::parse::<usize>)) {
                    (Ok(start), Some(Ok(end))) => Drive::Compose {
                        text: words.next().unwrap_or("").to_string(),
                        selection: Some((start.min(end), start.max(end))),
                    },
                    _ => Drive::Compose { text: rest.to_string(), selection: None },
                }
            }
            "commit" => Drive::Commit(rest.to_string()),
            "cancel" => Drive::Cancel,
            "key" => {
                let (mut ctrl, mut shift, mut alt, mut meta) = (false, false, false, false);
                let mut key = rest.trim();
                while let Some((modifier, after)) = key.split_once('+').filter(|(_, after)| !after.is_empty()) {
                    match modifier {
                        "ctrl" => ctrl = true,
                        "shift" => shift = true,
                        "alt" => alt = true,
                        "meta" => meta = true,
                        _ => break,
                    }
                    key = after;
                }
                if key.is_empty() {
                    return Err(format!("drive: {line:?}: which key?"));
                }
                Drive::Key { key: key.to_string(), ctrl, shift, alt, meta }
            }
            "click" => {
                let mut words = rest.split_whitespace();
                Drive::Click { x: number(words.next())?, y: number(words.next())? }
            }
            "permit-clipboard" => Drive::PermitClipboard { origin: rest.trim().to_string() },
            "newtab" => Drive::NewTab { url: rest.trim().to_string() },
            _ => {
                return Err(format!(
                    "drive: {line:?}: compose, commit, cancel, key, click, permit-clipboard or newtab"
                ));
            }
        })
    }
}

/// The line done in the browser whose output directory is `out` (Chrome's profile there, else Firefox's WebDriver
/// BiDi, whose address its browser.log holds); `Ok(false)` where it has neither (WebKit's run).
pub(crate) fn drive(out: &Path, line: &str) -> Result<bool, String> {
    let what = Drive::parse(line)?;
    if crate::devtools::drive(&out.join("chrome-profile"), &what)? {
        return Ok(true);
    }
    crate::bidi::drive(out, &what)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_are_read() {
        assert_eq!(Drive::parse("compose かな").unwrap(), Drive::Compose { text: "かな".into(), selection: None });
        assert_eq!(
            Drive::parse("compose 2 1 か な").unwrap(),
            Drive::Compose { text: "か な".into(), selection: Some((1, 2)) }
        );
        assert_eq!(Drive::parse("commit 仮名 ").unwrap(), Drive::Commit("仮名 ".into()));
        assert_eq!(Drive::parse("cancel").unwrap(), Drive::Cancel);
        assert_eq!(
            Drive::parse("key ctrl+shift+a").unwrap(),
            Drive::Key { key: "a".into(), ctrl: true, shift: true, alt: false, meta: false }
        );
        assert_eq!(
            Drive::parse("key ctrl++").unwrap(),
            Drive::Key { key: "+".into(), ctrl: true, shift: false, alt: false, meta: false }
        );
        assert_eq!(Drive::parse("click 10 20.5").unwrap(), Drive::Click { x: 10.0, y: 20.5 });
        assert!(Drive::parse("click 10").is_err());
        assert!(Drive::parse("key ").is_err());
        assert!(Drive::parse("jump").is_err());
    }
}
