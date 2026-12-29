//! What a request sends: Ktor's `OutgoingContent` (`TextContent`, `ByteArrayContent`, `LocalFileContent`, a channel's,
//! the forms'), and what `set_body` takes — text, bytes, a channel, a file, a form, and (through
//! `ContentNegotiation`) any `Serializable` value: a `#[derive(Serializable)]` type, a `JsonElement`.

use crate::channel::ByteReadChannel;
use crate::content_type::{ContentType, ContentTypeApplication, ContentTypeText};
use kompoz_json::{Json, Serializable, SerializationException};
use std::any::Any;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What opens a body's bytes to be read again (a file; a form with a file's part): sent as it is read, and opened
/// again for a retry or a redirect that sends it again.
pub type ReadOpener = Arc<dyn Fn() -> std::io::Result<Box<dyn Read + Send>> + Send + Sync>;

/// A request's body as the engine sends it (Ktor's `OutgoingContent`).
///
/// Kotlin: `OutgoingContent`
#[derive(Clone, Default)]
pub enum OutgoingContent {
    /// None (Ktor's `EmptyContent`).
    #[default]
    NoContent,
    /// Bytes held whole (Ktor's `ByteArrayContent`, `TextContent`'s bytes).
    ByteArray { bytes: Arc<[u8]>, content_type: Option<ContentType> },
    /// Bytes read as they are sent, opened again where it is sent again (Ktor's `ReadChannelContent` of a file,
    /// `LocalFileContent`; a multipart form with a file's part).
    Read { open: ReadOpener, length: Option<u64>, content_type: Option<ContentType> },
    /// A channel's bytes, sent once (Ktor's `ReadChannelContent`).
    Channel { channel: Arc<Mutex<Option<ByteReadChannel>>>, length: Option<u64>, content_type: Option<ContentType> },
}

impl OutgoingContent {
    /// Its type (Ktor's `contentType`).
    pub fn content_type(&self) -> Option<&ContentType> {
        match self {
            OutgoingContent::NoContent => None,
            OutgoingContent::ByteArray { content_type, .. }
            | OutgoingContent::Read { content_type, .. }
            | OutgoingContent::Channel { content_type, .. } => content_type.as_ref(),
        }
    }

    /// Its length where it is known (Ktor's `contentLength`).
    pub fn content_length(&self) -> Option<u64> {
        match self {
            OutgoingContent::NoContent => Some(0),
            OutgoingContent::ByteArray { bytes, .. } => Some(bytes.len() as u64),
            OutgoingContent::Read { length, .. } | OutgoingContent::Channel { length, .. } => *length,
        }
    }

    /// The same with its type `content_type` (where it has a body).
    pub fn with_content_type(mut self, ct: Option<ContentType>) -> OutgoingContent {
        match &mut self {
            OutgoingContent::NoContent => {}
            OutgoingContent::ByteArray { content_type, .. }
            | OutgoingContent::Read { content_type, .. }
            | OutgoingContent::Channel { content_type, .. } => *content_type = ct,
        }
        self
    }

    /// Whether it can be sent again (a retry, a redirect keeping the body): all but a channel's.
    pub fn is_repeatable(&self) -> bool {
        !matches!(self, OutgoingContent::Channel { .. })
    }

    /// Whether it is none.
    pub fn is_empty(&self) -> bool {
        matches!(self, OutgoingContent::NoContent)
    }

