//! (stage 20) `web test`'s hands in Firefox: WebDriver BiDi, over the WebSocket of the port Firefox chose
//! (web_gpu_test.rs's `open_firefox`, driven: `--remote-debugging-port=0`, the address it listens on written to its
//! output, browser.log), a session of its own (devtools.rs's [`Socket`]).
//!
//! - An input method's composition through Gecko's own: the TextInputProcessor (`nsITextInputProcessor`, what
//!   Firefox's own IME tests drive, an IME's composition as a native one's goes — the widget's composition events,
//!   forwarded to the focused page's process, trusted there), run in the browser window's privileged script (BiDi's
//!   `moz:scope: chrome` contexts, which Firefox opens to a client only with MOZ_REMOTE_ALLOW_SYSTEM_ACCESS=1 in its
//!   environment). WebDriver itself has no composition: its keys are keys.
//! - Keys and clicks as the user's (`input.performActions`: the browser's shortcuts run, a user's gesture with them).
//! - The clipboard's permission: Firefox's prefs, set as it opens (`dom.events.testing.asyncClipboard`: the
//!   clipboard read without its paste button); a new tab (`browsingContext.create`).
//! - The browser closed through its protocol at a run's end ([`close`]): a Flatpak's Firefox isn't the process
//!   started (bubblewrap's child).

use crate::devtools::Socket;
use crate::drive::Drive;
use crate::json::{self, Json, quoted};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A session with the browser of an output directory: its page's context (the first tab's) and its window's
/// privileged one.
struct Bidi {
    socket: Socket,
    next: u64,
    content: String,
    chrome: Option<String>,
}

static OPEN: Mutex<Option<(PathBuf, Bidi)>> = Mutex::new(None);

/// The port in the browser's output (`WebDriver BiDi listening on ws://127.0.0.1:<port>`); none where it says none.
fn port_of(out: &Path) -> Option<u16> {
    let log = std::fs::read_to_string(out.join("browser.log")).ok()?;
    let (_, rest) = log.split_once("WebDriver BiDi listening on ws://")?;
    let address = rest.split_whitespace().next()?.trim_end_matches('/');
    address.rsplit_once(':')?.1.parse().ok()
}

/// What drive.rs asks done in the browser of that output directory; `Ok(false)` where it has no BiDi.
pub(crate) fn drive(out: &Path, what: &Drive) -> Result<bool, String> {
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if open.as_ref().is_none_or(|(p, _)| p != out) {
        let Some(port) = port_of(out) else { return Ok(false) };
        *open = Some((out.to_path_buf(), Bidi::open(port)?));
    }
    let (_, bidi) = open.as_mut().ok_or("BiDi: no session")?;
    bidi.drive(what)?;
    Ok(true)
}

/// The browser of that output directory closed through its protocol, if it has a session or a port; whether it was.
pub(crate) fn close(out: &Path) -> bool {
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    let session = match open.take() {
        Some((p, bidi)) if p == out => Some(bidi),
        _ => port_of(out).and_then(|port| Bidi::open(port).ok()),
    };
    session.is_some_and(|mut bidi| bidi.call("browser.close", "{}").is_ok())
}

