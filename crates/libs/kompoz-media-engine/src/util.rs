//! Nucleus's media utilities: the times a player writes (`formatTime`, `toTimeMs`), its log switch and levels, the
//! logger of KompozR's media modules, and a picked file's URI.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// A time of `seconds` as a player writes it: `MM:SS`, or `HH:MM:SS` from an hour on (Nucleus's `formatTime`; the
/// hours not wrapped at a day).
pub(crate) fn format_time(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 { seconds as i64 } else { 0 };
    let (hours, minutes, secs) = (total / 3600, (total % 3600) / 60, total % 60);
    if hours > 0 { format!("{hours:02}:{minutes:02}:{secs:02}") } else { format!("{minutes:02}:{secs:02}") }
}

/// How serious a message of the media player's log is (Nucleus's `MediaPlayerLoggingLevel`).
///
/// Kotlin: `MediaPlayerLoggingLevel`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum MediaPlayerLoggingLevel {
    #[default]
    VERBOSE,
    DEBUG,
    INFO,
    WARN,
    ERROR,
}

static ALLOW: AtomicBool = AtomicBool::new(false);
static LEVEL: AtomicU8 = AtomicU8::new(0);

/// Whether the media player logs what it does (Nucleus's `allowMediaPlayerLogging`; off by default): to stderr,
/// `kompoz: media: …`, from [`media_player_logging_level`] up. Errors of the engine are logged whatever it says.
///
/// Kotlin: `allowMediaPlayerLogging`
pub fn allow_media_player_logging() -> bool {
    ALLOW.load(Ordering::Relaxed)
}

/// Turns the media player's log on or off.
///
/// Kotlin: `allowMediaPlayerLogging = value`
pub fn set_allow_media_player_logging(allow: bool) {
    ALLOW.store(allow, Ordering::Relaxed);
}

/// The least serious message logged while [`allow_media_player_logging`] (Nucleus's `mediaPlayerLoggingLevel`).
///
/// Kotlin: `mediaPlayerLoggingLevel`
pub fn media_player_logging_level() -> MediaPlayerLoggingLevel {
    match LEVEL.load(Ordering::Relaxed) {
        0 => MediaPlayerLoggingLevel::VERBOSE,
        1 => MediaPlayerLoggingLevel::DEBUG,
        2 => MediaPlayerLoggingLevel::INFO,
        3 => MediaPlayerLoggingLevel::WARN,
        _ => MediaPlayerLoggingLevel::ERROR,
    }
}

/// Sets the least serious message logged.
///
/// Kotlin: `mediaPlayerLoggingLevel = value`
pub fn set_media_player_logging_level(level: MediaPlayerLoggingLevel) {
    LEVEL.store(level as u8, Ordering::Relaxed);
}

/// The media modules' logger for one tag (Nucleus's `TaggedLogger`, its `@InternalMediaPlayerApi`: KompozR's media
/// crates' and the platforms' engines'): `kompoz: media: [tag] …` to stderr when the switch and the level allow it,
/// the message made only then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaggedLogger {
    tag: &'static str,
}

impl TaggedLogger {
    pub const fn new(tag: &'static str) -> TaggedLogger {
        TaggedLogger { tag }
    }

    fn log(&self, level: MediaPlayerLoggingLevel, message: impl FnOnce() -> String) {
        if allow_media_player_logging() && level >= media_player_logging_level() {
            eprintln!("kompoz: media: {:?} [{}] {}", level, self.tag, message());
        }
    }

    pub fn v(&self, message: impl FnOnce() -> String) {
        self.log(MediaPlayerLoggingLevel::VERBOSE, message);
    }
    pub fn d(&self, message: impl FnOnce() -> String) {
        self.log(MediaPlayerLoggingLevel::DEBUG, message);
    }
    pub fn i(&self, message: impl FnOnce() -> String) {
        self.log(MediaPlayerLoggingLevel::INFO, message);
    }
    pub fn w(&self, message: impl FnOnce() -> String) {
        self.log(MediaPlayerLoggingLevel::WARN, message);
    }
    pub fn e(&self, message: impl FnOnce() -> String) {
        self.log(MediaPlayerLoggingLevel::ERROR, message);
    }
}

/// The URI a player opens for a picked file (Nucleus's `PlatformFile.getUri()`): its path on the desktop, its
/// `content://` URI on Android.
pub trait PlatformFileUri {
    /// Kotlin: `getUri()`
    fn get_uri(&self) -> String;
}

#[cfg(feature = "filekit")]
impl PlatformFileUri for kompoz_filekit::PlatformFile {
    fn get_uri(&self) -> String {
        self.path()
    }
}

