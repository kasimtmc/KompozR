//! `KOMPOZ_SCRIPT`: drives the app without a user, for UI tests and screenshots.
//!
//! ```text
//! KOMPOZ_SCRIPT="click 100 200; type hello; key enter; wait 30; shot out.png; quit"
//! ```
//!
//! Commands, `;` apart (positions in dp; times in frames or ms):
//! `wait [n]` (frames), `sleep ms` (real time, for other threads), `realtime` (the rest in real time), `click x y`,
//! `rclick x y`, `mclick x y`, `down x y`, `up x y`, `move x y`, `fdown id x y`, `fmove id x y`, `fup id x y`,
//! `drag x1 y1 x2 y2`, `mdrag x1 y1 x2 y2` (with the mouse), (stage 20) `mdown x y`, `mmove x y`, `mup x y` (the
//! mouse's primary button pressed there, the mouse moved, the button let go: a mouse's drag step by step, with
//! `wait` and `shot` between), `swipe x1 y1 x2 y2 [frames]` (10), `wheel x y notches`
//! (up positive) or (stage 20) `wheel x y dx dy` (sideways, right positive, then up: `wheel x y 0 -10` is ten
//! notches down, `wheel x y 3 0` three to the right), `zoom x y [factor]` (1), `dropfile x y path`,
//! `droptext x y text`,
//! `window focuslost|focusgained|minimized|restored|close` (as the platform's events), `window minimize` (the
//! platform's window minimized: stage 19), `type text`, `key [ctrl+][shift+][alt+][meta+]name` (`control+`,
//! `option+` and `cmd+` too; enter,
//! backspace, escape, tab, space, up, down, left, right, home, end, delete, pageup, pagedown, a letter, a digit,
//! f1–f24, and (stage 19) `=`, `+`, `-`, `,`, `.`, `/`, `` ` ``, `[`, `]`, `'`, `\`: `key ctrl+=`, `key ctrl+-`; (stage
//! 20) names, letters and prefixes in any case: `key F11`, `key Ctrl+S`, `key Escape`; a name it doesn't know is an
//! error in the log that lists the names),
//! `resize w h` (window points), `shot path.png` (a path with blanks in double quotes), `quit`; (stage 20) the clipboard as another app would fill it, on
//! the headless platform only (elsewhere the command is an error in the log and the system's clipboard is left as it
//! is): `clipfiles path path…` (files copied in a file manager: a `text/uri-list` of their `file://` URIs; a path
//! with blanks in double quotes, `clipfiles "/tmp/a b.png" /tmp/c.txt`), `cliptext text` (the rest of the line, as
//! `type`'s), `cliphtml html` (`text/html`, and its text as `text/plain`), `clipclear` (nothing on it).
//! (stage 19) The mouse's commands — `click`, `rclick`, `mclick`,
//! `down`, `up`, `move`, `drag`, `mdrag`, (stage 20) `mdown`, `mmove`, `mup`, `wheel` — take the modifier keys held as
//! their first word
//! (`click ctrl 70 70`, `click ctrl+shift 70 70`, `wheel ctrl 70 70 1`): they are held for that command alone, a click
//! with them is the mouse's (the button's press and release, as a Ctrl+click is), not a touch's; `@Title: command` runs `command` in the app's
//! window of that title (a `Window`'s), at its next frame; in an app of windows (`application`,
//! `singleWindowApplication`) a command without a title is its first window's (but `wait`, `sleep`, `realtime`,
//! `quit`: the app's). Time is virtual while a script runs (16.7 ms a frame), so
//! animations are deterministic (the app's windows' frames follow it); then it goes on in real time.
//!
//! (stage 20) Every command keeps to its form: a line with too few words, too many, or one that isn't what it should
//! be (a number where one goes, a name a command knows) is an error in the log naming the command and its form
//! (`kompoz: script: 'wheel 1 2 0 -10 5': expected wheel [modifiers] x y notches, or wheel [modifiers] x y dx dy`),
//! and left out; a command not known lists those there are.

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
    /// (stage 20) The mouse's primary button pressed at a point (the mouse moved there first), the mouse moved, the
    /// button let go: a mouse's drag a command at a time.
    MouseDown(Offset),
    MouseMove(Offset),
    MouseUp(Offset),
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
    /// The wheel turned at a point by notches as a platform's wheel tells them: (stage 20) sideways (`x`, right
    /// positive) and up (`y`, up positive).
    Wheel(Offset, Offset),
    Zoom(Offset, f32),
    DropFile(Offset, String),
    DropText(Offset, String),
    Window(WindowEvent),
    Type(String),
    Key(Key, KeyModifiers),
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
}

