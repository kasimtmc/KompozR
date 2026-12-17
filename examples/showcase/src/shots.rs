//! The showcase's scripted shots against its own approved pictures (examples/showcase/reference): its program run
//! headless on lavapipe with one `KOMPOZ_SCRIPT` and one environment (no desktop accent, no wallpaper colors,
//! Turkish, left to right, the fonts in fonts/ alone) through its screens — light and dark, at scales 1 and 2 —, the
//! pictures cut into parts ([`run_parts`]): the window's menu bar, the top app bar, the navigation bar, the home,
//! list and item screens, the Material tab's sections and (at scale 1) the components screen's, the places screen's
//! bars, map and sheet; each told apart from its reference with kompoz-gpu's golden difference (every channel within
//! the goldens' tolerance), and what may differ listed with its reason in `reference/regions.txt`.
//!
//! The references are the showcase's own: `showcase-shots reference` writes what this run shoots into
//! examples/showcase/reference, to be looked at and approved before they are committed (a change of the showcase's
//! look is a change of its references, approved the same way).
//!
//! Text is set in the fonts of fonts/ alone: fontconfig's configuration of only that directory (Linux), the
//! platform's font services told `KOMPOZ_FONTS`/`KOMPOZ_FONT_FAMILIES` (every platform).
//!
//! `cargo run -p showcase --release --bin showcase-shots -- compare` (or `reference` to write the pictures anew), or
//! `cargo xtask showcase-shots …`.

use kompoz::gpu::device::{Backend, NATIVE_BACKEND};
use kompoz::gpu::golden::{self, Difference};
use kompoz::graphics::{decode_png, save_png};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The window's size in dp (the program's first size: `WINDOW_WIDTH` × `WINDOW_HEIGHT`).
pub const WINDOW_WIDTH: i32 = 440;
pub const WINDOW_HEIGHT: i32 = 900;
/// The real-window tests' window at least (dp): a desktop window the showcase lets the user make, the navigation a
/// collapsed rail on each screen they shoot. Its least window (from its content: the home screen's about 559 × 832 on
/// Windows, the Material screen's 640 wide — its long labels on one line, up to the readable line's 75 characters —
/// and taller) is a desktop window's floor, the 440 of the headless shots (a phone's screen, which has none) under it.
/// Between the two (a medium window under 760) the navigation is a rail beside the home screen and a bar under the
/// Material screen: the tests take a window the rail fits in beside both ([`desktop_size`]).
pub const DESKTOP_WIDTH: i32 = 800;
pub const DESKTOP_HEIGHT: i32 = 900;
/// The room a collapsed rail takes beside the content, with the size classes' margin (dp): what a window needs past
/// the content's least width for the rail (`smoothNavigationSuiteType`'s 96 + 24).
pub const RAIL_ROOM: i32 = 96 + 24;
/// The collapsed rail's width (dp), and the middle of its items' icons (x; y from the app's top, 68 dp apart).
pub const RAIL_WIDTH: i32 = 96;
pub const RAIL_TAB_X: i32 = 48;
pub const RAIL_TAB_TOP: i32 = 65;
pub const RAIL_TAB_STEP: i32 = 68;

