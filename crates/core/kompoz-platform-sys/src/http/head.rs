//! A response's head as the clients read it: a status line (`HTTP/1.1 200 OK`, `HTTP/2 200`), header lines in order
//! (an obsolete folded line joined to the one before), and the head made of them — its `Content-Length` kept only
//! where it is the body's length.
//!
//! (The lines' reading is the clients' that hand raw lines over, libcurl and WinHTTP: unused where the client gives a
//! dictionary.)
#![cfg_attr(any(target_os = "macos", target_os = "android"), allow(dead_code))]

use super::{HttpHead, HttpVersion};

/// A status line's version, status and reason; none if it isn't one.
pub fn status_line(line: &str) -> Option<(HttpVersion, u16, String)> {
    let line = line.trim_end_matches(['\r', '\n']);
    let rest = line.strip_prefix("HTTP/")?;
    let (version, rest) = rest.split_once(' ').unwrap_or((rest, ""));
    let version = version_of(version)?;
    let (code, reason) = rest.trim_start().split_once(' ').unwrap_or((rest.trim_start(), ""));
    let status = code.parse::<u16>().ok().filter(|s| (100..1000).contains(s))?;
    Some((version, status, reason.trim().to_string()))
}

/// A version's number as a status line or a client writes it (`1.1`, `2`, `2.0`, `3`).
pub fn version_of(text: &str) -> Option<HttpVersion> {
    match text.trim().to_ascii_lowercase().trim_start_matches("http/") {
        "1.0" => Some(HttpVersion::Http10),
        "1.1" => Some(HttpVersion::Http11),
        "2" | "2.0" | "h2" => Some(HttpVersion::Http2),
        "3" | "3.0" | "h3" => Some(HttpVersion::Http3),
        _ => None,
    }
}

/// Gathers header lines as they come (one at a time, their line ends included or not).
#[derive(Default, Debug)]
pub struct HeaderLines {
    pub headers: Vec<(String, String)>,
}

impl HeaderLines {
    /// One line: `Name: value`, or a continuation of the one before (starting with a space or a tab). An empty line
    /// or one without a colon is not a header.
    pub fn push(&mut self, line: &str) {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            return;
        }
        if line.starts_with([' ', '\t']) {
            if let Some((_, v)) = self.headers.last_mut() {
                if !v.is_empty() {
                    v.push(' ');
                }
                v.push_str(line.trim());
            }
            return;
        }
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim();
            if !name.is_empty() {
                self.headers.push((name.to_string(), value.trim().to_string()));
            }
        }
    }
}

/// The head of a response: `content_length` from its `Content-Length` (the last one), none where the body is sent
/// in chunks, or where `decoded` (the client decoded the body from its `Content-Encoding`, so the header counts other
/// bytes than those handed over). (A HEAD's keeps it: the length of the body a GET would have.)
pub fn make_head(
    version: HttpVersion,
    status: u16,
    reason: String,
    headers: Vec<(String, String)>,
    final_url: String,
    decoded: bool,
) -> HttpHead {
    let last = |name: &str| headers.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim());
    let chunked = last("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    let encoded = last("content-encoding").is_some_and(|v| !v.is_empty() && !v.eq_ignore_ascii_case("identity"));
    let content_length =
        if chunked || (decoded && encoded) { None } else { last("content-length").and_then(|v| v.parse().ok()) };
    HttpHead { status, reason, version, headers, content_length, final_url }
}

#[cfg_attr(not(any(windows, target_os = "android", target_os = "macos")), allow(dead_code))]
/// Whether a response to `method` with `status` has no body whatever its headers say (RFC 9110 §6.4.1).
pub fn has_no_body(method: &super::HttpMethod, status: u16) -> bool {
    *method == super::HttpMethod::Head || status < 200 || status == 204 || status == 304
}
