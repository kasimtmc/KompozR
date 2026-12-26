//! `cargo xtask web test|webview-check|media-check|notifications-check`: KompozR's apps checked on the web. (`cargo
//! xtask web build|serve` are the kompoz tool's `kompoz web build|serve`: tool.rs.)
//!
//! The apps are built for the web as the tool builds them (wasm32-unknown-unknown on the web's pinned nightly, std
//! rebuilt with unwinding, as `cargo check-web`) and put with their page into target/web/<app>/: index.html and
//! app.js (kompoz-platform's web/page), the glue's JavaScript (kompoz-web's kompoz.js, kompoz-gpu's webgpu.js,
//! kompoz-platform's web.js as platform.js), app.wasm, and the JavaScript of the KompozR libraries the app links
//! (each library's module, `<crate>.js`, listed in libraries.js, which app.js loads: [`web_libraries`]); with
//! threads (stage 18) also the threaded decoding module, decoder-threads.wasm (kompoz-web-decoder built with shared
//! memory, in target/wasm-threads), served cross-origin isolated.
//!
//! - `test [--firefox|--webkit] [--gpu] [--release] [apps…]`: the Counter and the showcase (or those named) run by
//!   scripts in a headless browser — Chrome on SwiftShader's WebGPU (with `--gpu` on the machine's GPU), Firefox with
//!   `--firefox`, WebKit (Safari's engine) with `--webkit` — and headless natively (lavapipe), with the same scripts,
//!   fonts and environment: each shot the page sends back is the native run's within the GPU goldens' three a
//!   channel (as Linux's display tests compare a window's shots with the headless run's; kompoz-gpu's golden tests
//!   hold WebGPU to lavapipe the same way). A browser without WebGPU (WebKit on Linux) starts no app: told so, and
//!   checked that the page says why.
//!   What differs is kept in target/web-test/<app>/ (`<shot>.web.png`, `<shot>.diff.png`), with the browser's log.
//!   The screen readers' mirror is checked too: dumped by the page as a screen reader reads it (its elements' roles,
//!   names, places and states: target/web-test/<app>/web/*.aria.txt) where the script says, each holding what it
//!   must, and the Counter's button activated through it as a screen reader does (its shot as natively the second
//!   click's). (stage 20) Chrome runs in Turkish, asking websites for English, and the page's query names no
//!   language: the apps' Turkish (the text toolbar's, the mirror's names) is the browser's own language's.
//!
//! - `webview-check [--firefox|--webkit]`: the WebView's engine checked by examples/webview's check; `media-check
//!   [--firefox|--webkit] [--software]`: the media player's engine (a `<video>` per session) checked by the
//!   showcase's check on its bundled clips, with a header and another origin's CORS served for it; (stage 18) pictures
//!   the browser doesn't decode shown by KompozR's decoders (kompoz-platform's tests/media/make-software.sh's
//!   fixtures), once with WebCodecs where the browser has it and once with KompozR's decoders in the module —
//!   `--software` those steps alone —, and (both ways) once more cross-origin isolated, the threaded module decoding,
//!   with the decoding benchmark (xtask/web-bench: the 1080p clip decoded flat out on one thread and on several; it
//!   draws nothing, so it runs in a browser without WebGPU too).
//!
//! - `notifications-check [--firefox|--webkit]` (stage 19; `test`'s first step too): the page's notifications
//!   (kompoz-notifications' notifications.js's `WebNotifications`) driven by xtask/src/web-notifications-check.js
//!   with its own clock, timers and Notification: what the Notification API is given, and when (no app built); and a hidden page's turns (its
//!   own timers slowed to whole seconds as Chrome slows them, a worker's not), each coming as the module's next timer
//!   is due.
//!
//! The environment: KOMPOZ_CHROME, KOMPOZ_FIREFOX, KOMPOZ_WEBKIT, KOMPOZ_WEB_TOOLCHAIN, KOMPOZ_WEB_TIMEOUT as
//! `web-gpu-test` reads them. Nothing is downloaded: the browsers are the machine's.

use crate::web_gpu_test::{Browser, BrowserLanguages, json_string, percent_decoded, percent_encoded, web_toolchain};
use kompoz_api_index::linked::{Graph, Linked, WEB_TARGET};
use kompoz_api_index::png::{self, Picture};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How far a channel may be off (kompoz-gpu's goldens').
const TOLERANCE: i32 = 3;

/// An app of the workspace: its package and its binary.
pub(crate) struct WebApp {
    pub name: String,
    pub package: String,
    pub binary: String,
    /// Its manifest where it isn't a package of KompozR's workspace (`cargo xtask package web --manifest-path`).
    pub manifest: Option<PathBuf>,
}

pub(crate) fn app_of(name: &str) -> WebApp {
    let (package, binary) = name.split_once(':').unwrap_or((name, name));
    WebApp { name: package.to_string(), package: package.to_string(), binary: binary.to_string(), manifest: None }
}

pub fn run(workspace: &Path, args: &[&str]) -> Result<(), String> {
    let release = args.contains(&"--release");
    let plain: Vec<&str> = args.iter().copied().filter(|a| !a.starts_with("--")).collect();
    match plain.first().copied() {
        Some("test") => test(workspace, args, &plain[1..], release),
        Some("webview-check") => webview_check(workspace, Browser::of(args)?, release),
        Some("media-check") => media_check(workspace, Browser::of(args)?, release, args.contains(&"--software")),
        Some("notifications-check") => notifications_check(workspace, Browser::of(args)?),
        _ => Err("web: test [--firefox|--webkit] [--gpu] [--release] [apps…] | \
                  webview-check [--firefox|--webkit] [--release] | media-check [--firefox|--webkit] [--release] [--software] | \
                  notifications-check [--firefox|--webkit]"
            .into()),
    }
}

/// The app built for the web; its module's path.
pub(crate) fn build_wasm(workspace: &Path, app: &WebApp, release: bool) -> Result<PathBuf, String> {
    let toolchain = web_toolchain();
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(app.manifest.as_deref().and_then(Path::parent).unwrap_or(workspace))
        .env_remove("RUSTUP_TOOLCHAIN")
        .env_remove("CARGO")
        // (No debug info: a module's size is limited, the showcase's with it is over a gigabyte.)
        .env("CARGO_PROFILE_DEV_DEBUG", "false")
        .env("CARGO_PROFILE_RELEASE_DEBUG", "false")
        // (A release module without its functions' names either — the `name` section, a quarter of the showcase's
        // module, which only a stack trace reads: `wasm-function[…]` there instead —; a debug build's keeps them.)
        .env("CARGO_PROFILE_RELEASE_STRIP", "symbols")
        .arg(format!("+{toolchain}"))
        .args(["build", "-p", &app.package, "--bin", &app.binary, "--message-format=json-render-diagnostics"])
        .args(["--target", "wasm32-unknown-unknown", "-Zbuild-std=std,panic_unwind", "--config"])
        .arg("target.wasm32-unknown-unknown.rustflags = ['-Cpanic=unwind', '-Cllvm-args=-wasm-use-legacy-eh=false']")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if release {
        cargo.arg("--release");
    }
    if let Some(manifest) = &app.manifest {
        cargo.arg("--manifest-path").arg(manifest);
    }
    println!("web: building {} for the web ({toolchain})", app.name);
    artifact(cargo, "web: the web build")
}

/// The app built natively; its program's path.
fn build_native(workspace: &Path, app: &WebApp, release: bool) -> Result<PathBuf, String> {
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(workspace)
        .args(["build", "-p", &app.package, "--bin", &app.binary, "--message-format=json-render-diagnostics"])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if release {
        cargo.arg("--release");
    }
    println!("web: building {} natively", app.name);
    artifact(cargo, "web: the native build")
}

/// What cargo built (its JSON's last executable).
pub(crate) fn artifact(mut cargo: Command, what: &str) -> Result<PathBuf, String> {
    let mut child = cargo.spawn().map_err(|e| format!("cargo: {e}"))?;
    let stdout = child.stdout.take().ok_or("cargo's output")?;
    let mut built = None;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if line.contains("\"reason\":\"compiler-artifact\"")
            && let Some(path) = json_string(&line, "executable")
        {
            built = Some(PathBuf::from(path));
        }
    }
    let status = child.wait().map_err(|e| format!("cargo: {e}"))?;
    if !status.success() {
        return Err(format!("{what} failed"));
    }
    built.ok_or_else(|| format!("{what}: cargo named no program"))
}

/// The page's files, with the module: target/web/<app>/.
pub(crate) fn build_dist(workspace: &Path, app: &WebApp, release: bool) -> Result<PathBuf, String> {
    let wasm = build_wasm(workspace, app, release)?;
    let dist = workspace.join("target").join("web").join(&app.name);
    put_page(workspace, app, &wasm, &dist)?;
    Ok(dist)
}

/// (stage 18) How the threaded decoding module is built: wasm32 with shared memory (`atomics`, `bulk-memory`; the
/// memory imported, shared, at most 2 GiB) — std rebuilt with it —, and what each thread's Worker sets exported (its
/// stack pointer, its thread-locals' initialization and their size and alignment).
const THREADS_RUSTFLAGS: [&str; 10] = [
    "-Cpanic=unwind",
    "-Cllvm-args=-wasm-use-legacy-eh=false",
    "-Ctarget-feature=+atomics,+bulk-memory,+mutable-globals",
    "-Clink-arg=--shared-memory",
    "-Clink-arg=--import-memory",
    "-Clink-arg=--max-memory=2147483648",
    "-Clink-arg=--export=__stack_pointer",
    "-Clink-arg=--export=__wasm_init_tls",
    "-Clink-arg=--export=__tls_size",
    "-Clink-arg=--export=__tls_align",
];

/// The flags the threaded module is built with: those of `RUSTFLAGS` (a CI's `-D warnings`), then its own. (Given
/// as `CARGO_ENCODED_RUSTFLAGS`: a `RUSTFLAGS` set replaces a configuration's `target.….rustflags` altogether — the
/// module was then built without shared memory.)
fn threads_rustflags(rustflags: Option<&str>) -> String {
    let mut flags: Vec<&str> = rustflags.map(|f| f.split_whitespace().collect()).unwrap_or_default();
    flags.extend(THREADS_RUSTFLAGS);
    flags.join("\x1f")
}

/// (stage 18) With `threads`, the threaded decoding module (kompoz-web-decoder, built with shared memory in
/// target/wasm-threads: its own std) put into `dist` as decoder-threads.wasm, which a cross-origin isolated page's
/// decoding worker loads; without, one an earlier build put there taken away. (stage 20) The module has the codec
/// libraries `app` links (kompoz-web-decoder's features of their names): the codecs the app's own module has.
pub(crate) fn put_threads(
    workspace: &Path,
    app: &WebApp,
    dist: &Path,
    release: bool,
    threads: bool,
) -> Result<(), String> {
    let to = dist.join("decoder-threads.wasm");
    if !threads {
        let _ = std::fs::remove_file(&to);
        return Ok(());
    }
    let codecs = codec_libraries(&linked(workspace, app)?);
    let toolchain = web_toolchain();
    let target_dir = workspace.join("target/wasm-threads");
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(workspace)
        .env_remove("RUSTUP_TOOLCHAIN")
        .env_remove("CARGO")
        .env("CARGO_PROFILE_DEV_DEBUG", "false")
        .env("CARGO_PROFILE_RELEASE_DEBUG", "false")
        .env_remove("RUSTFLAGS")
        .env("CARGO_ENCODED_RUSTFLAGS", threads_rustflags(std::env::var("RUSTFLAGS").ok().as_deref()))
        .arg(format!("+{toolchain}"))
        .args(["build", "-p", "kompoz-web-decoder", "--lib", "--target", "wasm32-unknown-unknown"])
        .args(["-Zbuild-std=std,panic_unwind", "--target-dir"])
        .arg(&target_dir);
    if !codecs.is_empty() {
        cargo.args(["--features", &codecs.join(",")]);
    }
    if release {
        cargo.arg("--release");
    }
    println!("web: building the threaded decoding module ({toolchain}; codecs: {})", codecs.join(", "));
    let status = cargo.status().map_err(|e| format!("cargo: {e}"))?;
    if !status.success() {
        return Err("web: the threaded decoding module's build failed".into());
    }
    let built = target_dir
        .join("wasm32-unknown-unknown")
        .join(if release { "release" } else { "debug" })
        .join("kompoz_web_decoder.wasm");
    std::fs::copy(&built, &to).map_err(|e| format!("{}: {e}", built.display()))?;
    Ok(())
}

