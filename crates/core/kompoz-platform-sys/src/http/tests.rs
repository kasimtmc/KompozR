use super::head::{HeaderLines, make_head, split_set_cookie, status_line};
use super::redirect::{Hop, headers_after, next};
use super::url::{Url, check, remove_dot_segments};
use super::*;

#[test]
fn urls_are_split_and_joined_as_rfc_3986_says() {
    let u = Url::parse("HTTPS://User:pw@Example.COM:8443/a/b/c?x=1#top").unwrap();
    assert_eq!(
        (u.scheme.as_str(), u.userinfo.as_deref(), u.host.as_str(), u.port),
        ("https", Some("User:pw"), "example.com", Some(8443))
    );
    assert_eq!((u.path.as_str(), u.query.as_deref(), u.fragment.as_deref()), ("/a/b/c", Some("x=1"), Some("top")));
    assert_eq!(u.request_target(), "/a/b/c?x=1");
    let v6 = Url::parse("http://[::1]:8080").unwrap();
    assert_eq!((v6.host.as_str(), v6.port, v6.request_target()), ("[::1]", Some(8080), "/".to_string()));
    assert_eq!(Url::parse("http://h:/p").unwrap().port, None);
    for bad in ["example.com/a", "http:/x", "http://", "http://h:99999/", "http://h:8a/", "1http://h/"] {
        assert!(Url::parse(bad).is_none(), "{bad}");
    }
    // RFC 3986 §5.4.1's normal examples and some of §5.4.2's.
    let base = Url::parse("http://a/b/c/d;p?q").unwrap();
    for (reference, expected) in [
        ("g:h", None),
        ("g", Some("http://a/b/c/g")),
        ("./g", Some("http://a/b/c/g")),
        ("g/", Some("http://a/b/c/g/")),
        ("/g", Some("http://a/g")),
        ("//g", Some("http://g")),
        ("?y", Some("http://a/b/c/d;p?y")),
        ("g?y", Some("http://a/b/c/g?y")),
        ("#s", Some("http://a/b/c/d;p?q#s")),
        ("g#s", Some("http://a/b/c/g#s")),
        (";x", Some("http://a/b/c/;x")),
        ("", Some("http://a/b/c/d;p?q")),
        (".", Some("http://a/b/c/")),
        ("./", Some("http://a/b/c/")),
        ("..", Some("http://a/b/")),
        ("../", Some("http://a/b/")),
        ("../g", Some("http://a/b/g")),
        ("../..", Some("http://a/")),
        ("../../g", Some("http://a/g")),
        ("../../../g", Some("http://a/g")),
        ("/./g", Some("http://a/g")),
        ("/../g", Some("http://a/g")),
        ("g.", Some("http://a/b/c/g.")),
        ("..g", Some("http://a/b/c/..g")),
        ("./../g", Some("http://a/b/g")),
        ("g/./h", Some("http://a/b/c/g/h")),
        ("g/../h", Some("http://a/b/c/h")),
        ("https://other.example/x/../y", Some("https://other.example/y")),
    ] {
        assert_eq!(base.join(reference).map(|u| u.to_string()).as_deref(), expected, "{reference}");
    }
    assert_eq!(remove_dot_segments("/a/b/c/./../../g"), "/a/g");
    assert_eq!(remove_dot_segments("mid/content=5/../6"), "mid/6");
    assert!(Url::parse("https://a/x").unwrap().same_origin(&Url::parse("https://A:443/y").unwrap()));
    assert!(!Url::parse("https://a/x").unwrap().same_origin(&Url::parse("http://a/x").unwrap()));
    assert!(!Url::parse("https://a/").unwrap().same_origin(&Url::parse("https://a:444/").unwrap()));
}