/// The largest least window a run's log told (points; `KOMPOZ_LEAST_WINDOW_LOG=1`'s "kompoz: least window: W×H"
/// lines): the size its window grew to.
pub fn least_window(log: &str) -> Option<(i32, i32)> {
    log.lines()
        .filter_map(|l| l.split("kompoz: least window: ").nth(1))
        .filter_map(|s| {
            let (w, h) = s.trim().split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .reduce(|a: (i32, i32), b| (a.0.max(b.0), a.1.max(b.1)))
}

/// The real-window tests' window (dp): [`DESKTOP_WIDTH`] × [`DESKTOP_HEIGHT`], or larger where the least window the
/// screens shot need (`least`, from a headless run of the same script: [`least_window`]) asks: as tall (the window
/// would grow to it), wide enough for the rail beside the content ([`RAIL_ROOM`]).
pub fn desktop_size(least: Option<(i32, i32)>) -> (i32, i32) {
    let (w, h) = least.unwrap_or((0, 0));
    (DESKTOP_WIDTH.max(w + RAIL_ROOM), DESKTOP_HEIGHT.max(h))
}
/// The window's menu bar as KompozR draws it (kompoz-platform's MENU_BAR_HEIGHT, dp): headless and on Linux it is
/// drawn across the window's top, the app below it. Where the platform shows its own menu (Windows', macOS's) the
/// headless run it is compared with is told so (`KOMPOZ_HEADLESS_MENU_BAR=native`): [`APP_TOP`] 0 there.
pub const MENU_BAR: i32 = 28;
/// Where the app starts in the window, dp (below the drawn menu bar).
pub const APP_TOP: i32 = MENU_BAR;
/// How far one scroll drags (dp): a finger down, moved up 50 dp a frame, held still, lifted (no fling).
pub const DRAG: i32 = 600;
/// Where it drags: in the screen's left margin (the sections' cards start 20 dp in), from 700 dp down the app.
pub const DRAG_X: i32 = 10;
pub const DRAG_FROM: i32 = 700;

/// The navigation bar's items (x in dp at the window's width; y: its middle, from the window's bottom): four sharing
/// its width.
pub const TAB_HOME: i32 = tab_x(0, WINDOW_WIDTH);
pub const TAB_LIST: i32 = tab_x(1, WINDOW_WIDTH);
pub const TAB_COMPONENTS: i32 = tab_x(2, WINDOW_WIDTH);
pub const TAB_MATERIAL: i32 = tab_x(3, WINDOW_WIDTH);
pub const TAB_FROM_BOTTOM: i32 = 30;
/// The app bar's moon (the dark theme's switch), in the app at the window's width (its actions at its end).
pub const MOON: (i32, i32) = (316, 32);

/// The middle of the navigation bar's item `i` (of four) in a window `width` dp wide.
pub const fn tab_x(i: i32, width: i32) -> i32 {
    width * (2 * i + 1) / 8
}

/// One run of the showcase: a theme at a scale.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Config {
    pub dark: bool,
    pub scale: u32,
}

impl Config {
    /// All four: light and dark, at scales 1 and 2.
    pub fn all() -> [Config; 4] {
        [
            Config { dark: false, scale: 1 },
            Config { dark: true, scale: 1 },
            Config { dark: false, scale: 2 },
            Config { dark: true, scale: 2 },
        ]
    }

    /// Its directory's name: `light-1x`.
    pub fn name(self) -> String {
        format!("{}-{}x", if self.dark { "dark" } else { "light" }, self.scale)
    }
}

/// A screen the shots go through: a run of its own (the program's arguments: a deep link), its pages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    /// The home screen (one page), then the list tab's (one page).
    Home,
    /// An item of the list, opened by its deep link.
    Item,
    /// The Material tab, page by page to its end.
    Material,
    /// The components tab, page by page to its end (at scale 1: its pictures are many).
    Components,
    /// The places screen, opened by its deep link.
    Places,
}

impl Screen {
    pub fn all() -> [Screen; 5] {
        [Screen::Home, Screen::Item, Screen::Material, Screen::Components, Screen::Places]
    }

    /// Its directory's name.
    pub fn name(self) -> &'static str {
        match self {
            Screen::Home => "home",
            Screen::Item => "item",
            Screen::Material => "material",
            Screen::Components => "components",
            Screen::Places => "places",
        }
    }

    /// The program's arguments that open it.
    pub fn args(self) -> Vec<&'static str> {
        match self {
            Screen::Item => vec!["kompoz://item/42"],
            Screen::Places => vec!["kompoz://places"],
            _ => Vec::new(),
        }
    }

    /// Whether `config` shoots it.
    pub fn shot_in(self, config: Config) -> bool {
        self != Screen::Components || config.scale == 1
    }

    /// How many pages it is shot in: the first, then one after each scroll (past its end a page brings nothing).
    pub fn pages(self) -> usize {
        match self {
            Screen::Material => 30,
            Screen::Components => 90,
            _ => 1,
        }
    }
}

/// The script of a run of `screen` with the app `app_top` dp below the window's top: the window made its size, the
/// theme switched (the app bar's moon) for a dark one, the screen's tab opened, its pages shot (`00.png` …; the home
/// run's second, `list.png`, the list tab's) in the current directory.
pub fn script(config: Config, screen: Screen, app_top: i32) -> String {
    script_with(config, screen, app_top, screen.pages())
}

/// The same with `pages` of a paged screen shot (its first ones).
pub fn script_with(config: Config, screen: Screen, app_top: i32, pages: usize) -> String {
    script_sized(config, screen, app_top, pages, (WINDOW_WIDTH, WINDOW_HEIGHT), false, 60)
}

