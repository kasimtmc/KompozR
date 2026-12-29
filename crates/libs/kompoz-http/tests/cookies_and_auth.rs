//! `HttpCookies` and `Auth` against `MockEngine` (no network): cookies taken from each answer and sent back on each
//! hop (a redirect's too), a request's own `Cookie` header kept, the storages (`ConstantCookiesStorage`, a
//! `default { }` block), `client.cookies(url)`; `Auth`'s 401 then refresh then retry, one refresh for many waiting
//! requests, no loop on a refresh's own 401, `sendWithoutRequest`, Basic's header, Digest's answer and its count,
//! no credentials over http, `clearToken`; with the feature `persistent-cookies`, the persistent storage across a
//! reopened DataStore. And the platform's engine against a server of the test's own on 127.0.0.1: the platforms'
//! own jars off (a `Set-Cookie` isn't sent back without the plugin), the plugin's cookies on each of the engine's
//! hops.

use kompoz_http::engine::respond;
use kompoz_http::plugins::auth::{AuthScheme, DigestAuthCredentials, parse_authorization_header};
use kompoz_http::plugins::cookies::{Cookie, CookiesStorage};
use kompoz_http::prelude::*;
use kompoz_http::{HttpRequestData, HttpResponseData};
use std::future::Future;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake};
use std::time::{Duration, Instant};

fn main() {
    kompoz_test_runner::run(&[
        ("cookies_taken_and_sent_back", cookies_taken_and_sent_back),
        ("cookies_on_each_redirect_hop", cookies_on_each_redirect_hop),
        ("constant_storage_and_defaults", constant_storage_and_defaults),
        #[cfg(feature = "persistent-cookies")]
        ("persistent_cookies_across_a_reopened_store", persistent_cookies_across_a_reopened_store),
        ("bearer_refresh_then_retry", bearer_refresh_then_retry),
        ("one_refresh_for_many_waiting_requests", one_refresh_for_many_waiting_requests),
        ("no_loop_on_a_refresh_requests_own_401", no_loop_on_a_refresh_requests_own_401),
        ("send_without_request_and_basic", send_without_request_and_basic),
        ("digest_answers_and_counts", digest_answers_and_counts),
        ("no_credentials_over_http", no_credentials_over_http),
        ("the_platforms_jars_are_off", the_platforms_jars_are_off),
    ]);
}

// ---- helpers ----------------------------------------------------------------------------------------------------

struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// `future` run to its end on this thread, outside any coroutine.
fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut all = join_all(vec![Box::pin(future) as Pin<Box<dyn Future<Output = T>>>]);
    all.pop().unwrap()
}

/// `futures` run together on this thread, each polled as any is woken: their values in order.
fn join_all<T>(futures: Vec<Pin<Box<dyn Future<Output = T> + '_>>>) -> Vec<T> {
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut futures: Vec<Option<Pin<Box<dyn Future<Output = T> + '_>>>> = futures.into_iter().map(Some).collect();
    let mut out: Vec<Option<T>> = futures.iter().map(|_| None).collect();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        for (i, f) in futures.iter_mut().enumerate() {
            if let Some(fut) = f
                && let Poll::Ready(v) = fut.as_mut().poll(&mut cx)
            {
                out[i] = Some(v);
                *f = None;
            }
        }
        if futures.iter().all(Option::is_none) {
            return out.into_iter().map(Option::unwrap).collect();
        }
        assert!(Instant::now() < deadline, "futures that never end");
        std::thread::park_timeout(Duration::from_millis(5));
    }
}

