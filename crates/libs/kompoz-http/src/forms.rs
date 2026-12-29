//! Forms: Ktor's `FormDataContent` (`application/x-www-form-urlencoded`), `MultiPartFormDataContent`
//! (`multipart/form-data`) and its `formData { }` builder, written byte for byte as Ktor writes them; and
//! `submitForm`, `submitFormWithBinaryData`.

use crate::content::{IntoBody, OutgoingContent, ReadOpener};
use crate::content_type::{ContentType, ContentTypeApplication, ContentTypeMultiPart, escape_if_needed};
use crate::headers::{Headers, HeadersBuilder, HttpHeaders, Parameters};
use crate::url::encode_url_parameter;
use std::fmt;
use std::io::Read;
use std::sync::Arc;

/// The parameters as a form writes them (Ktor's `formUrlEncode()`): `name=value` pairs joined by `&`, each encoded
/// as a URL parameter with spaces as `+`.
pub fn form_url_encode(parameters: &Parameters) -> String {
    parameters
        .pairs()
        .map(|(k, v)| format!("{}={}", encode_url_parameter(k, true), encode_url_parameter(v, true)))
        .collect::<Vec<_>>()
        .join("&")
}

/// A form's fields sent URL-encoded (Ktor's `FormDataContent(formData)`): `application/x-www-form-urlencoded;
/// charset=UTF-8`.
///
/// Kotlin: `FormDataContent(formData: Parameters)`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormDataContent {
    pub form_data: Parameters,
}

impl FormDataContent {
    pub fn new(form_data: Parameters) -> FormDataContent {
        FormDataContent { form_data }
    }

    /// Its type (Ktor's: `application/x-www-form-urlencoded; charset=UTF-8`).
    pub fn content_type(&self) -> ContentType {
        ContentTypeApplication::FormUrlEncoded.with_charset("UTF-8")
    }

    /// What it sends.
    pub fn bytes(&self) -> Vec<u8> {
        form_url_encode(&self.form_data).into_bytes()
    }
}

impl From<FormDataContent> for OutgoingContent {
    fn from(f: FormDataContent) -> OutgoingContent {
        OutgoingContent::ByteArray { bytes: f.bytes().into(), content_type: Some(f.content_type()) }
    }
}

impl IntoBody<crate::content::AsContent> for FormDataContent {
    fn into_body(self) -> crate::content::Body {
        crate::content::Body::Content(self.into())
    }
}

/// What reads a part's bytes, opened again where the form is sent again (Ktor's `InputProvider(size) { … }`): a
/// file's part.
///
/// Kotlin: `InputProvider(size: Long? = null, block: () -> Input)`
#[derive(Clone)]
pub struct InputProvider {
    pub size: Option<u64>,
    pub(crate) open: ReadOpener,
}

impl InputProvider {
    /// What `open` reads, `size` bytes where it is known.
    pub fn new(
        size: Option<u64>,
        open: impl Fn() -> std::io::Result<Box<dyn Read + Send>> + Send + Sync + 'static,
    ) -> InputProvider {
        InputProvider { size, open: Arc::new(open) }
    }

    /// A file's bytes, its size read now.
    pub fn file(path: impl Into<std::path::PathBuf>) -> InputProvider {
        let path = path.into();
        let size = std::fs::metadata(&path).ok().map(|m| m.len());
        InputProvider::new(size, move || {
            std::fs::File::open(&path)
                .map(|f| Box::new(f) as Box<dyn Read + Send>)
                .map_err(|e| std::io::Error::new(e.kind(), format!("{}: {e}", path.display())))
        })
    }
}

impl fmt::Debug for InputProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "InputProvider(size={:?})", self.size)
    }
}

/// One part of a multipart form (Ktor's `PartData`): its headers (its `Content-Disposition` among them) and its
/// value.
///
/// Kotlin: `PartData`
#[derive(Clone, Debug)]
pub enum PartData {
    /// A field's text (Ktor's `PartData.FormItem`).
    FormItem { value: String, headers: Headers },
    /// Bytes (Ktor's `PartData.BinaryItem` of a byte array).
    BinaryItem { bytes: Arc<[u8]>, headers: Headers },
    /// Bytes read as they are sent (Ktor's `PartData.BinaryItem` of an `InputProvider`, `PartData.FileItem`).
    InputItem { provider: InputProvider, headers: Headers },
}

impl PartData {
    /// Its headers (Ktor's `headers`).
    pub fn headers(&self) -> &Headers {
        match self {
            PartData::FormItem { headers, .. }
            | PartData::BinaryItem { headers, .. }
            | PartData::InputItem { headers, .. } => headers,
        }
    }

    /// Its field's name, from its `Content-Disposition` (Ktor's `name`).
    pub fn name(&self) -> Option<String> {
        let cd = self.headers().get(HttpHeaders::ContentDisposition)?;
        let (_, params) = crate::content_type::split_parameters(cd);
        params.into_iter().find(|p| p.name == "name").map(|p| p.value.into_owned())
    }
}

