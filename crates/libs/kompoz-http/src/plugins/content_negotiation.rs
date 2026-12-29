//! `ContentNegotiation` (Ktor's, with kotlinx.serialization's `json()` converter — kompoz-json's here): a typed
//! body (`set_body(value)`, a `#[derive(Serializable)]` value or a `JsonElement`) written as the request's
//! `Content-Type` says, an answer read as a type (`body::<T>()`) as its `Content-Type` says, and `Accept` of each
//! registered type sent. Text and bytes are never converted (Ktor's ignored types).

use crate::content::{OutgoingContent, TextContent};
use crate::content_type::{ContentType, ContentTypeApplication};
use crate::exception::HttpException;
use crate::headers::HttpHeaders;
use crate::plugin::{HttpClientPlugin, PluginInstaller, RequestPhase};
use kompoz_json::{Json, SerializationException};
use std::sync::Arc;

/// A converter registered for a content type (Ktor's `register(contentType, converter)`): JSON of a `Json` format.
#[derive(Clone, Debug)]
pub struct ContentConverterRegistration {
    pub content_type: ContentType,
    pub json: Json,
}

/// What `ContentNegotiation` converts (Ktor's `ContentNegotiationConfig`).
///
/// Kotlin: `ContentNegotiationConfig`
#[derive(Clone, Debug, Default)]
pub struct ContentNegotiationConfig {
    pub registrations: Vec<ContentConverterRegistration>,
}

impl ContentNegotiationConfig {
    /// JSON written and read by `json` for `application/json` (Ktor's `json(json)`).
    pub fn json(&mut self, json: Json) -> &mut Self {
        self.json_for(json, ContentTypeApplication::Json)
    }

    /// JSON written and read by `json` for `content_type` (Ktor's `json(json, contentType)`).
    pub fn json_for(&mut self, json: Json, content_type: ContentType) -> &mut Self {
        self.registrations.retain(|r| r.content_type != content_type);
        self.registrations.push(ContentConverterRegistration { content_type, json });
        self
    }
}

/// The converting plugin (Ktor's `ContentNegotiation`).
///
/// Kotlin: `ContentNegotiation`
#[derive(Clone, Copy, Debug)]
pub struct ContentNegotiation;

/// Ktor's `JsonConvertException`: the body isn't JSON of the type.
fn convert_error(e: SerializationException) -> HttpException {
    HttpException::Serialization(SerializationException::new(format!("Illegal input: {}", e.message())))
}

impl HttpClientPlugin for ContentNegotiation {
    type Config = ContentNegotiationConfig;
    type Plugin = ContentNegotiationConfig;
    const KEY: &'static str = "ContentNegotiation";

    fn prepare(&self, config: ContentNegotiationConfig) -> ContentNegotiationConfig {
        config
    }

    fn install(plugin: Arc<ContentNegotiationConfig>, scope: &mut PluginInstaller<'_>) {
        let accept = plugin.clone();
        scope.on_request(RequestPhase::Transform, move |_, mut request| {
            let accept = accept.clone();
            async move {
                for r in &accept.registrations {
                    let value = r.content_type.to_string();
                    if !request.headers.get_all(HttpHeaders::Accept).is_some_and(|v| v.contains(&value)) {
                        request.headers.append(HttpHeaders::Accept, value);
                    }
                }
                Ok(request)
            }
        });
        let write = plugin.clone();
        scope.transform_request_body(move |request, typed| {
            let content_type = request.content_type_of()?;
            let r = write.registrations.iter().find(|r| content_type.matches(&r.content_type))?;
            Some(
                typed
                    .encode_json(&r.json)
                    .map(|text| OutgoingContent::from(TextContent::new(text, content_type)))
                    .map_err(HttpException::Serialization),
            )
        });
        scope.transform_response_body(move |response, target, bytes| {
            let content_type = response.content_type()?;
            let r = plugin.registrations.iter().find(|r| content_type.matches(&r.content_type))?;
            let text = crate::response::decode_text(bytes, &response.charset());
            Some(target.decode_json(&r.json, &text).map_err(convert_error))
        });
    }
}
