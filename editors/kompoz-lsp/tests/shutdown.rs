//! The server's `shutdown` and `exit` with rust-analyzers that never answer and never exit by themselves: `shutdown`
//! answered at once, every request after it refused (`InvalidRequest`, -32600) and no rust-analyzer started after
//! it, the server gone soon after `exit` (and after the editor's stream ends) with none of its children left — the
//! proxied rust-analyzer, the shadow's, and a `cargo metadata` the shadow's worker is busy waiting for.
//!
//! This test's own executable (no libtest harness: `harness = false`) is the stand-in: run with `KOMPOZ_FAKE_PORT`
//! set, it connects to the test's socket, says its pid, and reads its input forever without answering (a
//! rust-analyzer), or (`cargo metadata --no-deps`, with `KOMPOZ_FAKE_CARGO` set: the shadow's) hangs; any other
//! cargo command runs the real cargo. The socket tells the test when a stand-in is gone: the system closes it when
//! the process ends (on Linux its pid is checked too).

use kompoz_lsp::json::Json;
use std::io::{BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

fn main() {
    if let Ok(port) = std::env::var("KOMPOZ_FAKE_PORT") {
        fake(&port);
    }
    let tests: [(&str, fn()); 4] = [
        ("shutdown_and_exit_with_a_silent_rust_analyzer", shutdown_and_exit_with_a_silent_rust_analyzer),
        ("shutdown_and_exit_with_a_busy_shadow", shutdown_and_exit_with_a_busy_shadow),
        ("nothing_is_served_or_started_after_shutdown", nothing_is_served_or_started_after_shutdown),
        ("the_editors_stream_ending_stops_the_children", the_editors_stream_ending_stops_the_children),
    ];
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--list") {
        for (name, _) in tests {
            println!("{name}: test");
        }
        return;
    }
    let filters: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    let (mut passed, mut failed) = (0, Vec::new());
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        println!("test {name} ...");
        match std::panic::catch_unwind(test) {
            Ok(()) => passed += 1,
            Err(_) => failed.push(name),
        }
    }
    println!(
        "test result: {}. {passed} passed; {} failed",
        if failed.is_empty() { "ok" } else { "FAILED" },
        failed.len()
    );
    if !failed.is_empty() {
        eprintln!("failed: {failed:?}");
        std::process::exit(101);
    }
}

// ---- The stand-ins ---------------------------------------------------------------------------------------------