/// A form field's value (what Ktor's `FormBuilder.append` takes): text (numbers and booleans as their text), bytes,
/// or an [`InputProvider`].
#[derive(Clone, Debug)]
pub enum FormValue {
    Text(String),
    Bytes(Arc<[u8]>),
    Input(InputProvider),
}

macro_rules! text_values {
    ($($t:ty),*) => {$(
        impl From<$t> for FormValue {
            fn from(v: $t) -> FormValue {
                FormValue::Text(v.to_string())
            }
        }
    )*};
}
text_values!(String, &str, &String, bool, i8, i16, i32, i64, u8, u16, u32, u64, f32, f64, usize, isize);

impl From<Vec<u8>> for FormValue {
    fn from(v: Vec<u8>) -> FormValue {
        FormValue::Bytes(v.into())
    }
}

impl From<&[u8]> for FormValue {
    fn from(v: &[u8]) -> FormValue {
        FormValue::Bytes(v.into())
    }
}

impl From<InputProvider> for FormValue {
    fn from(v: InputProvider) -> FormValue {
        FormValue::Input(v)
    }
}

/// What builds a multipart form's parts (Ktor's `FormBuilder`, the receiver of `formData { }`).
///
/// Kotlin: `FormBuilder`
#[derive(Debug, Default)]
pub struct FormBuilder {
    parts: Vec<PartData>,
}

impl FormBuilder {
    pub fn new() -> FormBuilder {
        FormBuilder::default()
    }

    /// A field `key` of `value` (Ktor's `append(key, value)`).
    pub fn append(&mut self, key: &str, value: impl Into<FormValue>) -> &mut Self {
        self.append_with_headers(key, value, Headers::empty())
    }

    /// A field `key` of `value` with `headers` of its own after its `Content-Disposition` (Ktor's
    /// `append(key, value, headers)`: a file's `filename`, its `Content-Type`). A part of bytes or of an input of a
    /// known size says its `Content-Length`, as Ktor's does.
    ///
    /// Kotlin: `append(key: String, value: FormValue, headers: Headers)`
    pub fn append_with_headers(&mut self, key: &str, value: impl Into<FormValue>, headers: Headers) -> &mut Self {
        let mut h = HeadersBuilder::new();
        h.append(HttpHeaders::ContentDisposition, format!("form-data; name={}", escape_if_needed(key)));
        h.append_all(&headers);
        let part = match value.into() {
            FormValue::Text(value) => PartData::FormItem { value, headers: h.build() },
            FormValue::Bytes(bytes) => {
                h.append(HttpHeaders::ContentLength, bytes.len().to_string());
                PartData::BinaryItem { bytes, headers: h.build() }
            }
            FormValue::Input(provider) => {
                if let Some(size) = provider.size {
                    h.append(HttpHeaders::ContentLength, size.to_string());
                }
                PartData::InputItem { provider, headers: h.build() }
            }
        };
        self.parts.push(part);
        self
    }

    /// A part as it is (Ktor's `append(part)`).
    pub fn append_part(&mut self, part: PartData) -> &mut Self {
        self.parts.push(part);
        self
    }

    /// The parts.
    pub fn build(self) -> Vec<PartData> {
        self.parts
    }
}

/// A multipart form's parts built by `builder` (Ktor's `formData { append(…) }`).
pub fn form_data(builder: impl FnOnce(&mut FormBuilder)) -> Vec<PartData> {
    let mut b = FormBuilder::new();
    builder(&mut b);
    b.build()
}

/// A multipart form (Ktor's `MultiPartFormDataContent(parts, boundary)`): `multipart/form-data; boundary=…`, each
/// part written as Ktor writes it — `--boundary`, its headers (a name's values joined by `; `), a blank line, its
/// bytes, a line end —, then `--boundary--`. Its length is known where every part's is. A form with an input's part
/// is read as it is sent, and opened again where it is sent again.
///
/// Kotlin: `MultiPartFormDataContent(parts: List<PartData>, boundary: String = generateBoundary(), contentType: ContentType = ContentType.MultiPart.FormData.withParameter("boundary", boundary))`
#[derive(Clone, Debug)]
pub struct MultiPartFormDataContent {
    pub parts: Vec<PartData>,
    pub boundary: String,
    pub content_type: ContentType,
}

impl MultiPartFormDataContent {
    /// `parts` with a boundary of its own ([`generate_boundary`]).
    pub fn new(parts: Vec<PartData>) -> MultiPartFormDataContent {
        MultiPartFormDataContent::with_boundary(parts, generate_boundary())
    }