/// The same in a window of `size` (dp: the real-window tests' [`desktop_size`]), the navigation the bar or (`rail`)
/// the collapsed rail, each page after the first shot `settle` frames after the drag's end.
pub fn script_sized(
    config: Config,
    screen: Screen,
    app_top: i32,
    pages: usize,
    size: (i32, i32),
    rail: bool,
    settle: i32,
) -> String {
    let (width, height) = size;
    // (the navigation's item `i`, and where a drag of the page starts: in its margin, past a rail)
    let tab = |i: i32| {
        if rail {
            (RAIL_TAB_X, app_top + RAIL_TAB_TOP + RAIL_TAB_STEP * i)
        } else {
            (tab_x(i, width), height - TAB_FROM_BOTTOM)
        }
    };
    let drag_x = DRAG_X + if rail { RAIL_WIDTH } else { 0 };
    let mut s = String::new();
    // (Headless, a window's points are its pixels: at scale 2 it is made twice as many, to hold the same dp.)
    let k = config.scale as i32;
    let _ = write!(s, "resize {} {}; wait 10; ", width * k, height * k);
    if config.dark {
        let _ = write!(s, "click {} {}; wait 40; ", MOON.0 + width - WINDOW_WIDTH, MOON.1 + app_top);
    }
    match screen {
        Screen::Home => {
            let (x, y) = tab(1);
            let _ = write!(s, "wait 30; shot 00.png; click {x} {y}; wait 60; shot list.png; ");
        }
        Screen::Item | Screen::Places => s.push_str("wait 60; shot 00.png; "),
        Screen::Material | Screen::Components => {
            let (x, y) = tab(if screen == Screen::Material { 3 } else { 2 });
            let _ = write!(s, "click {x} {y}; wait 60; shot 00.png; ");
            for page in 1..pages {
                let from = DRAG_FROM + app_top;
                let _ = write!(s, "down {drag_x} {from}; wait 1; ");
                for k in 1..=DRAG / 50 {
                    let _ = write!(s, "move {drag_x} {}; wait 1; ", from - 50 * k);
                }
                let _ = write!(s, "wait 6; up {drag_x} {}; wait {settle}; shot {page:02}.png; ", from - DRAG);
            }
        }
    }
    s.push_str("quit");
    s
}

/// The generic families of the app's text in [`fonts_dir`]'s fonts alone (`KOMPOZ_FONT_FAMILIES`), as
/// [`write_fontconfig`]'s configuration names them.
pub const FONT_FAMILIES: &str = "sans-serif=Noto Sans;serif=Noto Sans;cursive=Noto Sans;monospace=Noto Sans Mono";

/// The directory of the fonts the showcase's shots set their text in (examples/showcase/fonts).
pub fn fonts_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts")
}

/// The directory of the showcase's approved pictures (examples/showcase/reference).
pub fn reference_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("reference")
}

/// A fontconfig configuration of only the fonts in `fonts` (its cache in `dir`), written to `dir/fonts.conf`: the
/// families by name, sans-serif being Noto Sans and monospace Noto Sans Mono.
pub fn write_fontconfig(dir: &Path, fonts: &Path) -> std::io::Result<PathBuf> {
    let path = dir.join("fonts.conf");
    let alias = |generic: &str, family: &str| {
        format!(
            "  <alias binding=\"strong\"><family>{generic}</family><prefer><family>{family}</family></prefer></alias>\n"
        )
    };
    let conf = format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n<fontconfig>\n  <dir>{}</dir>\n  \
         <cachedir>{}</cachedir>\n{}{}{}</fontconfig>\n",
        fonts.display(),
        dir.join("fontconfig-cache").display(),
        alias("sans-serif", "Noto Sans"),
        alias("serif", "Noto Sans"),
        alias("monospace", "Noto Sans Mono"),
    );
    std::fs::write(&path, conf)?;
    Ok(path)
}

/// Runs `binary` headless with `args` and `script` in `dir` (its shots land there), the environment every run
/// shares, within five minutes. Its stderr, or why it failed.
pub fn run(
    binary: &Path,
    args: &[&str],
    dir: &Path,
    script: &str,
    config: Config,
    fontconfig: &Path,
) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut command = Command::new(binary);
    command.args(args);
    // (on lavapipe, the CPU's Vulkan, unless the environment names a driver: every machine draws alike — on Windows
    // lavapipe registered as the system's driver, as CI's job does, since an elevated process's loader ignores
    // VK_DRIVER_FILES; where Metal is the API, on the system's GPU, whose pictures are lavapipe's within the goldens'
    // three, as kompoz-gpu's tests check)
    if NATIVE_BACKEND == Backend::Vulkan
        && !cfg!(windows)
        && std::env::var_os("VK_DRIVER_FILES").is_none()
        && std::env::var_os("VK_ICD_FILENAMES").is_none()
    {
        command.env("VK_DRIVER_FILES", lavapipe().ok_or("no lavapipe (/usr/share/vulkan/icd.d/lvp_icd*.json)")?);
    }
    let mut child = command
        .current_dir(dir)
        .env("KOMPOZ_HEADLESS", "1")
        .env("KOMPOZ_SCRIPT", script)
        .env("KOMPOZ_SCALE", config.scale.to_string())
        .env("KOMPOZ_NO_DESKTOP_ACCENT", "1")
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("KOMPOZ_LANGUAGE", "tr")
        .env("KOMPOZ_LAYOUT_DIRECTION", "ltr")
        // (libmpv not loaded: the mpv section's picture the same where it is installed and where it isn't)
        .env("KOMPOZ_NO_MPV", "1")
        // (the showcase's text in fontconfig's configuration of the fonts; in those fonts alone on every system,
        // whose font services — CoreText's, DirectWrite's — no configuration narrows)
        .env("FONTCONFIG_FILE", fontconfig)
        .env("KOMPOZ_FONTS", fonts_dir())
        .env("KOMPOZ_FONT_FAMILIES", FONT_FAMILIES)
        // (the menu bar drawn, as on Linux)
        .env_remove("KOMPOZ_HEADLESS_MENU_BAR")
        .env_remove("KOMPOZ_STATE_FILE")
        .env_remove("KOMPOZ_PREVIEW")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", binary.display()))?;
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut stderr = String::new();
    let reader = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut s = String::new();
            let _ = e.read_to_string(&mut s);
            s
        })
    });
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{} didn't quit within five minutes", binary.display()));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if let Some(r) = reader {
        stderr = r.join().unwrap_or_default();
    }
    if !status.success() {
        return Err(format!("{} failed ({status}):\n{stderr}", binary.display()));
    }
    Ok(stderr)
}