/// (stage 17 V8) An ASS/SSA event's text as plain text (what KompozR draws of it): override blocks (`{\b1}`,
/// `{\pos(…)}`, comments in braces) dropped, `\N` and `\n` line breaks, `\h` a no-break space; drawing commands'
/// events (`{\p1}`…) give nothing.
pub fn ass_plain_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut drawing = false;
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut block = String::new();
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    block.push(c);
                }
                // (\p1 and more start a vector drawing, \p0 ends it)
                if let Some(at) = block.find("\\p") {
                    let level: String = block[at + 2..].chars().take_while(char::is_ascii_digit).collect();
                    if !level.is_empty() {
                        drawing = level != "0";
                    }
                }
            }
            '\\' if matches!(chars.peek(), Some('N' | 'n')) => {
                chars.next();
                out.push('\n');
            }
            '\\' if chars.peek() == Some(&'h') => {
                chars.next();
                out.push('\u{a0}');
            }
            _ if drawing => {}
            c => out.push(c),
        }
    }
    out.trim().to_string()
}

/// (stage 17 V8) An ASS/SSA time (`H:MM:SS.cc`) in milliseconds.
pub fn ass_time(text: &str) -> Option<i64> {
    let mut parts = text.trim().split(':');
    let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
    let (sec, frac) = s.split_once('.').unwrap_or((s, "0"));
    let frac_ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 100,
        2 => frac.parse::<i64>().ok()? * 10,
        _ => frac[..3].parse::<i64>().ok()?,
    };
    Some(((h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?) * 60 + sec.parse::<i64>().ok()?) * 1000 + frac_ms)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ass_text_is_made_plain() {
        assert_eq!(super::ass_plain_text("{\\b1}Hello{\\b0}\\Nworld\\hagain"), "Hello\nworld\u{a0}again");
        assert_eq!(super::ass_plain_text("{\\p1}m 0 0 l 10 10{\\p0}"), "");
        assert_eq!(super::ass_time("0:01:02.50"), Some(62_500));
        assert_eq!(super::ass_time("1:00:00.00"), Some(3_600_000));
    }

    use super::*;

    // (Nucleus's other time utilities, used by its tests alone)
    /// The same of a time in nanoseconds (Nucleus's `formatTime(value, isNanoseconds = true)`).
    fn format_time_nanos(nanos: i64) -> String {
        format_time(nanos as f64 / 1_000_000_000.0)
    }

    /// A `mm:ss` or `hh:mm:ss` time in milliseconds, 0 for anything else (Nucleus's `String.toTimeMs`; a part that isn't
    /// a number counts as 0).
    fn to_time_ms(text: &str) -> i64 {
        let parts: Vec<&str> = text.split(':').collect();
        let n = |s: &str| s.parse::<i64>().unwrap_or(0);
        match parts.as_slice() {
            [m, s] => (n(m) * 60 + n(s)) * 1000,
            [h, m, s] => (n(h) * 3600 + n(m) * 60 + n(s)) * 1000,
            _ => 0,
        }
    }

    /// Nucleus's TimeUtilsTest.
    #[test]
    fn format_time_with_seconds() {
        for (s, text) in [
            (0.0, "00:00"),
            (1.0, "00:01"),
            (59.0, "00:59"),
            (60.0, "01:00"),
            (61.0, "01:01"),
            (3599.0, "59:59"),
            (3600.0, "01:00:00"),
            (3601.0, "01:00:01"),
            (3661.0, "01:01:01"),
            (359999.0, "99:59:59"),
        ] {
            assert_eq!(format_time(s), text);
        }
    }

    #[test]
    fn format_time_with_nanoseconds() {
        for (ns, text) in [
            (0, "00:00"),
            (1_000_000_000, "00:01"),
            (59_000_000_000, "00:59"),
            (60_000_000_000, "01:00"),
            (61_000_000_000, "01:01"),
            (3_599_000_000_000, "59:59"),
            (3_600_000_000_000, "01:00:00"),
            (3_601_000_000_000, "01:00:01"),
            (3_661_000_000_000, "01:01:01"),
        ] {
            assert_eq!(format_time_nanos(ns), text);
        }
    }

    #[test]
    fn times_to_milliseconds() {
        for (text, ms) in [
            ("00:00", 0),
            ("00:01", 1000),
            ("00:59", 59000),
            ("01:00", 60000),
            ("01:01", 61000),
            ("59:59", 3599000),
            ("01:00:00", 3600000),
            ("01:00:01", 3601000),
            ("01:01:01", 3661000),
            ("invalid", 0),
            ("", 0),
            (":", 0),
            ("::", 0),
        ] {
            assert_eq!(to_time_ms(text), ms, "{text}");
        }
    }

    #[test]
    fn round_trip() {
        for s in [0.0, 1.0, 59.0, 60.0, 61.0, 3599.0, 3600.0, 3601.0, 3661.0] {
            let ms = to_time_ms(&format_time(s));
            assert!(((s * 1000.0) as i64 - ms).abs() <= 1000, "{s}");
        }
    }
}
