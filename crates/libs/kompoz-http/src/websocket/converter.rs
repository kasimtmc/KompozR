//! A WebSocket's content converter (Ktor's `WebsocketContentConverter`): what `send_serialized` writes a value as
//! and `receive_deserialized` reads a frame back as; kotlinx.serialization's (`KotlinxWebsocketSerializationConverter`)
//! of a kompoz-json `Json` format, a value a text frame of its JSON.

use super::frame::Frame;
use crate::content::TypedBody;
use crate::exception::HttpException;
use crate::response::TypeTarget;
use kompoz_json::Json;
use std::any::Any;
use std::fmt;

/// What writes a value as a frame and reads a frame back as a value (Ktor's `WebsocketContentConverter`), set as
/// the `WebSockets` plugin's `content_converter`.
///
/// Kotlin: `WebsocketContentConverter`
pub trait WebsocketContentConverter: Send + Sync + 'static {
    /// `value` as a frame (Ktor's `serialize(charset, typeInfo, value)`).
    fn serialize(&self, value: &TypedBody) -> Result<Frame, HttpException>;

    /// `content` read as `target`'s type, the value boxed (Ktor's `deserialize(charset, typeInfo, content)`).
    fn deserialize(&self, target: &TypeTarget, content: &Frame) -> Result<Box<dyn Any>, HttpException>;

    /// Whether it reads `frame` (Ktor's `isApplicable(frame)`).
    fn is_applicable(&self, frame: &Frame) -> bool;
}

/// kotlinx.serialization's converter (Ktor's `KotlinxWebsocketSerializationConverter(format)`): a value written as
/// a text frame of its JSON by `format`, a text frame read back by it; a binary frame isn't JSON's
/// (`WebsocketDeserializeException`).
///
/// Kotlin: `KotlinxWebsocketSerializationConverter(format: SerialFormat)`
#[derive(Clone)]
pub struct KotlinxWebsocketSerializationConverter {
    format: Json,
}

impl KotlinxWebsocketSerializationConverter {
    /// The converter of `format` (Ktor's `KotlinxWebsocketSerializationConverter(Json)`).
    pub fn new(format: Json) -> KotlinxWebsocketSerializationConverter {
        KotlinxWebsocketSerializationConverter { format }
    }

    /// Its format.
    pub fn format(&self) -> &Json {
        &self.format
    }
}

impl fmt::Debug for KotlinxWebsocketSerializationConverter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KotlinxWebsocketSerializationConverter(Json)")
    }
}

impl WebsocketContentConverter for KotlinxWebsocketSerializationConverter {
    fn serialize(&self, value: &TypedBody) -> Result<Frame, HttpException> {
        value.encode_json(&self.format).map(Frame::Text).map_err(HttpException::Serialization)
    }

    fn deserialize(&self, target: &TypeTarget, content: &Frame) -> Result<Box<dyn Any>, HttpException> {
        if !self.is_applicable(content) {
            return Err(HttpException::WebsocketConverterNotFound(format!(
                "Unsupported frame {:?}",
                content.frame_type()
            )));
        }
        match content {
            Frame::Text(text) => target.decode_json(&self.format, text).map_err(HttpException::Serialization),
            other => Err(HttpException::WebsocketDeserialize(
                format!("Unsupported format Json for {:?}", other.frame_type()),
                Box::new(other.clone()),
            )),
        }
    }

    fn is_applicable(&self, frame: &Frame) -> bool {
        matches!(frame, Frame::Text(_) | Frame::Binary(_))
    }
}