/// Pending once, its waker woken at once (another future's turn).
async fn yield_now() {
    let mut yielded = false;
    std::future::poll_fn(move |cx| {
        if yielded {
            Poll::Ready(())
        } else {
            yielded = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await
}

fn header(request: &HttpRequestData, name: &str) -> Option<String> {
    request.header(name)
}

fn ok_with(headers: &[(&str, &str)]) -> HttpResponseData {
    respond("ok", HttpStatusCode::OK, headers_of(headers.iter().copied()))
}

fn unauthorized(challenge: &str) -> HttpResponseData {
    respond("", HttpStatusCode::Unauthorized, headers_of([(HttpHeaders::WWWAuthenticate, challenge)]))
}

// ---- cookies ----------------------------------------------------------------------------------------------------

fn cookies_taken_and_sent_back() {
    let engine = MockEngine::config(|c| {
        c.reuse_handlers = true;
        c.add_handler(|r| async move {
            Ok(match r.url.encoded_path.as_str() {
                "/login" => ok_with(&[
                    (HttpHeaders::SetCookie, "sid=abc; Path=/; Secure; HttpOnly"),
                    (HttpHeaders::SetCookie, "theme=dark; Max-Age=3600"),
                    (HttpHeaders::SetCookie, "gone=1; Max-Age=0"),
                    (HttpHeaders::SetCookie, "wide=1; Domain=example.com; Path=/"),
                    (HttpHeaders::SetCookie, "evil=1; Domain=com"),
                ]),
                _ => respond_ok("ok"),
            })
        });
    });
    let client = HttpClient::with_engine(engine.clone(), |c| c.install(HttpCookies, |_| {}));
    block_on(async {
        client.get("https://www.example.com/login").await.unwrap();
        client.get("https://www.example.com/page").header(HttpHeaders::Cookie, "own=1").await.unwrap();
        client.get("https://api.example.com/").await.unwrap();
    });
    let history = engine.request_history();
    assert_eq!(header(&history[0], HttpHeaders::Cookie), None);
    assert_eq!(header(&history[1], HttpHeaders::Cookie).as_deref(), Some("own=1; sid=abc; theme=dark; wide=1"));
    assert_eq!(header(&history[2], HttpHeaders::Cookie).as_deref(), Some("wide=1"));
    let names = |cookies: Vec<Cookie>| cookies.into_iter().map(|c| c.name).collect::<Vec<_>>();
    assert_eq!(names(block_on(client.cookies("https://www.example.com/x"))), ["sid", "theme", "wide"]);
    assert_eq!(names(block_on(client.cookies("http://www.example.com/x"))), ["theme", "wide"]);
    let sid = block_on(client.cookies("https://www.example.com/")).into_iter().next().unwrap();
    assert!(sid.secure && sid.http_only);
    assert_eq!(sid.domain.as_deref(), Some("www.example.com"));
    // (no plugin: no cookies)
    let plain = HttpClient::with_engine(MockEngine::new(|_| async { Ok(respond_ok("")) }), |_| {});
    assert!(block_on(plain.cookies("https://www.example.com/")).is_empty());
}

fn cookies_on_each_redirect_hop() {
    let engine = MockEngine::config(|c| {
        c.reuse_handlers = true;
        c.add_handler(|r| async move {
            Ok(match (r.url.host.as_str(), r.url.encoded_path.as_str()) {
                ("a.org", "/start") => respond(
                    "",
                    HttpStatusCode::Found,
                    headers_of([(HttpHeaders::Location, "/next"), (HttpHeaders::SetCookie, "hop=1")]),
                ),
                ("a.org", "/next") => {
                    respond("", HttpStatusCode::Found, headers_of([(HttpHeaders::Location, "https://b.org/end")]))
                }
                _ => respond_ok("end"),
            })
        });
    });
    let client = HttpClient::with_engine(engine.clone(), |c| c.install(HttpCookies, |_| {}));
    let r = block_on(async { client.get("https://a.org/start").header(HttpHeaders::Cookie, "mine=1").await }).unwrap();
    assert_eq!(r.request.url.to_string(), "https://b.org/end");
    let h = engine.request_history();
    assert_eq!(h.len(), 3);
    assert_eq!(header(&h[0], HttpHeaders::Cookie).as_deref(), Some("mine=1"));
    // (the first hop's cookie on the second; the request's own to its origin only)
    assert_eq!(header(&h[1], HttpHeaders::Cookie).as_deref(), Some("mine=1; hop=1"));
    assert_eq!(header(&h[2], HttpHeaders::Cookie), None);
}

fn constant_storage_and_defaults() {
    let engine = MockEngine::config(|c| {
        c.reuse_handlers = true;
        c.add_handler(|_| async { Ok(ok_with(&[(HttpHeaders::SetCookie, "ignored=1")])) });
    });
    let fixed = HttpClient::with_engine(engine.clone(), |c| {
        c.install(HttpCookies, |k| {
            k.storage = Box::new(ConstantCookiesStorage::new([
                Cookie { domain: Some("example.com".into()), ..Cookie::new("lang", "tr") },
                Cookie { path: Some("/admin".into()), secure: true, ..Cookie::new("local", "a b") },
            ]));
        })
    });
    block_on(async {
        fixed.get("https://sub.example.com/").await.unwrap();
        fixed.get("https://localhost/admin/x").await.unwrap();
        fixed.get("https://sub.example.com/").await.unwrap();
    });
    let h = engine.request_history();
    assert_eq!(header(&h[0], HttpHeaders::Cookie).as_deref(), Some("lang=tr"));
    assert_eq!(header(&h[1], HttpHeaders::Cookie).as_deref(), Some("local=a%20b"));
    assert_eq!(header(&h[2], HttpHeaders::Cookie).as_deref(), Some("lang=tr"));
    // (a default block: run once, before the first request)
    let runs = Arc::new(AtomicUsize::new(0));
    let r = runs.clone();
    let engine = MockEngine::config(|c| {
        c.reuse_handlers = true;
        c.add_handler(|_| async { Ok(respond_ok("")) });
    });
    let client = HttpClient::with_engine(engine.clone(), move |c| {
        c.install(HttpCookies, move |k| {
            let r = r.clone();
            k.default(move |storage: Arc<dyn CookiesStorage>| {
                r.fetch_add(1, Ordering::SeqCst);
                async move {
                    let url = Url::parse("https://e.org/").unwrap();
                    storage.add_cookie(&url, Cookie::new("first", "1")).await;
                }
            });
        })
    });
    block_on(async {
        client.get("https://e.org/a").await.unwrap();
        client.get("https://e.org/b").await.unwrap();
    });
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    assert_eq!(header(&engine.request_history()[1], HttpHeaders::Cookie).as_deref(), Some("first=1"));
}

#[cfg(feature = "persistent-cookies")]
fn persistent_cookies_across_a_reopened_store() {
    use kompoz_datastore::PreferenceDataStoreFactory;
    use kompoz_http::plugins::cookies::PersistentCookiesStorage;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-http-cookies");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cookies.preferences_pb");
    let now = Arc::new(Mutex::new(1_000_000i64));
    let open = |now: Arc<Mutex<i64>>| {
        let f = file.clone();
        let store = PreferenceDataStoreFactory::create(None, Vec::new(), move || f.clone());
        PersistentCookiesStorage::with_store_and_clock(store, Arc::new(move || *now.lock().unwrap()))
    };
    let url = Url::parse("https://e.org/").unwrap();
    {
        let storage = open(now.clone());
        block_on(async {
            for header in ["keep=1; Max-Age=3600", "session=1", "soon=1; Max-Age=10", "gone=1; Max-Age=5"] {
                let c = kompoz_http::plugins::cookies::parse_server_set_cookie_header(header).unwrap();
                storage.add_cookie(&url, c).await;
            }
            // (one replaced by an expired one: removed from the store too)
            let c = kompoz_http::plugins::cookies::parse_server_set_cookie_header("gone=; Max-Age=0").unwrap();
            storage.add_cookie(&url, c).await;
        });
        let names: Vec<String> = block_on(storage.get(&url)).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["keep", "session", "soon"]);
    }
    // (reopened 20 s later: the session cookie gone, the expired one dropped as it loads)
    *now.lock().unwrap() += 20_000;
    let storage = open(now.clone());
    let names: Vec<String> = block_on(storage.get(&url)).into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["keep"]);
    // (through a client)
    let engine = MockEngine::new(|_| async { Ok(respond_ok("")) });
    let client =
        HttpClient::with_engine(engine.clone(), move |c| c.install(HttpCookies, |k| k.storage = Box::new(storage)));
    block_on(async { client.get("https://e.org/").await }).unwrap();
    assert_eq!(header(&engine.request_history()[0], HttpHeaders::Cookie).as_deref(), Some("keep=1"));
}

