//! (stage 20) `web test`'s fingers and hands in Chrome: the DevTools protocol, over the WebSocket of the port Chrome
//! chose (web_gpu_test.rs's `open_chrome` asks for one of the system's choosing, which Chrome writes into its
//! profile's DevToolsActivePort).
//!
//! - Touches Chrome takes as a touch screen's (`Input.dispatchTouchEvent`), its own gestures with them — a long press,
//!   the context menu at its end, what it does to the focus — as a phone's Chrome has them. A page script's events
//!   are only events: the browser's gestures don't follow them. The page asks its server for one (`POST /touch`,
//!   app.js's `touchdown` and `touchup`).
//! - What drive.rs asks of Chrome (`POST /drive`, app.js's `ime`, `realkey`, `realclick`, …): an input method's
//!   composition (`Input.imeSetComposition`, `Input.insertText`: Chrome's own IME pipeline, its composition events
//!   trusted), keys and clicks as the user's (`Input.dispatchKeyEvent`, `Input.dispatchMouseEvent`: the browser's
//!   shortcuts — Ctrl+C's copy event — and a user's gesture with them), the clipboard's permissions
//!   (`Browser.grantPermissions`), a new tab (`Target.createTarget`: a top-level one, its sessionStorage its own).
//!
//! The protocol's WebSocket is std alone ([`Socket`], bidi.rs's too): a client's frames, masked, text; the answers
//! read until the call's own.

use crate::drive::Drive;
use crate::json::{self, Json, quoted};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// A page's DevTools connection, or the browser's.
pub(crate) struct DevTools {
    socket: Socket,
    next: u64,
}

/// The connections (the page's, the browser's) of the browser whose profile is the path, made as first needed.
static OPEN: Mutex<Option<Open>> = Mutex::new(None);

/// A browser's connections: its profile, its port, its page's, its own (made at its first use).
struct Open {
    profile: PathBuf,
    port: u16,
    page: DevTools,
    browser: Option<DevTools>,
}

impl Open {
    fn browser(&mut self) -> Result<&mut DevTools, String> {
        if self.browser.is_none() {
            self.browser = Some(DevTools::browser(self.port)?);
        }
        self.browser.as_mut().ok_or_else(|| "DevTools: no browser connection".to_string())
    }
}

