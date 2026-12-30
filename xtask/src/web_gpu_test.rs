//! `cargo xtask web-gpu-test [-p <package>] [--firefox|--webkit] [--gpu] [--release] [names…]`: kompoz-gpu's GPU
//! tests (tests/gpu) in a browser, on WebGPU — or another package's of the same shape (`-p kompoz-video`: its
//! tests/gpu, on kompoz-gpu's page). The test binary is built for the web (wasm32-unknown-unknown on the web's
//! pinned nightly, std rebuilt with unwinding, as `cargo check-web`), served with its page (tests/gpu/web:
//! index.html, runner.js) and the glue's JavaScript (kompoz-web's kompoz.js, kompoz-gpu's webgpu.js, (stage 20)
//! kompoz-gpu-gles' webgl.js) from a server of our own on 127.0.0.1, and opened in a headless browser: Chrome on
//! SwiftShader's WebGPU (the CPU's, as lavapipe is natively), or with `--gpu` on the machine's GPU; Firefox with `--firefox`; WebKit (Safari's engine: WPE's
//! MiniBrowser, Playwright's build) with `--webkit`. The page sends back what the run prints (printed here as it
//! comes), the pictures it writes (saved into target/web-gpu-test/: `<name>.actual.png`, `<name>.diff.png`, or the
//! goldens with KOMPOZ_GOLDEN_UPDATE=1) and its result: the task fails if a check failed, or if nothing came back in
//! time.
//!
//! The tests' variables go in the page's query: KOMPOZ_GPU_REQUIRED=1 always (no device is a failure), and
//! KOMPOZ_GPU (`gles`: WebGL 2, kompoz-gpu-gles'), KOMPOZ_GPU_VALIDATION, KOMPOZ_GOLDEN_UPDATE, KOMPOZ_BLUR_WORST as
//! set here; names choose the tests
//! (KOMPOZ_GPU_TESTS). The environment:
//!
//!   KOMPOZ_CHROME=<binary>         Chrome (else google-chrome-stable, google-chrome, chromium on the PATH)
//!   KOMPOZ_FIREFOX=<binary>        Firefox (else firefox on the PATH)
//!   KOMPOZ_WEBKIT=<binary>         WebKit, WPE's MiniBrowser (else Playwright's newest: webkit-*/minibrowser-wpe/
//!                                  MiniBrowser in PLAYWRIGHT_BROWSERS_PATH, else in ~/.cache/ms-playwright)
//!   KOMPOZ_WEB_TOOLCHAIN=<name>    the toolchain built with (else nightly-2026-11-13 if installed, else nightly)
//!   KOMPOZ_WEB_TIMEOUT=<seconds>   how long the run may take (1800)
//!
//! Nothing is downloaded: the browsers are the machine's.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The web's pinned nightly (CI's web jobs and `cargo check-web` pin the same).
pub(crate) const WEB_NIGHTLY: &str = "nightly-2026-11-13";

/// What the page sends.
enum Message {
    Line(String),
    Done { checks: u64, failures: u64 },
}

