//! `KOMPOZ_SCRIPT`: drives the app without a user, for UI tests and screenshots.
//!
//! ```text
//! KOMPOZ_SCRIPT="click 100 200; type hello; key enter; wait 30; shot out.png; quit"
//! ```
//!
//! Commands, `;` apart (positions in dp; times in frames or ms):
//! `wait n` (frames), `sleep ms` (real time, for other threads), `realtime` (the rest in real time), `click x y`,
//! `rclick x y`, `mclick x y`, `down x y`, `up x y`, `move x y`, `fdown id x y`, `fmove id x y`, `fup id x y`,
//! `drag x1 y1 x2 y2`, `mdrag x1 y1 x2 y2` (with the mouse), `swipe x1 y1 x2 y2 frames`, `wheel x y notches`,
//! `zoom x y factor`, `dropfile x y path`, `droptext x y text`,
//! `window focuslost|focusgained|minimized|restored|close` (as the platform's events), `window minimize` (the
//! platform's window minimized: stage 19), `type text`, `key [ctrl+][shift+][alt+][meta+]name` (`control+`,
//! `option+` and `cmd+` too; enter,
//! backspace, escape, tab, space, up, down, left, right, home, end, delete, pageup, pagedown, a letter, a digit,
//! f1–f24, and (stage 19) `=`, `+`, `-`, `,`, `.`, `/`, `` ` ``, `[`, `]`, `'`, `\`: `key ctrl+=`, `key ctrl+-`; (stage
//! 20) names, letters and prefixes in any case: `key F11`, `key Ctrl+S`, `key Escape`; a name it doesn't know is an
//! error in the log that lists the names),
//! `resize w h` (window points), `shot path.png`, `quit`; (stage 20) the clipboard as another app would fill it, on
//! the headless platform only (elsewhere the command is an error in the log and the system's clipboard is left as it
//! is): `clipfiles path path…` (files copied in a file manager: a `text/uri-list` of their `file://` URIs; a path
//! with blanks in double quotes, `clipfiles "/tmp/a b.png" /tmp/c.txt`), `cliptext text` (the rest of the line, as
//! `type`'s), `cliphtml html` (`text/html`, and its text as `text/plain`), `clipclear` (nothing on it).
//! (stage 19) The mouse's commands — `click`, `rclick`, `mclick`,
//! `down`, `up`, `move`, `drag`, `mdrag`, `wheel` — take the modifier keys held as their first word
//! (`click ctrl 70 70`, `click ctrl+shift 70 70`, `wheel ctrl 70 70 1`): they are held for that command alone, a click
//! with them is the mouse's (the button's press and release, as a Ctrl+click is), not a touch's; `@Title: command` runs `command` in the app's
//! window of that title (a `Window`'s), at its next frame; in an app of windows (`application`,
//! `singleWindowApplication`) a command without a title is its first window's (but `wait`, `sleep`, `realtime`,
//! `quit`: the app's). Time is virtual while a script runs (16.7 ms a frame), so
//! animations are deterministic (the app's windows' frames follow it); then it goes on in real time.

use crate::keys::{DIGITS, FUNCTION_KEYS, LETTERS};
use kompoz_graphics::Offset;
use kompoz_ui::input::{Key, KeyModifiers};

/// A script's state.
#[derive(Clone, Debug, Default)]
pub(crate) struct Script {
    pub commands: Vec<String>,
    pub next: usize,
    pub wait_frames: i32,
    /// `sleep`: real time going by (the platform's clock), for work on other threads.
    pub sleep_until: i64,
    /// Its virtual clock.
    pub clock: i64,
    /// A swipe in progress: one pointer move a frame, so it has a real velocity.
    pub swipe_from: Offset,
    pub swipe_to: Offset,
    pub swipe_frames: i32,
    pub swipe_step: i32,
    /// `realtime`: from there on the clock is real and frames are paced as without a script.
    pub realtime: bool,
    /// Held: an app of windows' root waits for its windows to run what it handed them.
    pub held: bool,
    /// Its `quit` held: the app's windows still run what its script handed them (a shot's frame to come).
    pub quit_held: bool,
}

impl Script {
    /// The script `text` (its commands, `;` apart, blank ones left out).
    pub fn parse(text: &str) -> Script {
        let commands = text.split(';').filter(|c| !c.trim().is_empty()).map(str::to_string).collect();
        Script { commands, ..Script::default() }
    }

