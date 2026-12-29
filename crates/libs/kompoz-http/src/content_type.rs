//! A body's media type: Ktor's `ContentType`, its parameters, the standard types (`ContentType.Application.Json` …),
//! and the quoting of header values as Ktor writes them.

use std::borrow::Cow;
use std::fmt;

/// One parameter of a header value (Ktor's `HeaderValueParam`: `charset=UTF-8`).
///
/// Kotlin: `HeaderValueParam(name: String, value: String)`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderValueParam {
    pub name: Cow<'static, str>,
    pub value: Cow<'static, str>,
}

impl HeaderValueParam {
    pub fn new(name: impl Into<Cow<'static, str>>, value: impl Into<Cow<'static, str>>) -> HeaderValueParam {
        HeaderValueParam { name: name.into(), value: value.into() }
    }
}

/// A media type with its parameters (Ktor's `io.ktor.http.ContentType`): `application/json; charset=UTF-8`. Its type
/// and subtype match in any case. The standard ones are [`ContentTypeApplication`]'s, [`ContentTypeText`]'s …
/// (Ktor's `ContentType.Application.Json`, `ContentType.Text.Plain` …).
///
/// Kotlin: `ContentType(contentType: String, contentSubtype: String, parameters: List<HeaderValueParam> = emptyList())`
#[derive(Clone, Debug)]
pub struct ContentType {
    pub content_type: Cow<'static, str>,
    pub content_subtype: Cow<'static, str>,
    pub parameters: Cow<'static, [HeaderValueParam]>,
}

impl ContentType {
    /// `content_type/content_subtype` with `parameters`.
    pub fn new(
        content_type: impl Into<Cow<'static, str>>,
        content_subtype: impl Into<Cow<'static, str>>,
        parameters: Vec<HeaderValueParam>,
    ) -> ContentType {
        ContentType {
            content_type: content_type.into(),
            content_subtype: content_subtype.into(),
            parameters: Cow::Owned(parameters),
        }
    }

    const fn of(content_type: &'static str, content_subtype: &'static str) -> ContentType {
        ContentType {
            content_type: Cow::Borrowed(content_type),
            content_subtype: Cow::Borrowed(content_subtype),
            parameters: Cow::Borrowed(&[]),
        }
    }

    /// `*/*` (Ktor's `ContentType.Any`).
    #[allow(non_upper_case_globals)]
    pub const Any: ContentType = ContentType::of("*", "*");

    /// The type `value` writes (Ktor's `ContentType.parse`): `type/subtype` and its parameters; `*` alone is
    /// `*/*`. None where it isn't one (Ktor's `BadContentTypeFormatException`).
    pub fn parse(value: &str) -> Option<ContentType> {
        let (media, params) = split_parameters(value);
        let media = media.trim();
        if media.is_empty() {
            return None;
        }
        if media == "*" {
            return Some(ContentType { parameters: Cow::Owned(params), ..ContentType::Any });
        }
        let (t, s) = media.split_once('/')?;
        let (t, s) = (t.trim(), s.trim());
        if t.is_empty() || s.is_empty() || s.contains('/') || t.contains(' ') || s.contains(' ') {
            return None;
        }
        Some(ContentType::new(t.to_string(), s.to_string(), params))
    }

    /// The same type with `name=value` added (Ktor's `withParameter`: one of that name replaced).
    pub fn with_parameter(&self, name: &str, value: &str) -> ContentType {
        let mut params: Vec<HeaderValueParam> =
            self.parameters.iter().filter(|p| !p.name.eq_ignore_ascii_case(name)).cloned().collect();
        params.push(HeaderValueParam::new(name.to_string(), value.to_string()));
        ContentType { parameters: Cow::Owned(params), ..self.clone() }
    }

    /// The same type with its `charset` (Ktor's `withCharset(Charsets.UTF_8)`: the charset's name).
    pub fn with_charset(&self, charset: &str) -> ContentType {
        self.with_parameter("charset", charset)
    }

