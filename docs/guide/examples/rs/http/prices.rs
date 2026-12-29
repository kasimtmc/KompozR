use kompoz::http::HttpClientEngine;
use kompoz::http::prelude::*;
use kompoz::prelude::*;
use std::sync::Arc;
use std::time::Duration;

#[derive(Serializable, Clone, Debug, PartialEq)]
pub struct Price {
    pub symbol: String,
    pub value: f64,
}

// A client of a stream of server-sent events: a dropped connection is opened again after 3 s (or the server's own
// `retry`) with the last event's id, five times in a row at most.
pub fn prices_client(engine: Arc<dyn HttpClientEngine>) -> HttpClient {
    HttpClient::with_shared_engine(engine, |c| {
        c.install(SSE, |s| {
            s.set_reconnection_time(Duration::from_secs(3));
            s.max_reconnection_attempts = 5;
        });
    })
}

// The prices the stream sends until its `end` event, each event's data read as a Price.
pub async fn prices(client: &HttpClient) -> Result<Vec<String>, HttpException> {
    client
        .sse("https://prices.example.com/stream", |session| async move {
            let mut seen = Vec::new();
            let mut incoming = session.incoming();
            while let Some(event) = incoming.next().await {
                if event.event.as_deref() == Some("end") {
                    session.close();
                } else if let Some(price) = session.typed::<Price>(&event)?.data {
                    seen.push(format!("{} {}", price.symbol, price.value));
                }
            }
            Ok(seen)
        })
        .await
}