    /// Its bytes whole where it holds them (bytes, text), for `Logging` and the web's `fetch`.
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            OutgoingContent::ByteArray { bytes, .. } => Some(bytes),
            OutgoingContent::NoContent => Some(&[]),
            _ => None,
        }
    }

    /// All of it read (the web's `fetch`, which streams no uploads; MockEngine's `body`).
    pub async fn to_byte_array(&self) -> Result<Vec<u8>, crate::HttpException> {
        match self {
            OutgoingContent::NoContent => Ok(Vec::new()),
            OutgoingContent::ByteArray { bytes, .. } => Ok(bytes.to_vec()),
            OutgoingContent::Read { open, .. } => {
                let mut out = Vec::new();
                open()
                    .and_then(|mut r| r.read_to_end(&mut out))
                    .map_err(|e| crate::HttpException::Io(format!("the request's body: {e}")))?;
                Ok(out)
            }
            OutgoingContent::Channel { channel, .. } => {
                let taken = channel.lock().unwrap_or_else(|e| e.into_inner()).take();
                match taken {
                    Some(mut c) => c.read_remaining(usize::MAX).await,
                    None => Err(crate::HttpException::IllegalArgument("a channel's body can be sent once only".into())),
                }
            }
        }
    }
}

impl fmt::Debug for OutgoingContent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OutgoingContent::NoContent => f.write_str("EmptyContent"),
            OutgoingContent::ByteArray { bytes, content_type } => {
                write!(f, "ByteArrayContent({} bytes, {:?})", bytes.len(), content_type.as_ref().map(|c| c.to_string()))
            }
            OutgoingContent::Read { length, content_type, .. } => {
                write!(f, "ReadContent({length:?} bytes, {:?})", content_type.as_ref().map(|c| c.to_string()))
            }
            OutgoingContent::Channel { length, content_type, .. } => {
                write!(f, "ChannelContent({length:?} bytes, {:?})", content_type.as_ref().map(|c| c.to_string()))
            }
        }
    }
}

/// Text sent as its UTF-8 bytes (Ktor's `TextContent(text, contentType)`).
///
/// Kotlin: `TextContent(text: String, contentType: ContentType)`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextContent {
    pub text: String,
    pub content_type: ContentType,
}

impl TextContent {
    pub fn new(text: impl Into<String>, content_type: ContentType) -> TextContent {
        TextContent { text: text.into(), content_type }
    }
}

impl From<TextContent> for OutgoingContent {
    fn from(t: TextContent) -> OutgoingContent {
        OutgoingContent::ByteArray { bytes: t.text.into_bytes().into(), content_type: Some(t.content_type) }
    }
}

/// Bytes sent as they are (Ktor's `ByteArrayContent(bytes, contentType)`).
///
/// Kotlin: `ByteArrayContent(bytes: ByteArray, contentType: ContentType? = null)`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByteArrayContent {
    pub bytes: Vec<u8>,
    pub content_type: Option<ContentType>,
}

impl ByteArrayContent {
    pub fn new(bytes: impl Into<Vec<u8>>, content_type: Option<ContentType>) -> ByteArrayContent {
        ByteArrayContent { bytes: bytes.into(), content_type }
    }
}

impl From<ByteArrayContent> for OutgoingContent {
    fn from(b: ByteArrayContent) -> OutgoingContent {
        OutgoingContent::ByteArray { bytes: b.bytes.into(), content_type: b.content_type }
    }
}

/// A file sent as it is read (Ktor's `LocalFileContent(file, contentType)`): its length known, its type its
/// extension's unless given; opened again where it is sent again.
///
/// Kotlin: `LocalFileContent(file: File, contentType: ContentType = ContentType.defaultForFile(file))`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalFileContent {
    pub file: PathBuf,
    pub content_type: ContentType,
}

impl LocalFileContent {
    /// `file` with the type of its extension ([`default_for_file`]).
    pub fn new(file: impl Into<PathBuf>) -> LocalFileContent {
        let file = file.into();
        let content_type = default_for_file(&file);
        LocalFileContent { file, content_type }
    }

    /// `file` with `content_type`.
    pub fn with_content_type(file: impl Into<PathBuf>, content_type: ContentType) -> LocalFileContent {
        LocalFileContent { file: file.into(), content_type }
    }
}