    pub fn enabled(&self) -> bool {
        !self.commands.is_empty()
    }

    pub fn running(&self) -> bool {
        self.next < self.commands.len()
            || self.wait_frames > 0
            || self.sleep_until > 0
            || self.swipe_step < self.swipe_frames
    }
}

/// A window event a script sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WindowEvent {
    FocusLost,
    FocusGained,
    Minimized,
    Restored,
    /// The user closing it (the window manager's close).
    Close,
    /// (stage 19) The platform's window minimized for real (its events follow).
    Minimize,
}

/// A script's command.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Command {
    Wait(i32),
    Realtime,
    Sleep(i32),
    Click(Offset),
    RightClick(Offset),
    MiddleClick(Offset),
    Down(Offset),
    Up(Offset),
    Move(Offset),
    FingerDown(i64, Offset),
    FingerMove(i64, Offset),
    FingerUp(i64, Offset),
    Drag {
        from: Offset,
        to: Offset,
        mouse: bool,
    },
    Swipe {
        from: Offset,
        to: Offset,
        frames: i32,
    },
    Wheel(Offset, f32),
    Zoom(Offset, f32),
    DropFile(Offset, String),
    DropText(Offset, String),
    Window(Option<WindowEvent>),
    Type(String),
    /// A key named, or (stage 20) the error to log about its name.
    Key(Result<(Key, KeyModifiers), String>),
    /// (stage 19) A mouse's command with these modifier keys held (`click ctrl 70 70`).
    Held(KeyModifiers, Box<Command>),
    Resize(i32, i32),
    Shot(String),
    /// (stage 20) The clipboard filled as another app would (the headless platform's): files, a text, HTML, nothing.
    ClipFiles(Vec<String>),
    ClipText(String),
    ClipHtml(String),
    ClipClear,
    Quit,
    Unknown(String),
}

/// A line's words, whitespace apart: each word's start too, for what takes the rest of the line.
struct Words<'a> {
    line: &'a str,
    at: usize,
}

impl<'a> Words<'a> {
    fn next(&mut self) -> Option<&'a str> {
        let rest = &self.line[self.at..];
        let start = rest.len() - rest.trim_start().len();
        let rest = &rest[start..];
        if rest.is_empty() {
            self.at = self.line.len();
            return None;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        self.at += start + end;
        Some(&rest[..end])
    }

    /// A number (0 where there is none or it isn't one, as a failed `>>` leaves it).
    fn number<T: std::str::FromStr + Default>(&mut self) -> T {
        self.next().and_then(|w| w.parse().ok()).unwrap_or_default()
    }

    fn offset(&mut self) -> Offset {
        let x = self.number();
        let y = self.number();
        Offset::new(x, y)
    }

    /// (stage 20) A word, or what double quotes hold (`"/tmp/a b.png"`: a path with blanks in it). There are no
    /// escapes: the next quote ends it (one never closed: the rest of the line), and a `;` ends the command as
    /// everywhere.
    fn quoted(&mut self) -> Option<String> {
        let rest = &self.line[self.at..];
        let start = rest.len() - rest.trim_start().len();
        let Some(held) = rest[start..].strip_prefix('"') else {
            return self.next().map(str::to_string);
        };
        let end = held.find('"');
        self.at += start + 1 + end.map_or(held.len(), |e| e + 1);
        Some(held[..end.unwrap_or(held.len())].to_string())
    }

    /// The rest of the line from its next word on.
    fn rest(&mut self) -> String {
        let rest = self.line[self.at..].trim_start();
        self.at = self.line.len();
        rest.to_string()
    }
}

/// Modifier keys as a mouse's command names them: `ctrl` (`control`), `shift`, `alt` (`option`), `meta` (`cmd`),
/// `+` between.
fn modifiers_named(word: &str) -> Option<KeyModifiers> {
    let mut held = KeyModifiers::None;
    for name in word.split('+') {
        held = held
            | match name {
                "ctrl" | "control" => KeyModifiers::Ctrl,
                "shift" => KeyModifiers::Shift,
                "alt" | "option" => KeyModifiers::Alt,
                "meta" | "cmd" => KeyModifiers::Meta,
                _ => return None,
            };
    }
    Some(held)
}

