//! Responses: Ktor's `HttpResponse` (its status, headers, version, request, and its body read as text, bytes, a
//! `Serializable` type or a channel), `HttpResponseData` (what an engine answers) and `HttpProtocolVersion`.

use crate::channel::ByteReadChannel;
use crate::client::HttpClient;
use crate::content_type::ContentType;
use crate::exception::HttpException;
use crate::headers::{Headers, HttpHeaders};
use crate::request::HttpRequest;
use crate::status::HttpStatusCode;
use crate::url::Url;
use kompoz_json::Serializable;
use std::any::{Any, TypeId};
use std::borrow::Cow;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// An answer's HTTP version (Ktor's `HttpProtocolVersion`: `HTTP/1.1` …).
///
/// Kotlin: `HttpProtocolVersion(name: String, major: Int, minor: Int)`
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HttpProtocolVersion {
    pub name: Cow<'static, str>,
    pub major: u8,
    pub minor: u8,
}

impl HttpProtocolVersion {
    pub const HTTP_2_0: HttpProtocolVersion = HttpProtocolVersion { name: Cow::Borrowed("HTTP"), major: 2, minor: 0 };
    pub const HTTP_1_1: HttpProtocolVersion = HttpProtocolVersion { name: Cow::Borrowed("HTTP"), major: 1, minor: 1 };
    pub const HTTP_1_0: HttpProtocolVersion = HttpProtocolVersion { name: Cow::Borrowed("HTTP"), major: 1, minor: 0 };
    pub const SPDY_3: HttpProtocolVersion = HttpProtocolVersion { name: Cow::Borrowed("SPDY"), major: 3, minor: 0 };
    pub const QUIC: HttpProtocolVersion = HttpProtocolVersion { name: Cow::Borrowed("QUIC"), major: 1, minor: 0 };

    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub(crate) fn of_core(v: kompoz_platform_sys::http::HttpVersion) -> HttpProtocolVersion {
        use kompoz_platform_sys::http::HttpVersion;
        match v {
            HttpVersion::Http10 => HttpProtocolVersion::HTTP_1_0,
            HttpVersion::Http11 => HttpProtocolVersion::HTTP_1_1,
            HttpVersion::Http2 => HttpProtocolVersion::HTTP_2_0,
            HttpVersion::Http3 => HttpProtocolVersion::QUIC,
        }
    }
}

impl fmt::Display for HttpProtocolVersion {
    /// As Ktor writes it: `HTTP/1.1`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}.{}", self.name, self.major, self.minor)
    }
}

/// What an engine answers (Ktor's `HttpResponseData`): the status, headers and version, the body as it comes, and
/// the URL that answered where redirects were followed.
///
/// Kotlin: `HttpResponseData`
#[derive(Debug)]
pub struct HttpResponseData {
    pub status: HttpStatusCode,
    pub headers: Headers,
    pub version: HttpProtocolVersion,
    pub body: ByteReadChannel,
    /// The URL that answered, where the engine followed redirects to another.
    pub final_url: Option<Url>,
    pub request_time: SystemTime,
}

impl HttpResponseData {
    /// An answer of `status` with `headers` and `body`, HTTP/1.1, now.
    pub fn new(status: HttpStatusCode, headers: Headers, body: ByteReadChannel) -> HttpResponseData {
        HttpResponseData {
            status,
            headers,
            version: HttpProtocolVersion::HTTP_1_1,
            body,
            final_url: None,
            request_time: SystemTime::now(),
        }
    }
}

/// A response's body: held whole, or read as it comes (once).
pub(crate) enum ResponseBody {
    Saved(Arc<[u8]>),
    Streaming(ByteReadChannel),
    Taken,
}

/// A response (Ktor's `HttpResponse`): its status, headers, version and request, and its body — read whole where
/// the call read it (`client.get(url)`: as often as asked), else read as it comes, once
/// ([`HttpStatement::execute`](crate::HttpStatement::execute)).
///
/// Kotlin: `HttpResponse`
#[derive(Clone)]
pub struct HttpResponse {
    pub status: HttpStatusCode,
    pub headers: Headers,
    pub version: HttpProtocolVersion,
    /// What was sent (after the redirects the client followed itself: the last hop's).
    pub request: HttpRequest,
    /// When the request was sent and when the answer's head came (Ktor's `requestTime`, `responseTime`).
    pub request_time: SystemTime,
    pub response_time: SystemTime,
    pub(crate) body: Arc<Mutex<ResponseBody>>,
    pub(crate) client: HttpClient,
}