// ---- auth -------------------------------------------------------------------------------------------------------

/// A server of bearer tokens: `valid` its one good access token; `/token` refreshes (counted), answering 401 to a
/// stale refresh token.
fn bearer_server(valid: Arc<Mutex<String>>, refreshes: Arc<AtomicUsize>) -> MockEngine {
    MockEngine::config(move |c| {
        c.reuse_handlers = true;
        c.add_handler(move |r| {
            let valid = valid.clone();
            let refreshes = refreshes.clone();
            async move {
                let auth = header(&r, HttpHeaders::Authorization);
                if r.url.encoded_path == "/token" {
                    refreshes.fetch_add(1, Ordering::SeqCst);
                    let body = r.body_text().await?;
                    if body.contains("refresh_token=bad") {
                        return Ok(unauthorized("Bearer realm=\"auth\""));
                    }
                    let fresh = format!("access{}", refreshes.load(Ordering::SeqCst));
                    *valid.lock().unwrap() = fresh.clone();
                    return Ok(respond_ok(fresh.as_str()));
                }
                if auth.as_deref() == Some(&format!("Bearer {}", valid.lock().unwrap())) {
                    Ok(respond_ok("data"))
                } else {
                    Ok(unauthorized("Bearer realm=\"api\", error=\"invalid_token\""))
                }
            }
        });
    })
}