pub fn run(workspace: &Path, args: &[&str]) -> Result<(), String> {
    let browser = Browser::of(args)?;
    let gpu = args.contains(&"--gpu");
    let release = args.contains(&"--release");
    let package = args.iter().position(|a| *a == "-p").and_then(|i| args.get(i + 1)).copied();
    let names: Vec<&str> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with('-') && !(*i > 0 && args[i - 1] == "-p"))
        .map(|(_, a)| *a)
        .collect();
    if let Some(unknown) =
        args.iter().find(|a| a.starts_with('-') && !["-p", "--firefox", "--webkit", "--gpu", "--release"].contains(a))
    {
        return Err(format!("web-gpu-test: unknown option {unknown}"));
    }
    let wasm = build(workspace, package.unwrap_or("kompoz-gpu"), release)?;
    let out = workspace.join("target").join("web-gpu-test");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("the test server: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let files = Files {
        index: workspace.join("crates/core/kompoz-gpu/tests/gpu/web/index.html"),
        runner: workspace.join("crates/core/kompoz-gpu/tests/gpu/web/runner.js"),
        glue: workspace.join("crates/core/kompoz-web/js/kompoz.js"),
        webgpu: workspace.join("crates/core/kompoz-gpu/src/device/webgpu/webgpu.js"),
        webgl: workspace.join("crates/libs/kompoz-gpu-gles/src/web/webgl.js"),
        wasm,
        out: out.clone(),
    };
    let (sender, messages) = mpsc::channel();
    std::thread::spawn(move || serve(listener, files, sender));

    let mut query = vec![("KOMPOZ_GPU_REQUIRED".to_string(), "1".to_string())];
    for name in ["KOMPOZ_GPU", "KOMPOZ_GPU_VALIDATION", "KOMPOZ_GOLDEN_UPDATE", "KOMPOZ_BLUR_WORST"] {
        if let Ok(value) = std::env::var(name) {
            query.push((name.to_string(), value));
        }
    }
    if !names.is_empty() {
        query.push(("KOMPOZ_GPU_TESTS".to_string(), names.join(",")));
    }
    let query: Vec<String> = query.iter().map(|(n, v)| format!("{n}={}", percent_encoded(v))).collect();
    let url = format!("http://127.0.0.1:{port}/?{}", query.join("&"));
    let mut browser = browser.open(&out, &url, gpu)?;
    println!("web-gpu-test: {url}");

    let timeout = std::env::var("KOMPOZ_WEB_TIMEOUT").ok().and_then(|s| s.parse().ok()).unwrap_or(1800u64);
    let deadline = Instant::now() + Duration::from_secs(timeout);
    let result = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break Err(format!("web-gpu-test: no result in {timeout} s"));
        }
        match messages.recv_timeout(left.min(Duration::from_secs(1))) {
            Ok(Message::Line(line)) => println!("{line}"),
            Ok(Message::Done { checks, failures }) => {
                break if failures == 0 && checks > 0 {
                    Ok(())
                } else {
                    Err(format!("web-gpu-test: {failures} of {checks} checks failed"))
                };
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(Some(status)) = browser.try_wait() {
                    break Err(format!(
                        "web-gpu-test: the browser exited ({status}) before the run finished (its output: {})",
                        out.join("browser.log").display()
                    ));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break Err("web-gpu-test: the test server stopped".into()),
        }
    };
    let _ = browser.kill();
    let _ = browser.wait();
    result
}

/// The toolchain the web is built with: KOMPOZ_WEB_TOOLCHAIN, else the web's pinned nightly if installed, else
/// nightly.
pub(crate) fn web_toolchain() -> String {
    pinned_nightly("KOMPOZ_WEB_TOOLCHAIN", WEB_NIGHTLY)
}

/// A task's nightly: the one the environment's `var` names, else `pin` if rustup has it installed, else `nightly`.
pub(crate) fn pinned_nightly(var: &str, pin: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| {
        let installed = Command::new("rustup")
            .args(["toolchain", "list"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.starts_with(pin)))
            .unwrap_or(false);
        if installed { pin.to_string() } else { "nightly".to_string() }
    })
}

/// Builds the test binary for the web; its path.
fn build(workspace: &Path, package: &str, release: bool) -> Result<PathBuf, String> {
    let toolchain = web_toolchain();
    // (rustup's cargo for the toolchain: not the one running this task, which $CARGO names.)
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(workspace)
        .env_remove("RUSTUP_TOOLCHAIN")
        .env_remove("CARGO")
        .arg(format!("+{toolchain}"))
        .args(["test", "-p", package, "--test", "gpu", "--no-run", "--message-format=json-render-diagnostics"])
        .args(["--target", "wasm32-unknown-unknown", "-Zbuild-std=std,panic_unwind", "--config"])
        .arg("target.wasm32-unknown-unknown.rustflags = ['-Cpanic=unwind', '-Cllvm-args=-wasm-use-legacy-eh=false']")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if release {
        cargo.arg("--release");
    }
    println!("web-gpu-test: building {package}'s GPU tests for the web ({toolchain})");
    let mut child = cargo.spawn().map_err(|e| format!("cargo: {e}"))?;
    let stdout = child.stdout.take().ok_or("cargo's output")?;
    let mut wasm = None;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if line.contains("\"reason\":\"compiler-artifact\"")
            && let Some(path) = json_string(&line, "executable")
        {
            wasm = Some(PathBuf::from(path));
        }
    }
    let status = child.wait().map_err(|e| format!("cargo: {e}"))?;
    if !status.success() {
        return Err("web-gpu-test: the build failed".into());
    }
    wasm.ok_or_else(|| "web-gpu-test: cargo named no test binary".to_string())
}