/// The runs of the showcase (its `binary`) in `config` — each screen's, into `dir/<screen>` (made anew) —, on
/// lavapipe (where Vulkan is the API; else on the target's), checked for the validation layers' errors.
pub fn shoot(binary: &Path, config: Config, dir: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let fontconfig = write_fontconfig(dir, &fonts_dir()).map_err(|e| e.to_string())?;
    for screen in Screen::all().into_iter().filter(|s| s.shot_in(config)) {
        let log = run(
            binary,
            &screen.args(),
            &dir.join(screen.name()),
            &script(config, screen, APP_TOP),
            config,
            &fontconfig,
        )?;
        if NATIVE_BACKEND == Backend::Vulkan && !log.contains("llvmpipe") {
            return Err(format!("{}: not drawn on lavapipe:\n{log}", config.name()));
        }
        let renderer = format!("kompoz: renderer: KompozR on {}", NATIVE_BACKEND.name());
        if !log.contains(&renderer) {
            return Err(format!("{}: not drawn with {}:\n{log}", config.name(), NATIVE_BACKEND.name()));
        }
        if log.contains("GPU validation") {
            return Err(format!("{}: validation errors:\n{log}", config.name()));
        }
    }
    Ok(())
}

/// Mesa's lavapipe's driver file.
fn lavapipe() -> Option<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir("/usr/share/vulkan/icd.d")
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("lvp_icd") && n.ends_with(".json"))
        })
        .collect();
    files.sort();
    files.into_iter().next()
}

/// A picture: RGBA, the top row first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

impl Picture {
    pub fn load(path: &Path) -> Option<Picture> {
        let image = decode_png(&std::fs::read(path).ok()?)?;
        Some(Picture { width: image.width, height: image.height, rgba: image.rgba })
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        save_png(path, self.width, self.height, &self.rgba).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Without its top `rows` rows.
    pub fn without_top(&self, rows: i32) -> Picture {
        let start = (rows * self.width * 4) as usize;
        Picture { width: self.width, height: self.height - rows, rgba: self.rgba[start..].to_vec() }
    }
}

impl Picture {
    /// Rows `from..to` of it.
    pub fn rows(&self, from: i32, to: i32) -> Picture {
        let (from, to) = (from.clamp(0, self.height), to.clamp(0, self.height));
        let w = (self.width * 4) as usize;
        Picture { width: self.width, height: to - from, rgba: self.rgba[from as usize * w..to as usize * w].to_vec() }
    }

    fn row(&self, y: i32) -> &[u8] {
        let w = (self.width * 4) as usize;
        &self.rgba[y as usize * w..(y as usize + 1) * w]
    }

    fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }

    /// `below` appended under it (of its width).
    fn append(&mut self, below: &Picture) {
        self.rgba.extend_from_slice(&below.rgba);
        self.height += below.height;
    }
}

/// The app's bars, dp: the top app bar over the content on the first page (it scrolls away after), the navigation
/// bar under it on every page.
pub const TOP_BAR: i32 = 64;
/// The fewest telling rows an overlap of two pages is matched by share with.
const MIN_TELLING: usize = 20;
pub const BOTTOM_BAR: i32 = 64;

