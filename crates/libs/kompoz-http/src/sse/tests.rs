//! Streams against `MockEngine` (their requests, events, failures, reconnections on a dispatcher's virtual clock,
//! typed data) and against a server of the test's own on 127.0.0.1 through the platform's engine.

use super::*;
use crate::channel::ByteReadChannel;
use crate::engine::{MockEngine, MockEngineConfig, respond};
use crate::headers::{Headers, headers_of};
use crate::request::HttpRequestData;
use crate::response::HttpResponseData;
use crate::tests::block_on;
use kompoz_coroutines::{CoroutineScope, Dispatcher};
use kompoz_json::{Json, Serializable};
use std::cell::RefCell;
use std::pin::pin;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Instant;

/// A waker telling whether it was woken.
#[derive(Default)]
struct Woken(AtomicBool);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// `future` run as a coroutine of a dispatcher of the test's, its clock jumped to each timer as nothing else is
/// ready: its value, and the virtual time it took (milliseconds).
fn in_coroutine<T: 'static>(future: impl Future<Output = T> + 'static) -> (T, i64) {
    let dispatcher = Dispatcher::new();
    let scope = CoroutineScope::new(&dispatcher);
    let out: Rc<RefCell<Option<T>>> = Rc::new(RefCell::new(None));
    let slot = out.clone();
    let job = scope.launch(async move {
        *slot.borrow_mut() = Some(future.await);
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    while !job.is_completed() {
        assert!(Instant::now() < deadline, "a coroutine that never ends");
        dispatcher.run_ready();
        if dispatcher.has_ready() {
            continue;
        }
        if let Some(next) = dispatcher.next_deadline() {
            dispatcher.run_timers(next);
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let v = out.borrow_mut().take().expect("its value");
    (v, dispatcher.now() / 1_000_000)
}

fn stream_headers() -> Headers {
    headers_of([(HttpHeaders::ContentType, "text/event-stream; charset=utf-8")])
}

/// An answer of the event stream `text`.
fn stream(text: &str) -> HttpResponseData {
    respond(text.to_string(), HttpStatusCode::OK, stream_headers())
}

type Answer = Box<dyn Fn(&HttpRequestData) -> Result<HttpResponseData, HttpException> + Send + Sync>;

/// An engine answering its requests with `answers` in turn, each once.
fn engine(answers: Vec<Answer>) -> MockEngine {
    let mut config = MockEngineConfig { reuse_handlers: false, ..MockEngineConfig::default() };
    for answer in answers {
        let answer = Arc::new(answer);
        config.add_handler(move |request| {
            let answer = answer.clone();
            async move { answer(&request) }
        });
    }
    MockEngine::of(config)
}

fn ok(text: &'static str) -> Answer {
    Box::new(move |_| Ok(stream(text)))
}

fn io() -> Answer {
    Box::new(|_| Err(HttpException::Io("connection refused".into())))
}

fn client_of(engine: &MockEngine, configure: impl FnOnce(&mut SSEConfig)) -> HttpClient {
    let mut configure = Some(configure);
    HttpClient::with_engine(engine.clone(), |c| c.install(SSE, |s| (configure.take().unwrap())(s)))
}

fn data(event: &ServerSentEvent) -> &str {
    event.data.as_deref().unwrap_or("-")
}

#[test]
fn a_stream_read_through_mock_engine() {
    let mock = engine(vec![ok(": hello\n\nid: 1\nevent: tick\ndata: a\ndata: b\n\nretry: 100\n\ndata: c\n\n")]);
    let client = client_of(&mock, |_| {});
    let events = block_on(client.sse("https://example.com/events", |session| async move {
        let mut out = Vec::new();
        let mut incoming = session.incoming();
        while let Some(event) = incoming.next().await {
            out.push(event);
        }
        Ok(out)
    }))
    .unwrap();
    assert_eq!(
        events,
        vec![
            ServerSentEvent::new(Some("a\nb".into()), Some("tick".into()), Some("1".into()), None, None),
            ServerSentEvent::new(Some("c".into()), None, Some("1".into()), None, None),
        ]
    );
    let sent = &mock.request_history()[0];
    assert_eq!(sent.method, crate::method::HttpMethod::Get);
    assert_eq!(sent.headers.get(HttpHeaders::Accept), Some("text/event-stream"));
    assert_eq!(sent.headers.get(HttpHeaders::CacheControl), Some("no-store"));
    assert_eq!(sent.headers.get(HttpHeaders::LastEventID), None);

    // (comment and retry events shown where the config asks, or the call)
    let mock = engine(vec![ok(": hello\n\nretry: 100\n\ndata: c\n\n"), ok(": hello\n\nretry: 100\n\ndata: c\n\n")]);
    let client = client_of(&mock, |s| s.show_comment_events());
    let shown = block_on(client.sse("https://example.com/events", |session| async move {
        let mut out = Vec::new();
        session.incoming().collect(|e| out.push(e)).await?;
        Ok(out)
    }))
    .unwrap();
    assert!(shown[0].is_comments_event());
    assert_eq!((shown[0].comments.as_deref(), data(&shown[1]), shown.len()), (Some("hello"), "c", 2));
    let shown = block_on(
        client.sse_session("https://example.com/events").show_retry_events(true).show_comment_events(false).execute(
            |session| async move {
                let mut out = Vec::new();
                session.incoming().collect(|e| out.push(e)).await?;
                Ok(out)
            },
        ),
    )
    .unwrap();
    assert!(shown[0].is_retry_event());
    assert_eq!((shown[0].retry, shown.len()), (Some(100), 2));
}

#[test]
fn a_session_of_its_own_and_its_request() {
    let (writer, body) = ByteReadChannel::pipe();
    let body = Mutex::new(Some(body));
    let mock = engine(vec![Box::new(move |_| {
        Ok(respond(body.lock().unwrap().take().unwrap(), HttpStatusCode::OK, stream_headers()))
    })]);
    let client = client_of(&mock, |_| {});
    writer.write_now(b"data: first\n\ndata: sec");
    let session = block_on(
        client
            .sse_session("https://example.com/events")
            .bearer_auth("t0ken")
            .parameter("topic", "news")
            .apply(|r| {
                r.header(HttpHeaders::CacheControl, "no-cache");
            })
            .into_future(),
    )
    .unwrap();
    let mut incoming = session.incoming();
    assert_eq!(block_on(incoming.next()).as_ref().map(data), Some("first"));
    // (an event split across reads)
    writer.write_now(b"ond\n");
    writer.write_now(b"\n");
    assert_eq!(block_on(incoming.next()).as_ref().map(data), Some("second"));
    assert_eq!(session.response().status, HttpStatusCode::OK);
    // (a read waiting as the session closes is woken, and ends with none)
    let woken = Arc::new(Woken::default());
    let waker = Waker::from(woken.clone());
    let mut cx = Context::from_waker(&waker);
    {
        let mut reading = pin!(incoming.next());
        assert!(reading.as_mut().poll(&mut cx).is_pending());
        session.close();
        assert!(woken.0.load(Ordering::SeqCst));
        assert_eq!(reading.as_mut().poll(&mut cx), Poll::Ready(None));
    }
    assert!(session.is_closed() && writer.is_reader_gone());
    assert_eq!(block_on(incoming.next()), None);
    let sent = &mock.request_history()[0];
    assert_eq!(sent.url.to_string(), "https://example.com/events?topic=news");
    assert_eq!(sent.headers.get(HttpHeaders::Authorization), Some("Bearer t0ken"));
    assert_eq!(sent.headers.get(HttpHeaders::CacheControl), Some("no-cache"));
}

#[test]
fn answers_that_arent_streams_fail() {
    fn failure(answer: Answer, expect_success: bool) -> HttpException {
        let client = HttpClient::with_engine(engine(vec![answer]), |c| {
            c.expect_success = expect_success;
            c.install(SSE, |_| {});
        });
        block_on(client.sse("https://example.com/events", |_| async { Ok(()) })).unwrap_err()
    }
    let e = failure(Box::new(|_| Ok(respond("", HttpStatusCode::NoContent, Headers::empty()))), false);
    assert_eq!(e.kotlin_class(), "SSEClientException");
    assert_eq!(e.to_string(), "Expected status code 200 but was 204");
    assert_eq!(e.response().map(|r| r.status.value), Some(204));
    let e = failure(
        Box::new(|_| {
            Ok(respond("{}", HttpStatusCode::OK, headers_of([(HttpHeaders::ContentType, "application/json")])))
        }),
        false,
    );
    assert_eq!(e.to_string(), "Expected Content-Type text/event-stream but was application/json");
    let e = failure(Box::new(|_| Ok(respond("", HttpStatusCode::OK, Headers::empty()))), false);
    assert_eq!(e.to_string(), "Expected Content-Type text/event-stream but was null");
    let e = failure(Box::new(|_| Ok(respond("no", HttpStatusCode::NotFound, Headers::empty()))), false);
    assert_eq!(e.to_string(), "Expected status code 200 but was 404");
    // (the call's own failures, under it)
    let e = failure(Box::new(|_| Ok(respond("no", HttpStatusCode::NotFound, Headers::empty()))), true);
    let HttpException::SseClient { response: Some(r), cause: Some(cause), .. } = &e else { panic!("{e:?}") };
    assert_eq!((r.status.value, cause.kotlin_class()), (404, "ClientRequestException"));
    let e = failure(io(), false);
    assert!(
        matches!(&e, HttpException::SseClient { response: None, cause: Some(c), .. } if matches!(**c, HttpException::Io(_)))
    );
    assert_eq!(e.to_string(), "connection refused");
    assert!(std::error::Error::source(&e).is_some());
    // (no SSE installed: Ktor's message)
    let client = HttpClient::with_engine(engine(vec![ok("data: a\n\n")]), |_| {});
    let e = block_on(client.sse("https://example.com/events", |_| async { Ok(()) })).unwrap_err();
    assert!(e.to_string().starts_with("Plugin SSE is not installed."));
    // (plain HTTP refused as for any call)
    let client = client_of(&engine(vec![ok("data: a\n\n")]), |_| {});
    let e = block_on(client.sse("http://example.com/events", |_| async { Ok(()) })).unwrap_err();
    assert!(
        matches!(&e, HttpException::SseClient { cause: Some(c), .. } if matches!(**c, HttpException::InsecureUrl(_)))
    );
}

#[test]
fn reconnects_with_last_event_id_and_the_servers_retry() {
    let mock = engine(vec![
        ok("retry: 5000\nid: 1\ndata: a\n\nid: 2\ndata: lost"),
        Box::new(|request| {
            assert_eq!(request.headers.get(HttpHeaders::LastEventID), Some("1"));
            Ok(stream("data: b\n\nid\n\n"))
        }),
        Box::new(|request| {
            // (an empty id resets it: none sent)
            assert_eq!(request.headers.get(HttpHeaders::LastEventID), None);
            Ok(respond("", HttpStatusCode::NoContent, Headers::empty()))
        }),
    ]);
    let client = client_of(&mock, |s| s.max_reconnection_attempts = 5);
    let ((events, end), elapsed) = in_coroutine(async move {
        let session = client.sse_session("https://example.com/events").await.unwrap();
        let mut incoming = session.incoming();
        let mut events = Vec::new();
        loop {
            match incoming.try_next().await {
                Ok(Some(e)) => events.push(e),
                Ok(None) => break (events, None),
                Err(e) => break (events, Some(e)),
            }
        }
    });
    assert_eq!(events.iter().map(data).collect::<Vec<_>>(), vec!["a", "b"]);
    assert_eq!(events[1].id.as_deref(), Some("1"));
    // (a 204 ends it: no more reconnections)
    assert_eq!(end.map(|e| e.to_string()).as_deref(), Some("Expected status code 200 but was 204"));
    // (the server's retry for both waits)
    assert_eq!(elapsed, 10_000);
    assert_eq!(mock.request_history().len(), 3);
}

#[test]
fn reconnection_attempts_in_a_row_are_limited() {
    // (a connection's event starts the count again: two failures, one event, two failures, the end)
    let mock = engine(vec![ok("data: a\n\n"), io(), ok("data: b\n\n"), io(), io()]);
    let client = client_of(&mock, |s| {
        s.max_reconnection_attempts = 2;
        s.reconnection_time = Duration::from_millis(1000);
    });
    let (result, elapsed) = in_coroutine(async move {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        let r = client
            .sse("https://example.com/events", |session| async move {
                let mut incoming = session.incoming();
                while let Some(e) = incoming.next().await {
                    s.borrow_mut().push(data(&e).to_string());
                }
                Ok(())
            })
            .await;
        (r, seen.take())
    });
    assert_eq!(result.1, vec!["a", "b"]);
    // (the failure `next` ended with, given by `sse` after the block)
    let e = result.0.unwrap_err();
    assert!(matches!(&e, HttpException::SseClient { cause: Some(c), .. } if matches!(**c, HttpException::Io(_))));
    assert_eq!(elapsed, 4_000);
    assert_eq!(mock.request_history().len(), 5);

    // (Ktor's default: no reconnection)
    let mock = engine(vec![ok("data: a\n\n"), ok("data: b\n\n")]);
    let client = client_of(&mock, |_| {});
    let (seen, elapsed) = in_coroutine(async move {
        client
            .sse("https://example.com/events", |session| async move {
                let mut out = Vec::new();
                session.incoming().collect(|e| out.push(e)).await?;
                Ok(out.len())
            })
            .await
            .unwrap()
    });
    assert_eq!((seen, elapsed, mock.request_history().len()), (1, 0, 1));
}

#[test]
fn a_dropped_connection_is_reconnected_with_its_failure_kept() {
    // (the body fails mid-stream: reconnected, an event starting the count again; at the end of the attempts the
    // stream fails as the body did)
    fn failing(text: &'static [u8], why: &'static str) -> Answer {
        Box::new(move |request| {
            if text != b"id: 5\ndata: a\n\n" {
                assert_eq!(request.headers.get(HttpHeaders::LastEventID), Some("5"));
            }
            let (writer, body) = ByteReadChannel::pipe();
            writer.write_now(text);
            writer.fail(HttpException::Io(why.into()));
            Ok(respond(body, HttpStatusCode::OK, stream_headers()))
        })
    }
    let mock = engine(vec![
        failing(b"id: 5\ndata: a\n\n", "connection reset"),
        failing(b"data: b\n\n", "connection reset"),
        failing(b"data: c", "connection reset again"),
    ]);
    let client = client_of(&mock, |s| s.max_reconnection_attempts = 1);
    let ((events, end), elapsed) = in_coroutine(async move {
        let session = client
            .sse_session("https://example.com/events")
            .reconnection_time(Duration::from_millis(250))
            .await
            .unwrap();
        let mut incoming = session.incoming();
        let mut events = Vec::new();
        loop {
            match incoming.try_next().await {
                Ok(Some(e)) => events.push(data(&e).to_string()),
                Ok(None) => break (events, None),
                Err(e) => break (events, Some(e)),
            }
        }
    });
    assert_eq!(events, vec!["a", "b"]);
    assert!(matches!(end, Some(HttpException::Io(ref why)) if why == "connection reset again"));
    assert_eq!((elapsed, mock.request_history().len()), (500, 3));
}

#[test]
fn timeouts_of_the_plugin_arent_a_streams() {
    let mock = engine(vec![ok("data: a\n\n"), ok("data: a\n\n")]);
    let client = HttpClient::with_engine(mock.clone(), |c| {
        c.install(SSE, |_| {});
        c.install(HttpTimeout, |t| {
            t.request_timeout_millis = Some(1_000);
            t.socket_timeout_millis = Some(2_000);
            t.connect_timeout_millis = Some(3_000);
        });
    });
    block_on(client.sse("https://example.com/events", |_| async { Ok(()) })).unwrap();
    block_on(
        client
            .sse_session("https://example.com/events")
            .apply(|r| {
                r.timeout(|t| t.socket_timeout_millis = Some(60_000));
            })
            .execute(|_| async { Ok(()) }),
    )
    .unwrap();
    let sent = mock.request_history();
    let timeouts = |r: &HttpRequestData| (r.request_timeout, r.socket_timeout, r.connect_timeout);
    assert_eq!(timeouts(&sent[0]), (None, None, Some(Duration::from_millis(3_000))));
    assert_eq!(timeouts(&sent[1]), (None, Some(Duration::from_secs(60)), Some(Duration::from_millis(3_000))));
}

#[derive(Serializable, Debug, Clone, PartialEq)]
struct Tick {
    n: i32,
}

#[test]
fn typed_events_through_kompoz_json() {
    let text = "data: {\"n\": 3, \"extra\": true}\n\ndata: {\"n\": \"x\"}\n\n";
    let mock = engine(vec![ok(text), ok(text), ok(text)]);
    // (the client's ContentNegotiation's JSON format)
    let client = HttpClient::with_engine(mock.clone(), |c| {
        c.install(SSE, |_| {});
        c.install(crate::plugins::content_negotiation::ContentNegotiation, |n| {
            n.json(Json::new(|j| j.ignore_unknown_keys = true));
        });
    });
    let (first, second) = block_on(client.sse("https://example.com/ticks", |session| async move {
        let mut incoming = session.incoming();
        let a = incoming.next().await.unwrap();
        let b = incoming.next().await.unwrap();
        Ok((session.typed::<Tick>(&a), session.deserialize::<Tick>(b.data.as_deref())))
    }))
    .unwrap();
    assert_eq!(first.unwrap(), TypedServerSentEvent::new(Some(Tick { n: 3 }), None, None, None, None));
    assert!(matches!(second, Err(HttpException::Serialization(_))));
    // (a format of the call's own: unknown keys an error; no data, none)
    let (first, none) =
        block_on(client.sse_session("https://example.com/ticks").json(Json::Default).execute(|session| async move {
            let a = session.incoming().next().await.unwrap();
            Ok((session.deserialize::<Tick>(a.data.as_deref()), session.deserialize::<Tick>(None)))
        }))
        .unwrap();
    assert!(first.is_err());
    assert_eq!(none.unwrap(), None);
    // (a deserializer of the call's own)
    let n = block_on(
        client
            .sse_session("https://example.com/ticks")
            .deserialize(|_, text| Ok(Box::new(Tick { n: text.len() as i32 })))
            .execute(|session| async move {
                let a = session.incoming().next().await.unwrap();
                session.deserialize::<Tick>(a.data.as_deref())
            }),
    )
    .unwrap();
    assert_eq!(n, Some(Tick { n: 23 }));
}

// ---- the platform's engine --------------------------------------------------------------------------------------

#[cfg(not(target_family = "wasm"))]
#[test]
fn the_platform_engine_against_a_local_server() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    if kompoz_platform_sys::http::platform_http_features().unavailable.is_some() {
        eprintln!("no HTTP client in the core on this machine: the platform engine's part skipped");
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let got_first = Arc::new(AtomicBool::new(false));
    let (heads_tx, heads) = mpsc::channel::<Vec<String>>();
    let flag = got_first.clone();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = Vec::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                    break;
                }
                head.push(line.trim_end().to_string());
            }
            let _ = heads_tx.send(head);
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n");
            if n == 0 {
                // (the first event, then the second only once the client read the first: the body as it comes)
                let _ = write!(stream, "retry: 50\nid: 1\ndata: one\n\n");
                let _ = stream.flush();
                let start = Instant::now();
                while !flag.load(Ordering::Acquire) && start.elapsed() < Duration::from_secs(20) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                let _ = write!(stream, "data: two\n\n");
                // (the connection closed: the client reconnects)
            } else {
                let _ = write!(stream, "data: three\n\n");
                let _ = stream.flush();
                std::thread::sleep(Duration::from_secs(5));
                return;
            }
        }
    });
    let client = HttpClient::new(|c| {
        c.allow_insecure_http = true;
        c.install(SSE, |s| s.max_reconnection_attempts = 1);
    });
    let flag = got_first.clone();
    let events = block_on(client.sse(format!("http://127.0.0.1:{port}/events"), |session| async move {
        let mut incoming = session.incoming();
        let mut out = Vec::new();
        while let Some(e) = incoming.next().await {
            flag.store(true, Ordering::Release);
            out.push(data(&e).to_string());
            if out.len() == 3 {
                break;
            }
        }
        Ok(out)
    }))
    .unwrap();
    assert_eq!(events, vec!["one", "two", "three"]);
    let first = heads.recv_timeout(Duration::from_secs(5)).unwrap();
    let second = heads.recv_timeout(Duration::from_secs(5)).unwrap();
    let header = |head: &[String], name: &str| {
        head.iter().find_map(|l| {
            let (n, v) = l.split_once(':')?;
            n.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    };
    assert_eq!(header(&first, "accept").as_deref(), Some("text/event-stream"));
    assert_eq!(header(&first, "last-event-id"), None);
    assert_eq!(header(&second, "last-event-id").as_deref(), Some("1"));
}
