//! The windows' frames on Windows through the app core (`KOMPOZ_DISPLAY_TESTS=1`; on Windows, and under wine here;
//! skipped otherwise), each run in a process of its own (this test run again):
//! - the system's frame: a `Window`'s menu bar is Windows' own (not drawn: its content from the top); a transparent
//!   undecorated window is layered, its frames shown with their alpha (what it doesn't draw clear);
//! - `KOMPOZ_DECORATIONS=kompoz`: KompozR's title bar in Windows' style over the main window and a `Window` (the
//!   system's colors), the menu bar drawn below it, its Close button the `Window`'s close request.
//!
//! What only a real Windows shows (the CI's windows job runs this test there too): DWM's composition of the layered
//! window over the desktop, the snap layouts' flyout over Maximize, Mica and the dark caption.

#![allow(non_snake_case)]

#[cfg(windows)]
mod on_windows {
    use kompoz_foundation::prelude::*;
    use kompoz_graphics::*;
    use kompoz_platform::TitleBarColors;
    use kompoz_runtime::*;
    use kompoz_ui::Modifier;
    use kompoz_ui::input::Key;
    use kompoz_ui::window::{
        FrameWindowScope, KeyShortcut, MenuBarScope, MenuScope, Window, WindowPosition, remember_window_state,
    };
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    pub const CHILD: &str = "KOMPOZ_CHROME_WINDOWS_CHILD";

    /// The main window white (green once the menu's window asked to close); "Saydam" transparent and undecorated (a
    /// red square 40 dp down, nothing else drawn); "Menülü" blue with a menu bar (Dosya: Bitti, Ctrl+B).
    #[kompozable]
    pub fn Chrome() {
        let closed = remember(|| mutable_state_of(false));
        Box(modifier = Modifier.fill_max_size().background(if closed.get() { Color::Green } else { Color::White }));
        Window(
            on_close_request = || {},
            title = "Saydam".to_string(),
            transparent = true,
            undecorated = true,
            state = remember_window_state(
                position = WindowPosition::Absolute { x: 420.dp(), y: 40.dp() },
                size = DpSize(200.dp(), 150.dp()),
            ),
            content = |_: &FrameWindowScope| {
                Box(modifier = Modifier.padding_sides(top = 40.dp()).size(60.dp()).background(Color::Red));
            },
        );
        let close = closed.clone();
        Window(
            on_close_request = move || close.set(true),
            title = "Menülü".to_string(),
            state = remember_window_state(
                position = WindowPosition::Absolute { x: 420.dp(), y: 260.dp() },
                size = DpSize(240.dp(), 160.dp()),
            ),
            content = |scope: &FrameWindowScope| {
                scope.MenuBar(|bar: &MenuBarScope| {
                    bar.Menu(
                        text = "Dosya".to_string(),
                        mnemonic = Some('D'),
                        content = |m: &MenuScope| {
                            m.Item(
                                text = "Bitti".to_string(),
                                shortcut = Some(KeyShortcut(Key::B, ctrl = true)),
                                on_click = || {},
                            );
                        },
                    );
                });
                Box(modifier = Modifier.fill_max_size().background(Color::Blue));
            },
        );
    }

    /// The app run with `script` in `dir` and the environment `env`: what it logged.
    fn run_app(dir: &Path, script: &str, env: &[(&str, &str)]) -> String {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .current_dir(dir)
            .env(CHILD, "1")
            .env("KOMPOZ_SCALE", "1")
            .env("KOMPOZ_SCRIPT", script)
            .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
            .env("KOMPOZ_NO_DESKTOP_ACCENT", "1")
            .env_remove("KOMPOZ_HEADLESS")
            .env_remove("KOMPOZ_PLATFORM")
            .env_remove("KOMPOZ_DECORATIONS")
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        for (name, value) in env {
            command.env(name, value);
        }
        let mut child = command.spawn().expect("the app starts");
        let deadline = Instant::now() + Duration::from_secs(120);
        let status = loop {
            if let Some(status) = child.try_wait().expect("the app's status") {
                break status;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the app didn't quit within two minutes");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut stderr = String::new();
        if let Some(mut e) = child.stderr.take() {
            use std::io::Read;
            let _ = e.read_to_string(&mut stderr);
        }
        assert!(status.success(), "the app failed ({status}):\n{stderr}");
        for line in ["GPU validation:", "no window", "couldn't be opened", "no window titled", "not shown"] {
            assert!(!stderr.lines().any(|l| l.contains(line)), "logged '{line}':\n{stderr}");
        }
        stderr
    }

    fn shot(dir: &Path, name: &str) -> RgbaImage {
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        decode_png(&bytes).unwrap_or_else(|| panic!("{name} decodes"))
    }

    fn pixel(image: &RgbaImage, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * image.width + x) * 4) as usize;
        [image.rgba[i], image.rgba[i + 1], image.rgba[i + 2], image.rgba[i + 3]]
    }