/// (stage 20) Each command's form, as the error about a line that doesn't keep to it says it (`[…]` may be left
/// out; `modifiers`: the modifier keys held, `ctrl`, `ctrl+shift`…).
const FORMS: [(&str, &str); 32] = [
    ("wait", "wait [frames]"),
    ("realtime", "realtime"),
    ("sleep", "sleep ms"),
    ("click", "click [modifiers] x y"),
    ("rclick", "rclick [modifiers] x y"),
    ("mclick", "mclick [modifiers] x y"),
    ("down", "down [modifiers] x y"),
    ("up", "up [modifiers] x y"),
    ("move", "move [modifiers] x y"),
    ("mdown", "mdown [modifiers] x y"),
    ("mmove", "mmove [modifiers] x y"),
    ("mup", "mup [modifiers] x y"),
    ("fdown", "fdown id x y"),
    ("fmove", "fmove id x y"),
    ("fup", "fup id x y"),
    ("drag", "drag [modifiers] x1 y1 x2 y2"),
    ("mdrag", "mdrag [modifiers] x1 y1 x2 y2"),
    ("swipe", "swipe x1 y1 x2 y2 [frames]"),
    ("wheel", "wheel [modifiers] x y notches, or wheel [modifiers] x y dx dy"),
    ("zoom", "zoom x y [factor]"),
    ("dropfile", "dropfile x y path"),
    ("droptext", "droptext x y text"),
    ("window", "window focuslost|focusgained|minimized|restored|close|minimize"),
    ("type", "type text"),
    ("key", "key [ctrl+][shift+][alt+][meta+]name"),
    ("resize", "resize width height"),
    ("shot", "shot path.png"),
    ("clipfiles", "clipfiles path path… (a path with blanks in double quotes)"),
    ("cliptext", "cliptext text"),
    ("cliphtml", "cliphtml html"),
    ("clipclear", "clipclear"),
    ("quit", "quit"),
];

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

    /// (stage 20) Whether the line has no word left.
    fn done(&self) -> bool {
        self.line[self.at..].trim().is_empty()
    }

    /// (stage 20) A whole number; none where there is none or the word isn't one.
    fn integer<T: std::str::FromStr>(&mut self) -> Option<T> {
        self.next()?.parse().ok()
    }

    /// (stage 20) A finite number; none where there is none or the word isn't one.
    fn number(&mut self) -> Option<f32> {
        self.next()?.parse::<f32>().ok().filter(|n| n.is_finite())
    }

    /// (stage 20) What `read` reads where a word is left, `default` where none is; none where the word is wrong.
    fn optional<T>(&mut self, default: T, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        if self.done() { Some(default) } else { read(self) }
    }

    fn offset(&mut self) -> Option<Offset> {
        let x = self.number()?;
        let y = self.number()?;
        Some(Offset::new(x, y))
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
/// `+` between; (stage 20) in any case, as `key`'s.
fn modifiers_named(word: &str) -> Option<KeyModifiers> {
    let mut held = KeyModifiers::None;
    for name in word.to_ascii_lowercase().split('+') {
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

/// A command's line parsed: none for a blank one; (stage 20) the error to log for one that isn't a command or doesn't
/// keep to its form — too few words, too many, or one that isn't what it should be (a number, a name) — which names
/// the command and its form (`kompoz: script: 'wheel 1 2 0 -10 5': expected wheel [modifiers] x y notches, or …`).
pub(crate) fn parse_command(line: &str) -> Option<Result<Command, String>> {
    let mut w = Words { line, at: 0 };
    let name = w.next()?;
    let Some(&(_, form)) = FORMS.iter().find(|(n, _)| *n == name) else {
        let names: Vec<&str> = FORMS.iter().map(|(n, _)| *n).collect();
        return Some(Err(format!("kompoz: script: unknown command '{name}' (the commands: {})", names.join(", "))));
    };
    let expected = || format!("kompoz: script: '{}': expected {form}", line.trim());
    // (stage 19) A mouse's command with modifier keys held: their names before its numbers.
    if matches!(
        name,
        "click" | "rclick" | "mclick" | "down" | "up" | "move" | "mdown" | "mmove" | "mup" | "drag" | "mdrag" | "wheel"
    ) {
        let mut ahead = Words { line, at: w.at };
        if let Some(held) = ahead.next().and_then(modifiers_named) {
            let rest = format!("{name} {}", &line[ahead.at..]);
            return Some(match parse_command(&rest)? {
                Ok(command) => Ok(Command::Held(held, Box::new(command))),
                Err(_) => Err(expected()),
            });
        }
    }
    Some(match command_of(name, &mut w) {
        Some(Ok(command)) if w.done() => Ok(command),
        Some(Err(error)) => Err(error),
        _ => Err(expected()),
    })
}

/// Command `name`'s words read from `w`: none where they don't keep to its form (the caller says it, and that no
/// word is left over); an error of its own where it has a better one (a key's name).
fn command_of(name: &str, w: &mut Words) -> Option<Result<Command, String>> {
    let text = |w: &mut Words| Some(w.rest()).filter(|t| !t.is_empty());
    Some(Ok(match name {
        "wait" => Command::Wait(w.optional(0, |w| w.integer().filter(|n| *n >= 0))?),
        "realtime" => Command::Realtime,
        "sleep" => Command::Sleep(w.integer().filter(|n| *n >= 0)?),
        "click" => Command::Click(w.offset()?),
        "rclick" => Command::RightClick(w.offset()?),
        "mclick" => Command::MiddleClick(w.offset()?),
        "down" => Command::Down(w.offset()?),
        "up" => Command::Up(w.offset()?),
        "move" => Command::Move(w.offset()?),
        "mdown" => Command::MouseDown(w.offset()?),
        "mmove" => Command::MouseMove(w.offset()?),
        "mup" => Command::MouseUp(w.offset()?),
        "fdown" | "fmove" | "fup" => {
            let id = w.integer()?;
            let at = w.offset()?;
            match name {
                "fdown" => Command::FingerDown(id, at),
                "fmove" => Command::FingerMove(id, at),
                _ => Command::FingerUp(id, at),
            }
        }
        "drag" | "mdrag" => {
            let from = w.offset()?;
            let to = w.offset()?;
            Command::Drag { from, to, mouse: name == "mdrag" }
        }
        "swipe" => {
            let from = w.offset()?;
            let to = w.offset()?;
            let frames = w.optional(10, |w| w.integer().filter(|n| *n >= 1))?;
            Command::Swipe { from, to, frames }
        }
        // (stage 20) One amount: the wheel up (positive) or down; two: sideways (right positive), then up.
        "wheel" => {
            let at = w.offset()?;
            let first = w.number()?;
            match w.optional(None, |w| w.number().map(Some))? {
                None => Command::Wheel(at, Offset::new(0.0, first)),
                Some(up) => Command::Wheel(at, Offset::new(first, up)),
            }
        }
        "zoom" => {
            let at = w.offset()?;
            Command::Zoom(at, w.optional(1.0, |w| w.number().filter(|f| *f > 0.0))?)
        }
        "dropfile" | "droptext" => {
            let at = w.offset()?;
            let what = text(w)?;
            if name == "dropfile" { Command::DropFile(at, what) } else { Command::DropText(at, what) }
        }
        "window" => Command::Window(match w.next()? {
            "focuslost" => WindowEvent::FocusLost,
            "focusgained" => WindowEvent::FocusGained,
            "minimized" => WindowEvent::Minimized,
            "restored" => WindowEvent::Restored,
            "close" => WindowEvent::Close,
            "minimize" => WindowEvent::Minimize,
            _ => return None,
        }),
        "type" => Command::Type(text(w)?),
        "key" => {
            let named = w.next()?;
            if !w.done() {
                return None;
            }
            return Some(key_named(named).map(|(key, modifiers)| Command::Key(key, modifiers)));
        }
        "resize" => {
            let width = w.integer().filter(|n| *n > 0)?;
            Command::Resize(width, w.integer().filter(|n| *n > 0)?)
        }
        "shot" => Command::Shot(w.quoted().filter(|p| !p.is_empty())?),
        "clipfiles" => {
            let paths: Vec<String> = std::iter::from_fn(|| w.quoted()).collect();
            if paths.is_empty() || paths.iter().any(String::is_empty) {
                return None;
            }
            Command::ClipFiles(paths)
        }
        "cliptext" => Command::ClipText(text(w)?),
        "cliphtml" => Command::ClipHtml(text(w)?),
        "clipclear" => Command::ClipClear,
        "quit" => Command::Quit,
        _ => return None,
    }))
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

    /// A line read as its command.
    fn ok(command: Command) -> Option<Result<Command, String>> {
        Some(Ok(command))
    }

    /// The error a line reads as (it must be one).
    fn error(line: &str) -> String {
        match parse_command(line) {
            Some(Err(e)) => e,
            other => panic!("'{line}' read as {other:?}, not an error"),
        }
    }

    #[test]
    fn commands_read_as_cpps() {
        let o = Offset::new;
        assert_eq!(parse_command(" click 70 70"), ok(Command::Click(o(70.0, 70.0))));
        assert_eq!(parse_command("wait 30"), ok(Command::Wait(30)));
        assert_eq!(parse_command("wait"), ok(Command::Wait(0)));
        assert_eq!(
            parse_command("swipe 1 2 3 4"),
            ok(Command::Swipe { from: o(1.0, 2.0), to: o(3.0, 4.0), frames: 10 })
        );
        assert_eq!(
            parse_command("swipe 1 2 3 4 5"),
            ok(Command::Swipe { from: o(1.0, 2.0), to: o(3.0, 4.0), frames: 5 })
        );
        assert_eq!(parse_command("fdown 2 10.5 20"), ok(Command::FingerDown(2, o(10.5, 20.0))));
        assert_eq!(parse_command("type  merhaba dünya "), ok(Command::Type("merhaba dünya ".into())));
        assert_eq!(
            parse_command("dropfile 5 6 /tmp/a b.png"),
            ok(Command::DropFile(o(5.0, 6.0), "/tmp/a b.png".into()))
        );
        assert_eq!(parse_command("shot out.png"), ok(Command::Shot("out.png".into())));
        assert_eq!(parse_command("shot \"/tmp/a b.png\""), ok(Command::Shot("/tmp/a b.png".into())));
        assert_eq!(parse_command("window minimized"), ok(Command::Window(WindowEvent::Minimized)));
        assert_eq!(parse_command("window minimize"), ok(Command::Window(WindowEvent::Minimize)));
        assert_eq!(parse_command("zoom 1 2"), ok(Command::Zoom(o(1.0, 2.0), 1.0)));
        assert_eq!(parse_command("zoom 1 2 1.5"), ok(Command::Zoom(o(1.0, 2.0), 1.5)));
        assert_eq!(parse_command("resize 320 240"), ok(Command::Resize(320, 240)));
        assert_eq!(parse_command("sleep 200"), ok(Command::Sleep(200)));
        assert_eq!(parse_command("quit"), ok(Command::Quit));
        assert_eq!(parse_command("   "), None);
        let script = Script::parse("wait 30;click 70 70; ;shot shot.png;quit");
        assert_eq!(script.commands.len(), 4);
        assert!(script.enabled() && script.running());
    }

    /// (stage 20) The wheel by one amount (up positive) or two (sideways, right positive, then up): `wheel x y 0 -10`
    /// is ten notches down, not nothing.
    #[test]
    fn the_wheel_turns_by_one_amount_or_two() {
        let o = Offset::new;
        assert_eq!(parse_command("wheel 5 6 -2"), ok(Command::Wheel(o(5.0, 6.0), o(0.0, -2.0))));
        assert_eq!(parse_command("wheel 5 6 0 -10"), ok(Command::Wheel(o(5.0, 6.0), o(0.0, -10.0))));
        assert_eq!(parse_command("wheel 5 6 3 0"), ok(Command::Wheel(o(5.0, 6.0), o(3.0, 0.0))));
        assert_eq!(parse_command("wheel 5 6 -1.5 0.5"), ok(Command::Wheel(o(5.0, 6.0), o(-1.5, 0.5))));
        assert_eq!(
            parse_command("wheel shift 70 70 0 -3"),
            ok(Command::Held(KeyModifiers::Shift, Box::new(Command::Wheel(o(70.0, 70.0), o(0.0, -3.0)))))
        );
        let form = "expected wheel [modifiers] x y notches, or wheel [modifiers] x y dx dy";
        assert_eq!(error("wheel 1 2 0 -10 5"), format!("kompoz: script: 'wheel 1 2 0 -10 5': {form}"));
        assert_eq!(error("wheel 1 2"), format!("kompoz: script: 'wheel 1 2': {form}"));
        assert_eq!(error("wheel 1 2 down"), format!("kompoz: script: 'wheel 1 2 down': {form}"));
        assert_eq!(error("wheel ctrl 1 2"), format!("kompoz: script: 'wheel ctrl 1 2': {form}"));
    }

    /// (stage 20) Every command keeps to its form: too few words, too many, or one that isn't what it should be is an
    /// error naming the command and its form; a command not known lists those there are.
    #[test]
    fn a_line_off_its_form_is_an_error_naming_it() {
        let expected = |line: &str, form: &str| {
            assert_eq!(error(line), format!("kompoz: script: '{}': expected {form}", line.trim()), "{line}");
        };
        expected("wait x", "wait [frames]");
        expected("wait -1", "wait [frames]");
        expected("wait 1 2", "wait [frames]");
        expected("realtime now", "realtime");
        expected("sleep", "sleep ms");
        expected("sleep 1.5", "sleep ms");
        expected("click 70", "click [modifiers] x y");
        expected("click 70 70 70", "click [modifiers] x y");
        expected("click a b", "click [modifiers] x y");
        expected("click 70 NaN", "click [modifiers] x y");
        expected("rclick 1", "rclick [modifiers] x y");
        expected("mclick", "mclick [modifiers] x y");
        expected("down 1", "down [modifiers] x y");
        expected("up 1 2 3", "up [modifiers] x y");
        expected("move", "move [modifiers] x y");
        expected("mdown 1", "mdown [modifiers] x y");
        expected("mmove 1 2 3", "mmove [modifiers] x y");
        expected("mup", "mup [modifiers] x y");
        expected("mup a 2", "mup [modifiers] x y");
        expected("mdown ctrl 1", "mdown [modifiers] x y");
        expected("fdown 1 2", "fdown id x y");
        expected("fmove 1.5 2 3", "fmove id x y");
        expected("fup 1 2 3 4", "fup id x y");
        expected("drag 1 2 3", "drag [modifiers] x1 y1 x2 y2");
        expected("mdrag 1 2 3 4 5", "mdrag [modifiers] x1 y1 x2 y2");
        expected("swipe 1 2 3 4 0", "swipe x1 y1 x2 y2 [frames]");
        expected("swipe 1 2 3 4 5 6", "swipe x1 y1 x2 y2 [frames]");
        expected("zoom 1 2 0", "zoom x y [factor]");
        expected("zoom 1 2 3 4", "zoom x y [factor]");
        expected("dropfile 1 2", "dropfile x y path");
        expected("droptext 1", "droptext x y text");
        expected("window", "window focuslost|focusgained|minimized|restored|close|minimize");
        expected("window maximized", "window focuslost|focusgained|minimized|restored|close|minimize");
        expected("window close now", "window focuslost|focusgained|minimized|restored|close|minimize");
        expected("type", "type text");
        expected("key", "key [ctrl+][shift+][alt+][meta+]name");
        expected("key ctrl+a b", "key [ctrl+][shift+][alt+][meta+]name");
        expected("resize 320", "resize width height");
        expected("resize 0 240", "resize width height");
        expected("resize 320 240 1", "resize width height");
        expected("shot", "shot path.png");
        expected("shot a.png b.png", "shot path.png");
        expected("clipfiles", "clipfiles path path… (a path with blanks in double quotes)");
        expected("clipfiles \"\"", "clipfiles path path… (a path with blanks in double quotes)");
        expected("cliptext", "cliptext text");
        expected("cliphtml", "cliphtml html");
        expected("clipclear now", "clipclear");
        expected("quit 0", "quit");
        let unknown = error("dance");
        assert!(
            unknown.starts_with("kompoz: script: unknown command 'dance' (the commands: wait, realtime,"),
            "{unknown}"
        );
        assert!(unknown.ends_with("clipclear, quit)"), "{unknown}");
    }

    #[test]
    fn the_clipboards_commands() {
        let files = |paths: &[&str]| ok(Command::ClipFiles(paths.iter().map(|p| p.to_string()).collect()));
        assert_eq!(parse_command("clipfiles /tmp/a.png /tmp/b.txt"), files(&["/tmp/a.png", "/tmp/b.txt"]));
        assert_eq!(
            parse_command(r#" clipfiles "/tmp/a b.png"  C:\Users\x\c.txt "rel/d e" "#),
            files(&["/tmp/a b.png", r"C:\Users\x\c.txt", "rel/d e"])
        );
        assert_eq!(parse_command(r#"clipfiles "/tmp/never closed"#), files(&["/tmp/never closed"]));
        assert_eq!(parse_command("cliptext  merhaba \"dünya\" "), ok(Command::ClipText("merhaba \"dünya\" ".into())));
        assert_eq!(parse_command("cliphtml <b>kalın</b> yazı"), ok(Command::ClipHtml("<b>kalın</b> yazı".into())));
        assert_eq!(parse_command("clipclear"), ok(Command::ClipClear));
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
        assert_eq!(parse_command("key control+a"), ok(Command::Key(Key::A, KeyModifiers::Ctrl)));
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
        let e = super::key_named("F25").unwrap_err();
        assert!(e.starts_with("kompoz: script: unknown key 'F25' (the keys: enter, backspace,"), "{e}");
        assert!(e.contains("f1–f24") && e.contains("ctrl+ control+ shift+"), "{e}");
        assert!(super::key_named("Hyper+a").unwrap_err().contains("'Hyper+a'"));
        assert_eq!(parse_command("key F11"), ok(Command::Key(Key::F11, KeyModifiers::None)));
        assert!(error("key nope").contains("unknown key 'nope'"));
    }

    #[test]
    fn a_mouses_commands_take_the_modifiers_held() {
        let o = Offset::new;
        let held = |m, c| ok(Command::Held(m, Box::new(c)));
        assert_eq!(parse_command("click ctrl 70 70"), held(KeyModifiers::Ctrl, Command::Click(o(70.0, 70.0))));
        assert_eq!(
            parse_command("click ctrl+shift 1 2"),
            held(KeyModifiers::Ctrl | KeyModifiers::Shift, Command::Click(o(1.0, 2.0)))
        );
        assert_eq!(parse_command("click Ctrl 1 2"), held(KeyModifiers::Ctrl, Command::Click(o(1.0, 2.0))));
        assert_eq!(
            parse_command("wheel alt 5 6 -2"),
            held(KeyModifiers::Alt, Command::Wheel(o(5.0, 6.0), o(0.0, -2.0)))
        );
        assert_eq!(
            parse_command("mdrag meta 1 2 3 4"),
            held(KeyModifiers::Meta, Command::Drag { from: o(1.0, 2.0), to: o(3.0, 4.0), mouse: true })
        );
        assert_eq!(parse_command("rclick shift 3 4"), held(KeyModifiers::Shift, Command::RightClick(o(3.0, 4.0))));
        // (stage 20) a mouse's drag a command at a time
        assert_eq!(parse_command("mdown 1 2"), ok(Command::MouseDown(o(1.0, 2.0))));
        assert_eq!(parse_command("mmove 3.5 4"), ok(Command::MouseMove(o(3.5, 4.0))));
        assert_eq!(parse_command("mup 5 6"), ok(Command::MouseUp(o(5.0, 6.0))));
        assert_eq!(parse_command("mdown ctrl 1 2"), held(KeyModifiers::Ctrl, Command::MouseDown(o(1.0, 2.0))));
        assert_eq!(parse_command("mmove shift 3 4"), held(KeyModifiers::Shift, Command::MouseMove(o(3.0, 4.0))));
        assert_eq!(
            parse_command("mup ctrl+alt 5 6"),
            held(KeyModifiers::Ctrl | KeyModifiers::Alt, Command::MouseUp(o(5.0, 6.0)))
        );
        assert_eq!(parse_command("click 70 70"), ok(Command::Click(o(70.0, 70.0))));
        // (stage 20) a word that is neither a modifier nor a number: an error, not a 0
        assert_eq!(error("click ctrl+x 1 2"), "kompoz: script: 'click ctrl+x 1 2': expected click [modifiers] x y");
    }
}