/// (stage 20) The codec libraries among an app's crates (`kompoz-media-codec-<family>`, not the codecs' contract):
/// the features of kompoz-web-decoder of their names.
fn codec_libraries(linked: &Linked) -> Vec<String> {
    let mut out: Vec<String> = linked
        .crates
        .iter()
        .map(|c| c.name.replace('_', "-"))
        .filter(|n| n.starts_with("kompoz-media-codec-"))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The page's files and the module `wasm` of `app` put into `dist`: everything the page is, served from one folder —
/// the core's (index.html, app.js, the glue, platform.js) and the JavaScript of the KompozR libraries the app links
/// (stage 20: [`web_libraries`]), listed in libraries.js, which app.js loads.
pub(crate) fn put_page(workspace: &Path, app: &WebApp, wasm: &Path, dist: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dist).map_err(|e| format!("{}: {e}", dist.display()))?;
    let page = workspace.join("crates/core/kompoz-platform/src/web/page");
    for (from, to) in [
        (page.join("index.html"), "index.html"),
        (page.join("app.js"), "app.js"),
        (workspace.join("crates/core/kompoz-web/js/kompoz.js"), "kompoz.js"),
        (workspace.join("crates/core/kompoz-gpu/src/device/webgpu/webgpu.js"), "webgpu.js"),
        (workspace.join("crates/core/kompoz-platform/src/web/web.js"), "platform.js"),
        (wasm.to_path_buf(), "app.wasm"),
    ] {
        std::fs::copy(&from, dist.join(to)).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    let libraries = web_libraries(workspace, app)?;
    for library in &libraries {
        for (from, to) in std::iter::once((&library.module, library.module_name())).chain(
            library
                .files
                .iter()
                .map(|f| (f, f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())),
        ) {
            std::fs::copy(from, dist.join(&to)).map_err(|e| format!("{}: {e}", from.display()))?;
        }
    }
    let list = libraries_js(&libraries);
    std::fs::write(dist.join("libraries.js"), list).map_err(|e| format!("{}: {e}", dist.display()))?;
    Ok(())
}

/// A KompozR library's JavaScript on the web (its manifest's `[package.metadata.kompoz.web]`): its module (`module`,
/// a part of the page's glue: its `imports(glue)` the module's imports of its own) and the files served beside it
/// (`files`: a worker's script, …).
#[derive(Debug, PartialEq)]
pub(crate) struct WebLibrary {
    pub crate_name: String,
    pub module: PathBuf,
    pub files: Vec<PathBuf>,
}

impl WebLibrary {
    /// The name its module is served by: `<crate>.js`.
    fn module_name(&self) -> String {
        format!("{}.js", self.crate_name)
    }
}

/// The KompozR libraries with JavaScript of their own among what `app` links on the web: its crates for
/// wasm32-unknown-unknown (kompoz-api-index's `linked`, the kompoz tool's reading too: its own graph, its features as
/// its manifest enables them), each whose manifest names a web module, in the order the graph meets them (a library
/// before those it links).
pub(crate) fn web_libraries(workspace: &Path, app: &WebApp) -> Result<Vec<WebLibrary>, String> {
    Ok(web_libraries_of(&linked(workspace, app)?))
}

/// The crates `app` links on the web, their libraries by the checkout's table.
fn linked(workspace: &Path, app: &WebApp) -> Result<Linked, String> {
    Graph::of(workspace, app.manifest.as_deref(), &app.package, WEB_TARGET)?
        .linked(&crate::libraries::table(workspace)?)
}

/// [`web_libraries`] of the app's crates.
pub(crate) fn web_libraries_of(linked: &Linked) -> Vec<WebLibrary> {
    linked
        .crates
        .iter()
        .filter_map(|c| {
            Some(WebLibrary { crate_name: c.name.clone(), module: c.web_module.clone()?, files: c.web_files.clone() })
        })
        .collect()
}

/// libraries.js: the page's list of the libraries' modules (app.js adds each one's `imports` to the glue's parts).
pub(crate) fn libraries_js(libraries: &[WebLibrary]) -> String {
    let mut out = String::from(
        "// The KompozR libraries' JavaScript the app links (written by `cargo xtask web`: each library's module, a part\n\
         // of the page's glue).\n",
    );
    for (i, l) in libraries.iter().enumerate() {
        out.push_str(&format!("import * as library{i} from \"./{}\";\n", l.module_name()));
    }
    let names: Vec<String> = (0..libraries.len()).map(|i| format!("library{i}")).collect();
    out.push_str(&format!("export const libraries = [{}];\n", names.join(", ")));
    out
}

/// What the page sends.
pub(crate) enum Message {
    Line(String),
    Done(i64),
}

/// Serves `dist`'s files and takes what the page sends (its log, its files into `out`, its end).
fn serve(listener: TcpListener, dist: PathBuf, out: PathBuf, messages: mpsc::Sender<Message>) {
    TEST_SERVER.store(true, std::sync::atomic::Ordering::Relaxed);
    serve_with(listener, dist, out, messages, None)
}

/// (stage 20) The server is a test's (`web test`'s, its `/drive`): a request each on its own thread.
static TEST_SERVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// (stage 16 T1) `cargo xtask dev web`'s server: the page's files, and the builds it reloads at
/// (`/kompoz-dev/build`, which the page served with [`DEV_RELOAD`] asks for).
pub(crate) fn serve_with(
    listener: TcpListener,
    dist: PathBuf,
    out: PathBuf,
    messages: mpsc::Sender<Message>,
    dev: Option<std::sync::Arc<DevBuilds>>,
) {
    serve_isolated(listener, dist, out, messages, dev, false)
}

/// [`serve_with`], the page cross-origin isolated where `isolated` (stage 18: COOP and COEP on every answer, as
/// `crossOriginIsolated` needs: the decoding worker's threaded module then loads).
pub(crate) fn serve_isolated(
    listener: TcpListener,
    dist: PathBuf,
    out: PathBuf,
    messages: mpsc::Sender<Message>,
    dev: Option<std::sync::Arc<DevBuilds>>,
    isolated: bool,
) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        // (with `dev`, a request each on its own thread: the page's ask waits for the next build; (stage 20) a
        // test's page's too — what it asks of its browser (`/drive`) may wait for the page's own requests: a new
        // tab's page loaded from here. Its own posts come one after another: their order kept.)
        let (dist, out, messages, dev) = (dist.clone(), out.clone(), messages.clone(), dev.clone());
        let threaded = dev.is_some() || isolated || TEST_SERVER.load(std::sync::atomic::Ordering::Relaxed);
        let run = move || {
            let end = stream.try_clone().ok();
            if let Err(why) = answer(stream, &dist, &out, &messages, dev.as_deref(), isolated)
                && !matches!(why.kind(), std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset)
            {
                let _ = messages.send(Message::Line(format!("web: a request failed: {why}")));
            }
            if let Some(end) = end {
                end_connection(&end);
            }
        };
        if threaded {
            std::thread::spawn(run);
        } else {
            run();
        }
    }
}

/// A connection answered, ended the way a peer expects: the answer's end said (`shutdown(Write)`: a FIN) and what the
/// peer still sends read away (for a second at most) before the socket closes.
///
/// (Windows: std's `accept` gives an inheritable socket, so a process another thread starts meanwhile, a parallel
/// test's command, holds it too; closing ours then sent nothing, and that process' exit closed it abortively: a reset
/// instead of the answer's end, `os error 10054`. Unread bytes at close reset it as well. The shutdown ends the
/// connection whoever else holds the socket.)
pub(crate) fn end_connection(stream: &TcpStream) {
    let mut stream = stream;
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    let _ = std::io::copy(&mut stream.take(1 << 20), &mut std::io::sink());
}

/// (stage 16 T1) What `cargo xtask dev web` has built: the page reloads when the number changes (the app's state
/// kept in the tab's sessionStorage across it, as a reload keeps it); a failed build is told to its console.
#[derive(Default)]
pub(crate) struct DevBuilds {
    pub build: std::sync::atomic::AtomicU64,
    pub failed: std::sync::atomic::AtomicBool,
}

/// (stage 16 T1) What the dev server adds to the page: it asks for the build it was loaded at, then waits for
/// another (each answer at most 20 s later), and reloads then.
pub(crate) const DEV_RELOAD: &str = r#"<script>
(() => {
    let loaded = null;
    let told = false;
    const ask = async () => {
        try {
            const r = await fetch(`/kompoz-dev/build?since=${loaded ?? -1}`, { cache: "no-store" });
            const { build, failed } = await r.json();
            if (loaded === null) loaded = build;
            else if (build !== loaded) { location.reload(); return; }
            if (failed && !told) console.warn("kompoz dev: the last build failed (its errors are in the terminal)");
            told = failed;
        } catch {
            await new Promise((resolve) => setTimeout(resolve, 1000));
        }
        ask();
    };
    ask();
})();
</script>"#;

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("png") => "image/png",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