    /// `parts` with `boundary`.
    pub fn with_boundary(parts: Vec<PartData>, boundary: impl Into<String>) -> MultiPartFormDataContent {
        let boundary = boundary.into();
        let content_type = ContentTypeMultiPart::FormData.with_parameter("boundary", &boundary);
        MultiPartFormDataContent { parts, boundary, content_type }
    }

    /// A part's head: the boundary and its headers, and the blank line.
    fn head(&self, part: &PartData) -> Vec<u8> {
        let mut out = format!("--{}\r\n", self.boundary);
        for (name, values) in part.headers().entries() {
            out.push_str(&format!("{name}: {}\r\n", values.join("; ")));
        }
        out.push_str("\r\n");
        out.into_bytes()
    }

    /// The form's end.
    fn tail(&self) -> Vec<u8> {
        format!("--{}--\r\n", self.boundary).into_bytes()
    }

    /// Its length, where every part's is known.
    pub fn content_length(&self) -> Option<u64> {
        let mut n = self.tail().len() as u64;
        for p in &self.parts {
            n += self.head(p).len() as u64 + 2;
            n += match p {
                PartData::FormItem { value, .. } => value.len() as u64,
                PartData::BinaryItem { bytes, .. } => bytes.len() as u64,
                PartData::InputItem { provider, .. } => provider.size?,
            };
        }
        Some(n)
    }

    /// What it sends, whole (a form of text and bytes only; none where a part is read as it is sent).
    pub fn bytes(&self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        for p in &self.parts {
            out.extend(self.head(p));
            match p {
                PartData::FormItem { value, .. } => out.extend_from_slice(value.as_bytes()),
                PartData::BinaryItem { bytes, .. } => out.extend_from_slice(bytes),
                PartData::InputItem { .. } => return None,
            }
            out.extend_from_slice(b"\r\n");
        }
        out.extend(self.tail());
        Some(out)
    }
}

/// The pieces a form with inputs is read from, in order.
#[derive(Clone)]
enum Piece {
    Bytes(Arc<[u8]>),
    Input(ReadOpener),
}

/// A form read as it is sent: its pieces one after the other.
struct FormReader {
    pieces: std::vec::IntoIter<Piece>,
    current: Option<Box<dyn Read + Send>>,
}

impl Read for FormReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            if let Some(r) = &mut self.current {
                let n = r.read(buf)?;
                if n > 0 {
                    return Ok(n);
                }
                self.current = None;
            }
            match self.pieces.next() {
                None => return Ok(0),
                Some(Piece::Bytes(b)) => self.current = Some(Box::new(std::io::Cursor::new(b))),
                Some(Piece::Input(open)) => self.current = Some(open()?),
            }
        }
    }
}

impl From<MultiPartFormDataContent> for OutgoingContent {
    fn from(m: MultiPartFormDataContent) -> OutgoingContent {
        let content_type = Some(m.content_type.clone());
        if let Some(bytes) = m.bytes() {
            return OutgoingContent::ByteArray { bytes: bytes.into(), content_type };
        }
        let mut pieces = Vec::new();
        for p in &m.parts {
            pieces.push(Piece::Bytes(m.head(p).into()));
            match p {
                PartData::FormItem { value, .. } => pieces.push(Piece::Bytes(value.as_bytes().into())),
                PartData::BinaryItem { bytes, .. } => pieces.push(Piece::Bytes(bytes.clone())),
                PartData::InputItem { provider, .. } => pieces.push(Piece::Input(provider.open.clone())),
            }
            pieces.push(Piece::Bytes(Arc::from(&b"\r\n"[..])));
        }
        pieces.push(Piece::Bytes(m.tail().into()));
        let length = m.content_length();
        OutgoingContent::Read {
            open: Arc::new(move || {
                Ok(Box::new(FormReader { pieces: pieces.clone().into_iter(), current: None }) as Box<dyn Read + Send>)
            }),
            length,
            content_type,
        }
    }
}

impl IntoBody<crate::content::AsContent> for MultiPartFormDataContent {
    fn into_body(self) -> crate::content::Body {
        crate::content::Body::Content(self.into())
    }
}

/// A boundary of its own (Ktor's `generateBoundary()`: 32 random numbers in hexadecimal, 70 characters at most).
pub fn generate_boundary() -> String {
    use std::hash::{BuildHasher, Hasher};
    let state = std::collections::hash_map::RandomState::new();
    let mut s = String::new();
    for i in 0..32u32 {
        let mut h = state.build_hasher();
        h.write_u32(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        let n = h.finish() as u32 as i32;
        if n < 0 {
            s.push_str(&format!("-{:x}", n.unsigned_abs()));
        } else {
            s.push_str(&format!("{n:x}"));
        }
    }
    s.chars().take(70).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundaries_are_random_and_short() {
        let (a, b) = (generate_boundary(), generate_boundary());
        assert_ne!(a, b);
        assert!(a.len() <= 70 && a.len() > 30);
    }
}