/// The connections of a browser that is gone (a run's end) let go.
pub(crate) fn forget() {
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A touch the page asked for (`start <x> <y>`, `move <x> <y>`, `end`: CSS pixels from the viewport's top left, one
/// finger) sent to the browser of that profile; `Ok(false)`: it has no DevTools port (Firefox's, WebKit's run).
pub(crate) fn touch(profile: &Path, what: &str) -> Result<bool, String> {
    let mut words = what.split_whitespace();
    let kind = match words.next() {
        Some("start") => "touchStart",
        Some("move") => "touchMove",
        Some("end") => "touchEnd",
        _ => return Err(format!("touch: {what:?}: start, move or end")),
    };
    let number = |w: Option<&str>| w.and_then(|w| w.parse::<f64>().ok()).filter(|v| v.is_finite());
    let points = match kind {
        "touchEnd" => String::new(),
        _ => {
            let (Some(x), Some(y)) = (number(words.next()), number(words.next())) else {
                return Err(format!("touch: {what:?}: where?"));
            };
            format!(r#"{{"x":{x},"y":{y},"id":1,"radiusX":4,"radiusY":4,"force":0.5}}"#)
        }
    };
    with_open(profile, |open| {
        open.page.call("Input.dispatchTouchEvent", &format!(r#"{{"type":"{kind}","touchPoints":[{points}]}}"#))?;
        Ok(())
    })
}

/// What drive.rs asks done in the browser of that profile; `Ok(false)`: it has no DevTools port.
pub(crate) fn drive(profile: &Path, what: &Drive) -> Result<bool, String> {
    with_open(profile, |open| {
        let page = &mut open.page;
        match what {
            Drive::Compose { text, selection } => {
                let (start, end) = selection.unwrap_or_else(|| {
                    let n = text.encode_utf16().count();
                    (n, n)
                });
                page.call(
                    "Input.imeSetComposition",
                    &format!(r#"{{"text":{},"selectionStart":{start},"selectionEnd":{end}}}"#, quoted(text)),
                )?;
            }
            Drive::Commit(text) => {
                page.call("Input.insertText", &format!(r#"{{"text":{}}}"#, quoted(text)))?;
            }
            // (an empty composition: Chrome's cancel, the composition's text gone, the field's as it was)
            Drive::Cancel => {
                page.call("Input.imeSetComposition", r#"{"text":"","selectionStart":0,"selectionEnd":0}"#)?;
            }
            Drive::Key { key, ctrl, shift, alt, meta } => {
                // (the protocol's modifiers: Alt 1, Ctrl 2, Meta 4, Shift 8)
                let modifiers = u8::from(*alt) | u8::from(*ctrl) << 1 | u8::from(*meta) << 2 | u8::from(*shift) << 3;
                let (code, vk) = key_code(key)?;
                // (a key that types, unmodified or with Shift: its text too, as Chrome types it)
                let text = if !*ctrl && !*alt && !*meta && key.chars().count() == 1 {
                    let typed = if *shift { key.to_uppercase() } else { key.clone() };
                    format!(r#","text":{}"#, quoted(&typed))
                } else {
                    String::new()
                };
                let keyed = |kind: &str, text: &str| {
                    format!(
                        r#"{{"type":"{kind}","modifiers":{modifiers},"key":{},"code":"{code}","windowsVirtualKeyCode":{vk}{text}}}"#,
                        quoted(key)
                    )
                };
                page.call(
                    "Input.dispatchKeyEvent",
                    &keyed(if text.is_empty() { "rawKeyDown" } else { "keyDown" }, &text),
                )?;
                page.call("Input.dispatchKeyEvent", &keyed("keyUp", ""))?;
            }
            Drive::Click { x, y } => {
                let at = format!(r#""x":{x},"y":{y}"#);
                page.call("Input.dispatchMouseEvent", &format!(r#"{{"type":"mouseMoved",{at}}}"#))?;
                for kind in ["mousePressed", "mouseReleased"] {
                    page.call(
                        "Input.dispatchMouseEvent",
                        &format!(r#"{{"type":"{kind}",{at},"button":"left","buttons":1,"clickCount":1}}"#),
                    )?;
                }
            }
            Drive::PermitClipboard { origin } => {
                open.browser()?.call(
                    "Browser.grantPermissions",
                    &format!(
                        r#"{{"origin":{},"permissions":["clipboardReadWrite","clipboardSanitizedWrite"]}}"#,
                        quoted(origin)
                    ),
                )?;
            }
            Drive::NewTab { url } => {
                open.browser()?.call("Target.createTarget", &format!(r#"{{"url":{}}}"#, quoted(url)))?;
            }
        }
        Ok(())
    })
}

/// `act` with the connections of the browser of that profile, made at their first use; `Ok(false)` where the
/// profile has no DevTools port.
fn with_open(profile: &Path, act: impl FnOnce(&mut Open) -> Result<(), String>) -> Result<bool, String> {
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if open.as_ref().is_none_or(|o| o.profile != profile) {
        let Some(port) = port_of(profile)? else { return Ok(false) };
        *open = Some(Open { profile: profile.to_path_buf(), port, page: DevTools::page(port)?, browser: None });
    }
    act(open.as_mut().ok_or("DevTools: no connection")?)?;
    Ok(true)
}

/// The DevTools port in the profile's DevToolsActivePort; none where there is none.
fn port_of(profile: &Path) -> Result<Option<u16>, String> {
    let Ok(active) = std::fs::read_to_string(profile.join("DevToolsActivePort")) else { return Ok(None) };
    Ok(Some(active.lines().next().and_then(|l| l.trim().parse().ok()).ok_or("DevToolsActivePort: no port")?))
}

/// A key's DOM code and Windows virtual key code (what Chrome's key events carry): a letter's or digit's, or a
/// named key's.
fn key_code(key: &str) -> Result<(String, u32), String> {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => {
            Ok((format!("Key{}", c.to_ascii_uppercase()), c.to_ascii_uppercase() as u32))
        }
        (Some(c), None) if c.is_ascii_digit() => Ok((format!("Digit{c}"), c as u32)),
        _ => match key {
            "Enter" => Ok(("Enter".into(), 13)),
            "Backspace" => Ok(("Backspace".into(), 8)),
            "Escape" => Ok(("Escape".into(), 27)),
            "ArrowLeft" => Ok(("ArrowLeft".into(), 37)),
            "ArrowRight" => Ok(("ArrowRight".into(), 39)),
            "Home" => Ok(("Home".into(), 36)),
            "End" => Ok(("End".into(), 35)),
            other => Err(format!("DevTools: no key code for {other:?}")),
        },
    }
}

impl DevTools {
    /// The browser's page's (its first).
    fn page(port: u16) -> Result<DevTools, String> {
        let list = http_get(port, "/json/list")?;
        let targets = json::parse(&list)?;
        let page = targets
            .as_array()
            .iter()
            .find(|t| t.get("type").as_str() == Some("page"))
            .and_then(|t| t.get("webSocketDebuggerUrl").as_str().map(String::from))
            .ok_or("DevTools: no page")?;
        DevTools::at(port, &page)
    }

    /// The browser's own (its permissions, its tabs).
    fn browser(port: u16) -> Result<DevTools, String> {
        let version = json::parse(&http_get(port, "/json/version")?)?;
        let url = version.get("webSocketDebuggerUrl").as_str().ok_or("DevTools: no browser target")?.to_string();
        DevTools::at(port, &url)
    }

    fn at(port: u16, url: &str) -> Result<DevTools, String> {
        let path = url.split_once("://").and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_string()));
        let path = path.ok_or_else(|| format!("DevTools: {url}: no path"))?;
        Ok(DevTools { socket: Socket::open(port, &path).map_err(|e| format!("DevTools: {e}"))?, next: 1 })
    }

    /// A method called, its answer waited for (the events between left out): its `result`, or its `error`'s message.
    fn call(&mut self, method: &str, params: &str) -> Result<Json, String> {
        let id = self.next;
        self.next += 1;
        self.socket.send(format!(r#"{{"id":{id},"method":"{method}","params":{params}}}"#).as_bytes())?;
        loop {
            let answer = json::parse(&self.socket.receive()?)?;
            if answer.get("id") != &Json::Number(id as f64) {
                continue;
            }
            if let Some(message) = answer.get("error").get("message").as_str() {
                return Err(format!("DevTools: {method}: {message}"));
            }
            return Ok(answer.get("result").clone());
        }
    }
}

/// A WebSocket client's connection to 127.0.0.1 (a browser's protocol: the DevTools', WebDriver BiDi's).
pub(crate) struct Socket {
    stream: TcpStream,
}

impl Socket {
    /// Opened at `path` of the port (the opening handshake; its answer's head read a byte at a time: the frames after
    /// it are the protocol's).
    pub(crate) fn open(port: u16, path: &str) -> Result<Socket, String> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        stream.set_read_timeout(Some(Duration::from_secs(60))).map_err(|e| e.to_string())?;
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: a29tcG96ci1kZXZ0b29scw==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        .map_err(|e| e.to_string())?;
        let mut head = Vec::new();
        let mut byte = [0u8];
        while !head.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).map_err(|e| e.to_string())?;
            head.push(byte[0]);
        }
        if !head.starts_with(b"HTTP/1.1 101") {
            return Err(String::from_utf8_lossy(&head).lines().next().unwrap_or("").to_string());
        }
        Ok(Socket { stream })
    }

    /// A text frame, masked (a client's).
    pub(crate) fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.frame(0x1, data)
    }

    fn frame(&mut self, opcode: u8, data: &[u8]) -> Result<(), String> {
        let mask = [0x6b, 0x7a, 0x72, 0x21];
        let mut frame = vec![0x80 | opcode];
        match data.len() {
            n if n < 126 => frame.push(0x80 | n as u8),
            n if n < 1 << 16 => {
                frame.push(0x80 | 126);
                frame.extend((n as u16).to_be_bytes());
            }
            n => {
                frame.push(0x80 | 127);
                frame.extend((n as u64).to_be_bytes());
            }
        }
        frame.extend(mask);
        frame.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.stream.write_all(&frame).map_err(|e| format!("WebSocket: {e}"))
    }

    /// A message (its frames' data joined), its control frames passed over (a ping answered).
    pub(crate) fn receive(&mut self) -> Result<String, String> {
        let mut message = Vec::new();
        loop {
            let mut head = [0u8; 2];
            self.read(&mut head)?;
            let mut length = u64::from(head[1] & 0x7f);
            if length == 126 {
                let mut n = [0u8; 2];
                self.read(&mut n)?;
                length = u64::from(u16::from_be_bytes(n));
            } else if length == 127 {
                let mut n = [0u8; 8];
                self.read(&mut n)?;
                length = u64::from_be_bytes(n);
            }
            let mut data = vec![0u8; length as usize];
            self.read(&mut data)?;
            let opcode = head[0] & 0x0f;
            if opcode == 0x8 {
                return Err("WebSocket: the browser closed the connection".into());
            }
            if opcode == 0x9 {
                self.frame(0xA, &data)?;
                continue;
            }
            if opcode < 0x8 {
                message.extend(data);
                if head[0] & 0x80 != 0 {
                    return String::from_utf8(message).map_err(|e| format!("WebSocket: {e}"));
                }
            }
        }
    }

    fn read(&mut self, into: &mut [u8]) -> Result<(), String> {
        self.stream.read_exact(into).map_err(|e| format!("WebSocket: {e}"))
    }
}

/// A GET's body (the DevTools port's own HTTP: its target list).
fn http_get(port: u16, path: &str) -> Result<String, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| format!("DevTools: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(30))).map_err(|e| e.to_string())?;
    write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
        .map_err(|e| format!("DevTools: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).map_err(|e| format!("DevTools: {e}"))? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let mut body = Vec::new();
    match length {
        Some(n) => {
            body.resize(n, 0);
            reader.read_exact(&mut body).map_err(|e| format!("DevTools: {e}"))?;
        }
        None => {
            reader.read_to_end(&mut body).map_err(|e| format!("DevTools: {e}"))?;
        }
    }
    String::from_utf8(body).map_err(|e| format!("DevTools: {e}"))
}