fn answer(
    mut stream: TcpStream,
    dist: &Path,
    out: &Path,
    messages: &mpsc::Sender<Message>,
    dev: Option<&DevBuilds>,
    isolated: bool,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut length = 0usize;
    let mut token = String::new();
    let mut content_kind = String::new();
    let mut takes_gzip = false;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap_or(0);
            } else if name.eq_ignore_ascii_case("x-kompoz-token") {
                token = value.trim().to_string();
            } else if name.eq_ignore_ascii_case("content-type") {
                content_kind = value.trim().to_string();
            } else if name.eq_ignore_ascii_case("accept-encoding") {
                takes_gzip = value.split(',').any(|c| c.split(';').next().is_some_and(|c| c.trim() == "gzip"));
            }
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let mut parts = request.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    // (stage 18) A cross-origin isolated page's: its own answers and its workers' scripts, every one
    let isolation = if isolated {
        "Cross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Embedder-Policy: require-corp\r\n"
    } else {
        ""
    };
    let respond = |stream: &mut TcpStream, status: &str, kind: &str, content: &[u8]| -> std::io::Result<()> {
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
             {isolation}Connection: close\r\n\r\n",
            content.len()
        )?;
        stream.write_all(content)
    };
    match method {
        "GET" if path == "/kompoz-dev/build" && dev.is_some() => {
            use std::sync::atomic::Ordering;
            let dev = dev.expect("the dev server's builds");
            let since: i64 =
                query.split('&').find_map(|p| p.strip_prefix("since=")).and_then(|v| v.parse().ok()).unwrap_or(-1);
            // (an answer at once for the page's first ask; else once the build changes, or after 20 s)
            let until = Instant::now() + Duration::from_secs(20);
            while since >= 0 && dev.build.load(Ordering::SeqCst) as i64 == since && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(100));
            }
            let body = format!(
                "{{\"build\":{},\"failed\":{}}}",
                dev.build.load(Ordering::SeqCst),
                dev.failed.load(Ordering::SeqCst)
            );
            respond(&mut stream, "200 OK", "application/json", body.as_bytes())
        }
        // (the media check's clip, only for a request with its header: `media-check`)
        "GET" | "HEAD" if path.starts_with("/media/auth/") && MEDIA_FIXTURES.get().is_some() => {
            match media_fixture(&path["/media/auth/".len()..]) {
                Some(_) if token != "media-check" => respond(&mut stream, "403 Forbidden", "text/plain", b"no token"),
                Some((bytes, kind)) => {
                    respond(&mut stream, "200 OK", kind, if method == "HEAD" { &[] } else { &bytes })
                }
                None => respond(&mut stream, "404 Not Found", "text/plain", b"not here"),
            }
        }
        // (the WebView check's pages of the app's own origin: `webview_echo_page`, and what is posted to it)
        "GET" if path == "/webview-echo" => {
            let title = query.split('&').find_map(|p| p.strip_prefix("title=")).map(percent_decoded);
            let page = webview_echo_page(&title.unwrap_or_default());
            respond(&mut stream, "200 OK", "text/html; charset=utf-8", page.as_bytes())
        }
        "POST" if path == "/webview-echo" => {
            let page = format!(
                "<!DOCTYPE html><html><head><meta charset=utf-8><title>posted</title></head><body>\
                 <pre id=type>{}</pre><pre id=body>{}</pre></body></html>",
                html_escaped(&content_kind),
                html_escaped(&String::from_utf8_lossy(&body))
            );
            respond(&mut stream, "200 OK", "text/html; charset=utf-8", page.as_bytes())
        }
        // (a probe of a URL's: the media player's, telling a server that answers from one that doesn't)
        "HEAD" => respond(&mut stream, "200 OK", "text/plain", b""),
        "GET" => {
            let name = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
            // (Only the page's own files, by name.)
            if name.contains('/') || name.contains("..") {
                return respond(&mut stream, "404 Not Found", "text/plain", b"not here");
            }
            match std::fs::read(dist.join(name)) {
                // (the dev server's page: reloaded at each build)
                Ok(content) if dev.is_some() && name == "index.html" => {
                    let page = String::from_utf8_lossy(&content);
                    let page = match page.rfind("</body>") {
                        Some(at) => format!("{}{DEV_RELOAD}\n{}", &page[..at], &page[at..]),
                        None => format!("{page}{DEV_RELOAD}\n"),
                    };
                    respond(&mut stream, "200 OK", content_type(name), page.as_bytes())
                }
                // (`web serve`'s modules gzipped where the browser takes it: a fifth of the bytes to send)
                Ok(_)
                    if takes_gzip
                        && name.ends_with(".wasm")
                        && GZIP_MODULES.load(std::sync::atomic::Ordering::Relaxed)
                        && let Some(packed) = gzipped(&dist.join(name)) =>
                {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Encoding: gzip\r\nVary: Accept-Encoding\r\n\
                         Content-Length: {}\r\nCache-Control: no-store\r\n{isolation}Connection: close\r\n\r\n",
                        content_type(name),
                        packed.len()
                    )?;
                    stream.write_all(&packed)
                }
                Ok(content) => respond(&mut stream, "200 OK", content_type(name), &content),
                Err(_) => respond(&mut stream, "404 Not Found", "text/plain", b"not here"),
            }
        }
        "POST" => {
            match path {
                "/log" => {
                    let _ = messages.send(Message::Line(String::from_utf8_lossy(&body).into_owned()));
                }
                "/file" => {
                    // (Saved by its name alone, in the output directory.)
                    let named = query.split('&').find_map(|p| p.strip_prefix("path=")).map(percent_decoded);
                    if let Some(name) = named.as_deref().and_then(|p| Path::new(p).file_name()) {
                        std::fs::write(out.join(name), &body)?;
                    }
                }
                "/touch" => {
                    // (stage 20) A finger's touch, the browser's own (devtools.rs): told it is none where the browser
                    // has no DevTools port (Firefox, WebKit: the page's script makes its events itself).
                    let what = String::from_utf8_lossy(&body);
                    return match crate::devtools::touch(&out.join("chrome-profile"), &what) {
                        Ok(true) => respond(&mut stream, "204 No Content", "text/plain", b""),
                        Ok(false) => respond(&mut stream, "501 Not Implemented", "text/plain", b"no DevTools"),
                        Err(why) => {
                            let _ = messages.send(Message::Line(format!("web: a touch failed: {why}")));
                            respond(&mut stream, "500 Internal Server Error", "text/plain", why.as_bytes())
                        }
                    };
                }
                "/drive" => {
                    // (stage 20) What the page asks done as a user does it, through the browser's own input
                    // (drive.rs: Chrome's DevTools, Firefox's WebDriver BiDi); told it can't where the browser has
                    // neither (WebKit).
                    let what = String::from_utf8_lossy(&body);
                    return match crate::drive::drive(out, &what) {
                        Ok(true) => respond(&mut stream, "204 No Content", "text/plain", b""),
                        Ok(false) => respond(&mut stream, "501 Not Implemented", "text/plain", b"no driver"),
                        Err(why) => {
                            let _ = messages.send(Message::Line(format!("web: {what:?} failed: {why}")));
                            respond(&mut stream, "500 Internal Server Error", "text/plain", why.as_bytes())
                        }
                    };
                }
                "/done" => {
                    let text = String::from_utf8_lossy(&body);
                    let code = text
                        .split_once("\"code\":")
                        .and_then(|(_, rest)| {
                            rest.trim()
                                .chars()
                                .take_while(|c| c.is_ascii_digit() || *c == '-')
                                .collect::<String>()
                                .parse()
                                .ok()
                        })
                        .unwrap_or(1);
                    respond(&mut stream, "204 No Content", "text/plain", b"")?;
                    let _ = messages.send(Message::Done(code));
                    return Ok(());
                }
                _ => return respond(&mut stream, "404 Not Found", "text/plain", b"not here"),
            }
            respond(&mut stream, "204 No Content", "text/plain", b"")
        }
        _ => respond(&mut stream, "405 Method Not Allowed", "text/plain", b""),
    }
}