/// A command's line parsed.
pub(crate) fn parse_command(line: &str) -> Option<Command> {
    let mut w = Words { line, at: 0 };
    let name = w.next()?;
    // (stage 19) A mouse's command with modifier keys held: their names before its numbers.
    if matches!(name, "click" | "rclick" | "mclick" | "down" | "up" | "move" | "drag" | "mdrag" | "wheel") {
        let mut ahead = Words { line, at: w.at };
        if let Some(held) = ahead.next().and_then(modifiers_named) {
            let rest = format!("{name} {}", &line[ahead.at..]);
            let command = parse_command(&rest)?;
            return Some(Command::Held(held, Box::new(command)));
        }
    }
    Some(match name {
        "wait" => Command::Wait(w.number()),
        "realtime" => Command::Realtime,
        "sleep" => Command::Sleep(w.number()),
        "click" => Command::Click(w.offset()),
        "rclick" => Command::RightClick(w.offset()),
        "mclick" => Command::MiddleClick(w.offset()),
        "down" => Command::Down(w.offset()),
        "up" => Command::Up(w.offset()),
        "move" => Command::Move(w.offset()),
        "fdown" | "fmove" | "fup" => {
            let id = w.number();
            let at = w.offset();
            match name {
                "fdown" => Command::FingerDown(id, at),
                "fmove" => Command::FingerMove(id, at),
                _ => Command::FingerUp(id, at),
            }
        }
        "drag" | "mdrag" => {
            let from = w.offset();
            let to = w.offset();
            Command::Drag { from, to, mouse: name == "mdrag" }
        }
        "swipe" => {
            let from = w.offset();
            let to = w.offset();
            let frames = w.next().and_then(|f| f.parse().ok()).unwrap_or(10);
            Command::Swipe { from, to, frames }
        }
        "wheel" => {
            let at = w.offset();
            Command::Wheel(at, w.number())
        }
        "zoom" => {
            let at = w.offset();
            Command::Zoom(at, w.next().and_then(|f| f.parse().ok()).unwrap_or(1.0))
        }
        "dropfile" | "droptext" => {
            let at = w.offset();
            let what = w.rest();
            if name == "dropfile" { Command::DropFile(at, what) } else { Command::DropText(at, what) }
        }
        "window" => Command::Window(match w.next() {
            Some("focuslost") => Some(WindowEvent::FocusLost),
            Some("focusgained") => Some(WindowEvent::FocusGained),
            Some("minimized") => Some(WindowEvent::Minimized),
            Some("restored") => Some(WindowEvent::Restored),
            Some("close") => Some(WindowEvent::Close),
            Some("minimize") => Some(WindowEvent::Minimize),
            _ => None,
        }),
        "type" => Command::Type(w.rest()),
        "key" => Command::Key(match w.next() {
            Some(name) => key_named(name),
            None => Err("kompoz: script: 'key' names no key (key [ctrl+][shift+][alt+][meta+]name)".to_string()),
        }),
        "resize" => {
            let width = w.number();
            Command::Resize(width, w.number())
        }
        "shot" => Command::Shot(w.next().unwrap_or("").to_string()),
        "clipfiles" => Command::ClipFiles(std::iter::from_fn(|| w.quoted()).collect()),
        "cliptext" => Command::ClipText(w.rest()),
        "cliphtml" => Command::ClipHtml(w.rest()),
        "clipclear" => Command::ClipClear,
        "quit" => Command::Quit,
        other => Command::Unknown(other.to_string()),
    })
}

/// The keys a script names by a word (in any case: `Escape`, `ESCAPE` and `escape` are one).
const NAMED_KEYS: [(&str, Key); 14] = [
    ("enter", Key::Enter),
    ("backspace", Key::Backspace),
    ("escape", Key::Escape),
    ("tab", Key::Tab),
    ("space", Key::Spacebar),
    ("up", Key::DirectionUp),
    ("down", Key::DirectionDown),
    ("left", Key::DirectionLeft),
    ("right", Key::DirectionRight),
    ("home", Key::MoveHome),
    ("end", Key::MoveEnd),
    ("delete", Key::Delete),
    ("pageup", Key::PageUp),
    ("pagedown", Key::PageDown),
];