    fn rgba(c: Color) -> [u8; 4] {
        let argb = c.to_argb();
        [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8, (argb >> 24) as u8]
    }

    fn dir_of(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub fn the_systems_frame() {
        let dir = dir_of("chrome-windows-system");
        let script = "wait 40;@Menülü: shot menu.png;@Saydam: shot clear.png;wait 5;shot main.png;quit";
        let log = run_app(&dir, script, &[]);
        println!("{log}");
        assert_eq!(log.matches("renderer: KompozR on vulkan").count(), 3, "a device each:\n{log}");
        // Windows' menu bar: the window's content from its top (nothing drawn for the menus).
        let menu = shot(&dir, "menu.png");
        assert_eq!(pixel(&menu, 5, 5), [0, 0, 255, 255]);
        assert_eq!(menu.width, 240);
        // The layered window: clear where it draws nothing, its square red; its frames shown (nothing logged).
        let clear = shot(&dir, "clear.png");
        assert_eq!((clear.width, clear.height), (200, 150));
        assert_eq!(pixel(&clear, 100, 20)[3], 0, "what the transparent window doesn't draw is clear");
        assert_eq!(pixel(&clear, 30, 70), [255, 0, 0, 255]);
        // The main window: no title bar of KompozR's.
        assert_eq!(pixel(&shot(&dir, "main.png"), 5, 5), [255, 255, 255, 255]);
    }

    pub fn kompozr_s_own_frame() {
        let dir = dir_of("chrome-windows-own");
        // (Menülü's Close: its title bar's last 46 dp of its 240.)
        let script = "wait 40;shot main.png;@Menülü: shot menu.png;@Saydam: shot clear.png;wait 5;\
                      @Menülü: click 217 16;wait 30;shot closed.png;quit";
        let log = run_app(&dir, script, &[("KOMPOZ_DECORATIONS", "kompoz")]);
        println!("{log}");
        let bars =
            [TitleBarColors::of(false, None).surface_container, TitleBarColors::of(true, None).surface_container];
        let bar_colors = bars.map(rgba);
        // The main window: the bar across its top 32 dp in the system's colors, the content below.
        let main = shot(&dir, "main.png");
        assert!(bar_colors.contains(&pixel(&main, 5, 5)), "the title bar's color: {:?}", pixel(&main, 5, 5));
        assert!(bar_colors.contains(&pixel(&main, 5, 31)));
        assert_eq!(pixel(&main, 5, 33), [255, 255, 255, 255]);
        // Menülü: its bar, the menu bar drawn below it (not blue), its content below both.
        let menu = shot(&dir, "menu.png");
        assert_eq!((menu.width, menu.height), (240, 160));
        assert!(bar_colors.contains(&pixel(&menu, 5, 5)));
        assert_ne!(pixel(&menu, 5, 36), [0, 0, 255, 255], "the menu bar drawn below the title bar");
        assert_eq!(pixel(&menu, 120, 150), [0, 0, 255, 255]);
        // An undecorated window has no title bar, even of KompozR's.
        assert_eq!(pixel(&shot(&dir, "clear.png"), 100, 20)[3], 0);
        // The title bar's Close: the window's close request.
        assert_eq!(pixel(&shot(&dir, "closed.png"), 300, 400), [0, 255, 0, 255]);
    }
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use kompoz_graphics::UnitExt;
    if std::env::var_os(on_windows::CHILD).is_some() {
        return kompoz_platform::App::new("Çerçeveler").size(360.dp(), 480.dp()).run(on_windows::Chrome);
    }
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 runs it");
        return std::process::ExitCode::SUCCESS;
    }
    let tests: &[(&str, fn())] = &[
        ("the_systems_frame", on_windows::the_systems_frame),
        ("kompozr_s_own_frame", on_windows::kompozr_s_own_frame),
    ];
    let mut failed = 0;
    for (name, test) in tests {
        let ok = std::panic::catch_unwind(test).is_ok();
        failed += usize::from(!ok);
        println!("{} {name}", if ok { "ok    " } else { "FAILED" });
    }
    if failed == 0 { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

#[cfg(not(windows))]
fn main() {
    println!("skipped: the Windows platform's frames run on Windows");
}