/// A run's pictures cut as they are compared: the top app bar and the navigation bar (from the first page), and
/// the Material tab's content in one picture, the pages laid end to end (each page's rows past the last one's,
/// found where its rows match the last page's best: what a scroll moved can't be known otherwise, and animated
/// parts make the match not quite whole).
pub struct Cut {
    pub top: Picture,
    pub bottom: Picture,
    pub content: Picture,
}

/// The pages `pages` of a run at `scale` cut so.
pub fn cut(pages: &[Picture], scale: u32) -> Cut {
    let k = scale as i32;
    let first = &pages[0];
    // (the navigation bar's top: up from the window's bottom, its color in the left margin as far as it goes, at
    // least as far as the bar's height)
    let bar = first.pixel(2 * k, first.height - 1);
    let mut band_end = first.height - BOTTOM_BAR * k;
    while band_end > 0 && first.pixel(2 * k, band_end - 1) == bar {
        band_end -= 1;
    }
    let top = first.rows(0, TOP_BAR * k);
    let bottom = first.rows(band_end, first.height);
    let mut content = first.rows(TOP_BAR * k, band_end);
    // (the last page's rows above the navigation bar)
    let mut last = first.rows(0, band_end);
    // (the scroll a drag made last: every drag scrolls as far until the content's end)
    let mut expected: Option<i32> = None;
    for page in &pages[1..] {
        let band = page.rows(0, band_end);
        // the scroll: how far up the last page's rows moved, the shift its rows match best at. Only rows unlike the
        // row above them count (runs of like rows — a card's empty rows — match anywhere), and none of the top app
        // bar's (cut off the content: where it stays, its rows match at no scroll at all and outvote the true one).
        // At most the drag's length: the script's drags are slow and let go still, so a scroll never goes further.
        let from = TOP_BAR * k;
        let telling: Vec<bool> = (0..band_end).map(|y| y > from && band.row(y) != band.row(y - 1)).collect();
        // (how many telling rows of the overlap match, of how many there are: the share, not the count, so that a
        // small shift's big overlap doesn't outvote the true one where the pages have few telling rows — an empty
        // web view's box, a video's black — or moving parts; a shift whose overlap has too few to tell goes by count)
        let score = |shift: i32| {
            let rows = || (from..band_end - shift).filter(|&y| telling[y as usize]);
            let same = rows().filter(|&y| band.row(y) == last.row(y + shift)).count();
            (same, rows().count())
        };
        let share = |(same, of): (usize, usize)| if of >= MIN_TELLING { same as f64 / of as f64 } else { -1.0 };
        let mut best = (0usize, 0i32);
        let mut best_share = (-1.0f64, 0i32);
        for shift in 0..band_end.min(DRAG * k + 1) {
            let s = score(shift);
            if s.0 > best.0 {
                best = (s.0, shift);
            }
            if share(s) > best_share.0 {
                best_share = (share(s), shift);
            }
        }
        let best = if best_share.0 >= 0.0 { best_share } else { (best.0 as f64, best.1) };
        let measure = |shift: i32| if best_share.0 >= 0.0 { share(score(shift)) } else { score(shift).0 as f64 };
        // (the last drag's scroll where it matches nearly as well: moving parts — a marquee, a shimmer, a progress
        // indicator — spoil the true match and let a chance one win; a drag that reached the end scrolls less, and
        // then that one matches best by far)
        let shift = match expected {
            Some(e) if e != best.1 && e < band_end && measure(e) * 5.0 >= best.0 * 4.0 => e,
            _ => best.1,
        };
        if shift > 0 {
            // the rows it brings: past the last page's end
            content.append(&band.rows(band_end - shift, band_end));
            expected = Some(shift);
        }
        last = band;
    }
    Cut { top, bottom, content }
}

/// The sections in a run's content: where the cards are (rows of px), told by rows of the screen's background alone
/// between them — a whole row, as an outlined card's inside is the background's color too (its sides' borders keep
/// its rows apart from a gap).
pub fn sections(content: &Picture, scale: u32) -> Vec<(i32, i32)> {
    let k = scale as i32;
    let background = content.pixel(10 * k, 0);
    let gap = |y: i32| (0..content.width).all(|x| content.pixel(x, y) == background);
    let mut out = Vec::new();
    let mut start = None;
    for y in 0..content.height {
        match (gap(y), start) {
            (false, None) => start = Some(y),
            (true, Some(s)) => {
                out.push((s, y));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, content.height));
    }
    out
}

/// The sections of a paged screen's content cut (`<screen>-s00` … in the content's order).
pub fn section_parts(screen: &str, cut: &Cut, scale: u32) -> Vec<(String, Picture)> {
    sections(&cut.content, scale)
        .into_iter()
        .enumerate()
        .map(|(i, (from, to))| (format!("{screen}-s{i:02}"), cut.content.rows(from, to)))
        .collect()
}

