//! The client against `MockEngine` (no network) — the builders and `DefaultRequest`, `expect_success` and the
//! exceptions as Ktor says them, `ContentNegotiation` both ways, forms and multipart byte for byte as Ktor writes
//! them, `HttpRequestRetry`'s waits and `HttpTimeout` on a dispatcher's virtual clock, the client's redirects,
//! `onDownload` and a streamed statement, `Logging`, a closed client — and the platform's engine (the core HTTP
//! layer) against a server of the test's own on 127.0.0.1: an answer read, a body posted, a large body through the
//! bounded channel, a body given up on, HTTPS only unless asked.

use kompoz_coroutines::{CoroutineScope, Dispatcher};
use kompoz_http::plugins::content_negotiation::ContentNegotiation;
use kompoz_http::plugins::logging::{LogLevel, Logger, Logging};
use kompoz_http::plugins::retry::HttpRequestRetry;
use kompoz_http::plugins::timeout::HttpTimeout;
use kompoz_http::plugins::user_agent::UserAgent;
use kompoz_http::prelude::*;
use kompoz_http::{HttpResponseData, form_url_encode};
use kompoz_json::Serializable;
use std::cell::RefCell;
use std::future::Future;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::pin::pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake};
use std::time::{Duration, Instant};

fn main() {
    kompoz_test_runner::run(&[
        ("builders_and_default_request", builders_and_default_request),
        ("expect_success_and_the_exceptions", expect_success_and_the_exceptions),
        ("content_negotiation_both_ways", content_negotiation_both_ways),
        ("forms_and_multipart_as_ktor_writes_them", forms_and_multipart_as_ktor_writes_them),
        ("retries_wait_on_the_dispatchers_clock", retries_wait_on_the_dispatchers_clock),
        ("timeouts_on_the_dispatchers_clock", timeouts_on_the_dispatchers_clock),
        ("redirects_followed_by_the_client", redirects_followed_by_the_client),
        ("downloads_streamed_and_told", downloads_streamed_and_told),
        ("logging_as_ktor_logs", logging_as_ktor_logs),
        ("a_closed_client_refuses_calls", a_closed_client_refuses_calls),
        ("the_platform_engine_against_a_local_server", the_platform_engine_against_a_local_server),
    ]);
}

// ---- helpers ----------------------------------------------------------------------------------------------------

struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// `future` run to its end on this thread, outside any coroutine (an executor of the app's own).
fn block_on<T>(future: impl Future<Output = T>) -> T {
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        assert!(Instant::now() < deadline, "a future that never ends");
        std::thread::park_timeout(Duration::from_millis(100));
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

fn json_headers() -> Headers {
    headers_of([(HttpHeaders::ContentType, "application/json")])
}

/// An engine answering each request with `text`.
fn echo(text: &'static str) -> MockEngine {
    MockEngine::new(move |_| async move { Ok(respond_ok(text)) })
}

// ---- MockEngine -------------------------------------------------------------------------------------------------

fn builders_and_default_request() {
    let engine = echo("hi");
    let client = HttpClient::with_engine(engine.clone(), |c| {
        c.default_request(|d| {
            d.url("https://api.example.org/v1/?per_page=10").header("X-Api", "k");
        });
        c.install(UserAgent, |u| u.agent = "test-agent".into());
    });
    let text = block_on(async {
        client.get("users").parameter("page", 2).header("X-Own", "1").await.unwrap().body_as_text().await.unwrap()
    });
    assert_eq!(text, "hi");
    let r = &engine.request_history()[0];
    assert_eq!(r.url.to_string(), "https://api.example.org/v1/users?page=2&per_page=10");
    assert_eq!(r.method, HttpMethod::Get);
    assert_eq!(r.header("X-Api").as_deref(), Some("k"));
    assert_eq!(r.header("x-own").as_deref(), Some("1"));
    assert_eq!(r.header(HttpHeaders::UserAgent).as_deref(), Some("test-agent"));
    assert_eq!(r.header(HttpHeaders::AcceptCharset).as_deref(), Some("UTF-8"));
    // (a request's own header over the default's; an absolute URL kept; the block form)
    block_on(async {
        client
            .post("https://other.org/x")
            .apply(|r| {
                r.header("X-Api", "own");
                r.set_body("text body");
            })
            .await
            .unwrap();
    });
    let r = &engine.request_history()[1];
    assert_eq!(r.url.to_string(), "https://other.org/x");
    assert_eq!(r.header("X-Api").as_deref(), Some("own"));
    assert_eq!(r.header(HttpHeaders::ContentType).as_deref(), Some("text/plain; charset=UTF-8"));
    assert_eq!(block_on(r.body_text()).unwrap(), "text body");
    // (an engine-controlled header refused; a relative URL with no base)
    let bare = HttpClient::with_engine(echo(""), |_| {});
    let e = block_on(async { bare.get("https://a.org/").header(HttpHeaders::ContentLength, 3).await }).unwrap_err();
    assert!(e.to_string().contains("Content-Length"), "{e}");
    let e = block_on(async { bare.get("relative/path").await }).unwrap_err();
    assert!(matches!(e, HttpException::UrlParser(_)), "{e:?}");
}

fn expect_success_and_the_exceptions() {
    let engine = MockEngine::new(|request| async move {
        Ok(match request.url.encoded_path.as_str() {
            "/missing" => kompoz_http::engine::respond_error(HttpStatusCode::NotFound, "missing"),
            "/broken" => kompoz_http::engine::respond_error(HttpStatusCode::InternalServerError, ""),
            _ => respond_ok("fine"),
        })
    });
    let client = HttpClient::with_engine(engine, |c| c.expect_success = true);
    let e = block_on(async { client.get("https://x.org/missing").await }).unwrap_err();
    assert!(matches!(e, HttpException::ClientRequest(_)), "{e:?}");
    assert_eq!(e.to_string(), "Client request(GET https://x.org/missing) invalid: 404 Not Found. Text: \"missing\"");
    assert_eq!(e.kotlin_class(), "ClientRequestException");
    assert_eq!(block_on(e.response().unwrap().body_as_text()).unwrap(), "missing");
    let e = block_on(async { client.get("https://x.org/broken").await }).unwrap_err();
    assert!(matches!(e, HttpException::ServerResponse(_)), "{e:?}");
    // (a request's own expect_success over the client's)
    let r = block_on(async { client.get("https://x.org/missing").expect_success(false).await }).unwrap();
    assert_eq!(r.status, HttpStatusCode::NotFound);
    // (HTTPS only unless asked)
    let e = block_on(async { client.get("http://x.org/").await }).unwrap_err();
    assert!(matches!(e, HttpException::InsecureUrl(_)), "{e:?}");
    let lan = HttpClient::with_engine(echo("lan"), |c| c.allow_insecure_http = true);
    let r = block_on(async { lan.get("http://192.168.1.5:8080/").await.unwrap().body_as_text().await.unwrap() });
    assert_eq!(r, "lan");
    // (the validator's own check and its failure handler)
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let s = seen.clone();
    let checked = HttpClient::with_engine(echo("{bad}"), move |c| {
        let s = s.clone();
        c.http_response_validator(move |v| {
            v.validate_response(|r| async move {
                if r.body_as_text().await? == "{bad}" {
                    return Err(HttpException::IllegalArgument("bad body".into()));
                }
                Ok(())
            });
            v.handle_response_exception_with_request(move |e, r| {
                let s = s.clone();
                async move {
                    s.lock().unwrap().push(format!("{e} at {}", r.url.build_string()));
                    Ok(())
                }
            });
        });
    });
    let e = block_on(async { checked.get("https://v.org/a").await }).unwrap_err();
    assert_eq!(e.to_string(), "bad body");
    assert_eq!(seen.lock().unwrap().as_slice(), ["bad body at https://v.org/a"]);
}

#[derive(Serializable, Debug, Clone, PartialEq)]
struct User {
    name: String,
    age: i32,
}

fn content_negotiation_both_ways() {
    let engine = MockEngine::new(|request| async move {
        let sent = request.body_text().await?;
        Ok(if request.method == HttpMethod::Post {
            HttpResponseData::new(HttpStatusCode::Created, json_headers(), sent.as_str().into())
        } else {
            kompoz_http::engine::respond(r#"{"name":"Ada","age":36}"#, HttpStatusCode::OK, json_headers())
        })
    });
    let client = HttpClient::with_engine(engine.clone(), |c| {
        c.install(ContentNegotiation, |n| {
            n.json(Json::Default);
        });
    });
    let (user, back) = block_on(async {
        let user: User = client.get("https://api.org/u/1").await?.body().await?;
        let back: User = client
            .post("https://api.org/u")
            .content_type(ContentTypeApplication::Json)
            .set_body(User { name: "Grace".into(), age: 45 })
            .await?
            .body()
            .await?;
        Ok::<_, HttpException>((user, back))
    })
    .unwrap();
    assert_eq!(user, User { name: "Ada".into(), age: 36 });
    assert_eq!(back, User { name: "Grace".into(), age: 45 });
    let posted = &engine.request_history()[1];
    assert_eq!(posted.header(HttpHeaders::ContentType).as_deref(), Some("application/json"));
    assert_eq!(block_on(posted.body_text()).unwrap(), r#"{"name":"Grace","age":45}"#);
    assert_eq!(posted.header(HttpHeaders::Accept).as_deref(), Some("application/json"));
    // (text and bytes never converted)
    let text: String = block_on(async { client.get("https://api.org/u/1").await?.body::<String>().await }).unwrap();
    assert_eq!(text, r#"{"name":"Ada","age":36}"#);
    // (a body that isn't the type: kotlinx's error; no plugin: Ktor's NoTransformationFoundException)
    let e = block_on(async { client.get("https://api.org/u/1").await?.body::<Vec<User>>().await }).unwrap_err();
    assert!(matches!(e, HttpException::Serialization(_)), "{e:?}");
    let plain = HttpClient::with_engine(echo("{}"), |_| {});
    let e = block_on(async { plain.get("https://api.org/").await?.body::<User>().await }).unwrap_err();
    assert!(matches!(e, HttpException::NoTransformationFound(_)), "{e:?}");
    let e = block_on(async { plain.post("https://api.org/").set_body(User { name: "x".into(), age: 1 }).await })
        .unwrap_err();
    assert!(matches!(e, HttpException::NoTransformationFound(_)), "{e:?}");
}

fn forms_and_multipart_as_ktor_writes_them() {
    let engine = echo("");
    let client = HttpClient::with_engine(engine.clone(), |_| {});
    let form = parameters(|p| {
        p.append("q", "a b&c");
        p.append("lang", "tr");
    });
    assert_eq!(form_url_encode(&form), "q=a+b%26c&lang=tr");
    block_on(async { client.submit_form("https://f.org/s", form.clone(), false).await }).unwrap();
    block_on(async { client.submit_form("https://f.org/s", form, true).await }).unwrap();
    let h = engine.request_history();
    assert_eq!(h[0].method, HttpMethod::Post);
    assert_eq!(
        h[0].header(HttpHeaders::ContentType).as_deref(),
        Some("application/x-www-form-urlencoded; charset=UTF-8")
    );
    assert_eq!(block_on(h[0].body_text()).unwrap(), "q=a+b%26c&lang=tr");
    assert_eq!(h[1].method, HttpMethod::Get);
    assert_eq!(h[1].url.to_string(), "https://f.org/s?q=a+b%26c&lang=tr");
    let parts = form_data(|f| {
        f.append("title", "Tatil");
        f.append_with_headers(
            "photo",
            vec![1u8, 2, 3],
            headers_of([
                (HttpHeaders::ContentType, "image/png"),
                (HttpHeaders::ContentDisposition, "filename=\"a.png\""),
            ]),
        );
    });
    let content = MultiPartFormDataContent::with_boundary(parts, "BOUNDARY");
    let expected: &[u8] = b"--BOUNDARY\r\nContent-Disposition: form-data; name=title\r\n\r\nTatil\r\n\
        --BOUNDARY\r\nContent-Disposition: form-data; name=photo; filename=\"a.png\"\r\nContent-Type: image/png\r\n\
        Content-Length: 3\r\n\r\n\x01\x02\x03\r\n--BOUNDARY--\r\n";
    assert_eq!(String::from_utf8_lossy(&content.bytes().unwrap()), String::from_utf8_lossy(expected));
    assert_eq!(content.content_length(), Some(expected.len() as u64));
    block_on(async { client.post("https://f.org/up").set_body(content).await }).unwrap();
    let up = &engine.request_history()[2];
    assert_eq!(up.header(HttpHeaders::ContentType).as_deref(), Some("multipart/form-data; boundary=BOUNDARY"));
    assert_eq!(block_on(up.body_bytes()).unwrap(), expected);
}

fn retries_wait_on_the_dispatchers_clock() {
    let calls = Arc::new(Mutex::new(0));
    let c = calls.clone();
    let engine = MockEngine::new(move |_| {
        let c = c.clone();
        async move {
            let n = {
                let mut n = c.lock().unwrap();
                *n += 1;
                *n
            };
            Ok(if n < 3 {
                kompoz_http::engine::respond_error(HttpStatusCode::ServiceUnavailable, "")
            } else {
                respond_ok("at last")
            })
        }
    });
    let client = HttpClient::with_engine(engine, |c| {
        c.install(HttpRequestRetry, |r| {
            r.retry_on_server_errors(3).exponential_delay(2.0, 60_000, 0, false);
        });
    });
    let (text, took) = in_coroutine(async move { client.get("https://r.org/").await?.body_as_text().await });
    assert_eq!(text.unwrap(), "at last");
    assert_eq!(*calls.lock().unwrap(), 3);
    assert_eq!(took, 2_000 + 4_000, "2^1 and 2^2 seconds");
    // (Retry-After respected; the retries given up after max_retries)
    let engine = MockEngine::new(|_| async {
        Ok(kompoz_http::engine::respond(
            "",
            HttpStatusCode::ServiceUnavailable,
            headers_of([(HttpHeaders::RetryAfter, "7")]),
        ))
    });
    let client = HttpClient::with_engine(engine.clone(), |c| {
        c.install(HttpRequestRetry, |r| {
            r.retry_on_server_errors(2).constant_delay(1_000, 0, true);
        });
    });
    let (r, took) = in_coroutine(async move { client.get("https://r.org/").await });
    assert_eq!(r.unwrap().status, HttpStatusCode::ServiceUnavailable);
    assert_eq!(engine.request_history().len(), 3);
    assert_eq!(took, 14_000);
}

fn timeouts_on_the_dispatchers_clock() {
    let engine = MockEngine::new(|_| async {
        kompoz_coroutines::delay(Duration::from_secs(10)).await;
        Ok(respond_ok("late"))
    });
    let client = HttpClient::with_engine(engine.clone(), |c| {
        c.install(HttpTimeout, |t| t.request_timeout_millis = Some(1_000));
    });
    let c = client.clone();
    let (r, took) = in_coroutine(async move { c.get("https://t.org/").await });
    assert!(matches!(r, Err(HttpException::RequestTimeout)), "{r:?}");
    assert_eq!(took, 1_000);
    // (a request's own over the plugin's)
    let c = client.clone();
    let (r, took) =
        in_coroutine(async move { c.get("https://t.org/").timeout(|t| t.request_timeout_millis = Some(20_000)).await });
    assert_eq!(block_on(r.unwrap().body_as_text()).unwrap(), "late");
    assert_eq!(took, 10_000);
    // (a request's own without the plugin: Ktor's error)
    let bare = HttpClient::with_engine(echo(""), |_| {});
    let e = block_on(async { bare.get("https://t.org/").timeout(|t| t.request_timeout_millis = Some(5)).await })
        .unwrap_err();
    assert!(e.to_string().contains("HttpTimeout"), "{e}");
}

fn redirects_followed_by_the_client() {
    let engine = MockEngine::new(|request| async move {
        Ok(match request.url.encoded_path.as_str() {
            "/a" => {
                kompoz_http::engine::respond("", HttpStatusCode::Found, headers_of([(HttpHeaders::Location, "/b?x=1")]))
            }
            "/loop" => {
                kompoz_http::engine::respond("", HttpStatusCode::Found, headers_of([(HttpHeaders::Location, "/loop")]))
            }
            "/down" => kompoz_http::engine::respond(
                "",
                HttpStatusCode::MovedPermanently,
                headers_of([(HttpHeaders::Location, "http://plain.org/")]),
            ),
            _ => respond_ok("landed"),
        })
    });
    let client = HttpClient::with_engine(engine.clone(), |c| c.allow_insecure_http = true);
    let r = block_on(async { client.get("https://d.org/a").bearer_auth("t").await }).unwrap();
    assert_eq!(r.request.url.to_string(), "https://d.org/b?x=1");
    assert_eq!(block_on(r.body_as_text()).unwrap(), "landed");
    // (a POST's redirect not followed while check_http_method; a downgrade not; a loop given up on)
    let r = block_on(async { client.post("https://d.org/a").await }).unwrap();
    assert_eq!(r.status, HttpStatusCode::Found);
    let r = block_on(async { client.get("https://d.org/down").await }).unwrap();
    assert_eq!(r.status, HttpStatusCode::MovedPermanently);
    let e = block_on(async { client.get("https://d.org/loop").await }).unwrap_err();
    assert!(matches!(e, HttpException::TooManyRedirects), "{e:?}");
    // (follow_redirects off: the 302 itself)
    let off = HttpClient::with_engine(engine, |c| c.follow_redirects = false);
    let r = block_on(async { off.get("https://d.org/a").await }).unwrap();
    assert_eq!(r.status, HttpStatusCode::Found);
}

fn downloads_streamed_and_told() {
    let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let body = big.clone();
    let engine = MockEngine::new(move |_| {
        let body = body.clone();
        async move {
            let length = body.len().to_string();
            Ok(kompoz_http::engine::respond(
                body,
                HttpStatusCode::OK,
                headers_of([(HttpHeaders::ContentLength, &length)]),
            ))
        }
    });
    let client = HttpClient::with_engine(engine, |_| {});
    let told = Arc::new(Mutex::new(Vec::<(u64, Option<u64>)>::new()));
    let t = told.clone();
    let read = block_on(async {
        client
            .prepare_get("https://dl.org/file")
            .on_download(move |n, total| t.lock().unwrap().push((n, total)))
            .execute(|response| async move {
                let mut channel = response.body_as_channel();
                let mut got = Vec::new();
                while let Some(part) = channel.read_available(64 * 1024).await? {
                    got.extend(part);
                }
                Ok(got)
            })
            .await
    })
    .unwrap();
    assert_eq!(read, big);
    let told = told.lock().unwrap();
    assert_eq!(told.last(), Some(&(200_000, Some(200_000))));
    assert!(told.len() >= 4, "told part by part: {told:?}");
    // (a streamed body read once; a saved one as often as asked)
    let r = block_on(async { client.get("https://dl.org/file").await }).unwrap();
    assert_eq!(block_on(r.body_as_bytes()).unwrap().len(), 200_000);
    assert_eq!(block_on(r.body_as_bytes()).unwrap().len(), 200_000);
}

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Logger for Lines {
    fn log(&self, message: &str) {
        self.0.lock().unwrap().push(message.to_string());
    }
}

fn logging_as_ktor_logs() {
    let lines = Lines::default();
    let l = lines.clone();
    let client = HttpClient::with_engine(echo("pong"), move |c| {
        let l = l.clone();
        c.install(Logging, move |g| {
            g.level = LogLevel::ALL;
            g.logger(l);
        });
    });
    block_on(async {
        client.post("https://l.org/ping").bearer_auth("secret").set_body("ping").await?.body_as_text().await
    })
    .unwrap();
    let lines = lines.0.lock().unwrap();
    assert_eq!(lines.len(), 2, "{lines:?}");
    let request = &lines[0];
    assert!(request.starts_with("REQUEST: https://l.org/ping\nMETHOD: POST\nCOMMON HEADERS\n"), "{request}");
    assert!(request.contains("-> Authorization: ***\n"), "{request}");
    assert!(!request.contains("secret"), "{request}");
    assert!(
        request.contains("CONTENT HEADERS\n-> Content-Length: 4\n-> Content-Type: text/plain; charset=UTF-8"),
        "{request}"
    );
    assert!(request.ends_with("BODY START\nping\nBODY END"), "{request}");
    let response = &lines[1];
    assert!(response.starts_with("RESPONSE: 200 OK\nMETHOD: POST\nFROM: https://l.org/ping\n"), "{response}");
    assert!(response.ends_with("BODY START\npong\nBODY END"), "{response}");
}

fn a_closed_client_refuses_calls() {
    let client = HttpClient::with_engine(echo(""), |_| {});
    client.close();
    let e = block_on(async { client.get("https://c.org/").await }).unwrap_err();
    assert!(matches!(e, HttpException::EngineClosed), "{e:?}");
}

// ---- the platform's engine --------------------------------------------------------------------------------------

/// A server of the test's on 127.0.0.1: each connection's request read, answered by `answer` (its method, path
/// and body).
fn serve(answer: impl Fn(&str, &str, Vec<u8>, &mut std::net::TcpStream) + Send + Sync + 'static) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let answer = Arc::new(answer);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let answer = answer.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    return;
                }
                let mut words = line.split_whitespace();
                let (method, path) = (words.next().unwrap_or("").to_string(), words.next().unwrap_or("").to_string());
                let mut length = 0usize;
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                        break;
                    }
                    if let Some((n, v)) = h.split_once(':')
                        && n.eq_ignore_ascii_case("content-length")
                    {
                        length = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                answer(&method, &path, body, &mut stream);
            });
        }
    });
    port
}