/// A string field of a line of cargo's JSON (paths have no escapes but backslashes, Windows' only).
pub(crate) fn json_string(line: &str, field: &str) -> Option<String> {
    let key = format!("\"{field}\":\"");
    let start = line.find(&key)? + key.len();
    let end = start + line[start..].find('"')?;
    Some(line[start..end].replace("\\\\", "\\"))
}

pub(crate) fn percent_encoded(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub(crate) fn percent_decoded(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The first of these on the PATH.
fn on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    names.iter().find_map(|name| std::env::split_paths(&path).map(|dir| dir.join(name)).find(|p| p.is_file()))
}

fn browser_log(out: &Path) -> Result<Stdio, String> {
    let log = std::fs::File::create(out.join("browser.log")).map_err(|e| format!("browser.log: {e}"))?;
    Ok(Stdio::from(log))
}

/// (stage 20) A browser's languages as its user set them: the one it speaks to them in (its own: a POSIX locale,
/// which Chrome on Linux takes from `LANG`, and its BCP 47 tag) and the ones it asks websites for
/// (`navigator.languages`, the `Accept-Language` header).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BrowserLanguages {
    pub(crate) own: &'static str,
    pub(crate) own_tag: &'static str,
    pub(crate) content: &'static str,
}

/// Headless Chrome on WebGPU: SwiftShader's (Vulkan on the CPU, shipped with Chrome), or with `gpu` the machine's
/// GPU (Vulkan); in `languages` where given (else the machine's).
pub(crate) fn open_chrome(
    out: &Path,
    url: &str,
    gpu: bool,
    languages: Option<BrowserLanguages>,
) -> Result<Child, String> {
    let binary = std::env::var_os("KOMPOZ_CHROME")
        .map(PathBuf::from)
        .or_else(|| on_path(&["google-chrome-stable", "google-chrome", "chromium", "chromium-browser"]))
        .ok_or("web-gpu-test: no Chrome (KOMPOZ_CHROME names one)")?;
    let profile = out.join("chrome-profile");
    let _ = std::fs::remove_dir_all(&profile);
    let mut chrome = Command::new(binary);
    chrome
        .arg("--headless=new")
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(["--no-first-run", "--no-default-browser-check", "--disable-extensions", "--no-sandbox"])
        // (Room for an app's window, its pixels the CSS pixels.)
        .args(["--window-size=1000,1000", "--force-device-scale-factor=1"])
        .args(["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--disable-gpu-watchdog"])
        // (a video playing with its sound without a user's gesture: the media check's)
        .arg("--autoplay-policy=no-user-gesture-required")
        // (stage 20) a DevTools port of the system's choosing, written into the profile: `web test`'s fingers
        // (devtools.rs: touches the browser takes as a touch screen's, its gestures with them)
        .arg("--remote-debugging-port=0");
    if let Some(l) = languages {
        // (its own language the environment's on Linux, `--lang` elsewhere; the content languages its switch)
        chrome
            .env("LANG", l.own)
            .env_remove("LANGUAGE")
            .env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .arg(format!("--lang={}", l.own_tag))
            .arg(format!("--accept-lang={}", l.content));
    }
    // (A canvas WebGPU presents to is shared with the compositor: only a compositor on Vulkan too (ANGLE's) shares
    // it in headless Chrome; on GL its device is lost as the canvas is first configured.)
    chrome.arg("--use-angle=vulkan");
    if gpu {
        // (Headless Chrome keeps to software unless told the GPU is fine: its blocklist.)
        chrome.args(["--ignore-gpu-blocklist", "--enable-gpu"]);
    } else {
        chrome.args(["--use-webgpu-adapter=swiftshader", "--use-vulkan=swiftshader"]);
    }
    let log = browser_log(out)?;
    chrome.arg(url).stdout(Stdio::null()).stderr(log).spawn().map_err(|e| format!("Chrome: {e}"))
}