fn bearer_client(engine: MockEngine, loads: Arc<AtomicUsize>, refresh_token: &'static str) -> HttpClient {
    HttpClient::with_engine(engine, move |c| {
        c.install(Auth, move |a| {
            a.bearer(move |b| {
                let loads = loads.clone();
                b.load_tokens(move || {
                    loads.fetch_add(1, Ordering::SeqCst);
                    async move { Some(BearerTokens::new("stale", Some(refresh_token.into()))) }
                });
                b.refresh_tokens(|params: RefreshTokensParams| async move {
                    // (other requests' turn while the refresh is out)
                    for _ in 0..5 {
                        yield_now().await;
                    }
                    let old = params.old_tokens.clone()?;
                    let mut form = params.client.submit_form(
                        "https://auth.example.org/token",
                        parameters(|p| {
                            p.append("grant_type", "refresh_token");
                            p.append("refresh_token", old.refresh_token.as_deref().unwrap_or(""));
                        }),
                        false,
                    );
                    form.mark_as_refresh_token_request();
                    let r = form.await.ok()?;
                    if !r.status.is_success() {
                        return None;
                    }
                    Some(BearerTokens::new(r.body_as_text().await.ok()?, old.refresh_token))
                });
            });
        })
    })
}

fn bearer_refresh_then_retry() {
    let valid = Arc::new(Mutex::new("good".to_string()));
    let refreshes = Arc::new(AtomicUsize::new(0));
    let loads = Arc::new(AtomicUsize::new(0));
    let engine = bearer_server(valid.clone(), refreshes.clone());
    let client = bearer_client(engine.clone(), loads.clone(), "r1");
    let r = block_on(async { client.get("https://api.example.org/me").await }).unwrap();
    assert_eq!(r.status, HttpStatusCode::OK);
    assert_eq!(block_on(r.body_as_text()).unwrap(), "data");
    let h = engine.request_history();
    let auths: Vec<Option<String>> = h.iter().map(|r| header(r, HttpHeaders::Authorization)).collect();
    // (sent up front, a 401, the refresh with the old token, the retry with the new)
    assert_eq!(auths[0].as_deref(), Some("Bearer stale"));
    assert_eq!(h[1].url.encoded_path, "/token");
    assert_eq!(auths[2].as_deref(), Some("Bearer access1"));
    assert_eq!(h.len(), 3);
    // (the tokens cached: the next request sends the new one, nothing loaded again)
    block_on(async { client.get("https://api.example.org/me").await }).unwrap();
    assert_eq!(header(&engine.request_history()[3], HttpHeaders::Authorization).as_deref(), Some("Bearer access1"));
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    // (clear_token after logging out: loaded again)
    client.auth_provider::<BearerAuthProvider>().unwrap().clear_token();
    block_on(async { client.get("https://api.example.org/me").await }).unwrap();
    assert_eq!(loads.load(Ordering::SeqCst), 2);
    assert_eq!(refreshes.load(Ordering::SeqCst), 2);
}

fn one_refresh_for_many_waiting_requests() {
    let valid = Arc::new(Mutex::new("good".to_string()));
    let refreshes = Arc::new(AtomicUsize::new(0));
    let loads = Arc::new(AtomicUsize::new(0));
    let engine = bearer_server(valid, refreshes.clone());
    let client = bearer_client(engine.clone(), loads.clone(), "r1");
    let calls: Vec<Pin<Box<dyn Future<Output = HttpStatusCode>>>> = (0..6)
        .map(|i| {
            let client = client.clone();
            Box::pin(async move { client.get(format!("https://api.example.org/item/{i}")).await.unwrap().status })
                as Pin<Box<dyn Future<Output = HttpStatusCode>>>
        })
        .collect();
    let statuses = join_all(calls);
    assert!(statuses.iter().all(|s| *s == HttpStatusCode::OK), "{statuses:?}");
    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    let retried = engine
        .request_history()
        .iter()
        .filter(|r| header(r, HttpHeaders::Authorization).as_deref() == Some("Bearer access1"))
        .count();
    assert_eq!(retried, 6);
}

