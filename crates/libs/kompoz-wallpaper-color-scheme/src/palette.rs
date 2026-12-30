//! A wallpaper's palette, the way Android 12 takes its colors from the wallpaper:
//! the picture read, decoded as big as a screen (decoders scale down as they go) and its palette picked
//! ([`DynamicTonalPalette::from_image`]) — what Linux's and Windows' backends share, each finding the wallpaper and
//! following its changes its own way (`linux`, `windows`).
//!
//! A palette is worked out on a thread of its own ([`PaletteWork`]), which stopping (the app quitting) never waits
//! for: decoding a big picture is one long call (seconds in a debug build), so it is told to stop at its next step
//! and left to end by itself.
//!
//! A palette also goes in a file ([`write_palette_file`], [`read_palette_file`]), with where it comes from
//! ([`WallpaperPalette`], [`PaletteSource`]): where one program works the palette out and every app reads it. Yurt's
//! Kilim, the program drawing its wallpaper, writes it, and the apps' backend on Yurt reads it
//! ([`linux`](crate::linux)). Kilim always writes a palette — the wallpaper's while the wallpaper's colors are on,
//! else KompozR's default one (Google blue's, what this library and Android's System UI make where a wallpaper
//! gives no color) or the palette of a color the user picked (`DynamicTonalPalette::from_seed`):
//!
//! ```text
//! use kompoz_graphics::material_color::wallpaper::GOOGLE_BLUE;
//! let google_blue = || WallpaperPalette {
//!     palette: DynamicTonalPalette::from_seed(Color::from_argb(GOOGLE_BLUE)),
//!     source: PaletteSource::Default,
//! };
//! let palette = match (wallpaper_colors_on, chosen) {
//!     // The wallpaper's (a picture that can't be read: the default's).
//!     (true, _) => palette_of(&picture)
//!         .map(|palette| WallpaperPalette { palette, source: PaletteSource::Wallpaper })
//!         .unwrap_or_else(google_blue),
//!     // A color the user picked.
//!     (false, Some(color)) => {
//!         WallpaperPalette { palette: DynamicTonalPalette::from_seed(color), source: PaletteSource::Chosen(color) }
//!     }
//!     // KompozR's default.
//!     (false, None) => google_blue(),
//! };
//! write_palette_file(&linux::yurt_palette_file().to_string_lossy(), Some(&palette))?;
//! ```
//!
//! The file is a small TOML: the format's version ([`PALETTE_FILE_VERSION`]), the palette's source (`source`:
//! `"wallpaper"`, `"default"` or `"chosen"`, the color chosen in `chosen`), and its five key colors, each its 13
//! tones from tone 100 to tone 0 ([`DynamicTonalPalette::TONES`]):
//!
//! ```toml
//! # The wallpaper's palette (kompoz-wallpaper-color-scheme): each key color's 13 tones, tone 100 to tone 0.
//! version = 1
//! source = "chosen"
//! chosen = "#FF2E7D32"
//! accent1 = ["#FFFFFFFF", "#FFF6FFF0", "#FFCBFFBA", …, "#FF000000"]
//! accent2 = [ … ]
//! accent3 = [ … ]
//! neutral1 = [ … ]
//! neutral2 = [ … ]
//! ```
//!
//! A color is `#AARRGGBB` (sRGB, 8 bits a channel: every palette KompozR makes), or `0x` and its 16 hex digits
//! (Compose's `Color.value`: any other color space or precision), so the palette read is the one written exactly.
//! The file may also say there is no palette: the version alone (another writer's, or for robustness; Kilim always
//! writes one). A file not there, unreadable, of another version or not of this form reads as no palette too.

use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_graphics::{Color, ImageRequestSize};
#[cfg(any(target_os = "linux", windows))]
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The wallpaper's palette, if it is a picture that can be read.
pub fn palette_of(path: &str) -> Option<DynamicTonalPalette> {
    palette_unless_stopped(path, &AtomicBool::new(false))
}

/// [`palette_of`], given up (none) at the step after `stop` is set: read, decoded, made ARGB, its palette picked.
pub fn palette_unless_stopped(path: &str, stop: &AtomicBool) -> Option<DynamicTonalPalette> {
    let go = || !stop.load(Ordering::SeqCst);
    let bytes = std::fs::read(path).ok().filter(|b| !b.is_empty() && go())?;
    palette_of_bytes(&bytes, stop)
}