/// The Material screen's section names, in its order (MaterialScreen's calls), for the report.
pub const MATERIAL_SECTIONS: [&str; 29] = [
    "SearchSection",
    "TooltipSection",
    "DropdownSection",
    "DatePickerSection",
    "TimePickerSection",
    "InteractionSection",
    "AnchoredDraggableSection",
    "RippleSection",
    "SelectableRowsSection",
    "SemanticsSection",
    "DynamicColorSection",
    "InsetsSection",
    "ImeNestedScrollSection",
    "FrameRateSection",
    "TextFieldsSection",
    "NumberFieldSection",
    "CodeFieldsSection",
    "AnimateItemSection",
    "ButtonsSection",
    "ChipsSection",
    "SelectionControlsSection",
    "TabsSection",
    "ListItemSection",
    "DialogsSection",
    "FabMenuSection",
    "ShortNavigationBarSection",
    "WideNavigationRailSection",
    "FloatingToolbarsSection",
    "CardsSection",
];

/// The pages a run shot into `dir` (`00.png` … `count`).
pub fn load_pages(dir: &Path, count: usize) -> Result<Vec<Picture>, String> {
    (0..count)
        .map(|p| {
            let path = dir.join(format!("{p:02}.png"));
            Picture::load(&path).ok_or_else(|| format!("no shot {}", path.display()))
        })
        .collect()
}

/// A picture a run shot into `dir`.
pub fn load_shot(dir: &Path, name: &str) -> Result<Picture, String> {
    let path = dir.join(name);
    Picture::load(&path).ok_or_else(|| format!("no shot {}", path.display()))
}

/// The places screen's sheet: how far it peeks (PlacesScreen's `sheetPeekHeight`), and the rows above it its
/// shadow may reach, dp.
pub const PLACES_PEEK: i32 = 128;
pub const PLACES_SHADOW: i32 = 8;

/// What is compared of the runs shot into `dir` (its screens' directories) in `config`, the app `app_top` dp below
/// the window's top: the menu bar (`menubar`), the home page cut ([`cut`]) into `top`, `bottom` and `home`, the list
/// tab's content (`list`), the item screen's (`item`), the Material tab's and the components tab's sections
/// ([`section_parts`]), and the places screen's page into `places-top`, `places-map` (the map above the sheet),
/// `places-sheet` (the peeking sheet: the content's last rows, so that it is compared where it lies — on the
/// navigation bar's top, wherever that is) and `places-bottom`.
pub fn run_parts(dir: &Path, config: Config, app_top: i32) -> Result<Vec<(String, Picture)>, String> {
    let k = config.scale as i32;
    let top = app_top * k;
    let mut out = Vec::new();
    let home_dir = dir.join(Screen::Home.name());
    let home = load_shot(&home_dir, "00.png")?;
    if top > 0 {
        out.push(("menubar".to_string(), home.rows(0, top)));
    }
    let home = cut(&[home.without_top(top)], config.scale);
    out.push(("top".to_string(), home.top));
    out.push(("bottom".to_string(), home.bottom));
    out.push(("home".to_string(), home.content));
    out.push(("list".to_string(), cut(&[load_shot(&home_dir, "list.png")?.without_top(top)], config.scale).content));
    let item = load_shot(&dir.join(Screen::Item.name()), "00.png")?;
    out.push(("item".to_string(), cut(&[item.without_top(top)], config.scale).content));
    for screen in [Screen::Material, Screen::Components] {
        if !screen.shot_in(config) {
            continue;
        }
        let pages: Vec<Picture> =
            load_pages(&dir.join(screen.name()), screen.pages())?.iter().map(|p| p.without_top(top)).collect();
        let c = cut(&pages, config.scale);
        let _ = c.content.save(&dir.join(screen.name()).join("content.png"));
        out.extend(section_parts(screen.name(), &c, config.scale));
    }
    let places = cut(&[load_shot(&dir.join(Screen::Places.name()), "00.png")?.without_top(top)], config.scale);
    let sheet_top = places.content.height - (PLACES_PEEK + PLACES_SHADOW) * k;
    out.push(("places-top".to_string(), places.top));
    out.push(("places-map".to_string(), places.content.rows(0, sheet_top)));
    out.push(("places-sheet".to_string(), places.content.rows(sheet_top, places.content.height)));
    out.push(("places-bottom".to_string(), places.bottom));
    Ok(out)
}

/// A run's parts written into `dir` (`top.png`, `home.png`, `material-s00.png` …): the references as kept.
pub fn save_parts(parts: &[(String, Picture)], dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (name, p) in parts {
        p.save(&dir.join(format!("{name}.png")))?;
    }
    Ok(())
}