/// Whether the server gzips the modules it serves (`web serve`'s: a page loaded over a network; the tests' and the dev
/// server's, on this machine, send them as they are).
static GZIP_MODULES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The file at `path` gzipped (RFC 1952: miniz_oxide's deflate, level 6), kept while it stays as it was (its size and
/// time); none where it can't be read. One at a time: a request waits for the compression under way.
fn gzipped(path: &Path) -> Option<std::sync::Arc<Vec<u8>>> {
    type Packed = (PathBuf, u64, std::time::SystemTime, std::sync::Arc<Vec<u8>>);
    static PACKED: std::sync::Mutex<Vec<Packed>> = std::sync::Mutex::new(Vec::new());
    let mut packed = PACKED.lock().unwrap_or_else(|e| e.into_inner());
    let meta = std::fs::metadata(path).ok()?;
    let (len, time) = (meta.len(), meta.modified().ok()?);
    if let Some((_, _, _, bytes)) = packed.iter().find(|(p, l, t, _)| p == path && *l == len && *t == time) {
        return Some(bytes.clone());
    }
    let content = std::fs::read(path).ok()?;
    let bytes = std::sync::Arc::new(gzip(&content));
    packed.retain(|(p, ..)| p != path);
    packed.push((path.to_path_buf(), len, time, bytes.clone()));
    Some(bytes)
}

/// `data` as a gzip member (RFC 1952): its header (no name, no time), the deflated data, its CRC-32 and its size.
fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    out.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(data, 6));
    out.extend_from_slice(&kompoz_api_index::png::crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

/// A test run of an app: its script, its fonts, its shots.
struct Run {
    app: WebApp,
    script: String,
    /// The page's own script where its actions are the page's (`KOMPOZ_WEB_DRIVE`: what a user does, through the
    /// page's events) rather than the app script's: its script, and the actions by frame.
    web: Option<(String, String)>,
    /// The fonts natively (fontconfig's only ones): those the app is set in on the web (the bundled ones, or the
    /// showcase's own comparison fonts, which it registers there).
    fonts: PathBuf,
    shots: Vec<&'static str>,
    /// The screen readers' mirror as the page dumped it (`aria:<file>` among the page's actions; the other files it
    /// writes too: the text toolbar's, the field's, the clipboard's…): each file's lines that must be there (a line
    /// holding each: its pieces between ` … `, in that order).
    aria: Vec<(&'static str, Vec<&'static str>)>,
    /// (stage 20) More of the page's query: the actions after a reload, in a new tab (app.js's `reload`, `newtab`).
    extra: Vec<(&'static str, String)>,
}

fn runs(workspace: &Path, names: &[&str]) -> Result<Vec<Run>, String> {
    let names = if names.is_empty() { vec!["counter", "showcase", "session"] } else { names.to_vec() };
    names
        .into_iter()
        .map(|name| match name {
            // Linux's display tests' script: a shot, a click (the count changed), a resize (the new size); then a
            // second click. On the web the first click is the page's: a pointer's events on the canvas, before the
            // frame the script clicks in (its 33rd: the resize and the wait, the shot, then the click); the second
            // a screen reader's, on the button's mirrored element (frame 80, a few after shot c), the mirror dumped
            // before it and after.
            "counter" => Ok(Run {
                app: app_of("counter"),
                script: "resize 360 480;wait 30;shot a.png;click 70 70;wait 30;shot b.png;resize 500 400;wait 10;\
                         shot c.png;click 70 70;wait 30;shot d.png;quit"
                    .into(),
                web: Some((
                    "resize 360 480;wait 30;shot a.png;wait 30;shot b.png;resize 500 400;wait 10;shot c.png;wait 30;\
                     shot d.png;quit"
                        .into(),
                    "33:click:70,70;74:aria:c.aria.txt;80:ariaclick:button:+1;104:aria:d.aria.txt".into(),
                )),
                fonts: workspace.join("crates/core/kompoz-platform/src/web/fonts"),
                shots: vec!["a.png", "b.png", "c.png", "d.png"],
                aria: vec![
                    ("c.aria.txt", vec!["button \"+1\" @24,24 120x80", "\"Sayaç: 1\""]),
                    ("d.aria.txt", vec!["button \"+1\" @24,24 120x80", "\"Sayaç: 2\""]),
                ],
                extra: vec![],
            }),
            // The Windows test's: the Material tab's first page, the next as the page is dragged up, then the
            // theme switched (the app bar's moon) and the page again; the app below the window's menu bar (28 dp:
            // KompozR draws it on the web as on Linux).
            "showcase" => {
                let mut s = String::from("resize 440 860; wait 10; click 385 830; wait 60; shot 00.png; ");
                s.push_str("down 10 728; wait 1; ");
                for k in 1..=12 {
                    s.push_str(&format!("move 10 {}; wait 1; ", 728 - 50 * k));
                }
                s.push_str("wait 6; up 10 128; wait 60; shot 01.png; click 316 60; wait 60; shot 02.png; quit");
                // On the web the mirror is dumped before each shot's frame (73, 167, 229: the app of windows' root
                // hands its commands to the window, which runs them a frame or a few later); then, a while after the
                // last shot (the web's script waits before it quits), a screen reader activates the e-mail field and types into
                // it (the text area linked to it), then the password field (a password input linked), then a message
                // row's custom action (its button beside the row: the count of unread messages, a live region, said).
                // (stage 20) Then a finger's long press on the e-mail field's first word ("ali"), the text toolbar it
                // shows (its items, the framework's Turkish texts) and its Copy tapped; another long press on its last
                // word ("ornek.com") and Paste tapped (the app's own copy pasted: a script's tap may not read the
                // browser's clipboard), then ".tr" typed after it; meanwhile the text area's keyboard attributes (and `aria-multiline`) never
                // written again nor its focus lost, as the selection moved or the long press ended (a phone's keyboard
                // closed and opened again). In Chrome the fingers are a touch screen's (devtools.rs), the browser's
                // gestures with them. (Headless Chrome on Linux makes no context menu of a long press: the focus
                // Chrome on Android took at its end is checked on a phone.)
                // (stage 20) Then, in the e-mail field (its text "ali@ali.tr", the caret at its end), the browser's
                // own input (drive.rs: Chrome's DevTools protocol, Firefox's WebDriver BiDi): an input method's
                // composition as a Japanese one's — its composing text grown, its caret moved inside it, committed as
                // its conversion; another called off —, the field as the app told the platform checked at each step
                // (its text, its caret, the span composed, which the field underlines); then the clipboard, the
                // browser's own: Ctrl+A and Ctrl+C (the app's copy in the browser's copy event: the clipboard holds
                // it), another part of the page's copy, Ctrl+V (the browser's paste event bringing it), and the text
                // toolbar's Copy and Paste clicked (a user's gesture: the clipboard written, and read, within it).
                let web = s.replace("shot 02.png; quit", "shot 02.png; wait 800; quit");
                let drive = "72:aria:00.aria.txt;166:aria:01.aria.txt;228:aria:02.aria.txt;\
                             262:ariaclick:textbox:E-posta E-posta;268:watch;270:type:ali@ornek.com;278:watched:03.watch.txt;\
                             280:aria:03.aria.txt;\
                             282:ariaclick:textbox:Şifre Şifre;290:type:gizli;305:aria:04.aria.txt;\
                             310:ariaclick:button:Okundu say;330:aria:05.aria.txt;\
                             340:touchdown:textbox:E-posta:40;380:touchup:textbox:E-posta:40;\
                             392:toolbar:06.toolbar.txt;394:watch;396:toolbarclick:Kopyala;\
                             410:touchdown:textbox:E-posta:130;450:touchup:textbox:E-posta:130;\
                             462:toolbar:07.toolbar.txt;464:toolbarclick:Yapıştır;\
                             470:type:.tr;480:aria:08.aria.txt;\
                             482:watched:08.watch.txt;\
                             500:ime:compose か;520:field:09.field.txt;\
                             526:ime:compose かな;546:field:10.field.txt;\
                             552:ime:compose 1 1 かんな;572:field:11.field.txt;\
                             578:ime:commit 仮名;598:field:12.field.txt;\
                             604:ime:compose あ;624:field:13.field.txt;\
                             630:ime:cancel;650:field:14.field.txt;652:aria:14.aria.txt;\
                             660:permitclipboard;\
                             664:realkey:ctrl+a;684:field:15.field.txt;\
                             690:realkey:ctrl+c;710:clipboard:16.clipboard.txt;\
                             716:outsidecopy:dış@pano.tr;736:clipboard:17.clipboard.txt;\
                             742:realkey:ctrl+v;762:field:18.field.txt;\
                             770:touchdown:textbox:E-posta:40;810:touchup:textbox:E-posta:40;\
                             822:toolbar:19.toolbar.txt;826:realtoolbarclick:Kopyala;846:clipboard:20.clipboard.txt;\
                             852:outsidecopy:pano;872:clipboard:21.clipboard.txt;\
                             880:touchdown:textbox:E-posta:40;920:touchup:textbox:E-posta:40;\
                             932:toolbar:22.toolbar.txt;936:realtoolbarclick:Yapıştır;960:field:23.field.txt"
                    .to_string();
                Ok(Run {
                    app: app_of("showcase"),
                    script: s,
                    web: Some((web, drive)),
                    fonts: workspace.join("examples/showcase/fonts"),
                    shots: vec!["00.png", "01.png", "02.png"],
                    // (Roles, names, places and states; the places after the page was dragged up as it moved.)
                    aria: vec![
                        (
                            "00.aria.txt",
                            vec![
                                "button \"Koyu tema\" @296,40 40x40",
                                "textbox \"Arama Ara Şehir ara\" @36,152 368x56",
                                "checkbox \"Üst\" @36,504 56x32 aria-checked=true",
                                "combobox \"Meyve\" @36,720 368x57",
                                "tab \"Material\" @330,795 110x65 aria-posinset=4 aria-selected=true aria-setsize=4",
                                "radio \"Öğle\" … aria-checked=true aria-posinset=2 aria-setsize=3",
                                "switch \"Hatırlatmalar\" … aria-checked=true",
                                "slider \"Aralık başlangıcı\" … aria-valuemax=800 aria-valuemin=0 aria-valuenow=200",
                                "checkbox \"\" … aria-checked=mixed",
                                "textbox \"Kilitli Müşteri no (enabled = false) … aria-disabled=true",
                                "listitem \"Satır 1\" … aria-setsize=40",
                                "img \"Tutamak\"",
                                "button \"Arşivle\" (custom action)",
                                "region \"Gezinme menüsü\"",
                            ],
                        ),
                        (
                            "01.aria.txt",
                            vec![
                                "combobox \"Meyve\" @36,156 368x57",
                                "button \"Tarih seç\" @36,401 126x40",
                                "checkbox \"12 saat\" @170,569 81x32 aria-checked=false",
                                "tab \"Material\" @330,795 110x65 aria-posinset=4 aria-selected=true",
                            ],
                        ),
                        (
                            "02.aria.txt",
                            vec!["button \"Tarih seç\" @36,401 126x40", "tab \"Material\" @330,795 110x65"],
                        ),
                        (
                            "03.aria.txt",
                            vec![
                                "none \"\" @",
                                "  textbox \"E-posta E-posta … value=\"ali@ornek.com\" (text area) focused",
                            ],
                        ),
                        (
                            "04.aria.txt",
                            vec![
                                "  textbox \"Şifre Şifre … value=\"•••••\" (password input) focused",
                                "textbox \"E-posta E-posta",
                            ],
                        ),
                        (
                            "05.aria.txt",
                            vec!["\"Ayşe: Toplantı yarın 10'da Son eylem: okundu\"", "polite: 2 okunmamış ileti"],
                        ),
                        ("03.watch.txt", vec!["attribute writes: 0", "blurs: 0"]),
                        ("06.toolbar.txt", vec!["toolbar shown: Kopyala | Yapıştır | Kes | Tümünü seç"]),
                        ("07.toolbar.txt", vec!["toolbar shown: Kopyala | Yapıştır | Kes | Tümünü seç"]),
                        ("08.aria.txt", vec!["  textbox \"E-posta E-posta … value=\"ali@ali.tr\" (text area) focused"]),
                        ("08.watch.txt", vec!["attribute writes: 0", "blurs: 0"]),
                        // (the composition: UTF-16 offsets)
                        ("09.field.txt", vec!["text=\"ali@ali.trか\" selection=11,11 composition=10,11"]),
                        ("10.field.txt", vec!["text=\"ali@ali.trかな\" selection=12,12 composition=10,12"]),
                        ("11.field.txt", vec!["text=\"ali@ali.trかんな\" selection=11,11 composition=10,13"]),
                        ("12.field.txt", vec!["text=\"ali@ali.tr仮名\" selection=12,12 composition=none"]),
                        ("13.field.txt", vec!["text=\"ali@ali.tr仮名あ\" selection=13,13 composition=12,13"]),
                        ("14.field.txt", vec!["text=\"ali@ali.tr仮名\" selection=12,12 composition=none"]),
                        ("14.aria.txt", vec!["  textbox \"E-posta E-posta … value=\"ali@ali.tr仮名\" (text area) focused"]),
                        // (the clipboard)
                        ("15.field.txt", vec!["text=\"ali@ali.tr仮名\" selection=0,12 composition=none"]),
                        ("16.clipboard.txt", vec!["clipboard: \"ali@ali.tr仮名\""]),
                        ("17.clipboard.txt", vec!["clipboard: \"dış@pano.tr\""]),
                        ("18.field.txt", vec!["text=\"dış@pano.tr\" selection=11,11 composition=none"]),
                        ("19.toolbar.txt", vec!["toolbar shown: Kopyala | Yapıştır | Kes | Tümünü seç"]),
                        ("20.clipboard.txt", vec!["clipboard: \"dış\""]),
                        ("21.clipboard.txt", vec!["clipboard: \"pano\""]),
                        ("22.toolbar.txt", vec!["toolbar shown: Kopyala | Yapıştır | Kes | Tümünü seç"]),
                        ("23.field.txt", vec!["text=\"pano@pano.tr\" selection=4,4 composition=none"]),
                    ],
                    extra: vec![],
                })
            }
            // (stage 20) The tab's session: the Counter's count (`remember_saveable`) kept in sessionStorage as the
            // page goes, back after a reload; not in a new tab (its sessionStorage its own). Clicked twice, the page
            // reloaded (the drive's actions after it `KOMPOZ_WEB_DRIVE_RELOADED`'s), the count read; then a new tab
            // opened by the browser (drive.rs), the count read there. No native run: nothing to compare.
            "session" => {
                let script = "resize 360 480;wait 400";
                Ok(Run {
                    app: WebApp { name: "counter-session".into(), ..app_of("counter") },
                    script: script.into(),
                    web: Some((script.into(), "30:click:70,70;40:click:70,70;60:aria:s1.aria.txt;70:reload".into())),
                    fonts: workspace.join("crates/core/kompoz-platform/src/web/fonts"),
                    shots: vec![],
                    aria: vec![
                        ("s1.aria.txt", vec!["\"Sayaç: 2\""]),
                        ("s2.aria.txt", vec!["\"Sayaç: 2\""]),
                        ("s3.aria.txt", vec!["\"Sayaç: 0\""]),
                    ],
                    extra: vec![
                        ("KOMPOZ_WEB_DRIVE_RELOADED", "40:aria:s2.aria.txt;50:newtab".into()),
                        ("KOMPOZ_WEB_DRIVE_NEWTAB", "40:aria:s3.aria.txt;50:end".into()),
                    ],
                })
            }
            other => Err(format!("web test: no script for {other} (counter, showcase, session)")),
        })
        .collect()
}

/// What both runs share: the script, the scale, the language and direction, the time zone, no desktop colors,
/// validation on.
fn environment(script: &str) -> Vec<(String, String)> {
    [
        ("KOMPOZ_SCRIPT", script),
        ("KOMPOZ_SCALE", "1"),
        ("KOMPOZ_LANGUAGE", "tr"),
        ("KOMPOZ_LAYOUT_DIRECTION", "ltr"),
        ("LANG", "tr_TR.UTF-8"),
        ("TZ", "Europe/Istanbul"),
        ("KOMPOZ_NO_DESKTOP_ACCENT", "1"),
        ("KOMPOZ_NO_WALLPAPER_COLORS", "1"),
        ("KOMPOZ_GPU_VALIDATION", "1"),
    ]
    .iter()
    .map(|(n, v)| (n.to_string(), v.to_string()))
    .collect()
}

/// A fontconfig configuration of only `fonts` (sans-serif Noto Sans, monospace Noto Sans Mono where it is there).
fn write_fontconfig(dir: &Path, fonts: &Path) -> Result<PathBuf, String> {
    let path = dir.join("fonts.conf");
    let alias = |generic: &str, family: &str| {
        format!(
            "  <alias binding=\"strong\"><family>{generic}</family><prefer><family>{family}</family></prefer></alias>\n"
        )
    };
    let conf = format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n<fontconfig>\n  <dir>{}</dir>\n  \
         <cachedir>{}</cachedir>\n{}{}{}</fontconfig>\n",
        fonts.display(),
        dir.join("fontconfig-cache").display(),
        alias("sans-serif", "Noto Sans"),
        alias("serif", "Noto Sans"),
        alias("monospace", "Noto Sans Mono"),
    );
    std::fs::write(&path, conf).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Mesa's lavapipe's ICD file.
fn lavapipe() -> Option<PathBuf> {
    let dir = Path::new("/usr/share/vulkan/icd.d");
    ["lvp_icd.json".to_string(), format!("lvp_icd.{}.json", std::env::consts::ARCH)]
        .iter()
        .map(|name| dir.join(name))
        .find(|p| p.exists())
}

/// The app run headless natively by `run`'s script in `dir`.
fn run_native(binary: &Path, run: &Run, dir: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let fontconfig = write_fontconfig(dir, &run.fonts)?;
    let mut command = Command::new(binary);
    if std::env::var_os("VK_DRIVER_FILES").is_none() && std::env::var_os("VK_ICD_FILENAMES").is_none() {
        command.env("VK_DRIVER_FILES", lavapipe().ok_or("no lavapipe (/usr/share/vulkan/icd.d/lvp_icd*.json)")?);
    }
    let output = command
        .current_dir(dir)
        .envs(environment(&run.script))
        .env("KOMPOZ_HEADLESS", "1")
        .env("FONTCONFIG_FILE", fontconfig)
        .env_remove("KOMPOZ_STATE_FILE")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("{}: {e}", binary.display()))?;
    let log = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() || log.contains("GPU validation") {
        return Err(format!("web test: the native run of {} failed ({}):\n{log}", run.app.name, output.status));
    }
    Ok(())
}

/// The app run in the browser by `run`'s script; its shots land in `dir`.
fn run_web(dist: &Path, run: &Run, dir: &Path, engine: Browser, gpu: bool) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("the server: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (sender, messages) = mpsc::channel();
    let (dist, out) = (dist.to_path_buf(), dir.to_path_buf());
    std::thread::spawn(move || serve(listener, dist, out, sender));
    let (script, drive) = run.web.clone().unwrap_or_else(|| (run.script.clone(), String::new()));
    // (stage 20) Chrome in Turkish, the user's own language, asking websites for English (as a phone's Chrome may
    // keep the content languages it began with): the app's language the browser's, not the page's query's — the
    // framework's texts (the text toolbar's, the mirror's names) in Turkish from the browser alone. The other
    // browsers take it from the query (`LANG`, `KOMPOZ_LANGUAGE`).
    let languages = (engine == Browser::Chrome).then_some(TURKISH_CHROME);
    let mut query: Vec<String> = environment(&script)
        .iter()
        .filter(|(n, _)| languages.is_none() || !matches!(n.as_str(), "KOMPOZ_LANGUAGE" | "LANG"))
        .map(|(n, v)| format!("{n}={}", percent_encoded(v)))
        .collect();
    query.push("KOMPOZ_WEB_REPORT=1".into());
    if !drive.is_empty() {
        query.push(format!("KOMPOZ_WEB_DRIVE={}", percent_encoded(&drive)));
    }
    query.extend(run.extra.iter().map(|(name, value)| format!("{name}={}", percent_encoded(value))));
    let url = format!("http://127.0.0.1:{port}/?{}", query.join("&"));
    watch_page(&run.app.name, &url, messages, dir, engine, gpu, languages)
}

/// The browser `web test` runs the apps in: Turkish its own language, English the one it asks websites for.
const TURKISH_CHROME: BrowserLanguages = BrowserLanguages { own: "tr_TR.UTF-8", own_tag: "tr", content: "en-US,en" };

/// A page's log read for a browser without WebGPU (WebKit on Linux; Safari before 26): the app can't start there,
/// and its page must say why (app.js's `stopped`, sent as a `page: ` line).
#[derive(Default)]
struct NoWebGpu {
    seen: bool,
    said: bool,
}

impl NoWebGpu {
    fn see(&mut self, line: &str) {
        self.seen |= line.starts_with("kompoz: no WebGPU: ");
        self.said |= line.starts_with("page: This browser can't show this app: it has no WebGPU");
    }

    /// Why the app didn't run, where it was this.
    fn why(&self, engine: Browser) -> Option<String> {
        self.seen.then(|| {
            let said = if self.said { "the page says why" } else { "and the page doesn't say why" };
            format!("{} has no WebGPU here: the app can't start ({said})", engine.name())
        })
    }
}

fn watch_page(
    name: &str,
    url: &str,
    messages: mpsc::Receiver<Message>,
    dir: &Path,
    engine: Browser,
    gpu: bool,
    languages: Option<BrowserLanguages>,
) -> Result<(), String> {
    let mut browser = engine.open_in(dir, url, gpu, languages)?;
    println!("web: {name} in {}: {url}", engine.name());
    let timeout = std::env::var("KOMPOZ_WEB_TIMEOUT").ok().and_then(|s| s.parse().ok()).unwrap_or(900u64);
    let deadline = Instant::now() + Duration::from_secs(timeout);
    let mut validation = false;
    let mut no_webgpu = NoWebGpu::default();
    let result = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break Err(format!("web test: {name} didn't end in {timeout} s"));
        }
        match messages.recv_timeout(left.min(Duration::from_secs(1))) {
            Ok(Message::Line(line)) => {
                no_webgpu.see(&line);
                validation |= line.contains("GPU validation") || line.contains("WebGPU:");
                println!("  {line}");
            }
            Ok(Message::Done(0)) => break Ok(()),
            Ok(Message::Done(code)) => {
                break Err(match no_webgpu.why(engine) {
                    Some(why) => format!("web test: {name}: {why}"),
                    None => format!("web test: {name} ended with {code}"),
                });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(Some(status)) = browser.try_wait() {
                    break Err(format!(
                        "web test: the browser exited ({status}) (its output: {})",
                        dir.join("browser.log").display()
                    ));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break Err("web test: the server stopped".into()),
        }
    };
    // (Firefox closed through its protocol first, where it has it: a Flatpak's isn't the process started)
    if engine == Browser::Firefox && crate::bidi::close(dir) {
        let until = Instant::now() + Duration::from_secs(30);
        while Instant::now() < until && matches!(browser.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    crate::devtools::forget();
    let _ = browser.kill();
    let _ = browser.wait();
    result?;
    if validation {
        return Err(format!("web test: {name}: WebGPU reported errors (above)"));
    }
    Ok(())
}

/// `media-check`: the media player's engine on the web (a `<video>` per session, its frames copied into the WebGPU
/// content) checked by the showcase's check (`KOMPOZ_MEDIA_CHECK=1`, its src/media_check.rs: the bundled clips) in a
/// headless browser, its log followed to its verdict and its end. The page's server also serves the clip at
/// `/media/auth/` only to a request with the check's header, and a server of another origin (another port) serves
/// it at `/media/cors/` with CORS and at `/media/plain/` without (and the media tests' HDR clips: the check's HDR step,
/// the display said to be HDR, KOMPOZ_HDR=1: the canvas HDR while the HDR clip's frame shows).
fn media_check(workspace: &Path, engine: Browser, release: bool, software: bool) -> Result<(), String> {
    let app = app_of("showcase");
    let dist = build_dist(workspace, &app, release)?;
    // (stage 18) The threaded decoding module and the decoding benchmark's page (xtask/web-bench), for the pass on a
    // cross-origin isolated page
    put_threads(workspace, &app, &dist, release, true)?;
    for (name, text) in [
        ("decode-bench.html", include_str!("../web-bench/decode-bench.html")),
        ("decode-bench.js", include_str!("../web-bench/decode-bench.js")),
    ] {
        std::fs::write(dist.join(name), text).map_err(|e| format!("{name}: {e}"))?;
    }
    let dir = workspace.join("target/web-test/media-check");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let clips = workspace.join("examples/showcase/kompozResources/files/video");
    let _ = MEDIA_FIXTURES.set(clips);
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("the server: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let other = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("the other origin's server: {e}"))?;
    let other_port = other.local_addr().map_err(|e| e.to_string())?.port();
    let isolated = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("the isolated page's server: {e}"))?;
    let isolated_port = isolated.local_addr().map_err(|e| e.to_string())?.port();
    let (sender, messages) = mpsc::channel();
    let (d, out) = (dist.clone(), dir.clone());
    let to_isolated = sender.clone();
    std::thread::spawn(move || serve(listener, d, out, sender));
    let (d, out) = (dist.clone(), dir.clone());
    std::thread::spawn(move || serve_isolated(isolated, d, out, to_isolated, None, true));
    std::thread::spawn(move || serve_other_origin(other));
    // (stage 17 V6a) The adaptive stream fixtures, by the Android check's server (the header asked for on every
    // request, each answer a little late, `/__stop`), from another origin: KompozR's stream player's requests with CORS.
    // A server for each pass: the full check's stream steps stop theirs (its downloads played with the server
    // stopped), and a later pass asks its own.
    use crate::android::media::{Files, Seen, server};
    let streams = workspace.join("crates/libs/kompoz-media/tests/media/streams");
    let stream_server = || {
        server(
            Files::Folder(streams.clone()),
            std::sync::Arc::new(Seen::default()),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        )
    };
    // (stage 18) The pictures KompozR decodes: with WebCodecs where the browser has it (the full check's), then with
    // KompozR's decoders in the module. The decoding worker's steps: the streams of tests/media/streams/sw-*, the
    // HDR10 VP9 clip (WebCodecs' frames' colours), a stored download served once (played offline), and a large 1080p
    // clip made here with the local FFmpeg where there is one (read by ranges: the other origin's log of what it sent
    // checked after the pass; the page's thread kept free while it plays).
    let big = big_fixture(workspace);
    let big_sound = big_sound_fixture(workspace);
    let big_ogv = big_ogv_fixture(workspace);
    let _ = BIG_FIXTURES.set(workspace.join("target/web-test/media-big"));
    let software_at = format!("KOMPOZ_MEDIA_SOFTWARE=http://127.0.0.1:{other_port}/media/cors/");
    let worker_steps = |d: &str| -> Result<String, String> {
        let stream_port = stream_server()?;
        let mut at = format!(
            "&KOMPOZ_MEDIA_STREAMS=http://127.0.0.1:{stream_port}&KOMPOZ_MEDIA_HDR=http://127.0.0.1:{other_port}/media/cors/vp9-hdr10.webm&KOMPOZ_MEDIA_ONCE=http://127.0.0.1:{other_port}/media/once/sw-theora.ogv?pass={d}"
        );
        if big.is_some() {
            at.push_str(&format!("&KOMPOZ_MEDIA_BIG=http://127.0.0.1:{other_port}/media/cors/sw-big.webm?pass={d}"));
        }
        if big_ogv.is_some() {
            at.push_str(&format!("&KOMPOZ_MEDIA_BIG_OGV=http://127.0.0.1:{other_port}/media/cors/sw-big.ogv?pass={d}"));
        }
        if big_sound.is_some() {
            at.push_str(&format!(
                "&KOMPOZ_MEDIA_BIG_SOUND=http://127.0.0.1:{other_port}/media/cors/sw-big-sound.ogg?pass={d}"
            ));
        }
        Ok(at)
    };
    let mut passes: Vec<String> = if software {
        ["webcodecs", "wasm"]
            .iter()
            // (with KompozR's decoders, the sound KompozR's too)
            .map(|d| {
                Ok(format!(
                    "http://127.0.0.1:{port}/?KOMPOZ_MEDIA_CHECK=software&KOMPOZ_WEB_REPORT=1&{software_at}&KOMPOZ_WEB_VIDEO_DECODER={d}{}{}",
                    if *d == "wasm" { "&KOMPOZ_WEB_SOUND_DECODER=wasm" } else { "" },
                    worker_steps(d)?
                ))
            })
            .collect::<Result<_, String>>()?
    } else {
        vec![
            format!(
                "http://127.0.0.1:{port}/?KOMPOZ_MEDIA_CHECK=1&KOMPOZ_WEB_REPORT=1&KOMPOZ_MEDIA_ORIGIN=http://127.0.0.1:{other_port}\
                 &KOMPOZ_MEDIA_STREAMS=http://127.0.0.1:{}\
                 &KOMPOZ_HDR=1&KOMPOZ_MEDIA_HDR=http://127.0.0.1:{other_port}/media/cors/vp9-hdr10.webm\
                 &KOMPOZ_MEDIA_ADVANCED=http://127.0.0.1:{other_port}/media/cors/&{software_at}",
                stream_server()?
            ),
            format!(
                "http://127.0.0.1:{port}/?KOMPOZ_MEDIA_CHECK=software&KOMPOZ_WEB_REPORT=1&{software_at}\
                 &KOMPOZ_WEB_VIDEO_DECODER=wasm&KOMPOZ_WEB_SOUND_DECODER=wasm{}",
                worker_steps("wasm")?
            ),
        ]
    };
    // (stage 18) The page cross-origin isolated: KompozR's decoders in the threaded module, on several threads; then
    // the decoding benchmark there (the large clip decoded flat out on one thread and on several)
    passes.push(format!(
        "http://127.0.0.1:{isolated_port}/?KOMPOZ_MEDIA_CHECK=software&KOMPOZ_WEB_REPORT=1&{software_at}\
         &KOMPOZ_WEB_VIDEO_DECODER=wasm&KOMPOZ_WEB_THREADS=1{}",
        worker_steps("isolated")?
    ));
    if big.is_some() {
        passes.push(format!(
            "http://127.0.0.1:{isolated_port}/decode-bench.html?clip=http://127.0.0.1:{other_port}/media/cors/sw-big.webm"
        ));
    }
    // (A browser without WebGPU — WebKit on Linux — starts no app: the app's passes stop at the first, the decoding
    // benchmark, which draws nothing, still runs; the check fails after it.)
    let mut no_webgpu: Option<String> = None;
    for url in passes {
        let bench = url.contains("decode-bench");
        if no_webgpu.is_some() && !bench {
            continue;
        }
        match media_check_pass(&dir, &url, engine, &messages) {
            Err(why) if !bench && why.contains("has no WebGPU here") => {
                println!("{why}: the passes of the app not run");
                no_webgpu = Some(why);
                continue;
            }
            passed => passed?,
        }
        // (stage 18) The large clip, the large sound and the large Ogg Theora file read by ranges: less than half of
        // each sent for its start and a seek near its end (the page's probe of its first and last MiB included). The
        // browser's element, where it plays the sound, reads too, by open ranges (`bytes=N-`, read as it buffers,
        // dropped when it seeks): told apart, not KompozR's reading.
        for (file, variable, name) in [
            (&big, "KOMPOZ_MEDIA_BIG=", "sw-big.webm"),
            (&big_sound, "KOMPOZ_MEDIA_BIG_SOUND=", "sw-big-sound.ogg"),
            (&big_ogv, "KOMPOZ_MEDIA_BIG_OGV=", "sw-big.ogv"),
        ] {
            let Some(file) = file else { continue };
            let Some(pass) = url.split(variable).nth(1).and_then(|u| u.split("pass=").nth(1)) else { continue };
            let pass = pass.split('&').next().unwrap_or(pass);
            let size = std::fs::metadata(file).map_or(0, |m| m.len());
            let path = format!("/media/cors/{name}?pass={pass}");
            let (requests, sent, open_requests, open_sent) = served_by_kind(&path);
            println!(
                "web: {name} ({pass}): KompozR's reading {requests} requests, {sent} of its {size} bytes sent; the \
                 browser's element {open_requests} open ranges, {open_sent} bytes (as it buffers its sound)"
            );
            if requests == 0 || sent * 2 > size {
                for (p, range, n) in RANGES.lock().unwrap_or_else(|e| e.into_inner()).iter() {
                    if *p == path {
                        println!("web:   {range} → {n} bytes");
                    }
                }
                return Err(format!(
                    "web: {name} was read by {requests} requests, {sent} of its {size} bytes: not by ranges"
                ));
            }
        }
    }
    no_webgpu.map_or(Ok(()), Err)
}

/// (stage 18) The large Ogg Theora file of the ranged reading's step: two minutes of FFmpeg's `testsrc2` at 640 × 360,
/// 15 fps, a key frame every 2 s, with pink noise as Vorbis — made once in target/web-test/media-big with the local
/// FFmpeg; none without it.
fn big_ogv_fixture(workspace: &Path) -> Option<PathBuf> {
    let dir = workspace.join("target/web-test/media-big");
    let file = dir.join("sw-big.ogv");
    if file.exists() {
        return Some(file);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let partial = dir.join("partial.ogv");
    println!("web: making the large Ogg Theora file with FFmpeg (once): {}", file.display());
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=640x360:r=15:d=120"])
        .args(["-f", "lavfi", "-i", "anoisesrc=d=120:c=pink:r=48000:a=0.2"])
        .args(["-c:v", "libtheora", "-q:v", "6", "-g", "30", "-c:a", "libvorbis", "-q:a", "4"])
        .arg(&partial)
        .status();
    match made {
        Ok(s) if s.success() => std::fs::rename(&partial, &file).ok().map(|_| file),
        _ => {
            println!("web: no FFmpeg to make the large Ogg Theora file: its ranged reading's step not run");
            None
        }
    }
}

/// (stage 18) The large sound of the ranged reading's step: ten minutes of Ogg Vorbis, a tone on the left whose pitch
/// steps each second and noise on the right (a recording's bitrate), some 13 MB — made once in
/// target/web-test/media-big with the local FFmpeg; none without it.
fn big_sound_fixture(workspace: &Path) -> Option<PathBuf> {
    let dir = workspace.join("target/web-test/media-big");
    let file = dir.join("sw-big-sound.ogg");
    if file.exists() {
        return Some(file);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let partial = dir.join("partial-sound.ogg");
    println!("web: making the large sound with FFmpeg (once): {}", file.display());
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi"])
        .args(["-i", "aevalsrc=0.5*sin(2*PI*t*(200+floor(t)))|0.3*(random(0)*2-1):s=48000:d=600"])
        .args(["-c:a", "libvorbis", "-q:a", "6"])
        .arg(&partial)
        .status();
    match made {
        Ok(s) if s.success() => std::fs::rename(&partial, &file).ok().map(|_| file),
        _ => {
            println!("web: no FFmpeg to make the large sound: its ranged reading's step not run");
            None
        }
    }
}

/// (stage 18) Where the large clip is (served at `/media/cors/sw-big.webm`).
static BIG_FIXTURES: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// (stage 18) The large clip of the ranged reading's step: 1920 × 1080, 30 fps, 40 s of FFmpeg's `testsrc2`, VP9 (a
/// key frame a second), some 20 MB — made once in target/web-test/media-big with the local FFmpeg; none without it.
fn big_fixture(workspace: &Path) -> Option<PathBuf> {
    let dir = workspace.join("target/web-test/media-big");
    let file = dir.join("sw-big.webm");
    if file.exists() {
        return Some(file);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let partial = dir.join("partial.webm");
    println!("web: making the large clip with FFmpeg (once): {}", file.display());
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1920x1080:r=30:d=40"])
        .args(["-c:v", "libvpx-vp9", "-b:v", "4M", "-g", "30", "-deadline", "realtime", "-cpu-used", "8"])
        .args(["-row-mt", "1", "-threads", "4"])
        .arg(&partial)
        .status();
    match made {
        Ok(s) if s.success() => std::fs::rename(&partial, &file).ok().map(|_| file),
        _ => {
            println!("web: no FFmpeg to make the large clip: the ranged reading's step not run");
            None
        }
    }
}

/// (stage 18) The other origin's log: requests and bytes sent, by path (with its query).
static SERVED: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(Vec::new());

/// (stage 18) The ranges asked of the other origin, by path, and the bytes sent each (what a failed check shows).
static RANGES: std::sync::Mutex<Vec<(String, String, u64)>> = std::sync::Mutex::new(Vec::new());

/// How many requests of `path` the other origin answered, and how many bytes of the file it sent them: those with a
/// range that has an end (or none: the whole file) — KompozR's reading —, then those with an open range (`bytes=N-`:
/// a browser's element's).
fn served_by_kind(path: &str) -> (usize, u64, usize, u64) {
    let log = RANGES.lock().unwrap_or_else(|e| e.into_inner());
    let (mut closed, mut closed_sent, mut open, mut open_sent) = (0, 0, 0, 0);
    for (_, range, n) in log.iter().filter(|(p, _, _)| p == path) {
        if range.ends_with(", None))") {
            open += 1;
            open_sent += n;
        } else {
            closed += 1;
            closed_sent += n;
        }
    }
    (closed, closed_sent, open, open_sent)
}

/// The crash reports in a browser profile of `dir`'s (Firefox's `minidumps`, Chrome's `Crashpad/reports`): their
/// names.
fn crash_reports(dir: &Path) -> Vec<String> {
    ["firefox-profile/minidumps", "chrome-profile/Crashpad/reports", "chrome-profile/Crashpad/pending"]
        .iter()
        .filter_map(|sub| std::fs::read_dir(dir.join(sub)).ok())
        .flatten()
        .flatten()
        .map(|e| e.path().display().to_string())
        .collect()
}

/// How long a pass of the media check's page may take, s (the full one takes some 140 s on a desktop, 20 of them its
/// first step's wait for a fresh Firefox profile's H.264 decoder: the lines' times tell).
const MEDIA_PASS_S: u64 = 300;

/// A run of the media check's page at `url`, followed to its verdict and its end (each line with the seconds since
/// the page was opened).
fn media_check_pass(dir: &Path, url: &str, engine: Browser, messages: &mpsc::Receiver<Message>) -> Result<(), String> {
    let mut browser = engine.open(dir, url, false)?;
    println!("web: media check in {}: {url}", engine.name());
    let opened = Instant::now();
    let deadline = opened + Duration::from_secs(MEDIA_PASS_S);
    let mut passed = false;
    let mut hdr_shown = false;
    // (stage 18) KompozR's decoders' pictures decoded off the page's thread; on several threads (the isolated pass)
    let mut in_worker = false;
    let mut on_threads = false;
    // (stage 18) KompozR's sound decoded off the page's thread too (the software passes' sound-only file's)
    let mut sound_in_worker = false;
    let mut no_webgpu = NoWebGpu::default();
    let mut last_line = opened;
    let result = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            // (what tells a page frozen or gone from a step waiting: the page's last line — its loop tells it goes
            // on every 20 s —, the browser, its crash reports)
            let browser_state = match browser.try_wait() {
                Ok(Some(status)) => format!("the browser exited ({status})"),
                _ => "the browser still runs".to_string(),
            };
            let reports = crash_reports(dir);
            break Err(format!(
                "web: the media check didn't end in {MEDIA_PASS_S} s (its last line {} s before; {browser_state}; \
                 {})",
                last_line.elapsed().as_secs(),
                if reports.is_empty() {
                    "no crash report".to_string()
                } else {
                    format!("crash reports: {}", reports.join(", "))
                }
            ));
        }
        match messages.recv_timeout(left.min(Duration::from_secs(1))) {
            Ok(Message::Line(line)) => {
                last_line = Instant::now();
                no_webgpu.see(&line);
                passed |= line.contains("kompoz: media check: passed");
                in_worker |= line.contains("in the decoding worker");
                sound_in_worker |= line.contains("KompozR's, decoded in the decoding worker");
                on_threads |= line.contains("the decoding worker decodes on up to") && !line.contains("up to 1 thread");
                hdr_shown |= line.contains("the canvas HDR while it shows");
                println!("  [{:3}s] {line}", opened.elapsed().as_secs());
            }
            Ok(Message::Done(_)) => {
                break if let (false, Some(why)) = (passed, no_webgpu.why(engine)) {
                    Err(format!("web: the media check: {why}"))
                } else if !passed {
                    Err("web: the media check didn't pass (above)".to_string())
                } else if url.contains("KOMPOZ_MEDIA_CHECK=software") && !in_worker {
                    Err("web: no picture was decoded in the decoding worker (above)".to_string())
                } else if url.contains("KOMPOZ_MEDIA_CHECK=software") && !sound_in_worker {
                    Err("web: KompozR's sound wasn't decoded in the decoding worker (above)".to_string())
                } else if url.contains("KOMPOZ_WEB_THREADS=1") && !on_threads {
                    Err("web: the isolated page's decoding worker didn't decode on threads (above)".to_string())
                } else if engine == Browser::Chrome
                    && !hdr_shown
                    && !url.contains("KOMPOZ_MEDIA_CHECK=software")
                    && !url.contains("decode-bench")
                {
                    // (Chrome has HDR canvases and tells an element's transfer: its HDR step must have shown it)
                    Err("web: Chrome didn't show the HDR clip in HDR (above)".to_string())
                } else {
                    Ok(())
                };
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(Some(status)) = browser.try_wait() {
                    break Err(format!("web: the browser exited ({status})"));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break Err("web: the server stopped".into()),
        }
    };
    let _ = browser.kill();
    let _ = browser.wait();
    result
}

/// Where the media check's clips are (served at `/media/auth/<name>` by the page's server once set).
static MEDIA_FIXTURES: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// A clip of the media check's by its name (no other path), with its type.
fn media_fixture(name: &str) -> Option<(Vec<u8>, &'static str)> {
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return None;
    }
    // (the showcase's clips, else the media tests' — the HDR clips —)
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/libs/kompoz-media/tests/media");
    let bytes = std::fs::read(MEDIA_FIXTURES.get()?.join(name))
        .or_else(|_| std::fs::read(tests.join(name)))
        .or_else(|e| BIG_FIXTURES.get().map_or(Err(e), |big| std::fs::read(big.join(name))))
        .ok()?;
    let kind = match name.rsplit('.').next() {
        Some("mkv") => "video/x-matroska",
        Some("webm") => "video/webm",
        Some("ogv") => "video/ogg",
        Some("ogg") => "audio/ogg",
        Some("ivf") => "video/x-ivf",
        Some("mp4") => "video/mp4",
        Some("vtt") => "text/vtt",
        _ => "application/octet-stream",
    };
    Some((bytes, kind))
}

/// An HTTP response with extra header lines (each ending in CRLF).
fn respond_with(stream: &mut TcpStream, status: &str, kind: &str, extra: &str, content: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{extra}\
         Connection: close\r\n\r\n",
        content.len()
    )?;
    stream.write_all(content)
}

/// The media check's other origin: the clips at `/media/cors/<name>` with CORS (any origin), at `/media/plain/<name>`
/// without; a byte range asked for answered as one (stage 18: a media element seeks with them). (stage 18) What it
/// sent logged (`SERVED`); `/media/once/<name>` serves a clip with CORS once (a download of it), then never again (its
/// stored copy played offline).
fn serve_other_origin(listener: TcpListener) {
    // (each request on a thread of its own: a media element's long answer, read as it buffers, holds up no other)
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        std::thread::spawn(move || {
            let end = stream.try_clone().ok();
            answer_other_origin(stream);
            if let Some(end) = end {
                end_connection(&end);
            }
        });
    }
}

/// A request of the other origin's answered (see [`serve_other_origin`]).
fn answer_other_origin(mut stream: TcpStream) {
    {
        let Ok(read) = stream.try_clone() else { return };
        let mut reader = BufReader::new(read);
        let mut request = String::new();
        if reader.read_line(&mut request).is_err() {
            return;
        }
        // (stage 18) A range asked for (`Range: bytes=a-b`): what a media element seeks with before it has the whole
        // file
        let mut range: Option<(u64, Option<u64>)> = None;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).map_or(true, |n| n == 0) || header.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':')
                && name.trim().eq_ignore_ascii_case("range")
                && let Some((a, b)) = value.trim().strip_prefix("bytes=").and_then(|r| r.split_once('-'))
                && let Ok(a) = a.trim().parse::<u64>()
            {
                range = Some((a, b.trim().parse::<u64>().ok()));
            }
        }
        let mut parts = request.split_whitespace();
        let (method, full) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
        let path = full.split('?').next().unwrap_or(full);
        // (a clip served once: then gone)
        let once = path.strip_prefix("/media/once/").and_then(|name| {
            let mut log = SERVED.lock().unwrap_or_else(|e| e.into_inner());
            if method == "GET" && !log.iter().any(|(p, _)| p == full) {
                log.push((full.to_string(), 0));
                media_fixture(name)
            } else {
                None
            }
        });
        let found = |prefix: &str| path.strip_prefix(prefix).and_then(media_fixture);
        // (and CORP: a cross-origin isolated page's element, which asks without CORS, may have it)
        let cors = "Access-Control-Allow-Origin: *\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length\r\n\
                    Accept-Ranges: bytes\r\nCross-Origin-Resource-Policy: cross-origin\r\n";
        let body = |bytes: Vec<u8>| if method == "HEAD" { Vec::new() } else { bytes };
        let answer = |stream: &mut TcpStream, kind: &str, extra: &str, bytes: Vec<u8>| {
            let len = bytes.len() as u64;
            // (what reached the client logged: an answer it stopped reading counts what it read)
            let counted = |stream: &mut TcpStream, status: &str, extra: &str, content: &[u8]| {
                let mut written = 0;
                let result = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
                     {extra}Connection: close\r\n\r\n",
                    content.len()
                )
                .and_then(|_| {
                    for chunk in content.chunks(64 * 1024) {
                        stream.write_all(chunk)?;
                        written += chunk.len();
                    }
                    Ok(())
                });
                SERVED.lock().unwrap_or_else(|e| e.into_inner()).push((full.to_string(), written as u64));
                RANGES.lock().unwrap_or_else(|e| e.into_inner()).push((
                    full.to_string(),
                    format!("{range:?}"),
                    written as u64,
                ));
                result
            };
            match range {
                Some((a, b)) if a < len => {
                    let b = b.unwrap_or(len - 1).min(len - 1).max(a);
                    let extra = format!("{extra}Content-Range: bytes {a}-{b}/{len}\r\n");
                    let part = body(bytes[a as usize..=b as usize].to_vec());
                    counted(stream, "206 Partial Content", &extra, &part)
                }
                Some(_) => respond_with(stream, "416 Range Not Satisfiable", kind, extra, b""),
                None => {
                    let all = body(bytes);
                    counted(stream, "200 OK", extra, &all)
                }
            }
        };
        let _ = match (found("/media/cors/").or(once), found("/media/plain/")) {
            (Some((bytes, kind)), _) => answer(&mut stream, kind, cors, bytes),
            (_, Some((bytes, kind))) => answer(&mut stream, kind, "Accept-Ranges: bytes\r\n", bytes),
            _ => respond_with(&mut stream, "404 Not Found", "text/plain", cors, b"not here"),
        };
    }
}

