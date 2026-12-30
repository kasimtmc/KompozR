//! The Kotlin Counter on X11 on a real display (`KOMPOZ_DISPLAY_TESTS=1`, with `DISPLAY` naming an X server: Xvfb in
//! CI, the Xwayland of a kwin of one's own here; skipped otherwise), as the Rust Counter's X11 test runs it: its
//! window made and drawn into with Vulkan through `VK_KHR_xlib_surface`, a script clicking its button, resizing its
//! window, quitting; no validation errors. Its shots, before the click and after, are the Rust Counter's drawn
//! headless in this process on the same device (the one this process's environment picks: `VK_DRIVER_FILES`
//! naming lavapipe in CI), pixel for pixel; the click changed them; the shot after the resize is the new size.

#![allow(non_snake_case)]

#[cfg(target_os = "linux")]
#[path = "../../counter/src/counter.rs"]
mod rust_counter;

#[cfg(target_os = "linux")]
mod on_x11 {
    use super::rust_counter::Counter;
    use kompoz::platform::AppCore;
    use kompoz::platform::headless::{HeadlessPlatform, run_core};
    use kompoz::prelude::*;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    /// The script the Rust Counter's X11 test runs (its shots into `dir`), without the resize (`resized`: with it).
    fn script(dir: &Path, resized: bool) -> String {
        let at = |name: &str| dir.join(name).display().to_string();
        let resize = if resized {
            format!("resize 500 400;sleep 1500;wait 10;shot {};", at("resized.png"))
        } else {
            String::new()
        };
        format!("wait 30;shot {};click 70 70;wait 30;shot {};{resize}quit", at("before.png"), at("after.png"))
    }

    fn shots_dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("counter-kotlin-x11-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory for the shots");
        dir
    }

    fn shot(dir: &Path, name: &str) -> RgbaImage {
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        decode_png(&bytes).unwrap_or_else(|| panic!("{name} decodes"))
    }

    /// The Rust Counter run by the script on the headless platform, here, as the Rust example's binary runs it.
    fn run_rust_counter(dir: &Path) {
        let mut platform = HeadlessPlatform::new();
        platform.set_option("KOMPOZ_SCRIPT", &script(dir, false));
        let app = App::new("Sayaç").size(360.dp(), 480.dp());
        let mut core = AppCore::new(platform, app.config().clone(), Rc::new(Counter));
        assert!(core.start(), "the Rust Counter starts");
        let queue = core.platform().queue();
        run_core(&mut core, &queue);
    }

    /// The example's binary run on X11 by the script; its stderr. Fails if it doesn't end well within two minutes.
    fn run_kotlin_counter(dir: &Path) -> String {
        let mut child = Command::new(env!("CARGO_BIN_EXE_counter-kotlin"))
            .current_dir(dir)
            .env("KOMPOZ_PLATFORM", "x11")
            .env("KOMPOZ_GPU_VALIDATION", "1")
            .env("KOMPOZ_SCALE", "1")
            .env("KOMPOZ_SCRIPT", script(dir, true))
            .env_remove("KOMPOZ_HEADLESS")
            .env_remove("KOMPOZ_STATE_FILE")
            .env_remove("WAYLAND_DISPLAY")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the Kotlin Counter starts");
        let deadline = Instant::now() + Duration::from_secs(120);
        let status = loop {
            if let Some(status) = child.try_wait().expect("the Kotlin Counter's status") {
                break status;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the Kotlin Counter didn't quit within two minutes");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut stderr = String::new();
        if let Some(mut e) = child.stderr.take() {
            use std::io::Read;
            let _ = e.read_to_string(&mut stderr);
        }
        assert!(status.success(), "the Kotlin Counter failed ({status}):\n{stderr}");
        stderr
    }

    pub fn it_draws_as_the_rust_counter_on_x11() {
        let (rust, kotlin) = (shots_dir("rust"), shots_dir("kotlin"));
        run_rust_counter(&rust);
        let log = run_kotlin_counter(&kotlin);
        println!("{log}");
        let validation: Vec<&str> = log.lines().filter(|l| l.starts_with("kompoz: vulkan:")).collect();
        assert!(validation.is_empty(), "validation errors:\n{}", validation.join("\n"));
        assert!(!log.contains("GPU validation"), "validation errors:\n{log}");
        assert!(log.contains("kompoz: renderer: KompozR on vulkan"), "no renderer:\n{log}");
        for name in ["before.png", "after.png"] {
            let (r, k) = (shot(&rust, name), shot(&kotlin, name));
            assert_eq!((k.width, k.height), (360, 480), "{name}: the window's size");
            assert_eq!((k.width, k.height), (r.width, r.height), "{name}");
            let differ = r.rgba.chunks(4).zip(k.rgba.chunks(4)).filter(|(a, b)| a != b).count();
            assert_eq!(differ, 0, "{name}: {differ} pixels differ from the Rust Counter's ({})", kotlin.display());
        }
        assert_ne!(shot(&kotlin, "before.png").rgba, shot(&kotlin, "after.png").rgba, "the click changed nothing");
        let resized = shot(&kotlin, "resized.png");
        assert_eq!((resized.width, resized.height), (500, 400), "the window wasn't resized");
    }
}

#[cfg(target_os = "linux")]
fn main() {
    use kompoz::gpu::device::{self, Backend, Surface};
    kompoz::runtime::set_ui_thread();
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 (and an X display) runs it");
        return;
    }
    assert!(std::env::var_os("DISPLAY").is_some(), "KOMPOZ_DISPLAY_TESTS=1 but DISPLAY isn't set");
    let required = std::env::var_os("KOMPOZ_GPU_REQUIRED").is_some_and(|v| v == "1");
    match device::create(Backend::Vulkan, Surface::default()) {
        Ok(d) => println!("device: {}", d.device_name()),
        Err(why) if required => panic!("no GPU device (KOMPOZ_GPU_REQUIRED=1): {why}"),
        Err(why) => {
            println!("skipped it_draws_as_the_rust_counter_on_x11: {why}");
            return;
        }
    }
    kompoz_test_runner::run(&[("it_draws_as_the_rust_counter_on_x11", on_x11::it_draws_as_the_rust_counter_on_x11)]);
}

#[cfg(not(target_os = "linux"))]
fn main() {
    println!("skipped: the Kotlin Counter's X11 test runs on Linux");
}
