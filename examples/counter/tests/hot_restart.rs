//! Hot restart's round trip (`cargo xtask dev`) on the headless platform: the Counter run as the tool runs it
//! (KOMPOZ_DEV_CONTROL=stdin, a state file, a window file), clicked, asked to end on its input as the tool asks it
//! before a rebuild's start, then started again: the count it had is there (`remember_saveable`), drawn as one run
//! clicked once draws it; its window's size kept too. Without a GPU device it is skipped (the app can't draw), unless
//! `KOMPOZ_GPU_REQUIRED=1`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn counter() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_counter"));
    command.env("KOMPOZ_HEADLESS", "1").env_remove("KOMPOZ_PREVIEW").env_remove("KOMPOZ_STATE_FILE");
    command
}

fn dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hot-restart");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_restarted_app_keeps_its_saved_state_and_its_window() {
    use kompoz_gpu::device::{self, NATIVE_BACKEND, Surface};
    let required = std::env::var_os("KOMPOZ_GPU_REQUIRED").is_some_and(|v| v == "1");
    if let Err(why) = device::create(NATIVE_BACKEND, Surface::default()) {
        assert!(!required, "no GPU device (KOMPOZ_GPU_REQUIRED=1): {why}");
        println!("skipped: no GPU device to draw the Counter with ({why})");
        return;
    }
    let dir = dir();
    let (state, windows) = (dir.join("state"), dir.join("windows"));
    // The first build: clicked once (its script ends, the app goes on), then asked to end as the tool asks it.
    let mut first = counter()
        .env("KOMPOZ_DEV_CONTROL", "stdin")
        .env("KOMPOZ_STATE_FILE", &state)
        .env("KOMPOZ_WINDOW_FILE", &windows)
        .env("KOMPOZ_SCRIPT", "resize 400 500;wait 10;click 70 70;wait 10")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert!(first.try_wait().unwrap().is_none(), "the app ended before it was asked to");
    let mut input = first.stdin.take().unwrap();
    input.write_all(b"quit\n").unwrap();
    let asked = Instant::now();
    let status = loop {
        if let Some(status) = first.try_wait().unwrap() {
            break status;
        }
        assert!(asked.elapsed() < Duration::from_secs(20), "the app didn't end when asked");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success());
    assert!(state.is_file(), "no state written");
    let kept = std::fs::read_to_string(&windows).unwrap();
    assert!(kept.starts_with("Sayaç\t-\t-\t400\t500\tfloating"), "{kept:?}");

    // The next build: started with that state; what it draws.
    let restarted = dir.join("restarted.png");
    let status = counter()
        .env("KOMPOZ_STATE_FILE", &state)
        .env("KOMPOZ_WINDOW_FILE", &windows)
        .env("KOMPOZ_SCRIPT", format!("wait 10;shot {};quit", restarted.display()))
        .status()
        .unwrap();
    assert!(status.success());
    // One run clicked once, at the same size.
    let once = dir.join("once.png");
    let status = counter()
        .env("KOMPOZ_SCRIPT", format!("resize 400 500;wait 10;click 70 70;wait 10;shot {};quit", once.display()))
        .status()
        .unwrap();
    assert!(status.success());
    let (a, b) = (std::fs::read(&restarted).unwrap(), std::fs::read(&once).unwrap());
    assert!(a == b, "the restarted app doesn't show the count it had");
    // And not what a fresh one shows.
    let fresh = dir.join("fresh.png");
    let status = counter()
        .env("KOMPOZ_SCRIPT", format!("resize 400 500;wait 10;shot {};quit", fresh.display()))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(std::fs::read(&fresh).unwrap() != a);
}