fn no_loop_on_a_refresh_requests_own_401() {
    let valid = Arc::new(Mutex::new("good".to_string()));
    let refreshes = Arc::new(AtomicUsize::new(0));
    let engine = bearer_server(valid, refreshes.clone());
    let client = bearer_client(engine.clone(), Arc::new(AtomicUsize::new(0)), "bad");
    let r = block_on(async { client.get("https://api.example.org/me").await }).unwrap();
    // (the refresh's own 401 given back to it, the refresh failed: the first 401 is the answer)
    assert_eq!(r.status, HttpStatusCode::Unauthorized);
    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(engine.request_history().len(), 2);
}

fn send_without_request_and_basic() {
    let engine = MockEngine::config(|c| {
        c.reuse_handlers = true;
        c.add_handler(|r| async move {
            Ok(match header(&r, HttpHeaders::Authorization) {
                Some(a) if a == "Basic YWRhOnPDtnoxIQ==" => respond_ok("in"),
                _ => unauthorized("Basic realm=\"Admin\", charset=\"UTF-8\""),
            })
        });
    });
    let asked = Arc::new(AtomicUsize::new(0));
    let a = asked.clone();
    let client = HttpClient::with_engine(engine.clone(), move |c| {
        c.install(Auth, move |auth| {
            auth.basic(move |b| {
                let a = a.clone();
                b.credentials(move || {
                    a.fetch_add(1, Ordering::SeqCst);
                    async { Some(BasicAuthCredentials::new("ada", "söz1!")) }
                });
                b.realm = Some("Admin".into());
                b.send_without_request(|r| r.url.encoded_path.starts_with("/eager"));
            });
        })
    });
    // (not up front: the challenge, then the credentials)
    let r = block_on(async { client.get("https://e.org/lazy").await }).unwrap();
    assert_eq!(block_on(r.body_as_text()).unwrap(), "in");
    let h = engine.request_history();
    assert_eq!((header(&h[0], HttpHeaders::Authorization), h.len()), (None, 2));
    // (up front: one request)
    block_on(async { client.get("https://e.org/eager").await }).unwrap();
    assert_eq!(engine.request_history().len(), 3);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    // (a challenge of another realm: not answered)
    let other = MockEngine::new(|_| async { Ok(unauthorized("Basic realm=\"Other\"")) });
    let client2 = HttpClient::with_engine(other.clone(), |c| {
        c.install(Auth, |a| {
            a.basic(|b| {
                b.credentials(|| async { Some(BasicAuthCredentials::new("u", "p")) });
                b.realm = Some("Admin".into());
            });
        })
    });
    let r = block_on(async { client2.get("https://e.org/").await }).unwrap();
    assert_eq!((r.status, other.request_history().len()), (HttpStatusCode::Unauthorized, 1));
}