impl From<LocalFileContent> for OutgoingContent {
    fn from(f: LocalFileContent) -> OutgoingContent {
        let length = std::fs::metadata(&f.file).ok().map(|m| m.len());
        let path = f.file.clone();
        OutgoingContent::Read {
            open: Arc::new(move || {
                std::fs::File::open(&path)
                    .map(|file| Box::new(file) as Box<dyn Read + Send>)
                    .map_err(|e| std::io::Error::new(e.kind(), format!("{}: {e}", path.display())))
            }),
            length,
            content_type: Some(f.content_type),
        }
    }
}

/// The type of a file by its extension (Ktor's `ContentType.defaultForFile`): the common ones of the web's, else
/// `application/octet-stream`.
pub fn default_for_file(file: &Path) -> ContentType {
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    let (t, s) = match ext.as_str() {
        "txt" | "text" | "log" => ("text", "plain"),
        "html" | "htm" => ("text", "html"),
        "css" => ("text", "css"),
        "csv" => ("text", "csv"),
        "js" | "mjs" => ("text", "javascript"),
        "xml" => ("text", "xml"),
        "md" => ("text", "markdown"),
        "json" => ("application", "json"),
        "pdf" => ("application", "pdf"),
        "zip" => ("application", "zip"),
        "gz" | "tgz" => ("application", "gzip"),
        "wasm" => ("application", "wasm"),
        "png" => ("image", "png"),
        "jpg" | "jpeg" => ("image", "jpeg"),
        "gif" => ("image", "gif"),
        "webp" => ("image", "webp"),
        "svg" => ("image", "svg+xml"),
        "ico" => ("image", "x-icon"),
        "mp3" => ("audio", "mpeg"),
        "ogg" | "oga" => ("audio", "ogg"),
        "wav" => ("audio", "wav"),
        "flac" => ("audio", "flac"),
        "mp4" => ("video", "mp4"),
        "webm" => ("video", "webm"),
        "mkv" => ("video", "x-matroska"),
        "ttf" => ("font", "ttf"),
        "otf" => ("font", "otf"),
        "woff" => ("font", "woff"),
        "woff2" => ("font", "woff2"),
        _ => return ContentTypeApplication::OctetStream,
    };
    ContentType::new(t, s, Vec::new())
}

/// A typed body waiting for `ContentNegotiation` to write it (Ktor's body of a `TypeInfo`): the value, its type's
/// name, and how a `Json` format writes it.
#[derive(Clone)]
pub struct TypedBody {
    /// The value (what a converter of another format than JSON downcasts).
    pub value: Arc<dyn Any + Send + Sync>,
    /// Its Rust type's name (what an error names).
    pub type_name: &'static str,
    encode: Arc<dyn Fn(&Json) -> Result<String, SerializationException> + Send + Sync>,
}

impl TypedBody {
    /// `value` to be written by a converter.
    pub fn new<T: Serializable + Send + Sync + 'static>(value: T) -> TypedBody {
        let value = Arc::new(value);
        let v = value.clone();
        TypedBody {
            value,
            type_name: std::any::type_name::<T>(),
            encode: Arc::new(move |json| json.try_encode_to_string(&*v).map_err(|e| SerializationException::new(e.0))),
        }
    }

    /// Its JSON text, written by `json`.
    pub fn encode_json(&self, json: &Json) -> Result<String, SerializationException> {
        (self.encode)(json)
    }
}

impl fmt::Debug for TypedBody {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TypedBody({})", self.type_name)
    }
}

/// A body as `set_body` was given it: content ready to send, or a typed value for `ContentNegotiation`.
#[derive(Clone, Debug, Default)]
pub enum Body {
    /// None set.
    #[default]
    Empty,
    /// Content the engine sends as it is (a text's and bytes' type is the request's `Content-Type`, else
    /// `text/plain; charset=UTF-8` and `application/octet-stream`).
    Content(OutgoingContent),
    /// Text: `text/plain; charset=UTF-8` unless the request sets a type.
    Text(String),
    /// Bytes: `application/octet-stream` unless the request sets a type.
    Bytes(Arc<[u8]>),
    /// A value `ContentNegotiation` writes.
    Typed(TypedBody),
}

