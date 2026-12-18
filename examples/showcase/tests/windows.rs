//! The showcase on Windows in a real window (`KOMPOZ_DISPLAY_TESTS=1`; on Windows, and under wine here): run in its
//! window by the headless test's script (its theme switched for the dark run, the Material tab opened, its first
//! pages shot as the page is dragged up), and run headless by the same script, the same binary, the same fonts (the
//! system's: DirectWrite's), the same device, the window's menu bar Windows' own in both: the window's shots are the
//! headless run's, pixel for pixel (the headless test compares those with the showcase's references). Without a GPU
//! device it is skipped, unless `KOMPOZ_GPU_REQUIRED=1`.

#[cfg(windows)]
mod on_windows {
    use showcase::shots::{self, Config, DESKTOP_HEIGHT, DESKTOP_WIDTH, Picture, Screen};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// The pages shot: the Material tab's first, and the next as the test drags it up.
    const PAGES: usize = 2;

    /// The frames from the drag's end to the next page's shot: the page settled, and the Material screen's pager,
    /// which moves on by itself every 2.5 s (its timer on the frames' clock), between two of its moves. A window's
    /// run and the headless one may be a few frames apart there (the window's own frames as it opens and resizes);
    /// 60 frames shot the pager in the middle of a move, where four frames change thousands of pixels; at 150 it
    /// rests (140 to 160 the same pixels).
    const SETTLE: i32 = 150;

    /// The headless test's script (shots::script) for the Material tab's first pages, in a desktop window the showcase
    /// allows (`size`: its least window is wider than the headless shots' 440): the window made that size, the
    /// theme switched for a dark run, the tab opened, each page shot (the app at the window's top: the platform's own
    /// menu bar is outside it).
    fn script(config: Config, size: (i32, i32)) -> String {
        shots::script_sized(config, Screen::Material, 0, PAGES, size, true, SETTLE)
    }

    /// The window's size for `config`'s run: the desktop one, or larger where the least window its screens need (a
    /// headless run of the script telling it, at that size: the least height follows the width) asks.
    fn size(config: Config) -> (i32, i32) {
        let probe = dir(&format!("{}-least", config.name()));
        let mut size = (DESKTOP_WIDTH, DESKTOP_HEIGHT);
        for _ in 0..3 {
            let least = shots::least_window(&run(&probe, &script(config, size), true));
            let next = shots::desktop_size(least);
            println!("{}: the least window {least:?} at {size:?}", config.name());
            if next == size {
                break;
            }
            size = next;
        }
        // (a medium window: from 840 the rail is the expanded one)
        assert!(size.0 < 840 - 24, "{size:?}: no collapsed rail there");
        size
    }

    /// The showcase run by `script` in `dir`, headless or in its window; its stderr.
    fn run(dir: &Path, script: &str, headless: bool) -> String {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).expect("a directory for the shots");
        let mut command = Command::new(env!("CARGO_BIN_EXE_showcase"));
        if headless {
            // (the window's menu bar the platform's own, as in the window: not drawn over the app)
            command.env("KOMPOZ_HEADLESS", "1").env("KOMPOZ_HEADLESS_MENU_BAR", "native");
        } else {
            command.env_remove("KOMPOZ_HEADLESS");
        }
        let mut child = command
            .current_dir(dir)
            .env("KOMPOZ_SCRIPT", script)
            .env("KOMPOZ_LEAST_WINDOW_LOG", "1")
            .env("KOMPOZ_SCALE", "1")
            .env("KOMPOZ_LANGUAGE", "tr")
            .env("KOMPOZ_LAYOUT_DIRECTION", "ltr")
            .env("KOMPOZ_NO_DESKTOP_ACCENT", "1")
            .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
            // (libmpv not loaded, as in the headless run compared with)
            .env("KOMPOZ_NO_MPV", "1")
            .env_remove("KOMPOZ_PLATFORM")
            .env_remove("KOMPOZ_STATE_FILE")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the showcase starts");
        let reader = child.stderr.take().map(|mut e| {
            std::thread::spawn(move || {
                use std::io::Read;
                let mut s = String::new();
                let _ = e.read_to_string(&mut s);
                s
            })
        });
        let deadline = Instant::now() + Duration::from_secs(300);
        let status = loop {
            if let Some(status) = child.try_wait().expect("the showcase's status") {
                break status;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the showcase didn't quit within five minutes");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let log = reader.map(|r| r.join().unwrap_or_default()).unwrap_or_default();
        assert!(status.success(), "the showcase failed ({status}):\n{log}");
        log
    }

    fn dir(name: &str) -> PathBuf {
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("showcase-windows-{name}"))
    }