/// The modifier keys' prefixes (in any case: `Ctrl+`, `CTRL+`).
const MODIFIER_PREFIXES: [(&str, KeyModifiers); 7] = [
    ("ctrl+", KeyModifiers::Ctrl),
    ("control+", KeyModifiers::Ctrl),
    ("shift+", KeyModifiers::Shift),
    ("alt+", KeyModifiers::Alt),
    ("option+", KeyModifiers::Alt),
    ("meta+", KeyModifiers::Meta),
    ("cmd+", KeyModifiers::Meta),
];

/// The names a script's `key` takes, as the error about one it doesn't know says them.
fn key_names() -> String {
    let named: Vec<&str> = NAMED_KEYS.iter().map(|(n, _)| *n).collect();
    let prefixes: Vec<&str> = MODIFIER_PREFIXES.iter().map(|(p, _)| *p).collect();
    format!(
        "{}, a letter, a digit, f1–f24, = + - , . / ` [ ] ' \\; in front, in any order: {}; in any case: F11, Ctrl+S",
        named.join(", "),
        prefixes.join(" ")
    )
}

/// A key as a script names it: `ctrl+` (`control+`), `shift+`, `alt+` (`option+`) and `meta+` (`cmd+`) in front (any
/// order, each held across the key), then a name, a letter, a digit, f1–f24 or (stage 19) a punctuation key's
/// character (`=`, `+`, `-`: `ctrl++` is Ctrl and the plus key). (stage 20) Names, letters and prefixes in any case
/// (`F11`, `Ctrl+S`, `Escape`; a capital letter is its key, Shift is named: `shift+a`). One it doesn't know: the error
/// to log, which says the names there are.
pub(crate) fn key_named(name: &str) -> Result<(Key, KeyModifiers), String> {
    let unknown = || format!("kompoz: script: unknown key '{name}' (the keys: {})", key_names());
    let lower = name.to_ascii_lowercase();
    let mut modifiers = KeyModifiers::None;
    let mut bare = lower.as_str();
    'prefixes: loop {
        for (prefix, flag) in MODIFIER_PREFIXES {
            if let Some(rest) = bare.strip_prefix(prefix) {
                modifiers = modifiers | flag;
                bare = rest;
                continue 'prefixes;
            }
        }
        break;
    }
    if let Some(&(_, key)) = NAMED_KEYS.iter().find(|(n, _)| *n == bare) {
        return Ok((key, modifiers));
    }
    let b = bare.as_bytes();
    let key = match b {
        [c @ b'a'..=b'z'] => LETTERS[(c - b'a') as usize],
        [c @ b'0'..=b'9'] => DIGITS[(c - b'0') as usize],
        [b'='] => Key::Equals,
        [b'+'] => Key::Plus,
        [b'-'] => Key::Minus,
        [b','] => Key::Comma,
        [b'.'] => Key::Period,
        [b'/'] => Key::Slash,
        [b'`'] => Key::Grave,
        [b'['] => Key::LeftBracket,
        [b']'] => Key::RightBracket,
        [b'\''] => Key::Apostrophe,
        [b'\\'] => Key::Backslash,
        [b'f', ..] => match bare[1..].parse::<usize>().ok().filter(|n| (1..=24).contains(n)) {
            Some(n) => FUNCTION_KEYS[n - 1],
            None => return Err(unknown()),
        },
        _ => return Err(unknown()),
    };
    Ok((key, modifiers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_read_as_cpps() {
        let o = Offset::new;
        assert_eq!(parse_command(" click 70 70"), Some(Command::Click(o(70.0, 70.0))));
        assert_eq!(parse_command("wait 30"), Some(Command::Wait(30)));
        assert_eq!(parse_command("wait"), Some(Command::Wait(0)));
        assert_eq!(
            parse_command("swipe 1 2 3 4"),
            Some(Command::Swipe { from: o(1.0, 2.0), to: o(3.0, 4.0), frames: 10 })
        );
        assert_eq!(parse_command("fdown 2 10.5 20"), Some(Command::FingerDown(2, o(10.5, 20.0))));
        assert_eq!(parse_command("type  merhaba dünya "), Some(Command::Type("merhaba dünya ".into())));
        assert_eq!(
            parse_command("dropfile 5 6 /tmp/a b.png"),
            Some(Command::DropFile(o(5.0, 6.0), "/tmp/a b.png".into()))
        );
        assert_eq!(parse_command("shot out.png"), Some(Command::Shot("out.png".into())));
        assert_eq!(parse_command("window minimized"), Some(Command::Window(Some(WindowEvent::Minimized))));
        assert_eq!(parse_command("window minimize"), Some(Command::Window(Some(WindowEvent::Minimize))));
        assert_eq!(parse_command("zoom 1 2"), Some(Command::Zoom(o(1.0, 2.0), 1.0)));
        assert_eq!(parse_command("dance"), Some(Command::Unknown("dance".into())));
        assert_eq!(parse_command("   "), None);
        let script = Script::parse("wait 30;click 70 70; ;shot shot.png;quit");
        assert_eq!(script.commands.len(), 4);
        assert!(script.enabled() && script.running());
    }

    #[test]
    fn the_clipboards_commands() {
        let files = |paths: &[&str]| Some(Command::ClipFiles(paths.iter().map(|p| p.to_string()).collect()));
        assert_eq!(parse_command("clipfiles /tmp/a.png /tmp/b.txt"), files(&["/tmp/a.png", "/tmp/b.txt"]));
        assert_eq!(
            parse_command(r#" clipfiles "/tmp/a b.png"  C:\Users\x\c.txt "rel/d e" "#),
            files(&["/tmp/a b.png", r"C:\Users\x\c.txt", "rel/d e"])
        );
        assert_eq!(parse_command(r#"clipfiles "/tmp/never closed"#), files(&["/tmp/never closed"]));
        assert_eq!(parse_command("clipfiles \"\""), files(&[""]));
        assert_eq!(parse_command("clipfiles"), files(&[]));
        assert_eq!(parse_command("cliptext  merhaba \"dünya\" "), Some(Command::ClipText("merhaba \"dünya\" ".into())));
        assert_eq!(parse_command("cliphtml <b>kalın</b> yazı"), Some(Command::ClipHtml("<b>kalın</b> yazı".into())));
        assert_eq!(parse_command("clipclear"), Some(Command::ClipClear));
    }

    #[test]
    fn keys_are_named_as_cpps() {
        let key_named = |name: &str| key_named(name).ok();
        assert_eq!(key_named("enter"), Some((Key::Enter, KeyModifiers::None)));
        assert_eq!(key_named("ctrl+shift+a"), Some((Key::A, KeyModifiers::Ctrl | KeyModifiers::Shift)));
        assert_eq!(key_named("alt+7"), Some((Key::Seven, KeyModifiers::Alt)));
        assert_eq!(key_named("f12"), Some((Key::F12, KeyModifiers::None)));
        assert_eq!(key_named("f24"), Some((Key::F24, KeyModifiers::None)));
        assert_eq!(key_named("home"), Some((Key::MoveHome, KeyModifiers::None)));
        assert_eq!(key_named("f25"), None);
        assert_eq!(key_named("f0"), None);
        assert_eq!(key_named("f"), Some((Key::F, KeyModifiers::None)));
        assert_eq!(key_named("ctrl+"), None);
        assert_eq!(key_named("ab"), None);
        // (stage 19) Zoom's shortcuts, the punctuation keys, Meta.
        assert_eq!(key_named("ctrl+="), Some((Key::Equals, KeyModifiers::Ctrl)));
        assert_eq!(key_named("ctrl++"), Some((Key::Plus, KeyModifiers::Ctrl)));
        assert_eq!(key_named("ctrl+-"), Some((Key::Minus, KeyModifiers::Ctrl)));
        assert_eq!(key_named("+"), Some((Key::Plus, KeyModifiers::None)));
        assert_eq!(key_named("ctrl+shift+="), Some((Key::Equals, KeyModifiers::Ctrl | KeyModifiers::Shift)));
        assert_eq!(key_named("meta+,"), Some((Key::Comma, KeyModifiers::Meta)));
        assert_eq!(key_named("cmd+q"), Some((Key::Q, KeyModifiers::Meta)));
        // (stage 20) Ctrl and Alt by their macOS names too; the modifiers in any order
        assert_eq!(key_named("ctrl+a"), Some((Key::A, KeyModifiers::Ctrl)));
        assert_eq!(key_named("control+a"), Some((Key::A, KeyModifiers::Ctrl)));
        assert_eq!(key_named("meta+a"), Some((Key::A, KeyModifiers::Meta)));
        assert_eq!(key_named("cmd+a"), Some((Key::A, KeyModifiers::Meta)));
        assert_eq!(key_named("option+left"), Some((Key::DirectionLeft, KeyModifiers::Alt)));
        assert_eq!(key_named("shift+ctrl+left"), Some((Key::DirectionLeft, KeyModifiers::Ctrl | KeyModifiers::Shift)));
        assert_eq!(parse_command("key control+a"), Some(Command::Key(Ok((Key::A, KeyModifiers::Ctrl)))));
    }

    /// (stage 20) Names, letters and modifier prefixes in any case (`F11` as an app's test writes it); the punctuation
    /// keys as they are; a name not known an error that says the names there are.
    #[test]
    fn key_names_are_read_in_any_case() {
        let key_named = |name: &str| key_named(name).ok();
        assert_eq!(key_named("F11"), Some((Key::F11, KeyModifiers::None)));
        assert_eq!(key_named("F1"), Some((Key::F1, KeyModifiers::None)));
        assert_eq!(key_named("Escape"), Some((Key::Escape, KeyModifiers::None)));
        assert_eq!(key_named("PAGEDOWN"), Some((Key::PageDown, KeyModifiers::None)));
        assert_eq!(key_named("Ctrl+S"), Some((Key::S, KeyModifiers::Ctrl)));
        assert_eq!(key_named("CTRL+Shift+Left"), Some((Key::DirectionLeft, KeyModifiers::Ctrl | KeyModifiers::Shift)));
        assert_eq!(key_named("Cmd+Q"), Some((Key::Q, KeyModifiers::Meta)));
        assert_eq!(key_named("Option+F4"), Some((Key::F4, KeyModifiers::Alt)));
        assert_eq!(key_named("A"), Some((Key::A, KeyModifiers::None)));
        assert_eq!(key_named("Ctrl++"), Some((Key::Plus, KeyModifiers::Ctrl)));
        assert_eq!(key_named("Ctrl+\\"), Some((Key::Backslash, KeyModifiers::Ctrl)));
        assert_eq!(key_named("F25"), None);
        let error = super::key_named("F25").unwrap_err();
        assert!(error.starts_with("kompoz: script: unknown key 'F25' (the keys: enter, backspace,"), "{error}");
        assert!(error.contains("f1–f24") && error.contains("ctrl+ control+ shift+"), "{error}");
        assert!(super::key_named("Hyper+a").unwrap_err().contains("'Hyper+a'"));
        assert_eq!(parse_command("key F11"), Some(Command::Key(Ok((Key::F11, KeyModifiers::None)))));
        assert!(matches!(parse_command("key"), Some(Command::Key(Err(e))) if e.contains("names no key")));
        assert!(matches!(parse_command("key nope"), Some(Command::Key(Err(e))) if e.contains("unknown key 'nope'")));
    }

    #[test]
    fn a_mouses_commands_take_the_modifiers_held() {
        let o = Offset::new;
        let held = |m, c| Some(Command::Held(m, Box::new(c)));
        assert_eq!(parse_command("click ctrl 70 70"), held(KeyModifiers::Ctrl, Command::Click(o(70.0, 70.0))));
        assert_eq!(
            parse_command("click ctrl+shift 1 2"),
            held(KeyModifiers::Ctrl | KeyModifiers::Shift, Command::Click(o(1.0, 2.0)))
        );
        assert_eq!(parse_command("wheel alt 5 6 -2"), held(KeyModifiers::Alt, Command::Wheel(o(5.0, 6.0), -2.0)));
        assert_eq!(
            parse_command("mdrag meta 1 2 3 4"),
            held(KeyModifiers::Meta, Command::Drag { from: o(1.0, 2.0), to: o(3.0, 4.0), mouse: true })
        );
        assert_eq!(parse_command("rclick shift 3 4"), held(KeyModifiers::Shift, Command::RightClick(o(3.0, 4.0))));
        // (a word that names no modifier is the command's own: a number, else nothing)
        assert_eq!(parse_command("click 70 70"), Some(Command::Click(o(70.0, 70.0))));
        assert_eq!(parse_command("click ctrl+x 1 2"), Some(Command::Click(o(0.0, 1.0))));
    }
}