/// Headless Firefox with WebGPU on (its own pref, and past the blocklist: a CI machine's GPU is a software one),
/// (stage 20) WebGL 2 on a renderer on the CPU, JSPI and wasm's exception references, in a profile of its own.
/// `KOMPOZ_FIREFOX_HEADLESS=0` opens it on the display instead: headless Firefox on Linux has no GL of its own to
/// make a WebGL context with ("Exhausted GL driver options"), so CI's WebGL 2 run has it on Xvfb (Mesa's GL there).
/// (stage 20) `driven` (`web test`'s runs): WebDriver BiDi on a port of the system's choosing, its address in
/// browser.log, the browser window's privileged script open to it (bidi.rs: an input method's composition through
/// Gecko's TextInputProcessor), and the asynchronous clipboard read without asking (its paste button: a page's
/// read, within a click the protocol made, as with the permission Chrome is given).
pub(crate) fn open_firefox(out: &Path, url: &str, driven: bool) -> Result<Child, String> {
    let binary = std::env::var_os("KOMPOZ_FIREFOX")
        .map(PathBuf::from)
        .or_else(|| on_path(&["firefox", "firefox-esr"]))
        .ok_or("web-gpu-test: no Firefox (KOMPOZ_FIREFOX names one)")?;
    let profile = out.join("firefox-profile");
    let _ = std::fs::remove_dir_all(&profile);
    std::fs::create_dir_all(&profile).map_err(|e| format!("{}: {e}", profile.display()))?;
    let prefs = [
        ("dom.webgpu.enabled", "true"),
        ("gfx.webgpu.ignore-blocklist", "true"),
        ("gfx.webgpu.force-enabled", "true"),
        // (stage 20) WebGL 2 on a machine without a GPU, as CI's runners are (Mesa's llvmpipe): Firefox's blocklist
        // passed over (`force-enabled`), a renderer on the CPU taken (`forbid-software`, true by default: a context
        // refused on llvmpipe or SwiftShader), a context whatever its performance (`failIfMajorPerformanceCaveat`
        // ignored), EGL on X11 (Xvfb's: Mesa's llvmpipe) rather than GLX.
        ("webgl.disabled", "false"),
        ("webgl.enable-webgl2", "true"),
        ("webgl.force-enabled", "true"),
        ("webgl.forbid-software", "false"),
        ("webgl.disable-fail-if-major-performance-caveat", "true"),
        ("gfx.x11-egl.force-enabled", "true"),
        ("javascript.options.wasm_js_promise_integration", "true"),
        ("javascript.options.wasm_exnref", "true"),
        // (a video playing with its sound without a user's gesture: the media check's)
        ("media.autoplay.default", "0"),
        ("media.autoplay.blocking_policy", "0"),
        ("browser.shell.checkDefaultBrowser", "false"),
        ("browser.aboutwelcome.enabled", "false"),
        ("datareporting.policy.dataSubmissionEnabled", "false"),
        ("toolkit.telemetry.reportingpolicy.firstRun", "false"),
    ];
    let clipboard = [
        ("dom.events.asyncClipboard.readText", "true"),
        ("dom.events.asyncClipboard.clipboardItem", "true"),
        ("dom.events.testing.asyncClipboard", "true"),
    ];
    let prefs = prefs.iter().chain(if driven { &clipboard[..] } else { &[] });
    let user: String = prefs.map(|(name, value)| format!("user_pref(\"{name}\", {value});\n")).collect();
    std::fs::write(profile.join("user.js"), user).map_err(|e| format!("user.js: {e}"))?;
    let log = browser_log(out)?;
    let headless = std::env::var("KOMPOZ_FIREFOX_HEADLESS").map_or(true, |v| v.trim() != "0");
    let mut firefox = Command::new(binary);
    if headless {
        firefox.arg("--headless");
    }
    if driven {
        firefox.arg("--remote-debugging-port=0").env("MOZ_REMOTE_ALLOW_SYSTEM_ACCESS", "1");
    }
    firefox
        .args(["--no-remote", "--width=1000", "--height=1000", "--profile"])
        .arg(&profile)
        .arg(url)
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .map_err(|e| format!("Firefox: {e}"))
}

