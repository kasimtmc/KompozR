//! (stage 16 T1) The editor's preview pane: kompoz-preview's fixture (crates/libs/kompoz-preview/fixture, a package of
//! this workspace with previews and a program) opened and saved in the server as an editor asking for previews
//! does; the server builds the package's program and draws the saved file's previews; what it tells
//! (`kompoz/previews`) names PNGs, each drawn as the same program shows the preview headless
//! (`KOMPOZ_PREVIEW=<id>`, a script's shot), pixel for pixel; a provider's values (`#[preview_parameter]`) each a
//! preview of its own, drawn with its value. A source without previews: none, nothing built. And
//! Kate's command, `kompoz-lsp --preview`, drawing them the same way. Without a GPU device both are skipped (nothing
//! can draw a preview), unless `KOMPOZ_GPU_REQUIRED=1`.

use kompoz_lsp::json::Json;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// The two tests draw into the same directory: one at a time.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Whether a GPU device is here to draw with (else the test is skipped, unless `KOMPOZ_GPU_REQUIRED=1`).
fn gpu_here(test: &str) -> bool {
    use kompoz_gpu::device::{self, NATIVE_BACKEND, Surface};
    match device::create(NATIVE_BACKEND, Surface::default()) {
        Ok(_) => true,
        Err(why) => {
            assert!(
                std::env::var_os("KOMPOZ_GPU_REQUIRED").is_none_or(|v| v != "1"),
                "no GPU device (KOMPOZ_GPU_REQUIRED=1): {why}"
            );
            println!("skipped {test}: no GPU device to draw previews with ({why})");
            false
        }
    }
}

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn fixture_source() -> PathBuf {
    workspace().join("crates/libs/kompoz-preview/fixture/src/lib.rs")
}

fn send(stdin: &mut impl Write, m: &Json) {
    let body = m.dump();
    write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    stdin.flush().unwrap();
}

/// The next `kompoz/previews` notification for `uri` in state `state`, within `timeout`.
fn previews(inbox: &Receiver<Json>, uri: &str, state: &str, timeout: Duration) -> Json {
    let until = Instant::now() + timeout;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        let m = inbox.recv_timeout(left).unwrap_or_else(|_| panic!("no kompoz/previews {state} for {uri}"));
        if m["method"].str() == "kompoz/previews"
            && m["params"]["uri"].str() == uri
            && m["params"]["state"].str() == state
        {
            return m["params"].clone();
        }
    }
}

/// `png`'s pixels.
fn pixels(png: &Path) -> (i32, i32, Vec<u8>) {
    let image = kompoz_graphics::decode_png(&std::fs::read(png).unwrap()).expect("a PNG");
    (image.width, image.height, image.rgba)
}

/// The fixture's program's headless window showing `id`, shot, at `scale`.
fn headless_shot(program: &Path, id: &str, scale: f32, out: &Path) -> PathBuf {
    let shot = out.join(format!("{}.headless.png", id.replace(['#', ':', '[', ']'], "_")));
    let status = Command::new(program)
        .env("KOMPOZ_HEADLESS", "1")
        .env("KOMPOZ_PREVIEW", id)
        .env("KOMPOZ_SCALE", scale.to_string())
        .env("KOMPOZ_SCRIPT", format!("wait 30;shot {};quit", shot.display()))
        .env_remove("KOMPOZ_PREVIEW_RENDER")
        .status()
        .unwrap();
    assert!(status.success());
    shot
}