impl HttpResponse {
    pub(crate) fn new(client: &HttpClient, request: HttpRequest, data: HttpResponseData) -> HttpResponse {
        let mut request = request;
        if let Some(url) = data.final_url {
            request.url = url;
        }
        HttpResponse {
            status: data.status,
            headers: data.headers,
            version: data.version,
            request,
            request_time: data.request_time,
            response_time: SystemTime::now(),
            body: Arc::new(Mutex::new(ResponseBody::Streaming(data.body))),
            client: client.clone(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ResponseBody> {
        self.body.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The client that made it (Ktor's `call.client`).
    pub fn client(&self) -> &HttpClient {
        &self.client
    }

    /// Its body's type (Ktor's `contentType()`).
    pub fn content_type(&self) -> Option<ContentType> {
        self.headers.get(HttpHeaders::ContentType).and_then(ContentType::parse)
    }

    /// Its body's length as `Content-Length` says (Ktor's `contentLength()`).
    pub fn content_length(&self) -> Option<u64> {
        self.headers.get(HttpHeaders::ContentLength).and_then(|l| l.trim().parse().ok())
    }

    /// Its body's charset: its `Content-Type`'s, else UTF-8 (Ktor's `HttpPlainText`'s fallback).
    pub fn charset(&self) -> String {
        self.content_type().and_then(|c| c.charset().map(str::to_string)).unwrap_or_else(|| "UTF-8".into())
    }

    /// Whether its body is held whole.
    pub fn is_saved(&self) -> bool {
        matches!(*self.lock(), ResponseBody::Saved(_))
    }

    /// Its body read whole and held (Ktor's `call.save()`): what can be read again after.
    pub(crate) async fn save(&self) -> Result<(), HttpException> {
        let channel = {
            let mut b = self.lock();
            match std::mem::replace(&mut *b, ResponseBody::Taken) {
                ResponseBody::Streaming(c) => c,
                other => {
                    *b = other;
                    return Ok(());
                }
            }
        };
        let mut channel = channel;
        let bytes = channel.read_remaining(usize::MAX).await?;
        *self.lock() = ResponseBody::Saved(bytes.into());
        Ok(())
    }

    /// What is left of a streamed body dropped (the exchange stopped): a response closed.
    pub(crate) fn cancel_body(&self) {
        let mut b = self.lock();
        if let ResponseBody::Streaming(c) = &mut *b {
            c.cancel();
            *b = ResponseBody::Taken;
        }
    }

    /// A tap on its streamed body's reads (`onDownload`, `Logging`).
    pub(crate) fn tap_body(&self, tap: crate::channel::TapFn) {
        if let ResponseBody::Streaming(c) = &mut *self.lock() {
            c.tap(tap);
        }
    }

    /// Its body as it comes (Ktor's `bodyAsChannel()`): a channel of what is held where it is read whole; the
    /// streamed body itself, once (a second read fails as Ktor's `DoubleReceiveException`).
    pub fn body_as_channel(&self) -> ByteReadChannel {
        let mut b = self.lock();
        match &*b {
            ResponseBody::Saved(bytes) => ByteReadChannel::new(bytes.clone()),
            ResponseBody::Streaming(_) => match std::mem::replace(&mut *b, ResponseBody::Taken) {
                ResponseBody::Streaming(c) => c,
                _ => unreachable!(),
            },
            ResponseBody::Taken => {
                let (w, r) = ByteReadChannel::pipe();
                w.fail(HttpException::IllegalArgument(
                    "Response already received: its body was read (DoubleReceiveException)".into(),
                ));
                r
            }
        }
    }

    /// Its body's bytes (Ktor's `bodyAsBytes()`, `readRawBytes()`).
    pub async fn body_as_bytes(&self) -> Result<Vec<u8>, HttpException> {
        if let ResponseBody::Saved(bytes) = &*self.lock() {
            return Ok(bytes.to_vec());
        }
        let mut c = self.body_as_channel();
        c.read_remaining(usize::MAX).await
    }

    /// Its body's text in its charset (Ktor's `bodyAsText()`: the `Content-Type`'s, else UTF-8).
    pub async fn body_as_text(&self) -> Result<String, HttpException> {
        let bytes = self.body_as_bytes().await?;
        Ok(decode_text(&bytes, &self.charset()))
    }

    /// Its body read as `T` (Ktor's `body<T>()`): `String` its text, `Vec<u8>` its bytes, any other `Serializable`
    /// type (a `#[derive(Serializable)]` one, a `JsonElement`) by the client's `ContentNegotiation` for the body's
    /// type.
    pub async fn body<T: Serializable + 'static>(&self) -> Result<T, HttpException> {
        if TypeId::of::<T>() == TypeId::of::<String>() {
            let text: Box<dyn Any> = Box::new(self.body_as_text().await?);
            return Ok(*text.downcast::<T>().expect("a String"));
        }
        if TypeId::of::<T>() == TypeId::of::<Vec<u8>>() {
            let bytes: Box<dyn Any> = Box::new(self.body_as_bytes().await?);
            return Ok(*bytes.downcast::<T>().expect("bytes"));
        }
        let bytes = self.body_as_bytes().await?;
        let target = TypeTarget::of::<T>();
        let value = self.client.transform_response_body(self, &target, &bytes)?;
        Ok(*value.downcast::<T>().expect("the converter's value of the type asked for"))
    }

    /// Its body's text where it is held whole (what a response exception says; empty where it is streamed).
    pub(crate) fn cached_text(&self) -> String {
        match &*self.lock() {
            ResponseBody::Saved(bytes) => decode_text(bytes, &self.charset()),
            _ => String::new(),
        }
    }
}

impl fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpResponse[{}, {}]", self.request.url, self.status)
    }
}

impl fmt::Display for HttpResponse {
    /// As Ktor's `toString()`: `HttpResponse[https://…, 200 OK]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpResponse[{}, {}]", self.request.url, self.status)
    }
}

/// The type a body is read as (Ktor's `TypeInfo`): its name, and how a `Json` format reads it.
pub struct TypeTarget {
    pub type_name: &'static str,
    pub type_id: TypeId,
    decode: fn(&kompoz_json::Json, &str) -> Result<Box<dyn Any>, kompoz_json::SerializationException>,
}

impl TypeTarget {
    pub fn of<T: Serializable + 'static>() -> TypeTarget {
        TypeTarget {
            type_name: std::any::type_name::<T>(),
            type_id: TypeId::of::<T>(),
            decode: |json, text| {
                json.try_decode_from_string::<T>(text)
                    .map(|v| Box::new(v) as Box<dyn Any>)
                    .map_err(|e| kompoz_json::SerializationException::new(e.to_string()))
            },
        }
    }

