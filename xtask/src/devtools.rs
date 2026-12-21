//! (stage 20) `web test`'s fingers: touches Chrome takes as a touch screen's (the DevTools protocol's
//! `Input.dispatchTouchEvent`), its own gestures with them — a long press, the context menu at its end, what it
//! does to the focus — as a phone's Chrome has them. A page script's events are only events: the browser's
//! gestures don't follow them.
//!
//! Chrome is opened with a DevTools port of the system's choosing (web_gpu_test.rs's `open_chrome`), which it writes
//! into its profile's DevToolsActivePort; the page asks its server for a touch (`POST /touch`, app.js's `touchdown`
//! and `touchup`), which sends it to the page's target over the protocol's WebSocket (std alone: a client's frames,
//! masked, text; the answers read until the call's own).

use crate::json::{self, Json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// A page's DevTools connection.
pub(crate) struct DevTools {
    stream: TcpStream,
    next: u64,
}

/// The connection of the browser whose profile is the path, made at its first touch.
static OPEN: Mutex<Option<(PathBuf, DevTools)>> = Mutex::new(None);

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
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if open.as_ref().is_none_or(|(p, _)| p != profile) {
        let Some(tools) = DevTools::page(profile)? else { return Ok(false) };
        *open = Some((profile.to_path_buf(), tools));
    }
    let (_, tools) = open.as_mut().ok_or("touch: no DevTools")?;
    tools.call("Input.dispatchTouchEvent", &format!(r#"{{"type":"{kind}","touchPoints":[{points}]}}"#))?;
    Ok(true)
}

impl DevTools {
    /// The browser's page's (its first): `None` where the profile has no DevTools port.
    fn page(profile: &Path) -> Result<Option<DevTools>, String> {
        let Ok(active) = std::fs::read_to_string(profile.join("DevToolsActivePort")) else { return Ok(None) };
        let port: u16 =
            active.lines().next().and_then(|l| l.trim().parse().ok()).ok_or("DevToolsActivePort: no port")?;
        let list = http_get(port, "/json/list")?;
        let targets = json::parse(&list)?;
        let page = targets
            .as_array()
            .iter()
            .find(|t| t.get("type").as_str() == Some("page"))
            .and_then(|t| t.get("webSocketDebuggerUrl").as_str().map(String::from))
            .ok_or("DevTools: no page")?;
        let path = page.split_once("://").and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_string()));
        let path = path.ok_or_else(|| format!("DevTools: {page}: no path"))?;
        let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| format!("DevTools: {e}"))?;
        stream.set_read_timeout(Some(Duration::from_secs(30))).map_err(|e| e.to_string())?;
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: a29tcG96ci1kZXZ0b29scw==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        .map_err(|e| format!("DevTools: {e}"))?;
        // (the answer's head, read a byte at a time: the frames after it are the protocol's)
        let mut head = Vec::new();
        let mut byte = [0u8];
        while !head.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).map_err(|e| format!("DevTools: {e}"))?;
            head.push(byte[0]);
        }
        if !head.starts_with(b"HTTP/1.1 101") {
            return Err(format!("DevTools: {}", String::from_utf8_lossy(&head).lines().next().unwrap_or("")));
        }
        Ok(Some(DevTools { stream, next: 1 }))
    }

    /// A method called, its answer waited for (the events between left out): its `result`, or its `error`'s message.
    fn call(&mut self, method: &str, params: &str) -> Result<Json, String> {
        let id = self.next;
        self.next += 1;
        self.send(format!(r#"{{"id":{id},"method":"{method}","params":{params}}}"#).as_bytes())?;
        loop {
            let answer = json::parse(&self.receive()?)?;
            if answer.get("id") != &Json::Number(id as f64) {
                continue;
            }
            if let Some(message) = answer.get("error").get("message").as_str() {
                return Err(format!("DevTools: {method}: {message}"));
            }
            return Ok(answer.get("result").clone());
        }
    }

    /// A text frame, masked (a client's).
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        let mask = [0x6b, 0x7a, 0x72, 0x21];
        let mut frame = vec![0x81];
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
        self.stream.write_all(&frame).map_err(|e| format!("DevTools: {e}"))
    }

    /// A message (its frames' data joined), its control frames passed over.
    fn receive(&mut self) -> Result<String, String> {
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
                return Err("DevTools: the browser closed the connection".into());
            }
            if opcode < 0x8 {
                message.extend(data);
                if head[0] & 0x80 != 0 {
                    return String::from_utf8(message).map_err(|e| format!("DevTools: {e}"));
                }
            }
        }
    }

    fn read(&mut self, into: &mut [u8]) -> Result<(), String> {
        self.stream.read_exact(into).map_err(|e| format!("DevTools: {e}"))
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