#[test]
fn only_https_unless_asked_and_only_http_schemes() {
    assert!(check("https://example.com/", true).is_ok());
    assert_eq!(check("http://127.0.0.1/", true), Err(HttpError::Insecure("http://127.0.0.1/".into())));
    assert!(check("HTTP://127.0.0.1/", false).is_ok());
    assert!(matches!(check("ftp://example.com/", false), Err(HttpError::Other(_))));
    assert!(matches!(check("file:///etc/passwd", false), Err(HttpError::Other(_))));
    assert!(matches!(check("nothing", false), Err(HttpError::Other(_))));
    // Refused before anything is sent: no server, no client asked.
    struct Never;
    impl HttpExchange for Never {
        fn on_head(&mut self, _: &HttpHead) -> bool {
            panic!("no head")
        }
        fn on_data(&mut self, _: &[u8]) -> bool {
            panic!("no body")
        }
        fn cancelled(&self) -> bool {
            false
        }
    }
    assert_eq!(
        http_execute(HttpRequest::get("http://127.0.0.1:9/"), &mut Never),
        Err(HttpError::Insecure("http://127.0.0.1:9/".into()))
    );
    let mut bad = HttpRequest::get("https://127.0.0.1:9/");
    bad.method = HttpMethod::Other("GET THIS".into());
    assert_eq!(http_execute(bad, &mut Never), Err(HttpError::UnsupportedMethod("GET THIS".into())));
}

#[test]
fn methods_by_name() {
    for m in [
        HttpMethod::Get,
        HttpMethod::Head,
        HttpMethod::Post,
        HttpMethod::Put,
        HttpMethod::Patch,
        HttpMethod::Delete,
        HttpMethod::Options,
    ] {
        assert_eq!(HttpMethod::parse(&m.as_str().to_ascii_lowercase()), m);
        assert!(m.is_valid());
    }
    assert_eq!(HttpMethod::parse("PROPFIND"), HttpMethod::Other("PROPFIND".into()));
    assert!(!HttpMethod::Other(String::new()).is_valid());
    assert!(!HttpMethod::Other("A B".into()).is_valid());
}

#[test]
fn heads_are_read_from_their_lines() {
    assert_eq!(status_line("HTTP/1.1 404 Not Found\r\n"), Some((HttpVersion::Http11, 404, "Not Found".into())));
    assert_eq!(status_line("HTTP/2 200 \r\n"), Some((HttpVersion::Http2, 200, String::new())));
    assert_eq!(status_line("HTTP/1.0 302"), Some((HttpVersion::Http10, 302, String::new())));
    assert_eq!(status_line("HTTP/3 204"), Some((HttpVersion::Http3, 204, String::new())));
    assert_eq!(status_line("Content-Type: text/plain"), None);
    assert_eq!(status_line("HTTP/1.1 abc"), None);
    let mut lines = HeaderLines::default();
    for line in
        ["Set-Cookie: a=1\r\n", "X-Long: one\r\n", "\t two\r\n", "set-cookie: b=2", "bad line", ": none", "\r\n"]
    {
        lines.push(line);
    }
    assert_eq!(
        lines.headers,
        vec![
            ("Set-Cookie".to_string(), "a=1".to_string()),
            ("X-Long".to_string(), "one two".to_string()),
            ("set-cookie".to_string(), "b=2".to_string()),
        ]
    );
    let head = make_head(HttpVersion::Http11, 200, "OK".into(), lines.headers.clone(), "https://a/".into(), false);
    assert_eq!(head.headers_named("SET-COOKIE").collect::<Vec<_>>(), ["a=1", "b=2"]);
    assert_eq!(head.header("x-long"), Some("one two"));
    let length = |headers: &[(&str, &str)], decoded: bool| {
        let headers = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        make_head(HttpVersion::Http11, 200, String::new(), headers, String::new(), decoded).content_length
    };
    assert_eq!(length(&[("Content-Length", "12")], false), Some(12));
    assert_eq!(length(&[("Content-Length", "12"), ("Transfer-Encoding", "chunked")], false), None);
    assert_eq!(length(&[("Content-Length", "12"), ("Content-Encoding", "gzip")], true), None);
    assert_eq!(length(&[("Content-Length", "12"), ("Content-Encoding", "gzip")], false), Some(12));
    assert_eq!(length(&[("Content-Length", "12"), ("Content-Encoding", "identity")], true), Some(12));
    assert_eq!(length(&[], false), None);
}