    /// The same type without its parameters (Ktor's `withoutParameters()`).
    pub fn without_parameters(&self) -> ContentType {
        ContentType { parameters: Cow::Borrowed(&[]), ..self.clone() }
    }

    /// The value of its parameter `name` (any case).
    pub fn parameter(&self, name: &str) -> Option<&str> {
        self.parameters.iter().find(|p| p.name.eq_ignore_ascii_case(name)).map(|p| &*p.value)
    }

    /// Its `charset` parameter (Ktor's `charset()`).
    pub fn charset(&self) -> Option<&str> {
        self.parameter("charset")
    }

    /// Whether it is `pattern` or within it (Ktor's `match`): `*` in the pattern matches any type or subtype, and
    /// every parameter of the pattern must be its (`*` as a value: any).
    pub fn matches(&self, pattern: &ContentType) -> bool {
        let part = |p: &str, v: &str| p == "*" || p.eq_ignore_ascii_case(v);
        if !part(&pattern.content_type, &self.content_type) || !part(&pattern.content_subtype, &self.content_subtype) {
            return false;
        }
        pattern.parameters.iter().all(|p| match self.parameter(&p.name) {
            Some(v) => p.value == "*" || p.value.eq_ignore_ascii_case(v),
            None => p.value == "*",
        })
    }

    /// Whether it is the type `value` writes, or within it ([`matches`](Self::matches) of its parse).
    pub fn matches_str(&self, value: &str) -> bool {
        ContentType::parse(value).is_some_and(|p| self.matches(&p))
    }
}

impl PartialEq for ContentType {
    /// Ktor's: types and subtypes in any case, the parameters' names in any case and values as written.
    fn eq(&self, other: &Self) -> bool {
        self.content_type.eq_ignore_ascii_case(&other.content_type)
            && self.content_subtype.eq_ignore_ascii_case(&other.content_subtype)
            && self.parameters.len() == other.parameters.len()
            && self
                .parameters
                .iter()
                .all(|p| other.parameter(&p.name).is_some_and(|v| v.eq_ignore_ascii_case(&p.value)))
    }
}

impl Eq for ContentType {}

impl fmt::Display for ContentType {
    /// As Ktor writes it: `type/subtype`, each parameter `; name=value` (quoted where it needs to be).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.content_type, self.content_subtype)?;
        for p in self.parameters.iter() {
            write!(f, "; {}={}", p.name, escape_if_needed(&p.value))?;
        }
        Ok(())
    }
}

/// A header value's parameters split from it: `form-data; name="a b"` → (`form-data`, [name=a b]).
pub(crate) fn split_parameters(value: &str) -> (&str, Vec<HeaderValueParam>) {
    let (media, rest) = match value.find(';') {
        Some(i) => (&value[..i], &value[i + 1..]),
        None => (value, ""),
    };
    let mut params = Vec::new();
    // (a parameter at a time: its name to `=`, its value to `;` or a quoted string)
    let bytes = rest;
    let mut start = 0;
    while start < bytes.len() {
        let Some(eq) = bytes[start..].find(['=', ';']).map(|i| start + i) else {
            let name = bytes[start..].trim();
            if !name.is_empty() {
                params.push(HeaderValueParam::new(name.to_string(), String::new()));
            }
            break;
        };
        let name = bytes[start..eq].trim().to_string();
        if bytes.as_bytes()[eq] == b';' {
            if !name.is_empty() {
                params.push(HeaderValueParam::new(name, String::new()));
            }
            start = eq + 1;
            continue;
        }
        let mut i = eq + 1;
        while i < bytes.len() && bytes.as_bytes()[i] == b' ' {
            i += 1;
        }
        let (value, next) = if bytes.as_bytes().get(i) == Some(&b'"') {
            let mut v = String::new();
            let mut j = i + 1;
            let raw = bytes.as_bytes();
            while j < raw.len() && raw[j] != b'"' {
                if raw[j] == b'\\' && j + 1 < raw.len() {
                    j += 1;
                }
                let c = bytes[j..].chars().next().expect("a char");
                v.push(c);
                j += c.len_utf8();
            }
            let after = bytes[j.min(bytes.len())..].find(';').map_or(bytes.len(), |k| j + k + 1);
            (v, after)
        } else {
            let end = bytes[i..].find(';').map_or(bytes.len(), |k| i + k);
            (bytes[i..end].trim().to_string(), end + 1)
        };
        if !name.is_empty() {
            params.push(HeaderValueParam::new(name, value));
        }
        start = next;
    }
    (media, params)
}