/// Headless WebKit (Safari's engine): WPE's MiniBrowser, as Playwright builds it — no Playwright needed, the
/// MiniBrowser opens the page's address itself. WebGPU asked for (`+WebGPU`, still off by default in WebKit's own
/// builds; Linux's have no WebGPU behind it, so `navigator.gpu` stays missing there), in a profile of its own, the
/// window Chrome's and Firefox's size. A video plays with its sound without a user's gesture (MiniBrowser's
/// default). KOMPOZ_WEBKIT names what runs the browser itself (MiniBrowser: its wrapper `exec`s it), not
/// Playwright's pw_run.sh, which runs it as a child: stopping the script would leave the browser running.
pub(crate) fn open_webkit(out: &Path, url: &str) -> Result<Child, String> {
    let binary = std::env::var_os("KOMPOZ_WEBKIT")
        .map(PathBuf::from)
        .or_else(playwright_webkit)
        .ok_or("web-gpu-test: no WebKit (KOMPOZ_WEBKIT names WPE's MiniBrowser)")?;
    let profile = out.join("webkit-profile");
    let _ = std::fs::remove_dir_all(&profile);
    let log = browser_log(out)?;
    Command::new(binary)
        .args(["--headless", "--size=1000x1000", "--features=+WebGPU"])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(url)
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .map_err(|e| format!("WebKit: {e}"))
}

/// Playwright's newest WebKit's headless MiniBrowser (WPE's), where Playwright keeps its browsers.
fn playwright_webkit() -> Option<PathBuf> {
    let browsers = std::env::var_os("PLAYWRIGHT_BROWSERS_PATH")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache/ms-playwright")))?;
    let mut builds: Vec<(u64, PathBuf)> = std::fs::read_dir(&browsers)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let number = entry.file_name().to_str()?.strip_prefix("webkit-")?.parse().ok()?;
            let binary = entry.path().join("minibrowser-wpe/MiniBrowser");
            binary.is_file().then_some((number, binary))
        })
        .collect();
    builds.sort();
    builds.pop().map(|(_, binary)| binary)
}

/// The browser a web run opens: Chrome, unless `--firefox` or `--webkit` says otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Browser {
    Chrome,
    Firefox,
    WebKit,
}

impl Browser {
    /// The one the arguments ask for (one of `--firefox` and `--webkit` at most).
    pub(crate) fn of(args: &[&str]) -> Result<Browser, String> {
        match (args.contains(&"--firefox"), args.contains(&"--webkit")) {
            (true, true) => Err("--firefox or --webkit, not both".into()),
            (true, false) => Ok(Browser::Firefox),
            (false, true) => Ok(Browser::WebKit),
            (false, false) => Ok(Browser::Chrome),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Browser::Chrome => "Chrome",
            Browser::Firefox => "Firefox",
            Browser::WebKit => "WebKit",
        }
    }

    /// Opened headless at `url`, its output into `out`'s browser.log (`gpu`: Chrome on the machine's GPU).
    pub(crate) fn open(self, out: &Path, url: &str, gpu: bool) -> Result<Child, String> {
        match self {
            Browser::Chrome => open_chrome(out, url, gpu, None),
            Browser::Firefox => open_firefox(out, url, false),
            Browser::WebKit => open_webkit(out, url),
        }
    }

