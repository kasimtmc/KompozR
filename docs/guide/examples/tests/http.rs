//! The HTTP part: a client of GitHub's API (its plugins, a release read as a class, a 404 caught), an account's client
//! (cookies kept, a bearer token refreshed after a 401), a chat's WebSocket (a message sent and its answer read as
//! JSON) and a stream of server-sent events (typed, reconnected); each in Kotlin's syntax and in Rust, against a
//! MockEngine (no network), both forms giving the same answers.

#![allow(non_snake_case)]

use kompoz::http::prelude::*;
use kompoz::http::websocket::MockWebSocketServer;
use kompoz::http::{HttpRequestData, HttpResponseData};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kr/http/github.kr");
    kompoz_file!("kr/http/account.kr");
    kompoz_file!("kr/http/chat.kr");
    kompoz_file!("kr/http/prices.kr");
}

#[path = "../rs/http/account.rs"]
mod account;
#[path = "../rs/http/chat.rs"]
mod chat;
#[path = "../rs/http/github.rs"]
mod github;
#[path = "../rs/http/prices.rs"]
mod prices;

fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    kompoz::resources::run_blocking(future)
}

fn header(request: &HttpRequestData, name: &str) -> String {
    request.header(name).unwrap_or_default()
}

fn json_answer(text: &str) -> HttpResponseData {
    respond(text, HttpStatusCode::OK, headers_of([(HttpHeaders::ContentType, "application/json")]))
}

// ---- GitHub's API --------------------------------------------------------------------------------------------------