fn the_platform_engine_against_a_local_server() {
    if kompoz_platform_sys::http::platform_http_features().unavailable.is_some() {
        eprintln!("no HTTP client in the core on this machine: the platform engine's part skipped");
        return;
    }
    let big: Arc<Vec<u8>> = Arc::new((0..3_000_000u32).map(|i| (i % 253) as u8).collect());
    let served = big.clone();
    let gave_up = Arc::new(Mutex::new(false));
    let g = gave_up.clone();
    let port = serve(move |method, path, body, out| {
        let reply = |out: &mut std::net::TcpStream, status: &str, headers: &str, body: &[u8]| {
            let _ = write!(
                out,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n",
                body.len()
            );
            let _ = out.write_all(body);
        };
        match (method, path) {
            ("GET", "/hello") => {
                reply(out, "200 OK", "Content-Type: text/plain; charset=UTF-8\r\n", "merhaba".as_bytes())
            }
            ("POST", "/echo") => reply(out, "201 Created", "", &body),
            ("GET", "/big") => reply(out, "200 OK", "", &served),
            ("GET", "/moved") => reply(out, "302 Found", "Location: /hello\r\n", b""),
            ("GET", "/forever") => {
                let _ = write!(out, "HTTP/1.1 200 OK\r\nContent-Length: 1000000000\r\n\r\n");
                let part = vec![7u8; 64 * 1024];
                while out.write_all(&part).is_ok() {}
                *g.lock().unwrap() = true;
            }
            _ => reply(out, "404 Not Found", "", b""),
        }
    });
    let base = format!("http://127.0.0.1:{port}");
    let client = HttpClient::new(|c| {
        c.allow_insecure_http = true;
        c.install(HttpTimeout, |t| t.request_timeout_millis = Some(30_000));
    });
    let r = block_on(async { client.get(format!("{base}/hello")).await }).unwrap();
    assert_eq!(r.status, HttpStatusCode::OK);
    assert_eq!(r.version.to_string(), "HTTP/1.1");
    assert_eq!(block_on(r.body_as_text()).unwrap(), "merhaba");
    // (redirects the engine follows: the URL that answered)
    let r = block_on(async { client.get(format!("{base}/moved")).await }).unwrap();
    assert_eq!(r.request.url.to_string(), format!("{base}/hello"));
    // (a body posted, its upload told)
    let sent = Arc::new(Mutex::new(0u64));
    let s = sent.clone();
    let r = block_on(async {
        client
            .post(format!("{base}/echo"))
            .on_upload(move |n, _| *s.lock().unwrap() = n)
            .set_body(vec![9u8; 100_000])
            .await
    })
    .unwrap();
    assert_eq!(r.status, HttpStatusCode::Created);
    assert_eq!(block_on(r.body_as_bytes()).unwrap(), vec![9u8; 100_000]);
    assert_eq!(*sent.lock().unwrap(), 100_000);
    // (a large body streamed through the bounded channel, read slowly)
    let got = block_on(async {
        client
            .prepare_get(format!("{base}/big"))
            .execute(|r| async move {
                let mut c = r.body_as_channel();
                let mut got = Vec::new();
                while let Some(part) = c.read_available(16 * 1024).await? {
                    got.extend(part);
                    if got.len() < 300_000 {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                }
                Ok(got)
            })
            .await
    })
    .unwrap();
    assert_eq!(got.len(), big.len());
    assert!(got == *big);
    // (a body given up on: the exchange stops, the server's writes fail)
    block_on(async {
        client
            .prepare_get(format!("{base}/forever"))
            .execute(|r| async move {
                let mut c = r.body_as_channel();
                c.read_available(1024).await?;
                Ok(())
            })
            .await
    })
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !*gave_up.lock().unwrap() {
        assert!(Instant::now() < deadline, "an exchange that went on after its body was given up");
        std::thread::sleep(Duration::from_millis(10));
    }
    // (HTTPS only unless asked: the engine is never given the request)
    let strict = HttpClient::new(|_| {});
    let e = block_on(async { strict.get(format!("{base}/hello")).await }).unwrap_err();
    assert!(matches!(e, HttpException::InsecureUrl(_)), "{e:?}");
    // (nothing listening: Ktor's IOException)
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = closed.local_addr().unwrap().port();
    drop(closed);
    let e = block_on(async { client.get(format!("http://127.0.0.1:{dead}/")).await }).unwrap_err();
    assert!(matches!(e, HttpException::Io(_) | HttpException::ConnectTimeout), "{e:?}");
}