/// A place where a part may differ from its reference for a reason (what isn't the same from run to run, or from
/// machine to machine): the config it holds for (a name, or every one: `*`), the part (`top`, `material-s00` …, or
/// `*`), its rectangle in dp in the part, and why.
#[derive(Clone, PartialEq, Debug)]
pub struct Region {
    pub config: String,
    pub part: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// A height of its own: the part's height may differ from the picture's (`config part height reason…`).
    pub tall: bool,
    pub reason: String,
}

impl Region {
    fn holds_for(&self, config: &str, part: &str) -> bool {
        (self.config == "*" || self.config == config) && (self.part == "*" || self.part == part)
    }

    /// Whether it holds the pixel (px) at `scale`.
    fn contains(&self, px: i32, py: i32, scale: u32) -> bool {
        let s = scale as f32;
        let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
        x >= self.x * s && x < (self.x + self.width) * s && y >= self.y * s && y < (self.y + self.height) * s
    }
}

/// The regions of `reference/regions.txt`: a line `config part x y width height reason…` each (dp; `#` starts a
/// comment).
pub fn read_regions(path: &Path) -> Result<Vec<Region>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut regions = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let at = |m: String| format!("{}:{}: {m}", path.display(), n + 1);
        if words.len() >= 4 && words[2] == "height" {
            regions.push(Region {
                config: words[0].to_string(),
                part: words[1].to_string(),
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
                tall: true,
                reason: words[3..].join(" "),
            });
            continue;
        }
        if words.len() < 7 {
            return Err(at("a region is `config part x y width height reason`".to_string()));
        }
        let number = |w: &str| w.parse::<f32>().map_err(|e| at(e.to_string()));
        regions.push(Region {
            config: words[0].to_string(),
            part: words[1].to_string(),
            x: number(words[2])?,
            y: number(words[3])?,
            width: number(words[4])?,
            height: number(words[5])?,
            tall: false,
            reason: words[6..].join(" "),
        });
    }
    Ok(regions)
}

/// How a part came out against its picture.
#[derive(Clone, PartialEq, Debug)]
pub struct Comparison {
    pub config: String,
    pub part: String,
    /// Outside the listed regions (of the rows both have): what must be nothing.
    pub outside: Difference,
    /// In each listed region that holds for it: how much differs there (accepted, with its reason).
    pub inside: Vec<(Region, Difference)>,
    /// Its height against the picture's, px, where they differ.
    pub heights: Option<(i32, i32)>,
    /// Why its height may differ (a `height` region's reason).
    pub height_accepted: Option<String>,
    /// Why it couldn't be compared.
    pub problem: Option<String>,
}

/// Compares a run's `parts` with the pictures in `reference/<config>/`, the regions left out; writes each part into
/// `out` (`<part>.png`), and for one that differs outside them `<part>.diff.png` and the picture (`<part>.cpp.png`).
pub fn compare(
    config: Config,
    parts: &[(String, Picture)],
    reference: &Path,
    regions: &[Region],
    out: &Path,
) -> Vec<Comparison> {
    let name = config.name();
    let _ = std::fs::create_dir_all(out);
    let mut result = Vec::new();
    let mut names: Vec<String> = parts.iter().map(|(n, _)| n.clone()).collect();
    // (a part the reference has and the run doesn't: reported too)
    if let Ok(entries) = std::fs::read_dir(reference.join(&name)) {
        let mut theirs: Vec<String> =
            entries.filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".png").map(str::to_string)).collect();
        theirs.sort();
        for t in theirs {
            if !names.contains(&t) {
                names.push(t);
            }
        }
    }
    for part in names {
        let mut c = Comparison {
            config: name.clone(),
            part: part.clone(),
            outside: Difference::default(),
            inside: Vec::new(),
            heights: None,
            height_accepted: None,
            problem: None,
        };
        let theirs = Picture::load(&reference.join(&name).join(format!("{part}.png")));
        let ours = parts.iter().find(|(n, _)| *n == part).map(|(_, p)| p.clone());
        match (theirs, ours) {
            (None, ours) => {
                // (the part as shot all the same: a new section's picture, to be looked at and taken as its reference)
                if let Some(b) = ours {
                    let _ = b.save(&out.join(format!("{part}.png")));
                }
                c.problem = Some("no reference picture of it".to_string());
            }
            (_, None) => c.problem = Some("not in the shots".to_string()),
            (Some(a), Some(b)) if a.width != b.width => {
                c.problem = Some(format!("{} px wide against {}", b.width, a.width));
            }
            (Some(a), Some(b)) => {
                let held: Vec<&Region> = regions.iter().filter(|g| g.holds_for(&name, &part) && !g.tall).collect();
                if a.height != b.height {
                    c.heights = Some((b.height, a.height));
                    c.height_accepted =
                        regions.iter().find(|g| g.holds_for(&name, &part) && g.tall).map(|g| g.reason.clone());
                }
                // (the part as shot, beside the comparison: what a region list is made from)
                let _ = b.save(&out.join(format!("{part}.png")));
                let h = a.height.min(b.height);
                let (a, b) = (a.rows(0, h), b.rows(0, h));
                let w = a.width;
                let at = |i: usize| ((i as i32) % w, (i as i32) / w);
                c.outside = golden::difference_within(&a.rgba, &b.rgba, tolerance(), |i| {
                    let (x, y) = at(i);
                    held.iter().any(|g| g.contains(x, y, config.scale))
                });
                for g in &held {
                    let d = golden::difference_within(&a.rgba, &b.rgba, tolerance(), |i| {
                        let (x, y) = at(i);
                        !g.contains(x, y, config.scale)
                    });
                    c.inside.push(((*g).clone(), d));
                }
                if c.outside.count > 0 || c.heights.is_some() {
                    let diff = Picture { width: a.width, height: h, rgba: golden::diff_picture(&a.rgba, &b.rgba) };
                    let _ = diff.save(&out.join(format!("{part}.diff.png")));
                    let _ = a.save(&out.join(format!("{part}.cpp.png")));
                }
            }
        }
        result.push(c);
    }
    result
}