    /// As [`open`](Browser::open), in `languages` where given (Chrome's: the others are opened in the machine's), and
    /// (stage 20) driven: `web test`'s hands (drive.rs) — Chrome's DevTools port is always open, Firefox's WebDriver
    /// BiDi opened.
    pub(crate) fn open_in(
        self,
        out: &Path,
        url: &str,
        gpu: bool,
        languages: Option<BrowserLanguages>,
    ) -> Result<Child, String> {
        match self {
            Browser::Chrome => open_chrome(out, url, gpu, languages),
            Browser::Firefox => open_firefox(out, url, true),
            Browser::WebKit => open_webkit(out, url),
        }
    }
}

/// What the server serves, and where it saves the pictures.
struct Files {
    index: PathBuf,
    runner: PathBuf,
    glue: PathBuf,
    webgpu: PathBuf,
    webgl: PathBuf,
    wasm: PathBuf,
    out: PathBuf,
}

/// Serves the page and takes what it sends, a connection at a time (the page sends one request after another).
fn serve(listener: TcpListener, files: Files, messages: mpsc::Sender<Message>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        // (A browser may close a connection it no longer wants the answer of: not the run's failure.)
        let end = stream.try_clone().ok();
        if let Err(why) = answer(stream, &files, &messages)
            && !matches!(why.kind(), std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset)
        {
            let _ = messages.send(Message::Line(format!("web-gpu-test: a request failed: {why}")));
        }
        if let Some(end) = end {
            crate::web::end_connection(&end);
        }
    }
}

fn answer(mut stream: TcpStream, files: &Files, messages: &mpsc::Sender<Message>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut length = 0usize;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let mut parts = request.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let respond = |stream: &mut TcpStream, status: &str, kind: &str, content: &[u8]| -> std::io::Result<()> {
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
             Connection: close\r\n\r\n",
            content.len()
        )?;
        stream.write_all(content)
    };
    match (method, path) {
        ("GET", "/" | "/index.html") => respond(&mut stream, "200 OK", "text/html", &std::fs::read(&files.index)?),
        ("GET", "/runner.js") => respond(&mut stream, "200 OK", "text/javascript", &std::fs::read(&files.runner)?),
        ("GET", "/kompoz.js") => respond(&mut stream, "200 OK", "text/javascript", &std::fs::read(&files.glue)?),
        ("GET", "/webgpu.js") => respond(&mut stream, "200 OK", "text/javascript", &std::fs::read(&files.webgpu)?),
        ("GET", "/webgl.js") => respond(&mut stream, "200 OK", "text/javascript", &std::fs::read(&files.webgl)?),
        ("GET", "/gpu.wasm") => respond(&mut stream, "200 OK", "application/wasm", &std::fs::read(&files.wasm)?),
        ("POST", "/log") => {
            let _ = messages.send(Message::Line(String::from_utf8_lossy(&body).into_owned()));
            respond(&mut stream, "204 No Content", "text/plain", b"")
        }
        ("POST", "/file") => {
            // (Saved by its name alone, in the output directory: the page names it by the run's own path.)
            let named = query.split('&').find_map(|p| p.strip_prefix("path=")).map(percent_decoded);
            let name = named.as_deref().and_then(|p| Path::new(p).file_name()).map(|n| n.to_owned());
            if let Some(name) = name {
                let saved = files.out.join(name);
                std::fs::write(&saved, &body)?;
                let _ = messages.send(Message::Line(format!("  (saved {})", saved.display())));
            }
            respond(&mut stream, "204 No Content", "text/plain", b"")
        }
        ("POST", "/done") => {
            let text = String::from_utf8_lossy(&body);
            let number = |field: &str| {
                let key = format!("\"{field}\":");
                let start = text.find(&key)? + key.len();
                text[start..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()
            };
            let (checks, failures) = (number("checks").unwrap_or(0), number("failures").unwrap_or(1));
            respond(&mut stream, "204 No Content", "text/plain", b"")?;
            let _ = messages.send(Message::Done { checks, failures });
            Ok(())
        }
        ("GET", "/favicon.ico") => respond(&mut stream, "204 No Content", "text/plain", b""),
        _ => respond(&mut stream, "404 Not Found", "text/plain", b"not here"),
    }
}
