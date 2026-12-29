use kompoz::http::HttpClientEngine;
use kompoz::http::prelude::*;
use kompoz::prelude::*;
use std::sync::Arc;

#[derive(Serializable, Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub text: String,
}

// A client of a chat's WebSocket: a ping every 20 s (no pong within 15 s ends the session), messages as JSON.
pub fn chat_client(engine: Arc<dyn HttpClientEngine>) -> HttpClient {
    HttpClient::with_shared_engine(engine, |c| {
        c.install(WebSockets, |w| {
            w.ping_interval_millis = Some(20_000);
            w.set_content_converter(Some(KotlinxWebsocketSerializationConverter::new(Json)));
        });
    })
}

// One question asked over the chat's WebSocket, its answer read back; the session is closed after the block.
pub async fn ask(client: &HttpClient, question: &str) -> Result<String, HttpException> {
    let question = question.to_string();
    client
        .wss("wss://chat.example.com/ask", |session| async move {
            session.send_serialized(ChatMessage { text: question }).await?;
            let reply: ChatMessage = session.receive_deserialized().await?;
            Ok(reply.text)
        })
        .await
}