/// How far a channel may be off the references (drawn on lavapipe): the goldens' [`golden::TOLERANCE`] drawn on
/// lavapipe too; where Metal is the API, on the system's GPU, twice it — its pictures within the goldens' three of
/// lavapipe's (kompoz-gpu's tests check it), and an Apple GPU's edge coverage and blending land a channel one more off.
pub fn tolerance() -> i32 {
    if NATIVE_BACKEND == Backend::Metal { 2 * golden::TOLERANCE } else { golden::TOLERANCE }
}

/// A part's name with its section's (`material-s05 InteractionSection`).
pub fn part_title(part: &str) -> String {
    match part.strip_prefix("material-s").and_then(|n| n.parse::<usize>().ok()) {
        Some(i) => format!("{part} {}", MATERIAL_SECTIONS.get(i).copied().unwrap_or("?")),
        None => part.to_string(),
    }
}

/// The report of a comparison, a line a part: its height if it differs, what differs outside the regions, and in
/// each region.
pub fn report(comparisons: &[Comparison]) -> String {
    let mut s = String::new();
    for c in comparisons {
        let _ = write!(s, "{}/{}: ", c.config, part_title(&c.part));
        if let Some(p) = &c.problem {
            let _ = writeln!(s, "{p}");
            continue;
        }
        if let Some((ours, theirs)) = c.heights {
            match &c.height_accepted {
                Some(why) => {
                    let _ = write!(s, "{ours} px tall against {theirs} (accepted: {why}); ");
                }
                None => {
                    let _ = write!(s, "{ours} px tall against {theirs}; ");
                }
            }
        }
        let _ = writeln!(s, "{} pixels differ outside the regions (by up to {})", c.outside.count, c.outside.worst);
        for (g, d) in &c.inside {
            if d.count > 0 {
                let _ = writeln!(
                    s,
                    "    {} px in {} {} {}×{} (accepted: {})",
                    d.count, g.x, g.y, g.width, g.height, g.reason
                );
            }
        }
    }
    s
}

/// Whether every part matched its picture outside the regions (and is as tall).
pub fn all_match(comparisons: &[Comparison]) -> bool {
    comparisons
        .iter()
        .all(|c| c.problem.is_none() && (c.heights.is_none() || c.height_accepted.is_some()) && c.outside.count == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture `width` × `height` of the background, with `paint(x, y)` where it says.
    fn picture(width: i32, height: i32, paint: impl Fn(i32, i32) -> Option<[u8; 4]>) -> Picture {
        let background = [250, 248, 255, 255];
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                rgba.extend(paint(x, y).unwrap_or(background));
            }
        }
        Picture { width, height, rgba }
    }

    #[test]
    fn sections_are_cards_filled_or_outlined_between_rows_of_background() {
        let border = [120, 117, 126, 255];
        let filled = [236, 230, 240, 255];
        // A filled card in rows 4..20, an outlined one (its inside the background's color) in rows 30..60.
        let p = picture(60, 70, |x, y| match y {
            4..20 if (16..44).contains(&x) => Some(filled),
            30 | 59 if (16..44).contains(&x) => Some(border),
            31..59 if x == 16 || x == 43 => Some(border),
            _ => None,
        });
        assert_eq!(sections(&p, 1), [(4, 20), (30, 60)]);
    }
}