/// A page of the app's own origin for the WebView check (`/webview-echo?title=…`, its title the query's): a tall
/// page (to scroll) with a link to another such page, a fragment of its own, a form getting another page and a form
/// posting a field and a file to `/webview-echo` (which answers with the post's type and body); the `popstate`
/// events it hears kept (`window.pops`, each state as JSON).
fn webview_echo_page(title: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><meta charset=utf-8><title>{}</title><script>window.pops = []; \
         addEventListener('popstate', function (e) {{ pops.push(JSON.stringify(e.state)); }});</script></head>\
         <body style='margin: 0'><div style='height: 4000px'>\
         <a id=next href='/webview-echo?title=Sonraki'>next</a> <a id=frag href='#alt'>alt</a>\
         <form id=get action='/webview-echo'><input name=title value='Aranan'></form>\
         <form id=post method=post enctype=multipart/form-data action='/webview-echo'>\
         <input name=c value='\u{e7}'><input id=file type=file name=f></form>\
         <div id=alt style='margin-top: 2000px'>alt</div></div></body></html>",
        html_escaped(title)
    )
}

/// `s` as HTML text.
fn html_escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// `webview-check`: the WebView's engine on the web (an iframe over the canvas) checked by examples/webview's check
/// (`KOMPOZ_WEBVIEW_CHECK=1`) in a headless browser: its log followed to its verdict and its end.
fn webview_check(workspace: &Path, engine: Browser, release: bool) -> Result<(), String> {
    let app = app_of("webview");
    let dist = build_dist(workspace, &app, release)?;
    let dir = workspace.join("target/web-test/webview-check");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("the server: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (sender, messages) = mpsc::channel();
    let (d, out) = (dist.clone(), dir.clone());
    std::thread::spawn(move || serve(listener, d, out, sender));
    let url = format!("http://127.0.0.1:{port}/?KOMPOZ_WEBVIEW_CHECK=1&KOMPOZ_WEB_REPORT=1");
    let mut browser = engine.open(&dir, &url, false)?;
    println!("web: webview check in {}: {url}", engine.name());
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut passed = false;
    let mut no_webgpu = NoWebGpu::default();
    let result = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break Err("web: the webview check didn't end in 300 s".to_string());
        }
        match messages.recv_timeout(left.min(Duration::from_secs(1))) {
            Ok(Message::Line(line)) => {
                no_webgpu.see(&line);
                passed |= line.contains("kompoz: webview check: passed");
                println!("  {line}");
            }
            Ok(Message::Done(_)) => {
                break match (passed, no_webgpu.why(engine)) {
                    (true, _) => Ok(()),
                    (false, Some(why)) => Err(format!("web: the webview check: {why}")),
                    (false, None) => Err("web: the webview check didn't pass (above)".to_string()),
                };
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(Some(status)) = browser.try_wait() {
                    break Err(format!("web: the browser exited ({status})"));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break Err("web: the server stopped".into()),
        }
    };
    let _ = browser.kill();
    let _ = browser.wait();
    result
}

/// (stage 19) `notifications-check`: the page's notifications (kompoz-notifications' notifications.js's
/// `WebNotifications`: what the Notification API is given, and when) driven by xtask/src/web-notifications-check.js
/// in a headless browser, with a clock, timers and a Notification of its own: no app built, the page platform.js,
/// notifications.js and the check alone. (Also the page's turns while it
/// is hidden, a module of the check's asking for them.)
fn notifications_check(workspace: &Path, engine: Browser) -> Result<(), String> {
    let dir = workspace.join("target/web-test/notifications-check");
    let page = dir.join("page");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&page).map_err(|e| format!("{}: {e}", page.display()))?;
    let platform = workspace.join("crates/core/kompoz-platform/src/web/web.js");
    std::fs::copy(&platform, page.join("platform.js")).map_err(|e| format!("{}: {e}", platform.display()))?;
    let notifications = workspace.join("crates/libs/kompoz-notifications/src/web/notifications.js");
    std::fs::copy(&notifications, page.join("notifications.js"))
        .map_err(|e| format!("{}: {e}", notifications.display()))?;
    let written = [
        ("check.js", include_str!("web-notifications-check.js")),
        (
            "index.html",
            "<!DOCTYPE html><html><head><meta charset=utf-8><title>notifications check</title></head>\
             <body><script type=module src=check.js></script></body></html>",
        ),
    ];
    for (name, text) in written {
        std::fs::write(page.join(name), text).map_err(|e| format!("{name}: {e}"))?;
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("the server: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (sender, messages) = mpsc::channel();
    let (d, out) = (page.clone(), dir.clone());
    std::thread::spawn(move || serve(listener, d, out, sender));
    watch_page("notifications check", &format!("http://127.0.0.1:{port}/"), messages, &dir, engine, false, None)
        .map_err(|why| format!("web: the notifications check: {why}"))
}

/// The screen readers' mirror as the page dumped it: each file there, holding what it must.
fn check_aria(run: &Run, web: &Path) -> Vec<String> {
    let mut failures = Vec::new();
    for (file, wanted) in &run.aria {
        let dump = match std::fs::read_to_string(web.join(file)) {
            Ok(d) => d,
            Err(e) => {
                failures.push(format!("{}: the mirror's {file}: {e}", run.app.name));
                continue;
            }
        };
        // (A line holding the pieces between ` … `, in order.)
        let holds = |line: &str, wanted: &str| {
            let mut rest = line;
            wanted.split(" … ").all(|piece| match rest.find(piece) {
                Some(at) => {
                    rest = &rest[at + piece.len()..];
                    true
                }
                None => false,
            })
        };
        let missing: Vec<&str> = wanted.iter().copied().filter(|w| !dump.lines().any(|l| holds(l, w))).collect();
        if missing.is_empty() {
            println!("web: {}: the mirror's {file} as it must be", run.app.name);
        } else {
            failures.push(format!(
                "{}: the mirror's {file} has no line with {} (it is in {})",
                run.app.name,
                missing.iter().map(|m| format!("`{m}`")).collect::<Vec<_>>().join(", "),
                web.join(file).display()
            ));
        }
    }
    failures
}

/// The web run's shots against the native run's: the same size, every channel within [`TOLERANCE`]. What differs
/// kept beside the native ones.
fn compare(run: &Run, native: &Path, web: &Path, out: &Path) -> Vec<String> {
    let mut failures = Vec::new();
    for name in &run.shots {
        let read = |dir: &Path| -> Result<Picture, String> {
            let bytes = std::fs::read(dir.join(name)).map_err(|e| format!("{}: {e}", dir.join(name).display()))?;
            png::decode(&bytes).map_err(|e| format!("{name}: {e}"))
        };
        let (n, w) = match (read(native), read(web)) {
            (Ok(n), Ok(w)) => (n, w),
            (Err(e), _) | (_, Err(e)) => {
                failures.push(format!("{}: {e}", run.app.name));
                continue;
            }
        };
        if (n.width, n.height) != (w.width, w.height) {
            failures.push(format!(
                "{}: {name}: {}x{} on the web, {}x{} natively",
                run.app.name, w.width, w.height, n.width, n.height
            ));
            continue;
        }
        let (mut count, mut worst) = (0usize, 0i32);
        let mut diff = n.rgba.clone();
        for (i, (p, q)) in n.rgba.chunks(4).zip(w.rgba.chunks(4)).enumerate() {
            let m = p.iter().zip(q).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap_or(0);
            worst = worst.max(m);
            let d = &mut diff[i * 4..i * 4 + 4];
            if m > TOLERANCE {
                count += 1;
                d.copy_from_slice(&[255, 0, 80, 255]);
            } else {
                for c in d.iter_mut().take(3) {
                    *c = 255 - (255 - *c) / 4;
                }
            }
        }
        if count > 0 {
            let stem = name.trim_end_matches(".png");
            let _ = std::fs::write(out.join(format!("{stem}.native.png")), png::encode(&n));
            let _ = std::fs::write(out.join(format!("{stem}.web.png")), png::encode(&w));
            let _ = std::fs::write(
                out.join(format!("{stem}.diff.png")),
                png::encode(&Picture { width: n.width, height: n.height, rgba: diff }),
            );
            failures
                .push(format!("{}: {name}: {count} pixels off by more than {TOLERANCE} (worst {worst})", run.app.name));
        } else {
            println!("web: {}: {name} as natively (worst {worst})", run.app.name);
        }
    }
    failures
}

fn test(workspace: &Path, args: &[&str], names: &[&str], release: bool) -> Result<(), String> {
    let engine = Browser::of(args)?;
    let gpu = args.contains(&"--gpu");
    if let Some(unknown) =
        args.iter().find(|a| a.starts_with("--") && !["--firefox", "--webkit", "--gpu", "--release"].contains(a))
    {
        return Err(format!("web test: unknown option {unknown}"));
    }
    let mut failures = Vec::new();
    // (stage 19: the page's notifications, no app built for it)
    if let Err(why) = notifications_check(workspace, engine) {
        failures.push(why);
    }
    for run in runs(workspace, names)? {
        let dist = build_dist(workspace, &run.app, release)?;
        let out = workspace.join("target").join("web-test").join(&run.app.name);
        let (native, web) = (out.join("native"), out.join("web"));
        // (a run without shots has nothing to compare: no native run — the session's)
        if !run.shots.is_empty() {
            let native_binary = build_native(workspace, &run.app, release)?;
            run_native(&native_binary, &run, &native)?;
        }
        if let Err(why) = run_web(&dist, &run, &web, engine, gpu) {
            failures.push(why);
            continue;
        }
        failures.extend(compare(&run, &native, &web, &out));
        failures.extend(check_aria(&run, &web));
    }
    if failures.is_empty() {
        println!("web test: every shot as natively");
        Ok(())
    } else {
        Err(format!("web test:\n  {}", failures.join("\n  ")))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_page_loads_the_linked_libraries_javascript() {
        // (the app's graph as `cargo tree` lists it: a dev-dependency's crate, kompoz-test, isn't there)
        let metadata = kompoz_api_index::json::parse(
            r#"{"packages":[
                {"id":"app 0.1","name":"app","version":"0.1.0","manifest_path":"/w/app/Cargo.toml","metadata":null},
                {"id":"media 0.1","name":"kompoz-media","version":"0.1.0","manifest_path":"/w/media/Cargo.toml",
                 "metadata":{"kompoz":{"web":{"module":"src/web/media.js","files":["src/web/decoder-worker.js"]}}}},
                {"id":"session 0.1","name":"kompoz-media-session","version":"0.1.0",
                 "manifest_path":"/w/session/Cargo.toml","metadata":{"kompoz":{"web":{"module":"src/web/session.js"}}}},
                {"id":"test 0.1","name":"kompoz-test","version":"0.1.0","manifest_path":"/w/test/Cargo.toml",
                 "metadata":{"kompoz":{"web":{"module":"t.js"}}}},
                {"id":"core 0.1","name":"kompoz-platform","version":"0.1.0","manifest_path":"/w/core/Cargo.toml",
                 "metadata":null}]}"#,
        )
        .unwrap();
        let tree = "app v0.1.0 (/w/app)\nkompoz-media v0.1.0 (/w/media)\nkompoz-media-session v0.1.0 (/w/session)\n\
                    kompoz-platform v0.1.0 (/w/core)\nkompoz-platform v0.1.0 (/w/core) (*)\n";
        let linked = kompoz_api_index::linked::linked_of(&metadata, tree, &crate::libraries::Table::default());
        let found = super::web_libraries_of(&linked);
        // (linked through another library too; a dev-dependency's not)
        assert_eq!(
            found,
            [
                super::WebLibrary {
                    crate_name: "kompoz-media".into(),
                    module: "/w/media/src/web/media.js".into(),
                    files: vec!["/w/media/src/web/decoder-worker.js".into()],
                },
                super::WebLibrary {
                    crate_name: "kompoz-media-session".into(),
                    module: "/w/session/src/web/session.js".into(),
                    files: vec![],
                },
            ]
        );
        assert_eq!(
            super::libraries_js(&found).lines().skip(2).collect::<Vec<_>>(),
            [
                r#"import * as library0 from "./kompoz-media.js";"#,
                r#"import * as library1 from "./kompoz-media-session.js";"#,
                "export const libraries = [library0, library1];",
            ]
        );
        assert!(super::web_libraries_of(&Linked::default()).is_empty());
    }

    /// The real examples' graphs for the web (`cargo tree`, `cargo metadata`: offline where cargo is), their
    /// libraries by the checkout's table: the counter (the core's crates alone: no library's JavaScript) and the
    /// showcase (`full`: the JavaScript of every crate that declares one).
    #[test]
    fn the_examples_get_the_javascript_of_what_they_added() {
        let root = crate::workspace();
        let counter = linked(&root, &app_of("counter")).unwrap();
        assert_eq!(counter.libraries(), std::collections::BTreeSet::from(["core"]), "{:?}", counter.crates);
        assert!(web_libraries_of(&counter).is_empty(), "{:?}", counter.crates);
        let showcase = web_libraries(&root, &app_of("showcase")).unwrap();
        let modules: std::collections::BTreeSet<&str> = showcase.iter().map(|l| l.crate_name.as_str()).collect();
        let declared: std::collections::BTreeSet<String> = crate::crate_dirs(&root)
            .unwrap()
            .into_iter()
            .filter(|d| {
                std::fs::read_to_string(d.join("Cargo.toml")).is_ok_and(|m| m.contains("[package.metadata.kompoz.web]"))
            })
            .map(|d| d.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(modules, declared.iter().map(String::as_str).collect());
    }
    use super::*;

    #[test]
    fn the_threaded_module_keeps_its_shared_memory_under_a_ci_s_rustflags() {
        // (a CI's RUSTFLAGS kept, the module's own after them: a RUSTFLAGS would replace a configuration's)
        let flags = threads_rustflags(Some("-D warnings"));
        let flags: Vec<&str> = flags.split('\x1f').collect();
        assert_eq!(&flags[..2], ["-D", "warnings"]);
        assert!(flags.contains(&"-Clink-arg=--shared-memory") && flags.contains(&"-Clink-arg=--import-memory"));
        assert_eq!(threads_rustflags(None).split('\x1f').count(), THREADS_RUSTFLAGS.len());
        assert_eq!(threads_rustflags(Some("  ")).split('\x1f').count(), THREADS_RUSTFLAGS.len());
    }

    #[test]
    fn a_module_gzipped_inflates_back_with_its_crc_and_size() {
        let data: Vec<u8> = (0..100_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let packed = gzip(&data);
        assert_eq!(&packed[..4], &[0x1f, 0x8b, 8, 0]);
        let n = packed.len();
        let body = &packed[10..n - 8];
        assert_eq!(miniz_oxide::inflate::decompress_to_vec(body).unwrap(), data);
        assert_eq!(packed[n - 8..n - 4], kompoz_api_index::png::crc32(&data).to_le_bytes());
        assert_eq!(packed[n - 4..], (data.len() as u32).to_le_bytes());
        assert!(n < data.len() / 4);
    }

    #[test]
    fn a_browser_is_chosen_by_its_flag() {
        assert_eq!(Browser::of(&["test"]), Ok(Browser::Chrome));
        assert_eq!(Browser::of(&["test", "--firefox"]), Ok(Browser::Firefox));
        assert_eq!(Browser::of(&["--webkit", "counter"]), Ok(Browser::WebKit));
        assert!(Browser::of(&["--webkit", "--firefox"]).is_err());
    }

    #[test]
    fn no_webgpu_is_told_with_whether_the_page_said_why() {
        let mut log = NoWebGpu::default();
        log.see("kompoz: the app started");
        assert_eq!(log.why(Browser::WebKit), None);
        log.see("kompoz: no WebGPU: this browser has no WebGPU (navigator.gpu)");
        assert_eq!(
            log.why(Browser::WebKit).as_deref(),
            Some("WebKit has no WebGPU here: the app can't start (and the page doesn't say why)")
        );
        log.see("page: This browser can't show this app: it has no WebGPU, which the app draws with (…).");
        assert_eq!(
            log.why(Browser::WebKit).as_deref(),
            Some("WebKit has no WebGPU here: the app can't start (the page says why)")
        );
    }
}