#[test]
fn redirects_follow_the_rules() {
    let get = HttpMethod::Get;
    let hop = |from: &str, method: &HttpMethod, status, location| next(from, method, status, location, true, 0, 20);
    // Not redirects: another status, no Location.
    assert_eq!(hop("https://a/x", &get, 200, Some("/y")), Ok(None));
    assert_eq!(hop("https://a/x", &get, 304, Some("/y")), Ok(None));
    assert_eq!(hop("https://a/x", &get, 302, None), Ok(None));
    // Resolved against the URL that answered; the fragment not sent.
    assert_eq!(
        hop("https://a/b/c", &get, 302, Some("d?e#f")),
        Ok(Some(Hop { url: "https://a/b/d?e".into(), method: get.clone(), drop_body: false, cross_origin: false }))
    );
    // To plain HTTP: refused with https_only, followed without.
    assert_eq!(hop("https://a/", &get, 301, Some("http://a/")), Err(HttpError::Insecure("http://a/".into())));
    assert!(next("https://a/", &get, 301, Some("http://a/"), false, 0, 20).unwrap().unwrap().cross_origin);
    assert!(matches!(hop("https://a/", &get, 301, Some("ftp://a/")), Err(HttpError::Other(_))));
    // The limit.
    assert_eq!(next("https://a/", &get, 302, Some("/b"), true, 20, 20), Err(HttpError::TooManyRedirects));
    assert!(next("https://a/", &get, 302, Some("/b"), true, 19, 20).unwrap().is_some());
    // Methods: 303 → GET (a HEAD stays), a POST's 301/302 → GET, 307/308 keep it.
    let post = HttpMethod::Post;
    let put = HttpMethod::Put;
    let method = |m: &HttpMethod, status| hop("https://a/", m, status, Some("/n")).unwrap().unwrap();
    assert_eq!((method(&put, 303).method, method(&put, 303).drop_body), (HttpMethod::Get, true));
    assert_eq!(
        (method(&HttpMethod::Head, 303).method, method(&HttpMethod::Head, 303).drop_body),
        (HttpMethod::Head, false)
    );
    assert_eq!((method(&post, 302).method, method(&post, 301).method), (HttpMethod::Get, HttpMethod::Get));
    assert_eq!((method(&put, 302).method, method(&put, 302).drop_body), (put.clone(), false));
    assert_eq!((method(&post, 307).method, method(&post, 308).drop_body), (post.clone(), false));
    // Headers sent on.
    let headers: Vec<(String, String)> = [
        ("Authorization", "Bearer t"),
        ("Cookie", "a=1"),
        ("Content-Type", "text/plain"),
        ("Content-Length", "4"),
        ("Accept", "*/*"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let names = |h: Vec<(String, String)>| h.into_iter().map(|(k, _)| k).collect::<Vec<_>>();
    let same = Hop { url: String::new(), method: get.clone(), drop_body: false, cross_origin: false };
    assert_eq!(names(headers_after(&headers, &same)).len(), 5);
    let dropped = Hop { drop_body: true, ..same.clone() };
    assert_eq!(names(headers_after(&headers, &dropped)), ["Authorization", "Cookie", "Accept"]);
    let elsewhere = Hop { cross_origin: true, ..same };
    assert_eq!(names(headers_after(&headers, &elsewhere)), ["Content-Type", "Content-Length", "Accept"]);
}

/// A client of the test's own (answers scripted per URL) driven through `redirect::follow`: hops told in order, the
/// body sent again or not, a stream refused a second time, the time shared.
#[test]
fn hand_following_drives_hops() {
    struct Answers(Vec<(&'static str, u16, Option<&'static str>)>);
    let answers = Answers(vec![
        ("https://a/start", 307, Some("/again")),
        ("https://a/again", 303, Some("https://b/other")),
        ("https://b/other", 200, None),
    ]);
    let sent: std::cell::RefCell<Vec<(String, String, usize, Vec<String>)>> = Default::default();
    let mut send = |hop: HttpRequest<'_>, exchange: &mut dyn HttpExchange| -> Result<(), HttpError> {
        let body = match hop.body {
            HttpRequestBody::None => 0,
            HttpRequestBody::Bytes(b) => b.len(),
            HttpRequestBody::Stream { read, .. } => {
                let mut buf = [0u8; 16];
                read(&mut buf).unwrap()
            }
        };
        assert!(!hop.follow_redirects);
        sent.borrow_mut().push((
            hop.method.to_string(),
            hop.url.to_string(),
            body,
            hop.headers.iter().map(|(k, _)| k.clone()).collect(),
        ));
        let (_, status, location) = answers.0.iter().find(|(u, ..)| *u == hop.url).copied().expect("a scripted URL");
        let headers = location.map(|l| vec![("Location".to_string(), l.to_string())]).unwrap_or_default();
        let head = make_head(HttpVersion::Http11, status, String::new(), headers, hop.url.to_string(), false);
        if exchange.on_head(&head) {
            exchange.on_data(b"done");
        }
        Ok(())
    };
    #[derive(Default)]
    struct Seen {
        heads: Vec<(u16, String)>,
        body: Vec<u8>,
    }
    impl HttpExchange for Seen {
        fn on_head(&mut self, head: &HttpHead) -> bool {
            self.heads.push((head.status, head.final_url.clone()));
            true
        }
        fn on_data(&mut self, bytes: &[u8]) -> bool {
            self.body.extend_from_slice(bytes);
            true
        }
        fn cancelled(&self) -> bool {
            false
        }
    }
    let headers = vec![("Authorization".to_string(), "x".to_string()), ("Content-Type".to_string(), "t".to_string())];
    let mut request = HttpRequest::new(HttpMethod::Post, "https://a/start");
    request.headers = &headers;
    request.body = HttpRequestBody::Bytes(b"body");
    let mut seen = Seen::default();
    redirect::follow(request, &mut seen, &mut send).unwrap();
    assert_eq!(seen.heads, [(200, "https://b/other".to_string())]);
    assert_eq!(seen.body, b"done");
    assert_eq!(
        *sent.borrow(),
        [
            ("POST".into(), "https://a/start".into(), 4, vec!["Authorization".into(), "Content-Type".into()]),
            ("POST".into(), "https://a/again".into(), 4, vec!["Authorization".into(), "Content-Type".into()]),
            ("GET".into(), "https://b/other".into(), 0, vec![]),
        ]
    );
    // Not following: the redirect is the answer.
    sent.borrow_mut().clear();
    let mut request = HttpRequest::get("https://a/start");
    request.follow_redirects = false;
    let mut seen = Seen::default();
    redirect::follow(request, &mut seen, &mut send).unwrap();
    assert_eq!(seen.heads, [(307, "https://a/start".to_string())]);
    // A stream can't be sent twice (a 307 keeps the body).
    let mut source = std::io::Cursor::new(b"streamed".to_vec());
    let mut read = |buf: &mut [u8]| std::io::Read::read(&mut source, buf);
    let mut request = HttpRequest::new(HttpMethod::Put, "https://a/start");
    request.body = HttpRequestBody::Stream { length: Some(8), read: &mut read };
    assert!(matches!(redirect::follow(request, &mut Seen::default(), &mut send), Err(HttpError::Body(_))));
    // The whole exchange's time is shared: none left before a hop, the request's timeout.
    let mut request = HttpRequest::get("https://a/start");
    request.request_timeout = Some(std::time::Duration::ZERO);
    assert_eq!(redirect::follow(request, &mut Seen::default(), &mut send), Err(HttpError::RequestTimeout));
}

#[test]
fn set_cookies_joined_by_commas_are_split_again() {
    let joined = "a=1; Path=/, b=2; Expires=Wed, 21 Oct 2026 07:28:00 GMT; HttpOnly,c=3, d=; Max-Age=0";
    assert_eq!(
        split_set_cookie(joined),
        ["a=1; Path=/", "b=2; Expires=Wed, 21 Oct 2026 07:28:00 GMT; HttpOnly", "c=3", "d=; Max-Age=0"]
    );
    assert_eq!(split_set_cookie("a=1"), ["a=1"]);
    // (an Expires date's comma, whatever its case; a comma not followed by a cookie stays)
    let expired = "x=1; expires=Thu, 01 Jan 1970 00:00:00 GMT";
    assert_eq!(split_set_cookie(expired), [expired]);
    assert_eq!(split_set_cookie("x=1; Comment=a, b"), ["x=1; Comment=a, b"]);
    assert!(split_set_cookie("").is_empty());
}