    /// `text` read as the type by `json`.
    pub fn decode_json(
        &self,
        json: &kompoz_json::Json,
        text: &str,
    ) -> Result<Box<dyn Any>, kompoz_json::SerializationException> {
        (self.decode)(json, text)
    }
}

impl fmt::Debug for TypeTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TypeTarget({})", self.type_name)
    }
}

/// `bytes` as text of `charset`: UTF-8 (bytes that aren't replaced, as Kotlin's decoder does), ISO-8859-1, US-ASCII,
/// UTF-16 (its BOM's order, else big-endian), UTF-16BE and UTF-16LE; another charset read as UTF-8.
pub fn decode_text(bytes: &[u8], charset: &str) -> String {
    let c = charset.trim().trim_matches('"').to_ascii_lowercase().replace('_', "-");
    match c.as_str() {
        "iso-8859-1" | "latin1" | "latin-1" | "l1" | "iso8859-1" => bytes.iter().map(|&b| b as char).collect(),
        "us-ascii" | "ascii" => bytes.iter().map(|&b| if b < 128 { b as char } else { '\u{FFFD}' }).collect(),
        "utf-16" | "utf-16be" | "utf-16le" => {
            let (body, le) = match bytes {
                [0xFF, 0xFE, rest @ ..] if c == "utf-16" => (rest, true),
                [0xFE, 0xFF, rest @ ..] if c == "utf-16" => (rest, false),
                _ => (bytes, c == "utf-16le"),
            };
            let units =
                body.as_chunks::<2>().0.iter().map(|&p| if le { u16::from_le_bytes(p) } else { u16::from_be_bytes(p) });
            char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect()
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_read_in_their_charsets() {
        assert_eq!(decode_text("ğ".as_bytes(), "UTF-8"), "ğ");
        assert_eq!(decode_text(&[0xE7], "ISO-8859-1"), "ç");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'a', 0], "utf-16"), "a");
        assert_eq!(decode_text(&[0, b'a'], "UTF-16BE"), "a");
        assert_eq!(decode_text(&[b'x', 0xFF], "utf-8"), "x\u{FFFD}");
        assert_eq!(HttpProtocolVersion::HTTP_1_1.to_string(), "HTTP/1.1");
    }
}