/// A stand-in (see the module's doc): never returns.
fn fake(port: &str) -> ! {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cargo = args.first().is_some_and(|a| a == "metadata");
    if cargo && !(std::env::var_os("KOMPOZ_FAKE_CARGO").is_some() && args.iter().any(|a| a == "--no-deps")) {
        // (any other cargo command: the real one's)
        let real = std::env::var_os("KOMPOZ_REAL_CARGO").unwrap_or_else(|| "cargo".into());
        let status = Command::new(real).args(&args).env_remove("KOMPOZ_FAKE_PORT").status();
        std::process::exit(status.ok().and_then(|s| s.code()).unwrap_or(1));
    }
    let mut socket =
        TcpStream::connect(("127.0.0.1", port.parse::<u16>().expect("a port"))).expect("the test's socket");
    let _ = writeln!(socket, "{} {}", std::process::id(), if cargo { "cargo" } else { "rust-analyzer" });
    if !cargo {
        // (its messages read, none answered, `exit` too)
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
    }
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

/// A stand-in that connected: its pid, what it is, its socket.
struct Fake {
    pid: u32,
    what: String,
    socket: TcpStream,
}

impl Fake {
    /// Whether it is gone by `deadline`: its socket closed (and, on Linux, no such process, or a zombie).
    fn gone_by(&mut self, deadline: Instant) -> bool {
        loop {
            let left = deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            let _ = self.socket.set_read_timeout(Some(left));
            let mut byte = [0u8; 1];
            match self.socket.read(&mut byte) {
                Ok(0) => break,
                Ok(_) => continue,
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                    return false;
                }
                // (reset: closed too)
                Err(_) => break,
            }
        }
        #[cfg(target_os = "linux")]
        // (gone, or a zombie its parent is about to reap)
        while let Ok(stat) = std::fs::read_to_string(format!("/proc/{}/stat", self.pid)) {
            let state = stat.rsplit(')').next().and_then(|r| r.split_whitespace().next()).unwrap_or("");
            if state == "Z" {
                break;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }
}

/// The socket the stand-ins connect to.
struct Fakes {
    listener: TcpListener,
    port: u16,
    found: Vec<Fake>,
}

impl Fakes {
    fn new() -> Fakes {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        Fakes { listener, port, found: Vec::new() }
    }

    /// Waits until `n` stand-ins have connected (in all), or `timeout` passes; how many have.
    fn wait_for(&mut self, n: usize, timeout: Duration) -> usize {
        let deadline = Instant::now() + timeout;
        while self.found.len() < n && Instant::now() < deadline {
            match self.listener.accept() {
                Ok((socket, _)) => {
                    socket.set_nonblocking(false).unwrap();
                    socket.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
                    let mut line = Vec::new();
                    let mut byte = [0u8; 1];
                    let mut reader = &socket;
                    while reader.read(&mut byte).is_ok_and(|n| n == 1) && byte[0] != b'\n' {
                        line.push(byte[0]);
                    }
                    let line = String::from_utf8_lossy(&line).into_owned();
                    let (pid, what) = line.split_once(' ').unwrap_or((&line, ""));
                    self.found.push(Fake { pid: pid.parse().unwrap_or(0), what: what.to_string(), socket });
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        self.found.len()
    }

    /// Asserts every stand-in is gone by `deadline`.
    fn all_gone_by(&mut self, deadline: Instant) {
        for f in &mut self.found {
            let (pid, what) = (f.pid, f.what.clone());
            assert!(f.gone_by(deadline), "the {what} stand-in (pid {pid}) is still running");
        }
    }
}

// ---- The server ------------------------------------------------------------------------------------------------

const KT: &str = "fun half(n: Int): Int = n / 2\n";
const LIB: &str = "//! The fixture.\n\npub fn one() -> i32 {\n    1\n}\n\nkompoz_file!(\"src/ui.kr\");\n";

/// A package whose shadow the server makes (its name starts with `kompoz`: one using KompozR), removed after.
struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Fixture {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("shutdown-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"kompoz_shutdown_fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/lib.rs"), LIB).unwrap();
        std::fs::write(dir.join("src/ui.kr"), KT).unwrap();
        Fixture(dir.canonicalize().unwrap())
    }

    fn uri(&self, rel: &str) -> String {
        kompoz_lsp::doc::path_to_uri(&self.0.join(rel))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    inbox: Receiver<Json>,
    next: i64,
}

impl Client {
    /// The server, its rust-analyzers this executable; `busy`: the shadow's `cargo metadata` hangs.
    fn start(root: &Path, fakes: &Fakes, busy: bool) -> Client {
        let me = std::env::current_exe().unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kompoz-lsp"));
        cmd.arg("--rust-analyzer")
            .arg(&me)
            .current_dir(root)
            .env("KOMPOZ_FAKE_PORT", fakes.port.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        if busy {
            let real = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            cmd.env("CARGO", &me).env("KOMPOZ_REAL_CARGO", real).env("KOMPOZ_FAKE_CARGO", "1");
        }
        let mut child = cmd.spawn().expect("kompoz-lsp runs");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (tx, inbox) = mpsc::channel();
        std::thread::spawn(move || {
            let mut input = BufReader::new(stdout);
            while let Ok(Some(m)) = kompoz_lsp::rpc::read(&mut input) {
                if tx.send(m).is_err() {
                    return;
                }
            }
        });
        Client { child, stdin, inbox, next: 0 }
    }

    fn send(&mut self, m: Json) {
        let stdin = self.stdin.as_mut().expect("the server's input open");
        stdin.write_all(&kompoz_lsp::rpc::frame(&m)).unwrap();
        stdin.flush().unwrap();
    }

    fn notify(&mut self, method: &str, params: Json) {
        self.send(kompoz_lsp::rpc::notification(method, params));
    }

    /// The whole answer to a request (`result` or `error`), and how long it took.
    fn request(&mut self, method: &str, params: Json, timeout: Duration) -> (Json, Duration) {
        self.next += 1;
        let id = self.next;
        let sent = Instant::now();
        self.send(kompoz_lsp::rpc::request(id, method, params));
        while sent.elapsed() < timeout {
            let Ok(m) = self.inbox.recv_timeout(Duration::from_millis(20)) else { continue };
            if m.has("method") && m.has("id") {
                self.send(kompoz_lsp::rpc::response(m["id"].clone(), Json::Null));
            } else if !m.has("method") && m["id"].as_i64() == Some(id) {
                return (m, sent.elapsed());
            }
        }
        panic!("no answer to {method} in {timeout:?}");
    }

    fn initialize(&mut self, root: &Path) {
        let params = Json::object([
            ("processId", Json::Null),
            ("rootUri", kompoz_lsp::doc::path_to_uri(root).into()),
            ("capabilities", Json::new_object()),
        ]);
        let (r, _) = self.request("initialize", params, Duration::from_secs(120));
        assert!(r["result"]["capabilities"].is_object(), "{}", r.dump());
        self.notify("initialized", Json::new_object());
    }

    fn open(&mut self, uri: &str, text: &str, language: &str) {
        let doc = Json::object([
            ("uri", uri.into()),
            ("languageId", language.into()),
            ("version", 1.into()),
            ("text", text.into()),
        ]);
        self.notify("textDocument/didOpen", Json::object([("textDocument", doc)]));
    }

    /// Waits until the server has exited, by `deadline`: its exit code (`None`: still running, killed).
    fn exited_by(&mut self, deadline: Instant) -> Option<Option<i32>> {
        while Instant::now() < deadline {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Some(status.code());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        None
    }
}

/// A hover request's parameters.
fn hover_at(uri: &str) -> Json {
    Json::object([
        ("textDocument", Json::object([("uri", uri.into())])),
        ("position", Json::object([("line", 0.into()), ("character", 0.into())])),
    ])
}

/// `shutdown` answered within a second, a request after it refused, `exit` ending the server within three seconds
/// with code 0, and every stand-in gone by then.
fn shutdown_then_exit(client: &mut Client, fakes: &mut Fakes, f: &Fixture) {
    let (answer, took) = client.request("shutdown", Json::Null, Duration::from_secs(10));
    assert!(answer.has("result") && answer["result"].is_null(), "{}", answer.dump());
    assert!(took < Duration::from_secs(1), "shutdown answered after {took:?}");
    let (refused, _) = client.request("textDocument/hover", hover_at(&f.uri("src/lib.rs")), Duration::from_secs(5));
    assert_eq!(refused["error"]["code"].as_i64(), Some(-32600), "{}", refused.dump());
    client.notify("exit", Json::Null);
    let exited = Instant::now();
    let deadline = exited + Duration::from_secs(3);
    let code = client.exited_by(deadline);
    assert_eq!(code, Some(Some(0)), "the server didn't exit with 0 within 3 s of exit");
    println!("  exited {:?} after exit", exited.elapsed());
    fakes.all_gone_by(deadline);
}

fn shutdown_and_exit_with_a_silent_rust_analyzer() {
    let f = Fixture::new("silent");
    let mut fakes = Fakes::new();
    let mut client = Client::start(&f.0, &fakes, false);
    client.initialize(&f.0);
    client.open(&f.uri("src/lib.rs"), LIB, "rust");
    client.open(&f.uri("src/ui.kr"), KT, "kotlin");
    // (the proxied rust-analyzer, then the shadow's once the shadow is made)
    let n = fakes.wait_for(2, Duration::from_secs(60));
    assert_eq!(n, 2, "rust-analyzers started: {:?}", fakes.found.iter().map(|f| &f.what).collect::<Vec<_>>());
    shutdown_then_exit(&mut client, &mut fakes, &f);
}

fn shutdown_and_exit_with_a_busy_shadow() {
    let f = Fixture::new("busy");
    let mut fakes = Fakes::new();
    let mut client = Client::start(&f.0, &fakes, true);
    client.initialize(&f.0);
    client.open(&f.uri("src/lib.rs"), LIB, "rust");
    client.open(&f.uri("src/ui.kr"), KT, "kotlin");
    // (the proxied rust-analyzer, and the shadow's `cargo metadata`, which hangs: its worker busy)
    let n = fakes.wait_for(2, Duration::from_secs(60));
    let what: Vec<&String> = fakes.found.iter().map(|f| &f.what).collect();
    assert!(n == 2 && what.iter().any(|w| *w == "cargo"), "started: {what:?}");
    shutdown_then_exit(&mut client, &mut fakes, &f);
}

fn nothing_is_served_or_started_after_shutdown() {
    let f = Fixture::new("after");
    let mut fakes = Fakes::new();
    let mut client = Client::start(&f.0, &fakes, false);
    client.initialize(&f.0);
    let (answer, took) = client.request("shutdown", Json::Null, Duration::from_secs(10));
    assert!(answer["result"].is_null() && took < Duration::from_secs(1), "{} after {took:?}", answer.dump());
    // (a Rust document opened after it: dropped, no rust-analyzer started for it)
    client.open(&f.uri("src/lib.rs"), LIB, "rust");
    for (method, params) in [
        ("textDocument/hover", hover_at(&f.uri("src/lib.rs"))),
        ("workspace/symbol", Json::object([("query", "one".into())])),
        ("shutdown", Json::Null),
    ] {
        let (refused, _) = client.request(method, params, Duration::from_secs(5));
        assert_eq!(refused["error"]["code"].as_i64(), Some(-32600), "{method}: {}", refused.dump());
    }
    assert_eq!(fakes.wait_for(1, Duration::from_millis(800)), 0, "a rust-analyzer started after shutdown");
    client.notify("exit", Json::Null);
    let code = client.exited_by(Instant::now() + Duration::from_secs(3));
    assert_eq!(code, Some(Some(0)));
}

fn the_editors_stream_ending_stops_the_children() {
    let f = Fixture::new("closed");
    let mut fakes = Fakes::new();
    let mut client = Client::start(&f.0, &fakes, false);
    client.initialize(&f.0);
    client.open(&f.uri("src/lib.rs"), LIB, "rust");
    client.open(&f.uri("src/ui.kr"), KT, "kotlin");
    assert_eq!(fakes.wait_for(2, Duration::from_secs(60)), 2);
    // (the editor gone without `shutdown` or `exit`)
    client.stdin = None;
    let deadline = Instant::now() + Duration::from_secs(3);
    let code = client.exited_by(deadline);
    assert_eq!(code, Some(Some(1)), "the server didn't exit (with 1) within 3 s of its input's end");
    fakes.all_gone_by(deadline);
}