#[test]
fn saved_sources_previews_drawn_as_the_program_shows_them() {
    if !gpu_here("saved_sources_previews_drawn_as_the_program_shows_them") {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut child = Command::new(env!("CARGO_BIN_EXE_kompoz-lsp"))
        .args(["--no-rust-analyzer", "--no-shadow"])
        .current_dir(workspace())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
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
    let root = kompoz_lsp::doc::path_to_uri(&workspace());
    send(
        &mut stdin,
        &Json::parse(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"rootUri":"{root}","capabilities":{{}},"initializationOptions":{{"previews":true}}}}}}"#
        ))
        .unwrap(),
    );
    let source = fixture_source();
    let uri = kompoz_lsp::doc::path_to_uri(&source);
    let text = std::fs::read_to_string(&source).unwrap();
    let mut open = Json::parse(r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"languageId":"rust","version":1}}}"#).unwrap();
    open.entry("params").entry("textDocument").set("uri", uri.as_str());
    open.entry("params").entry("textDocument").set("text", text.as_str());
    send(&mut stdin, &open);
    let mut save =
        Json::parse(r#"{"jsonrpc":"2.0","method":"textDocument/didSave","params":{"textDocument":{}}}"#).unwrap();
    save.entry("params").entry("textDocument").set("uri", uri.as_str());
    send(&mut stdin, &save);

    previews(&inbox, &uri, "rendering", Duration::from_secs(30));
    // (the build: the fixture's program, likely built already by the workspace's tests)
    let done = previews(&inbox, &uri, "done", Duration::from_secs(1800));
    assert!(done["error"].is_null(), "{}", done["error"].str());
    let list = done["previews"].array();
    let names: Vec<&str> = list.iter().map(|p| p["name"].str()).collect();
    // (a provider's values each a preview of its own, named as Android Studio names them: `limit = 2` of three)
    assert_eq!(
        names,
        [
            "SwatchPreview - Fixed",
            "SwatchPreview - Dark",
            "TurkishSwatch",
            "LabelledSwatch - Labels (label 0)",
            "LabelledSwatch - Labels (Second)"
        ]
    );
    for p in list {
        assert!(p["error"].is_null(), "{}: {}", p["id"].str(), p["error"].str());
        assert!(Path::new(p["png"].str()).is_file());
        assert!(p["pngUri"].str().starts_with("file://"));
    }
    assert_eq!((list[0]["line"].int(), list[2]["line"].int(), list[3]["line"].int()), (37, 47, 69));
    assert_eq!(
        (list[3]["id"].str(), list[4]["id"].str()),
        ("kompoz_preview_fixture::LabelledSwatch[0]", "kompoz_preview_fixture::LabelledSwatch[1]")
    );
    assert!(
        list[4]["png"].str().ends_with("kompoz_preview_fixture.LabelledSwatch.0.1.png"),
        "{}",
        list[4]["png"].str()
    );
    // (each drawn with its own value: its label)
    assert_ne!(pixels(Path::new(list[3]["png"].str())), pixels(Path::new(list[4]["png"].str())));

    // Each as the program shows it headless (the device's density: a phone's 420 dpi).
    let fixed = &list[0];
    assert_eq!((fixed["width"].int(), fixed["height"].int()), (315, 210), "120×80 dp at 2.625");
    let png = PathBuf::from(fixed["png"].str());
    let program = png.ancestors().nth(4).unwrap().join("debug/preview-fixture");
    let program = if program.is_file() { program } else { program.with_extension("exe") };
    let out = png.parent().unwrap().to_path_buf();
    let shot = headless_shot(&program, fixed["id"].str(), 2.625, &out);
    assert_eq!(pixels(&png), pixels(&shot), "the PNG isn't what the program shows");
    // Of their content's size: the window's top left, cut to it (a value's preview shown by its id, `…[1]`).
    for cut in [&list[2], &list[4]] {
        let (w, h, drawn) = pixels(Path::new(cut["png"].str()));
        let shot = headless_shot(&program, cut["id"].str(), 2.625, &out);
        let (sw, _, shown) = pixels(&shot);
        assert!(w < sw && h > 0);
        for y in 0..h as usize {
            let row = &drawn[y * w as usize * 4..(y + 1) * w as usize * 4];
            let shown_row = &shown[y * sw as usize * 4..y * sw as usize * 4 + w as usize * 4];
            // (drawn on nothing in the PNG, on the window's background in the shot: where the PNG is opaque)
            for (a, b) in row.chunks(4).zip(shown_row.chunks(4)) {
                if a[3] == 255 {
                    assert_eq!(a, b, "{}: row {y}", cut["id"].str());
                }
            }
        }
    }

    // A source without previews: told so, nothing drawn.
    let plain = workspace().join("crates/libs/kompoz-preview/fixture/src/main.rs");
    let plain_uri = kompoz_lsp::doc::path_to_uri(&plain);
    let mut save =
        Json::parse(r#"{"jsonrpc":"2.0","method":"textDocument/didSave","params":{"textDocument":{}}}"#).unwrap();
    save.entry("params").entry("textDocument").set("uri", plain_uri.as_str());
    send(&mut stdin, &save);
    let none = previews(&inbox, &plain_uri, "done", Duration::from_secs(30));
    assert!(none["previews"].array().is_empty() && none["error"].is_null());

    send(&mut stdin, &Json::parse(r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#).unwrap());
    send(&mut stdin, &Json::parse(r#"{"jsonrpc":"2.0","method":"exit"}"#).unwrap());
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(started.elapsed() < Duration::from_secs(30), "the server didn't exit");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn kate_s_command_draws_them_too() {
    if !gpu_here("kate_s_command_draws_them_too") {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // (no image viewer opened: the command's opener is the environment's `xdg-open`, made one that does nothing;
    // Windows' `cmd` is the system's whatever the PATH says, so there the viewer opens, and the test closes it)
    let bin = Path::new(env!("CARGO_TARGET_TMPDIR")).join("preview-opener");
    std::fs::create_dir_all(&bin).unwrap();
    let opener = bin.join(if cfg!(windows) {
        "cmd.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    });
    if !cfg!(windows) {
        std::fs::write(&opener, "#!/bin/sh\necho \"$1\" > \"$(dirname \"$0\")/opened\"\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&opener, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let _ = std::fs::remove_file(bin.join("opened"));
    let path = std::env::join_paths(
        std::iter::once(bin.clone()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kompoz-lsp"))
        .args(["--preview", &fixture_source().to_string_lossy(), "--line0", "47"])
        .env("PATH", path)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    // (all it said, on a failure: its build's messages may be on either stream)
    assert!(out.status.success(), "{}: {}\n{said}", out.status, String::from_utf8_lossy(&out.stderr));
    assert!(
        said.contains("SwatchPreview - Fixed: ")
            && said.contains("TurkishSwatch: ")
            && said.contains("LabelledSwatch - Labels (Second): "),
        "{said}"
    );
    if cfg!(unix) && !cfg!(target_os = "macos") {
        // (the cursor on line 48, in TurkishSwatch: its PNG opened)
        // (the opener's shell makes the file before it writes the line: waited for whole, its newline at the end)
        let until = Instant::now() + Duration::from_secs(10);
        let mut opened = String::new();
        while !opened.ends_with('\n') && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
            opened = std::fs::read_to_string(bin.join("opened")).unwrap_or_default();
        }
        assert!(opened.trim().ends_with("kompoz_preview_fixture.more.TurkishSwatch.png"), "{opened}");
    }
    #[cfg(windows)]
    {
        // (the cursor on line 48, in TurkishSwatch: its PNG opened by the system's viewer — a window whose title
        // names it —, then closed: nothing left open on the desktop for the tests after this one)
        let name = "kompoz_preview_fixture.more.TurkishSwatch";
        let until = Instant::now() + Duration::from_secs(30);
        let mut viewers = viewer::windows(name);
        while viewers.is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(200));
            viewers = viewer::windows(name);
        }
        assert!(!viewers.is_empty(), "no viewer's window opened TurkishSwatch's PNG in 30 s");
        viewer::close(&viewers);
    }
}

/// The top-level windows whose titles name a file, found and closed (Windows).
#[cfg(windows)]
mod viewer {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, IsWindow, IsWindowVisible, PostMessageW, WM_CLOSE,
    };
    use windows::core::BOOL;

    struct Found<'a> {
        name: &'a str,
        windows: Vec<HWND>,
    }

    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is `windows`' `Found`, alive through its EnumWindows.
        let found = unsafe { &mut *(data.0 as *mut Found) };
        let mut title = [0u16; 512];
        // SAFETY: queries of a window's, its title written into the buffer (its length told).
        let (visible, n) = unsafe { (IsWindowVisible(hwnd).as_bool(), GetWindowTextW(hwnd, &mut title)) };
        if visible && String::from_utf16_lossy(&title[..n.max(0) as usize]).contains(found.name) {
            found.windows.push(hwnd);
        }
        true.into()
    }

    /// The visible top-level windows whose titles contain `name`.
    pub fn windows(name: &str) -> Vec<HWND> {
        let mut found = Found { name, windows: Vec::new() };
        // SAFETY: `each` given `found`, alive through the call.
        let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut found as isize)) };
        found.windows
    }

    /// `windows` closed (their close buttons' WM_CLOSE), waited for (at most ten seconds).
    pub fn close(windows: &[HWND]) {
        for &hwnd in windows {
            // SAFETY: a posted message; a window gone fails it.
            let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        let until = Instant::now() + Duration::from_secs(10);
        // SAFETY: queries of whether the windows still are.
        while windows.iter().any(|&h| unsafe { IsWindow(Some(h)) }.as_bool()) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