/// A picture's palette from its file's bytes (any format our decoders read: Windows' TranscodedWallpaper has no
/// extension), given up at the step after `stop` is set.
pub fn palette_of_bytes(bytes: &[u8], stop: &AtomicBool) -> Option<DynamicTonalPalette> {
    let go = || !stop.load(Ordering::SeqCst);
    let image = kompoz_graphics::decode_image(bytes, ImageRequestSize::new(1920, 1080, true)).filter(|_| go())?;
    let rgba = image.pixels();
    let argb: Vec<u32> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| u32::from(p[3]) << 24 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))
        .collect();
    go().then(|| DynamicTonalPalette::from_image(&argb, image.width() as usize, image.height() as usize))
}

/// Where a wallpaper palette comes from (KompozR's own): what Yurt tints its glass with only when it is the
/// wallpaper's.
///
/// Kotlin: `PaletteSource` (`PaletteSource.Wallpaper`, `PaletteSource.Default`, `PaletteSource.Chosen(color)`)
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum PaletteSource {
    /// The wallpaper's own colors ([`palette_of`]): every palette this library takes of a wallpaper itself (Android's,
    /// Windows', the Linux desktops' but Yurt's).
    Wallpaper,
    /// KompozR's default palette, the wallpaper's colors off: Google blue's
    /// (`DynamicTonalPalette::from_seed(Color::from_argb(GOOGLE_BLUE))`, kompoz-graphics'
    /// `material_color::wallpaper::GOOGLE_BLUE`: what Android's System UI and this library make where a wallpaper
    /// gives no color).
    Default,
    /// The palette of a color the user picked (`DynamicTonalPalette::from_seed(color)`), the wallpaper's colors off.
    Chosen(Color),
}

/// A wallpaper palette and where it comes from: what the palette file holds ([`write_palette_file`]) and what an app
/// reads with [`current_wallpaper_palette`](crate::current_wallpaper_palette) (the palette alone, as Material 3
/// reads it: `LocalWallpaperTonalPalette`).
///
/// Kotlin: `WallpaperPalette(palette, source)`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallpaperPalette {
    pub palette: DynamicTonalPalette,
    pub source: PaletteSource,
}

/// The palette file's format's version ([`palette_file_text`]): a file of another is read as no palette.
pub const PALETTE_FILE_VERSION: i64 = 1;

/// The palette file's keys: the palette's key colors, in the order written.
const PALETTE_FILE_KEYS: [&str; 5] = ["accent1", "accent2", "accent3", "neutral1", "neutral2"];

/// A palette file's text (module docs): `palette`'s source, key colors and their tones, or none (the version
/// alone). [`palette_from_file_text`] of it is `palette` exactly.
pub fn palette_file_text(palette: Option<&WallpaperPalette>) -> String {
    let mut text = String::from(
        "# The wallpaper's palette (kompoz-wallpaper-color-scheme): each key color's 13 tones, tone 100 to tone 0.\n",
    );
    text += &format!("version = {PALETTE_FILE_VERSION}\n");
    let Some(WallpaperPalette { palette: p, source }) = palette else {
        text += "# No palette.\n";
        return text;
    };
    match source {
        PaletteSource::Wallpaper => text += "source = \"wallpaper\"\n",
        PaletteSource::Default => text += "source = \"default\"\n",
        PaletteSource::Chosen(color) => text += &format!("source = \"chosen\"\nchosen = \"{}\"\n", color_text(*color)),
    }
    for (key, tones) in PALETTE_FILE_KEYS.iter().zip([&p.accent1, &p.accent2, &p.accent3, &p.neutral1, &p.neutral2]) {
        let tones: Vec<String> = tones.iter().map(|&c| format!("\"{}\"", color_text(c))).collect();
        text += &format!("{key} = [{}]\n", tones.join(", "));
    }
    text
}

/// The palette a palette file's text holds (module docs); none where it holds none (the version alone), is of
/// another version, or isn't of the format (no source or one it doesn't know, a chosen color missing, a key color
/// missing, not 13 tones, a tone not a color).
pub fn palette_from_file_text(text: &str) -> Option<WallpaperPalette> {
    use crate::toml::{top_level_integer, top_level_string, top_level_strings};
    if top_level_integer(text, "version")? != PALETTE_FILE_VERSION {
        return None;
    }
    let source = match top_level_string(text, "source")?.as_str() {
        "wallpaper" => PaletteSource::Wallpaper,
        "default" => PaletteSource::Default,
        "chosen" => PaletteSource::Chosen(color_of_text(&top_level_string(text, "chosen")?)?),
        _ => return None,
    };
    let key_color = |key: &str| -> Option<[Color; 13]> {
        let tones = top_level_strings(text, key)?;
        let tones: Vec<Color> = tones.iter().map(|t| color_of_text(t)).collect::<Option<_>>()?;
        tones.try_into().ok()
    };
    let [accent1, accent2, accent3, neutral1, neutral2] = PALETTE_FILE_KEYS.map(key_color);
    let palette = DynamicTonalPalette {
        accent1: accent1?,
        accent2: accent2?,
        accent3: accent3?,
        neutral1: neutral1?,
        neutral2: neutral2?,
    };
    Some(WallpaperPalette { palette, source })
}