    pub fn the_showcase_runs_in_a_window() {
        for config in [Config { dark: false, scale: 1 }, Config { dark: true, scale: 1 }] {
            let size = size(config);
            let script = script(config, size);
            let (window, headless) = (dir(&format!("{}-window", config.name())), dir(&config.name()));
            let log = run(&headless, &script, true);
            assert!(!log.contains("GPU validation"), "validation errors:\n{log}");
            let log = run(&window, &script, false);
            println!("{log}");
            assert!(log.contains("kompoz: renderer: KompozR on vulkan"), "no renderer:\n{log}");
            assert!(!log.contains("GPU validation"), "validation errors:\n{log}");
            // (the home screen's least window, the first told, in Windows' own fonts (Segoe UI): near 445 dp wide,
            // the to-do card's text field (280 dp at least) and "Ekle" button with their paddings, as in the
            // headless test's fonts. The user's screenshot's 565 dp was the media line kept whole on one line —
            // 83 characters, under 75 of Segoe UI's "0" wide; a label kept whole is at most 75 characters since
            // 4b422b59, so it wraps in the info card in any fonts. The height the screen's own, smaller screens
            // showing less of it whole)
            let home = log.lines().find_map(|l| l.split("kompoz: least window: ").nth(1)?.split_once('x'));
            let width = home.and_then(|(w, _)| w.trim().parse::<i32>().ok());
            assert!(width.is_some_and(|w| (w - 445).abs() <= 10), "{width:?}: not near the to-do card's 445 dp");
            for page in 0..PAGES {
                let name = format!("{page:02}.png");
                let w = Picture::load(&window.join(&name)).unwrap_or_else(|| panic!("{name} in the window's run"));
                let h = Picture::load(&headless.join(&name)).unwrap_or_else(|| panic!("{name} in the headless run"));
                assert_eq!((w.width, w.height), size, "{}: {name}: the window's size", config.name());
                assert_eq!((w.width, w.height), (h.width, h.height), "{name}");
                let differ = w.rgba.chunks(4).zip(h.rgba.chunks(4)).filter(|(a, b)| a != b).count();
                assert_eq!(differ, 0, "{}: {name}: {differ} pixels differ ({})", config.name(), window.display());
            }
        }
    }
}

#[cfg(windows)]
fn main() {
    use kompoz::gpu::device::{self, Backend, Surface};
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 runs it");
        return;
    }
    let required = std::env::var_os("KOMPOZ_GPU_REQUIRED").is_some_and(|v| v == "1");
    match device::create(Backend::Vulkan, Surface::default()) {
        Ok(d) => println!("device: {}", d.device_name()),
        Err(why) if required => panic!("no GPU device (KOMPOZ_GPU_REQUIRED=1): {why}"),
        Err(why) => {
            println!("skipped the_showcase_runs_in_a_window: {why}");
            return;
        }
    }
    let ok = std::panic::catch_unwind(on_windows::the_showcase_runs_in_a_window).is_ok();
    println!("{} the_showcase_runs_in_a_window", if ok { "ok    " } else { "FAILED" });
    if !ok {
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    println!("skipped: the showcase's Windows test runs on Windows");
}
