//! (stage 16 T1) Hot restart's side in the app (`cargo xtask dev`): the tool rebuilds the app as its sources change
//! and starts the new build in place of the old, the app's state and its window's place kept between them.
//!
//! - `KOMPOZ_DEV_CONTROL=stdin`: the tool's requests come on the app's standard input, a line each. `quit` (or the
//!   input closing: the tool is gone) ends the app as its user closing it would — its state written to
//!   `KOMPOZ_STATE_FILE` (`remember_saveable`'s, as Android keeps an app's when it ends it: what the next build
//!   starts with), its windows' places to `KOMPOZ_WINDOW_FILE` — so a rebuilt app is started where the old one was.
//!   A line is read on a thread of its own; the app's loop is woken and ends at its next frame.
//! - `KOMPOZ_WINDOW_FILE=path`: each window's place, size and placement, by its title (a line each: title, x and y
//!   in dp from the screen's top left or `-` where the platform places windows itself — Wayland —, width and
//!   height in dp, the placement), written as the app ends and read as a window of that title opens: the window as
//!   it was, whatever size the app's code gives it first.
//!
//! Nothing here runs unless the tool set those variables.

use kompoz_ui::HostHandle;
use kompoz_ui::window::WindowPlacement;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The tool asked the app to end.
static QUIT: AtomicBool = AtomicBool::new(false);
/// The root's host, woken when it does.
static ROOT: Mutex<Option<HostHandle>> = Mutex::new(None);

/// Starts reading the tool's requests (`KOMPOZ_DEV_CONTROL=stdin`) for the app whose root host is `root`; once.
pub(crate) fn start_control(option: Option<String>, root: HostHandle) {
    *ROOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(root);
    // (none on the web: no standard input there, a page's reload is its restart)
    #[cfg(target_family = "wasm")]
    let _ = option;
    #[cfg(not(target_family = "wasm"))]
    if option.as_deref() == Some("stdin") {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let spawned = std::thread::Builder::new().name("kompoz-dev".into()).spawn(|| {
                control(std::io::stdin().lock());
            });
            if spawned.is_err() {
                crate::system::log("kompoz: dev: no thread to read the tool's requests on");
            }
        });
    }
}

/// Reads requests from `input` until `quit` or its end, then asks the app to end. (No standard input on the web:
/// a page's reload is its restart there.)
#[cfg(not(target_family = "wasm"))]
pub(crate) fn control(input: impl std::io::BufRead) {
    for line in input.lines() {
        match line {
            Ok(line) if line.trim() == "quit" => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    request_quit();
}

/// Asks the app to end at its next frame (the tool's `quit`).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn request_quit() {
    QUIT.store(true, Ordering::SeqCst);
    if let Some(root) = ROOT.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        root.wake();
    }
}

/// Whether the tool asked the app to end.
pub(crate) fn quit_requested() -> bool {
    QUIT.load(Ordering::SeqCst)
}

/// Forgets a request (the next test).
#[cfg(test)]
pub(crate) fn reset() {
    QUIT.store(false, Ordering::SeqCst);
    *ROOT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A window's place as `KOMPOZ_WINDOW_FILE` keeps it (dp).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Geometry {
    pub position: Option<(f32, f32)>,
    pub size: (f32, f32),
    pub placement: WindowPlacement,
}

fn placement_name(p: WindowPlacement) -> &'static str {
    match p {
        WindowPlacement::Floating => "floating",
        WindowPlacement::Maximized => "maximized",
        WindowPlacement::Fullscreen => "fullscreen",
    }
}

/// The file's windows: title and place.
fn parse(text: &str) -> Vec<(String, Geometry)> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() != 6 {
                return None;
            }
            let position = match (f[1].parse::<f32>(), f[2].parse::<f32>()) {
                (Ok(x), Ok(y)) => Some((x, y)),
                _ => None,
            };
            let size = (f[3].parse::<f32>().ok()?, f[4].parse::<f32>().ok()?);
            let placement = match f[5] {
                "maximized" => WindowPlacement::Maximized,
                "fullscreen" => WindowPlacement::Fullscreen,
                _ => WindowPlacement::Floating,
            };
            Some((f[0].to_string(), Geometry { position, size, placement }))
        })
        .collect()
}

/// The place `path` keeps for the window titled `title`.
pub(crate) fn read_geometry(path: &str, title: &str) -> Option<Geometry> {
    let text = std::fs::read_to_string(path).ok()?;
    parse(&text).into_iter().find(|(t, _)| t == title).map(|(_, g)| g)
}

/// `geometry` kept in `path` for the window titled `title` (the file's other windows kept).
pub(crate) fn write_geometry(path: &str, title: &str, geometry: Geometry) -> std::io::Result<()> {
    let mut windows = std::fs::read_to_string(path).map(|t| parse(&t)).unwrap_or_default();
    windows.retain(|(t, _)| t != title);
    // (a title is one line, a field: its tabs and line ends as spaces)
    let title: String = title.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect();
    windows.push((title, geometry));
    let text: String = windows
        .iter()
        .map(|(t, g)| {
            let (x, y) = match g.position {
                Some((x, y)) => (x.round().to_string(), y.round().to_string()),
                None => ("-".to_string(), "-".to_string()),
            };
            format!("{t}\t{x}\t{y}\t{}\t{}\t{}\n", g.size.0.round(), g.size.1.round(), placement_name(g.placement))
        })
        .collect();
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_places_round_trip_by_title() {
        let dir = std::env::temp_dir().join(format!("kompoz-dev-geometry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("windows").to_string_lossy().into_owned();
        let main =
            Geometry { position: Some((100.0, 50.0)), size: (360.0, 480.0), placement: WindowPlacement::Floating };
        let other = Geometry { position: None, size: (800.0, 600.0), placement: WindowPlacement::Maximized };
        write_geometry(&path, "Sayaç", main).unwrap();
        write_geometry(&path, "Other\twindow", other).unwrap();
        // Written again: replaced, the other kept.
        let moved = Geometry { position: Some((10.0, 20.0)), ..main };
        write_geometry(&path, "Sayaç", moved).unwrap();
        assert_eq!(read_geometry(&path, "Sayaç"), Some(moved));
        assert_eq!(read_geometry(&path, "Other window"), Some(other));
        assert_eq!(read_geometry(&path, "None"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quit_comes_on_a_line_or_at_the_end() {
        reset();
        control(std::io::Cursor::new("hello\nquit\nmore\n"));
        assert!(quit_requested());
        reset();
        assert!(!quit_requested());
        control(std::io::Cursor::new(""));
        assert!(quit_requested());
        reset();
    }
}