/// The characters that make a header value need quotes (Ktor's `HeaderFieldValueSeparators`).
const SEPARATORS: &[char] =
    &['(', ')', '<', '>', '@', ',', ';', ':', '\\', '"', '/', '[', ']', '?', '=', '{', '}', ' ', '\t', '\n', '\r'];

/// Whether `value` is a quoted string already (Ktor's `isQuoted`).
fn is_quoted(value: &str) -> bool {
    if value.len() < 2 || !value.starts_with('"') || !value.ends_with('"') {
        return false;
    }
    let bytes = value.as_bytes();
    let mut i = 1;
    while i < bytes.len() - 1 {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return false,
            _ => i += 1,
        }
    }
    i == bytes.len() - 1
}

/// `value` as a header's parameter writes it (Ktor's `escapeIfNeeded`): quoted (with `\\`, `\"` and the line ends
/// escaped) where it is empty or has a separator, as it is otherwise.
pub fn escape_if_needed(value: &str) -> Cow<'_, str> {
    let needs = value.is_empty() || (!is_quoted(value) && value.contains(SEPARATORS));
    if !needs {
        return Cow::Borrowed(value);
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out.push('"');
    Cow::Owned(out)
}

// (each holder is written out, its doc line the Kotlin index's: `ContentType.Application`; the macro gives it its
// types)
macro_rules! types {
    ($holder:ident $major:literal { $($name:ident $sub:literal,)* }) => {
        #[allow(non_upper_case_globals)]
        impl $holder {
            #[doc = concat!("`", $major, "/*`.")]
            pub const Any: ContentType = ContentType::of($major, "*");
            $(
                #[doc = concat!("`", $major, "/", $sub, "`.")]
                pub const $name: ContentType = ContentType::of($major, $sub);
            )*
        }
    };
}

/// The `application/…` types (Ktor's `ContentType.Application`).
///
/// Kotlin: `ContentType.Application`
pub struct ContentTypeApplication;

types!(
    ContentTypeApplication "application" {
        Atom "atom+xml",
        Cbor "cbor",
        Json "json",
        HalJson "hal+json",
        JavaScript "javascript",
        OctetStream "octet-stream",
        Rss "rss+xml",
        Soap "soap+xml",
        Xml "xml",
        Xml_Dtd "xml-dtd",
        Yaml "yaml",
        Zip "zip",
        GZip "gzip",
        FormUrlEncoded "x-www-form-urlencoded",
        Pdf "pdf",
        Xlsx "vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Docx "vnd.openxmlformats-officedocument.wordprocessingml.document",
        Pptx "vnd.openxmlformats-officedocument.presentationml.presentation",
        ProtoBuf "protobuf",
        Wasm "wasm",
        ProblemJson "problem+json",
        ProblemXml "problem+xml",
    }
);

/// The `text/…` types (Ktor's `ContentType.Text`).
///
/// Kotlin: `ContentType.Text`
pub struct ContentTypeText;

types!(
    ContentTypeText "text" {
        Plain "plain",
        CSS "css",
        CSV "csv",
        Html "html",
        JavaScript "javascript",
        VCard "vcard",
        Xml "xml",
        EventStream "event-stream",
    }
);