/// GitHub's two answers: Notes' latest release (with fields the app doesn't read), and a 404 for a repository with
/// none.
fn github_engine() -> MockEngine {
    MockEngine::config(|c| {
        c.reuse_handlers = true;
        c.add_handler(|request| async move {
            Ok(match request.url.encoded_path.as_str() {
                "/repos/kasimtmc/Notes/releases/latest" => json_answer(
                    r#"{"tag_name":"v1.3.0","name":"Notes 1.3.0","prerelease":false,"draft":false,"assets":[]}"#,
                ),
                _ => respond_error(HttpStatusCode::NotFound, r#"{"message":"Not Found"}"#),
            })
        });
    })
}

fn github_checked(texts: (String, String), engine: &MockEngine) {
    assert_eq!(texts.0, "v1.3.0: Notes 1.3.0");
    assert_eq!(texts.1, "No release (404)");
    let sent = &engine.request_history()[0];
    assert_eq!(sent.url.to_string(), "https://api.github.com/repos/kasimtmc/Notes/releases/latest");
    assert_eq!(header(sent, HttpHeaders::UserAgent), "Notes/1.2.0");
    assert_eq!(header(sent, HttpHeaders::Accept), "application/vnd.github+json");
}

fn github_kotlin() {
    let engine = github_engine();
    let client = kotlin::github_client(Arc::new(engine.clone()));
    let texts = block_on(async {
        let notes = kotlin::release_text(client.clone(), "kasimtmc/Notes").await;
        let none = kotlin::release_text(client.clone(), "kasimtmc/None").await;
        (notes, none)
    });
    github_checked(texts, &engine);
}

fn github_rust() {
    let engine = github_engine();
    let client = github::github_client(Arc::new(engine.clone()));
    let texts = block_on(async {
        let notes = github::release_text(&client, "kasimtmc/Notes").await.unwrap();
        let none = github::release_text(&client, "kasimtmc/None").await.unwrap();
        (notes, none)
    });
    github_checked(texts, &engine);
    let release = block_on(github::latest_release(&client, "kasimtmc/Notes")).unwrap();
    assert_eq!(release, github::Release { tag_name: "v1.3.0".into(), name: "Notes 1.3.0".into(), prerelease: false });
}

// ---- an account: cookies and a bearer token ------------------------------------------------------------------------

/// The account's server: `/me` answers the fresh token only (401 to the saved one) and sets a cookie; `/token`
/// gives the fresh token for the saved refresh token. The refreshes counted.
fn account_engine(refreshes: Arc<AtomicUsize>) -> MockEngine {
    MockEngine::config(move |c| {
        c.reuse_handlers = true;
        c.add_handler(move |request| {
            let refreshes = refreshes.clone();
            async move {
                let auth = header(&request, HttpHeaders::Authorization);
                Ok(match request.url.encoded_path.as_str() {
                    "/token" => {
                        refreshes.fetch_add(1, Ordering::SeqCst);
                        let form = request.body_text().await?;
                        assert_eq!(form, "grant_type=refresh_token&refresh_token=saved-refresh");
                        respond_ok("fresh-access")
                    }
                    "/me" if auth == "Bearer fresh-access" => respond(
                        "Ada",
                        HttpStatusCode::OK,
                        headers_of([(HttpHeaders::SetCookie, "session=s1; Path=/; Secure; HttpOnly")]),
                    ),
                    _ => respond(
                        "",
                        HttpStatusCode::Unauthorized,
                        headers_of([(HttpHeaders::WWWAuthenticate, "Bearer realm=\"api\"")]),
                    ),
                })
            }
        });
    })
}

fn account_kotlin() {
    let refreshes = Arc::new(AtomicUsize::new(0));
    let client = kotlin::account_client(Arc::new(account_engine(refreshes.clone())));
    assert_eq!(block_on(kotlin::account_name(client)), "Ada, cookies: 1");
    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
}

fn account_rust() {
    let refreshes = Arc::new(AtomicUsize::new(0));
    let client = account::account_client(Arc::new(account_engine(refreshes.clone())));
    assert_eq!(block_on(account::account_name(&client)).unwrap(), "Ada, cookies: 1");
    // (the fresh token kept: no second refresh)
    assert_eq!(block_on(account::account_name(&client)).unwrap(), "Ada, cookies: 1");
    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
}

// ---- a chat's WebSocket --------------------------------------------------------------------------------------------

/// The chat's server: each message answered with its text in capitals, as JSON.
fn chat_engine(seen: Arc<Mutex<Vec<String>>>) -> MockEngine {
    MockEngine::web_socket(move |request, server: MockWebSocketServer| {
        let seen = seen.clone();
        async move {
            seen.lock().unwrap().push(request.url.to_string());
            while let Some(Frame::Text(text)) = server.incoming.receive().await {
                let question = kompoz::json::Json.parse_to_json_element(&text);
                let asked =
                    question.json_object().get("text").map(|t| t.json_primitive().content()).unwrap_or_default();
                server.send(format!(r#"{{"text":"{}"}}"#, asked.to_uppercase())).await?;
            }
            Ok(())
        }
    })
}

fn chat_kotlin() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let client = kotlin::chat_client(Arc::new(chat_engine(seen.clone())));
    assert_eq!(block_on(kotlin::ask(client, "hello")), "HELLO");
    assert_eq!(seen.lock().unwrap().as_slice(), ["wss://chat.example.com/ask"]);
}

fn chat_rust() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let client = chat::chat_client(Arc::new(chat_engine(seen.clone())));
    assert_eq!(block_on(chat::ask(&client, "hello")).unwrap(), "HELLO");
    assert_eq!(seen.lock().unwrap().as_slice(), ["wss://chat.example.com/ask"]);
}

// ---- server-sent events --------------------------------------------------------------------------------------------

/// The stream: two prices and a comment, the server's `retry` 10 ms; dropped once after the first, opened again with
/// its id; after the second the server's `end` event (a reconnection after it would be answered 204, Ktor's
/// SSEClientException).
fn prices_engine(asked: Arc<Mutex<Vec<String>>>) -> MockEngine {
    let stream = |body: &str| {
        respond(body.to_string(), HttpStatusCode::OK, headers_of([(HttpHeaders::ContentType, "text/event-stream")]))
    };
    let first = stream("retry: 10\nid: 1\ndata: {\"symbol\":\"KMP\",\"value\":101.5}\n\n");
    let second = stream(
        ": the market is open\n\nid: 2\ndata: {\"symbol\":\"KMP\",\"value\":102.25}\n\nevent: end\ndata: closed\n\n",
    );
    let answers = Arc::new(Mutex::new(vec![first, second]));
    MockEngine::config(move |c| {
        c.reuse_handlers = true;
        c.add_handler(move |request| {
            let (asked, answers) = (asked.clone(), answers.clone());
            async move {
                asked.lock().unwrap().push(header(&request, "Last-Event-ID"));
                let mut answers = answers.lock().unwrap();
                Ok(if answers.is_empty() {
                    respond("", HttpStatusCode::NoContent, Headers::empty())
                } else {
                    answers.remove(0)
                })
            }
        });
    })
}

fn prices_checked(seen: Vec<String>, asked: &Mutex<Vec<String>>) {
    assert_eq!(seen, ["KMP 101.5", "KMP 102.25"]);
    assert_eq!(asked.lock().unwrap().as_slice(), ["", "1"]);
}

fn prices_kotlin() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let client = kotlin::prices_client(Arc::new(prices_engine(asked.clone())));
    prices_checked(block_on(kotlin::prices(client)).to_vec(), &asked);
}

fn prices_rust() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let client = prices::prices_client(Arc::new(prices_engine(asked.clone())));
    prices_checked(block_on(prices::prices(&client)).unwrap(), &asked);
}

guide_examples::checks!(
    github_kotlin,
    github_rust,
    account_kotlin,
    account_rust,
    chat_kotlin,
    chat_rust,
    prices_kotlin,
    prices_rust,
);