/// What `set_body` takes (Ktor's `setBody(body)`): the content types ([`OutgoingContent`], [`TextContent`],
/// [`ByteArrayContent`], [`LocalFileContent`], the forms, a [`ByteReadChannel`], `&str`, `&[u8]`) and every
/// `Serializable` value — `String` and `Vec<u8>` sent as text and bytes (as Ktor sends `String` and `ByteArray`),
/// any other written by `ContentNegotiation`. `M` tells the two apart (inferred; never written).
pub trait IntoBody<M> {
    fn into_body(self) -> Body;
}

/// [`IntoBody`]'s mark of content.
#[doc(hidden)]
pub struct AsContent;
/// [`IntoBody`]'s mark of a `Serializable` value.
#[doc(hidden)]
pub struct AsSerializable;

impl<T: Serializable + Send + Sync + 'static> IntoBody<AsSerializable> for T {
    fn into_body(self) -> Body {
        let any: Box<dyn Any> = Box::new(self);
        let any = match any.downcast::<String>() {
            Ok(text) => return Body::Text(*text),
            Err(other) => other,
        };
        match any.downcast::<Vec<u8>>() {
            Ok(bytes) => Body::Bytes((*bytes).into()),
            Err(other) => {
                let value = *other.downcast::<T>().expect("the value given");
                Body::Typed(TypedBody::new(value))
            }
        }
    }
}

impl IntoBody<AsContent> for Body {
    fn into_body(self) -> Body {
        self
    }
}

impl IntoBody<AsContent> for OutgoingContent {
    fn into_body(self) -> Body {
        Body::Content(self)
    }
}

impl IntoBody<AsContent> for &str {
    fn into_body(self) -> Body {
        Body::Text(self.to_string())
    }
}

impl IntoBody<AsContent> for &String {
    fn into_body(self) -> Body {
        Body::Text(self.clone())
    }
}

impl IntoBody<AsContent> for &[u8] {
    fn into_body(self) -> Body {
        Body::Bytes(self.into())
    }
}

impl<const N: usize> IntoBody<AsContent> for &[u8; N] {
    fn into_body(self) -> Body {
        Body::Bytes(self.as_slice().into())
    }
}

impl IntoBody<AsContent> for Arc<[u8]> {
    fn into_body(self) -> Body {
        Body::Bytes(self)
    }
}

impl IntoBody<AsContent> for TextContent {
    fn into_body(self) -> Body {
        Body::Content(self.into())
    }
}

impl IntoBody<AsContent> for ByteArrayContent {
    fn into_body(self) -> Body {
        Body::Content(self.into())
    }
}

impl IntoBody<AsContent> for LocalFileContent {
    fn into_body(self) -> Body {
        Body::Content(self.into())
    }
}

impl IntoBody<AsContent> for ByteReadChannel {
    fn into_body(self) -> Body {
        let content = match self.whole() {
            Some(bytes) => OutgoingContent::ByteArray { bytes, content_type: None },
            None => {
                OutgoingContent::Channel { channel: Arc::new(Mutex::new(Some(self))), length: None, content_type: None }
            }
        };
        Body::Content(content)
    }
}

/// The content a text body is sent as: its type the request's, else `text/plain; charset=UTF-8`.
pub(crate) fn text_content(text: &str, content_type: Option<ContentType>) -> OutgoingContent {
    let ct = content_type.unwrap_or_else(|| ContentTypeText::Plain.with_charset("UTF-8"));
    OutgoingContent::ByteArray { bytes: text.as_bytes().into(), content_type: Some(ct) }
}

/// The content a bytes body is sent as: its type the request's, else `application/octet-stream`.
pub(crate) fn bytes_content(bytes: Arc<[u8]>, content_type: Option<ContentType>) -> OutgoingContent {
    OutgoingContent::ByteArray {
        bytes,
        content_type: Some(content_type.unwrap_or(ContentTypeApplication::OctetStream)),
    }
}