fn digest_answers_and_counts() {
    let challenge = r#"Digest realm="api@e.org", qop="auth", algorithm=SHA-256, nonce="n0nce", opaque="op""#;
    let engine = MockEngine::config(|c| {
        c.reuse_handlers = true;
        c.add_handler(move |r| async move {
            Ok(match header(&r, HttpHeaders::Authorization) {
                Some(a) if a.starts_with("Digest ") => respond_ok(a.as_str()),
                _ => unauthorized(challenge),
            })
        });
    });
    let client = HttpClient::with_engine(engine.clone(), |c| {
        c.install(Auth, |a| {
            a.digest(|d| {
                d.credentials(|| async { Some(DigestAuthCredentials::new("Mufasa", "Circle of Life")) });
                d.send_without_request(|_| true);
            });
        })
    });
    let answer =
        block_on(async { client.get("https://e.org/dir/index.html?x=1").await.unwrap().body_as_text().await }).unwrap();
    let auth = parse_authorization_header(&answer).unwrap();
    assert!(auth.is_scheme(AuthScheme::Digest));
    let p = |n: &str| auth.parameter(n).unwrap().to_string();
    assert_eq!(
        (p("username"), p("realm"), p("uri"), p("nonce"), p("opaque")),
        ("Mufasa".into(), "api@e.org".into(), "/dir/index.html?x=1".into(), "n0nce".into(), "op".into())
    );
    assert_eq!((p("algorithm"), p("qop"), p("nc")), ("SHA-256".into(), "auth".into(), "00000001".into()));
    // (the response as RFC 7616 computes it, with the client nonce the request chose)
    let h =
        |s: String| kompoz_crypto::sha256::sha256(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let ha1 = h("Mufasa:api@e.org:Circle of Life".into());
    let ha2 = h("GET:/dir/index.html?x=1".into());
    assert_eq!(p("response"), h(format!("{ha1}:n0nce:00000001:{}:auth:{ha2}", p("cnonce"))));
    assert_eq!(p("cnonce").len(), 32);
    // (the next request up front on the same nonce: its count goes on, no challenge first)
    let before = engine.request_history().len();
    let answer = block_on(async { client.get("https://e.org/").await.unwrap().body_as_text().await }).unwrap();
    assert_eq!(engine.request_history().len(), before + 1);
    assert_eq!(parse_authorization_header(&answer).unwrap().parameter("nc"), Some("00000002"));
}

fn no_credentials_over_http() {
    let engine = MockEngine::config(|c| {
        c.reuse_handlers = true;
        c.add_handler(|_| async { Ok(unauthorized("Bearer")) });
    });
    let client = |allow: bool| {
        HttpClient::with_engine(engine.clone(), move |c| {
            c.allow_insecure_http = true;
            c.install(Auth, move |a| {
                a.bearer(move |b| {
                    b.load_tokens(|| async { Some(BearerTokens::new("t", None)) });
                    b.allow_insecure = allow;
                });
                a.basic(|b| {
                    b.credentials(|| async { Some(BasicAuthCredentials::new("u", "p")) });
                });
            });
        })
    };
    let r = block_on(async { client(false).get("http://lan.local/").await }).unwrap();
    assert_eq!(r.status, HttpStatusCode::Unauthorized);
    let h = engine.request_history();
    assert_eq!((h.len(), header(&h[0], HttpHeaders::Authorization)), (1, None));
    // (a provider that allows it)
    block_on(async { client(true).get("http://lan.local/").await }).unwrap();
    assert_eq!(header(&engine.request_history()[1], HttpHeaders::Authorization).as_deref(), Some("Bearer t"));
}

// ---- the platform's engine --------------------------------------------------------------------------------------

/// A server of the test's own on 127.0.0.1: each request's path and `Cookie` header recorded, answered by `answer`.
fn serve(seen: Arc<Mutex<Vec<(String, Option<String>)>>>, answer: fn(&str) -> String) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let seen = seen.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    return;
                }
                let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
                let mut cookie = None;
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                        break;
                    }
                    if let Some((n, v)) = h.split_once(':')
                        && n.eq_ignore_ascii_case("cookie")
                    {
                        cookie = Some(v.trim().to_string());
                    }
                }
                seen.lock().unwrap().push((path.clone(), cookie));
                let _ = stream.write_all(answer(&path).as_bytes());
            });
        }
    });
    port
}

fn the_platforms_jars_are_off() {
    if kompoz_platform_sys::http::platform_http_features().unavailable.is_some() {
        eprintln!("no HTTP client in the core on this machine: the platform engine's part skipped");
        return;
    }
    let seen = Arc::new(Mutex::new(Vec::new()));
    let port = serve(seen.clone(), |path| {
        match path {
        "/set" => "HTTP/1.1 302 Found\r\nSet-Cookie: a=1; Path=/\r\nLocation: /check\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            .to_string(),
        _ => "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string(),
    }
    });
    let base = format!("http://127.0.0.1:{port}");
    // (no plugin: the engine follows the redirect, and no jar of its own sends the cookie back)
    let plain = HttpClient::new(|c| c.allow_insecure_http = true);
    let r = block_on(async { plain.get(format!("{base}/set")).await }).unwrap();
    assert_eq!(r.status, HttpStatusCode::OK);
    block_on(async { plain.get(format!("{base}/again")).await }).unwrap();
    let got: Vec<(String, Option<String>)> = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(got, [("/set".into(), None), ("/check".into(), None), ("/again".into(), None)]);
    // (the plugin: the cookie of the redirect's hop sent on the next hop and after)
    let client = HttpClient::new(|c| {
        c.allow_insecure_http = true;
        c.install(HttpCookies, |_| {});
    });
    let r = block_on(async { client.get(format!("{base}/set")).await }).unwrap();
    assert_eq!(r.request.url.to_string(), format!("{base}/check"));
    block_on(async { client.get(format!("{base}/again")).await }).unwrap();
    let got: Vec<(String, Option<String>)> = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(
        got,
        [("/set".into(), None), ("/check".into(), Some("a=1".into())), ("/again".into(), Some("a=1".into()))]
    );
}