/// Writes the palette file at `path` ([`palette_file_text`]; none: no palette), its directory made where it isn't
/// there: whole, as a file written beside it and renamed over it, so a reader never reads half of one.
pub fn write_palette_file(path: &str, palette: Option<&WallpaperPalette>) -> std::io::Result<()> {
    use std::io::Write;
    let path = std::path::Path::new(path);
    let name = path.file_name().ok_or_else(|| std::io::Error::other("the palette file's path names no file"))?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut temporary = std::ffi::OsString::from(".");
    temporary.push(name);
    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(temporary);
    let written = (|| {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(palette_file_text(palette).as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// The palette the palette file at `path` holds ([`palette_from_file_text`]); none where it holds none, isn't there
/// or can't be read.
pub fn read_palette_file(path: &str) -> Option<WallpaperPalette> {
    palette_from_file_text(&std::fs::read_to_string(path).ok()?)
}

/// A color as the palette file writes it: `#AARRGGBB` where that is the color exactly, else `0x` and its value.
fn color_text(color: Color) -> String {
    if color.value() & 0xFFFF_FFFF == 0 {
        format!("#{:08X}", color.value() >> 32)
    } else {
        format!("0x{:016X}", color.value())
    }
}

/// A color written by [`color_text`] (hex digits in either case).
fn color_of_text(text: &str) -> Option<Color> {
    let hex = |digits: &str, n: usize| {
        (digits.len() == n && digits.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| u64::from_str_radix(digits, 16).ok())
            .flatten()
    };
    if let Some(argb) = text.strip_prefix('#') {
        return hex(argb, 8).map(|argb| Color::from_argb(argb as u32));
    }
    let value = hex(text.strip_prefix("0x")?, 16)?;
    // (Only what `color_text` writes so: a value the `#` form wouldn't be.)
    (value & 0xFFFF_FFFF != 0).then(|| Color::from_value(value))
}

/// Tells the log, once per path (not at every look again), that the wallpaper the desktop names gives no palette:
/// its file missing (moved or deleted), or there but unreadable (not a picture our decoders read, not a file, not
/// ours to read) — why the wallpaper's colors are none, or another picture's.
#[cfg(any(target_os = "linux", windows))]
pub(crate) fn report_unusable(path: &str) {
    static REPORTED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    if !REPORTED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_string()) {
        return;
    }
    let why = match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
        _ => "unreadable",
    };
    kompoz_platform_sys::system::log(&format!("kompoz: wallpaper colors: wallpaper file {why}: {path}"));
}

/// A palette being worked out on a thread of its own, told to stop when dropped (its result then goes nowhere):
/// `done` is called on that thread when it is ready (to wake whoever waits for it), never after it was dropped.
pub struct PaletteWork {
    stop: Arc<AtomicBool>,
    /// The palette once worked out (none in it: the picture couldn't be read).
    result: Arc<Mutex<Option<Option<DynamicTonalPalette>>>>,
}

impl PaletteWork {
    pub fn start(path: String, done: impl Fn() + Send + Sync + 'static) -> PaletteWork {
        let work = PaletteWork { stop: Arc::new(AtomicBool::new(false)), result: Arc::new(Mutex::new(None)) };
        let (result, done) = (work.result.clone(), Arc::new(done));
        let finish = move |palette| {
            *result.lock().unwrap_or_else(|e| e.into_inner()) = Some(palette);
            done();
        };
        let spawned = std::thread::Builder::new().name("kompoz-wallpaper-palette".into()).spawn({
            let (path, stop, finish) = (path.clone(), work.stop.clone(), finish.clone());
            move || {
                let palette = palette_unless_stopped(&path, &stop);
                if !stop.load(Ordering::SeqCst) {
                    finish(palette);
                }
            }
        });
        if spawned.is_err() {
            finish(palette_unless_stopped(&path, &work.stop)); // (no thread to be had: here, then)
        }
        work
    }

    /// The palette, once it was worked out.
    pub fn take(&self) -> Option<Option<DynamicTonalPalette>> {
        self.result.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

impl Drop for PaletteWork {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// A 24-bit BMP of one color (`rgb`), `w` × `h` (the tests' wallpapers).
#[cfg(test)]
pub(crate) fn test_bmp(rgb: u32, w: u32, h: u32) -> Vec<u8> {
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut b = vec![0u8; size as usize];
    let mut put = |at: usize, v: u32, n: usize| {
        for i in 0..n {
            b[at + i] = (v >> (8 * i)) as u8;
        }
    };
    put(0, u32::from(b'B') | u32::from(b'M') << 8, 2);
    put(2, size, 4);
    put(10, 54, 4);
    put(14, 40, 4);
    put(18, w, 4);
    put(22, h, 4);
    put(26, 1, 2);
    put(28, 24, 2);
    for y in 0..h {
        for x in 0..w {
            put((54 + y * row + x * 3) as usize, rgb, 3); // (little endian: B, G, R)
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_graphics::Color;
    use kompoz_graphics::material_color::hct::Hct;

    /// A picture's palette is its color's (as Android's from its best seed), from any decoder's format; none for
    /// what isn't a picture, or once stopped.
    #[test]
    fn a_picture_gives_its_palette() {
        let hue_of = |p: &DynamicTonalPalette| Hct::from_color(p.accent1[8]).hue();
        for rgb in [0x2E7D32, 0x1565C0, 0xD32F2F] {
            let palette = palette_of_bytes(&test_bmp(rgb, 64, 48), &AtomicBool::new(false)).expect("a palette");
            let seed = DynamicTonalPalette::from_seed(Color::hex(rgb));
            assert!((hue_of(&palette) - hue_of(&seed)).abs() < 8.0, "{rgb:06x}");
        }
        assert_eq!(palette_of_bytes(b"not a picture", &AtomicBool::new(false)), None);
        assert_eq!(palette_of_bytes(&test_bmp(0x2E7D32, 8, 8), &AtomicBool::new(true)), None);
        assert_eq!(palette_of("/surely/not/a/wallpaper.png"), None);
    }

    /// A palette written is the palette read, exactly, its source too: a picture's, seeds', a palette of colors in
    /// other color spaces; none written is none read.
    #[test]
    fn the_palette_file_reads_as_written() {
        let picture = palette_of_bytes(&test_bmp(0x2E7D32, 64, 48), &AtomicBool::new(false)).expect("a palette");
        let mut wide = DynamicTonalPalette::from_seed(Color::hex(0xD32F2F));
        wide.accent1[4] = Color::new_in(0.9, 0.2, 0.3, 0.5, &kompoz_graphics::colorspace::ColorSpaces::DisplayP3);
        let linear = &kompoz_graphics::colorspace::ColorSpaces::LinearExtendedSrgb;
        wide.neutral2[12] = Color::new_in(0.1, 0.2, 0.3, 1.0, linear);
        let p3 = Color::new_in(0.2, 0.6, 0.3, 1.0, &kompoz_graphics::colorspace::ColorSpaces::DisplayP3);
        let round = |p: &WallpaperPalette| palette_from_file_text(&palette_file_text(Some(p)));
        for rgb in [0x000000, 0xFFFFFF, 0x1565C0, 0xFFB300] {
            let color = Color::hex(rgb);
            let palette = DynamicTonalPalette::from_seed(color);
            for source in [PaletteSource::Wallpaper, PaletteSource::Default, PaletteSource::Chosen(color)] {
                let p = WallpaperPalette { palette, source };
                assert_eq!(round(&p), Some(p), "{rgb:06x} {source:?}");
            }
        }
        for (palette, source) in
            [(picture, PaletteSource::Wallpaper), (wide, PaletteSource::Chosen(p3)), (wide, PaletteSource::Default)]
        {
            let p = WallpaperPalette { palette, source };
            assert_eq!(round(&p), Some(p), "{source:?}");
        }
        assert_eq!(palette_from_file_text(&palette_file_text(None)), None);
        // (`#AARRGGBB` for the palettes KompozR makes.)
        let chosen = WallpaperPalette { palette: picture, source: PaletteSource::Chosen(Color::hex(0x2E7D32)) };
        let text = palette_file_text(Some(&chosen));
        assert!(text.contains("\nversion = 1\nsource = \"chosen\"\nchosen = \"#FF2E7D32\"\n"), "{text}");
        assert!(text.contains("\naccent1 = [\"#FFFFFFFF\", "), "{text}");
        assert!(!text.contains("0x"), "{text}");
        let wide_text = palette_file_text(Some(&WallpaperPalette { palette: wide, source: PaletteSource::Default }));
        assert!(wide_text.contains("\"0x"), "{wide_text}");

        // Written whole (renamed over it), its directory made; read back; written again as none.
        let dir = std::env::temp_dir().join(format!("kompoz-palette-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("yurt/kilim-palet.toml");
        let path = path.to_str().unwrap();
        let wallpaper = WallpaperPalette { palette: picture, source: PaletteSource::Wallpaper };
        write_palette_file(path, Some(&wallpaper)).unwrap();
        assert_eq!(read_palette_file(path), Some(wallpaper));
        write_palette_file(path, Some(&chosen)).unwrap();
        assert_eq!(read_palette_file(path), Some(chosen));
        write_palette_file(path, None).unwrap();
        assert_eq!(read_palette_file(path), None);
        assert_eq!(std::fs::read_dir(dir.join("yurt")).unwrap().count(), 1, "no temporary file left");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(read_palette_file(path), None, "not there");
        assert!(write_palette_file("", None).is_err());
    }

    /// What isn't a palette file of this version, whole, is no palette.
    #[test]
    fn a_broken_palette_file_is_no_palette() {
        let palette = DynamicTonalPalette::from_seed(Color::hex(0x1565C0));
        let good = palette_file_text(Some(&WallpaperPalette { palette, source: PaletteSource::Wallpaper }));
        let chosen =
            palette_file_text(Some(&WallpaperPalette { palette, source: PaletteSource::Chosen(Color::hex(0x1565C0)) }));
        assert!(palette_from_file_text(&good).is_some() && palette_from_file_text(&chosen).is_some());
        let lines: Vec<&str> = good.lines().collect();
        let without =
            |text: &str, prefix: &str| text.lines().filter(|l| !l.starts_with(prefix)).collect::<Vec<_>>().join("\n");
        let cases = [
            String::new(),
            "not toml at all".to_string(),
            good.replace("version = 1", "version = 2"),
            good.replace("version = 1", "version = \"1\""),
            without(&good, "version"),
            without(&good, "source"),
            good.replace("source = \"wallpaper\"", "source = \"elsewhere\""),
            good.replace("source = \"wallpaper\"", "source = 1"),
            without(&chosen, "chosen ="),
            chosen.replace("chosen = \"#FF1565C0\"", "chosen = \"blue\""),
            without(&good, "accent3"),
            without(&good, "neutral2"),
            good.replacen("\"#FFFFFFFF\", ", "", 1), // (12 tones)
            good.replacen("\"#FFFFFFFF\"", "\"#FFFFFFFF\", \"#FF000000\"", 1), // (14)
            good.replacen("#FFFFFFFF", "#FFFFFF", 1),
            good.replacen("#FFFFFFFF", "#FFFFFFFG", 1),
            good.replacen("#FFFFFFFF", "FFFFFFFF", 1),
            good.replacen("#FFFFFFFF", "0xFF00000000000000", 1), // (a `#` color in the other form)
            good.replacen("#FFFFFFFF", "0x12", 1),
            good.replacen("\"#FFFFFFFF\"", "1", 1),
            good[..good.len() / 2].to_string(), // (half a file)
            format!("[table]\n{good}"),
        ];
        for (i, text) in cases.iter().enumerate() {
            assert_eq!(palette_from_file_text(text), None, "case {i}: {text}");
        }
        // (Its comments and blank lines, its keys' order and hex digits' case aside.)
        let mut reordered: Vec<&str> = lines.clone();
        reordered.reverse();
        let reordered = format!("\n# a comment\n{}\n", reordered.join("\n\n")).to_lowercase();
        assert_eq!(palette_from_file_text(&reordered), palette_from_file_text(&good));
    }

    /// The work's result comes on its thread, `done` called once it is there.
    #[test]
    fn the_work_tells_when_done() {
        let path = std::env::temp_dir().join(format!("kompoz-palette-{}.bmp", std::process::id()));
        std::fs::write(&path, test_bmp(0x1565C0, 32, 32)).unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        let work = PaletteWork::start(path.to_string_lossy().into_owned(), move || {
            let _ = sender.send(());
        });
        receiver.recv_timeout(std::time::Duration::from_secs(60)).expect("done");
        assert!(work.take().expect("worked out").is_some());
        assert_eq!(work.take(), None, "taken once");
        let _ = std::fs::remove_file(path);
    }
}