impl Bidi {
    fn open(port: u16) -> Result<Bidi, String> {
        let socket = Socket::open(port, "/session").map_err(|e| format!("BiDi: {e}"))?;
        let mut bidi = Bidi { socket, next: 1, content: String::new(), chrome: None };
        bidi.call("session.new", r#"{"capabilities":{}}"#)?;
        let tree = bidi.call("browsingContext.getTree", r#"{"maxDepth":0}"#)?;
        bidi.content = first_context(&tree).ok_or("BiDi: no tab")?;
        Ok(bidi)
    }

    /// A method called, its answer waited for (the events between left out): its `result`, or its error.
    fn call(&mut self, method: &str, params: &str) -> Result<Json, String> {
        let id = self.next;
        self.next += 1;
        self.socket.send(format!(r#"{{"id":{id},"method":"{method}","params":{params}}}"#).as_bytes())?;
        loop {
            let answer = json::parse(&self.socket.receive()?)?;
            if answer.get("id") != &Json::Number(id as f64) {
                continue;
            }
            if answer.get("type").as_str() == Some("error") {
                let (error, message) = (answer.get("error").as_str(), answer.get("message").as_str());
                return Err(format!("BiDi: {method}: {}: {}", error.unwrap_or("?"), message.unwrap_or("")));
            }
            return Ok(answer.get("result").clone());
        }
    }

    /// The browser window's privileged context (made known at its first use).
    fn chrome(&mut self) -> Result<String, String> {
        if self.chrome.is_none() {
            let tree = self.call("browsingContext.getTree", r#"{"maxDepth":0,"moz:scope":"chrome"}"#)?;
            self.chrome = Some(first_context(&tree).ok_or("BiDi: no browser window")?);
        }
        self.chrome.clone().ok_or_else(|| "BiDi: no browser window".into())
    }

    /// `body` run in the browser window with its TextInputProcessor (`tip`, one for the session: its composition
    /// goes on from call to call), the page's tab focused (the window's focus in its page, as a user's typing has
    /// it: not the address bar).
    fn with_tip(&mut self, body: &str) -> Result<(), String> {
        let script = format!(
            r#"(() => {{
                const b = window.gBrowser && window.gBrowser.selectedBrowser;
                if (b && document.activeElement !== b) b.focus();
                const tip = window.__kompozTip ||
                    (window.__kompozTip = Cc["@mozilla.org/text-input-processor;1"].createInstance(Ci.nsITextInputProcessor));
                if (!tip.beginInputTransactionForTests(window)) throw new Error("no input transaction");
                {body}
                return "done";
            }})()"#
        );
        let chrome = self.chrome()?;
        let answer = self.call(
            "script.evaluate",
            &format!(
                r#"{{"expression":{},"target":{{"context":{}}},"awaitPromise":false}}"#,
                quoted(&script),
                quoted(&chrome)
            ),
        )?;
        if answer.get("type").as_str() == Some("exception") {
            let text = answer.get("exceptionDetails").get("text").as_str().unwrap_or("?").to_string();
            return Err(format!("BiDi: the TextInputProcessor: {text}"));
        }
        Ok(())
    }

    fn actions(&mut self, actions: &str) -> Result<(), String> {
        let params = format!(r#"{{"context":{},"actions":[{actions}]}}"#, quoted(&self.content));
        self.call("input.performActions", &params)?;
        Ok(())
    }

    fn drive(&mut self, what: &Drive) -> Result<(), String> {
        match what {
            Drive::Compose { text, selection } => {
                let length = text.encode_utf16().count();
                // (the caret, or a selection as an input method's selected clause between raw ones)
                let clauses = match *selection {
                    Some((start, end)) if start < end => {
                        let mut c = String::new();
                        if start > 0 {
                            c.push_str(&format!("tip.appendClauseToPendingComposition({start}, tip.ATTR_RAW_CLAUSE);"));
                        }
                        c.push_str(&format!(
                            "tip.appendClauseToPendingComposition({}, tip.ATTR_SELECTED_CLAUSE);",
                            end.min(length) - start
                        ));
                        if end < length {
                            c.push_str(&format!(
                                "tip.appendClauseToPendingComposition({}, tip.ATTR_RAW_CLAUSE);",
                                length - end
                            ));
                        }
                        c
                    }
                    caret => format!(
                        "tip.appendClauseToPendingComposition({length}, tip.ATTR_RAW_CLAUSE);\
                         tip.setCaretInPendingComposition({});",
                        caret.map_or(length, |(at, _)| at.min(length))
                    ),
                };
                self.with_tip(&format!(
                    "tip.setPendingCompositionString({}); {clauses} tip.flushPendingComposition();",
                    quoted(text)
                ))
            }
            Drive::Commit(text) => self.with_tip(&format!("tip.commitCompositionWith({});", quoted(text))),
            Drive::Cancel => self.with_tip("tip.cancelComposition();"),
            Drive::Key { key, ctrl, shift, alt, meta } => {
                let modifiers: Vec<&str> =
                    [(*ctrl, "\u{E009}"), (*shift, "\u{E008}"), (*alt, "\u{E00A}"), (*meta, "\u{E03D}")]
                        .into_iter()
                        .filter_map(|(held, value)| held.then_some(value))
                        .collect();
                let value = match key.as_str() {
                    "Enter" => "\u{E007}".to_string(),
                    "Backspace" => "\u{E003}".to_string(),
                    "Escape" => "\u{E00C}".to_string(),
                    "ArrowLeft" => "\u{E012}".to_string(),
                    "ArrowRight" => "\u{E014}".to_string(),
                    "Home" => "\u{E011}".to_string(),
                    "End" => "\u{E010}".to_string(),
                    k if k.chars().count() == 1 => k.to_string(),
                    other => return Err(format!("BiDi: no key {other:?}")),
                };
                let step = |kind: &str, v: &str| format!(r#"{{"type":"{kind}","value":{}}}"#, quoted(v));
                let mut steps: Vec<String> = modifiers.iter().map(|m| step("keyDown", m)).collect();
                steps.push(step("keyDown", &value));
                steps.push(step("keyUp", &value));
                steps.extend(modifiers.iter().rev().map(|m| step("keyUp", m)));
                self.actions(&format!(r#"{{"type":"key","id":"keyboard","actions":[{}]}}"#, steps.join(",")))
            }
            Drive::Click { x, y } => self.actions(&format!(
                r#"{{"type":"pointer","id":"mouse","parameters":{{"pointerType":"mouse"}},"actions":[
                    {{"type":"pointerMove","x":{},"y":{},"origin":"viewport"}},
                    {{"type":"pointerDown","button":0}},{{"type":"pointerUp","button":0}}]}}"#,
                x.round() as i64,
                y.round() as i64
            )),
            // (Firefox's prefs, set as it opened: web_gpu_test.rs's `open_firefox`)
            Drive::PermitClipboard { .. } => Ok(()),
            Drive::NewTab { url } => {
                let made = self.call("browsingContext.create", r#"{"type":"tab"}"#)?;
                let context = made.get("context").as_str().ok_or("BiDi: no new tab")?.to_string();
                self.call(
                    "browsingContext.navigate",
                    &format!(r#"{{"context":{},"url":{},"wait":"none"}}"#, quoted(&context), quoted(url)),
                )?;
                Ok(())
            }
        }
    }
}

/// The first top-level context of a `browsingContext.getTree`'s result.
fn first_context(tree: &Json) -> Option<String> {
    tree.get("contexts").as_array().first()?.get("context").as_str().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_is_read_from_the_browsers_output() {
        let dir = std::env::temp_dir().join(format!("kompoz-bidi-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(port_of(&dir), None);
        std::fs::write(
            dir.join("browser.log"),
            "*** You are running in headless mode.\nWebDriver BiDi listening on ws://127.0.0.1:40123\nRead port: 0\n",
        )
        .unwrap();
        assert_eq!(port_of(&dir), Some(40123));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