/// The `multipart/…` types (Ktor's `ContentType.MultiPart`).
///
/// Kotlin: `ContentType.MultiPart`
pub struct ContentTypeMultiPart;

types!(
    ContentTypeMultiPart "multipart" {
        Mixed "mixed",
        Alternative "alternative",
        Related "related",
        FormData "form-data",
        Signed "signed",
        Encrypted "encrypted",
        ByteRanges "byteranges",
    }
);

/// The `image/…` types (Ktor's `ContentType.Image`).
///
/// Kotlin: `ContentType.Image`
pub struct ContentTypeImage;

types!(
    ContentTypeImage "image" {
        GIF "gif",
        JPEG "jpeg",
        PNG "png",
        SVG "svg+xml",
        XIcon "x-icon",
    }
);

/// The `audio/…` types (Ktor's `ContentType.Audio`).
///
/// Kotlin: `ContentType.Audio`
pub struct ContentTypeAudio;

types!(
    ContentTypeAudio "audio" {
        MP4 "mp4",
        MPEG "mpeg",
        OGG "ogg",
    }
);

/// The `video/…` types (Ktor's `ContentType.Video`).
///
/// Kotlin: `ContentType.Video`
pub struct ContentTypeVideo;

types!(
    ContentTypeVideo "video" {
        MPEG "mpeg",
        MP4 "mp4",
        OGG "ogg",
        QuickTime "quicktime",
    }
);

/// The `font/…` types (Ktor's `ContentType.Font`).
///
/// Kotlin: `ContentType.Font`
pub struct ContentTypeFont;

types!(
    ContentTypeFont "font" {
        Collection "collection",
        Otf "otf",
        Sfnt "sfnt",
        Ttf "ttf",
        Woff "woff",
        Woff2 "woff2",
    }
);

/// The `message/…` types (Ktor's `ContentType.Message`).
///
/// Kotlin: `ContentType.Message`
pub struct ContentTypeMessage;

types!(
    ContentTypeMessage "message" {
        Http "http",
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_written_and_parsed_as_ktor_does() {
        assert_eq!(ContentTypeApplication::Json.to_string(), "application/json");
        assert_eq!(ContentTypeText::Plain.with_charset("UTF-8").to_string(), "text/plain; charset=UTF-8");
        assert_eq!(
            ContentTypeMultiPart::FormData.with_parameter("boundary", "a b").to_string(),
            "multipart/form-data; boundary=\"a b\""
        );
        let parsed = ContentType::parse("Application/JSON; charset=\"utf-8\"; q=1").unwrap();
        assert_eq!(parsed.charset(), Some("utf-8"));
        assert!(parsed.matches(&ContentTypeApplication::Json));
        assert!(parsed.matches(&ContentTypeApplication::Any) && parsed.matches(&ContentType::Any));
        assert!(!parsed.matches(&ContentTypeText::Plain));
        assert_eq!(parsed.without_parameters(), ContentTypeApplication::Json);
        assert!(ContentType::parse("nonsense").is_none());
        assert_eq!(ContentType::parse("*").unwrap(), ContentType::Any);
    }

    #[test]
    fn values_are_quoted_where_they_need_it() {
        assert_eq!(escape_if_needed("file"), "file");
        assert_eq!(escape_if_needed("a b"), "\"a b\"");
        assert_eq!(escape_if_needed(""), "\"\"");
        assert_eq!(escape_if_needed("\"q\""), "\"q\"");
        assert_eq!(escape_if_needed("a\"b"), "\"a\\\"b\"");
        let (media, params) = split_parameters("form-data; name=\"a;b\"; filename=x.png");
        assert_eq!(media, "form-data");
        assert_eq!(params, [HeaderValueParam::new("name", "a;b"), HeaderValueParam::new("filename", "x.png")]);
    }
}
