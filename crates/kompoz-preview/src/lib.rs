//! KompozR's previews (Compose's `@Preview`, androidx.compose.ui.tooling.preview): a composable of no arguments
//! marked `#[preview]` (Kotlin's syntax: `@Preview`) is shown on its own — in a window (`KOMPOZ_PREVIEW=<name>`, or
//! `cargo xtask preview`), or drawn headless into a PNG (what kompoz-lsp shows in the editor) — with the
//! configuration its attribute gives: a size, a background, the dark theme, a font scale, a locale, a device.
//!
//! ```ignore
//! #[preview(name = "Dark", ui_mode = Configuration::UI_MODE_NIGHT_YES, show_background = true)]
//! #[preview(width_dp = 200, font_scale = 1.5)]
//! #[kompozable]
//! fn CounterPreview() {
//!     Counter();
//! }
//! ```
//!
//! What `#[preview]` takes are `@Preview`'s parameters in snake case: `name`, `group`, `api_level`, `width_dp`,
//! `height_dp`, `locale` (a BCP 47 tag, or Android's `"fr-rCA"`), `font_scale`, `show_system_ui`,
//! `show_background`, `background_color` (ARGB, Kotlin's `Long`: `0xFF00FF00`), `ui_mode` (Android's
//! `Configuration.UI_MODE_*` bits), `device` (one of [`Devices`], an `"id:…"` or a `"spec:…"`), `wallpaper`. It
//! may be repeated (Compose's `@Preview` is repeatable); `#[preview_light_dark]`, `#[preview_font_scale]`,
//! `#[preview_screen_sizes]` and `#[preview_dynamic_colors]` are Compose's multipreview annotations
//! (`@PreviewLightDark`, …): the previews they stand for.
//!
//! The previews of a program are gathered by the linker into a section of its own ([`registry`]: no constructors,
//! nothing registered at run time), whichever of its crates they are in; [`previews`] lists them, sorted.
//!
//! What a preview shows ([`PreviewContent`]): its composable in a box at the top left of the window, of the size
//! it asks (`width_dp`, `height_dp`), else its content's own (up to the device's screen: a phone's without one), on
//! its background when `show_background` (white, or `background_color`), else on nothing (a PNG's transparent
//! pixels); the configuration's composition locals over it: the theme (`ui_mode`'s night bits: the system's dark
//! theme, `is_system_in_dark_theme`), the font scale (`LocalDensity`), the locale (`LocalConfiguration`'s locales,
//! the library's texts in it, the layout direction it is written in, the resources' language), `ui_mode` itself
//! (`LocalConfiguration`). `show_system_ui` shows the device's whole screen (KompozR draws no status bar).
//! `api_level` is kept for code that reads it: there are no API levels outside Android. A `wallpaper` makes the
//! dynamic color scheme the one of Compose's example wallpaper (`Wallpapers`).

// (the macros name this crate `::kompoz_preview` in it too)
extern crate self as kompoz_preview;

mod content;
mod device;
pub mod registry;

pub use content::{PreviewContent, PreviewSize};
pub use device::{Device, Devices};
pub use kompoz_macros::{
    preview, preview_dynamic_colors, preview_font_scale, preview_light_dark, preview_screen_sizes,
};

/// What `#[preview]`'s expansion names (not for apps).
#[doc(hidden)]
pub mod __private {
    pub use crate::registry::Slot;
    pub use kompoz_runtime::Content;
}

/// A preview as its `#[preview]` gave it (Compose's `@Preview`'s parameters), and what it shows.
#[derive(Debug)]
pub struct PreviewEntry {
    /// The function's name (`CounterPreview`).
    pub function: &'static str,
    /// Its module's path (`counter::previews`).
    pub module: &'static str,
    /// Its source file (as `file!()` gives it, from the package's directory) and line.
    pub file: &'static str,
    pub line: u32,
    /// Which of the function's previews this is (its attributes in order, a multipreview's each one), from 0.
    pub index: u32,
    /// `@Preview`'s parameters: `""`, `-1`, … where not given.
    pub name: &'static str,
    pub group: &'static str,
    pub api_level: i32,
    pub width_dp: i32,
    pub height_dp: i32,
    pub locale: &'static str,
    pub font_scale: f32,
    pub show_system_ui: bool,
    pub show_background: bool,
    pub background_color: i64,
    pub ui_mode: i32,
    pub device: &'static str,
    pub wallpaper: i32,
    /// Composes the preview's function.
    pub content: fn(),
}

/// Compose's `Wallpapers`: `@Preview(wallpaper = …)`.
#[allow(non_snake_case)]
pub mod Wallpapers {
    pub const NONE: i32 = -1;
    pub const RED_DOMINATED_EXAMPLE: i32 = 0;
    pub const GREEN_DOMINATED_EXAMPLE: i32 = 1;
    pub const BLUE_DOMINATED_EXAMPLE: i32 = 2;
    pub const YELLOW_DOMINATED_EXAMPLE: i32 = 3;
}

impl PreviewEntry {
    /// The function's path: `module::Function`.
    pub fn qualified_name(&self) -> String {
        format!("{}::{}", self.module, self.function)
    }

    /// What an IDE shows: `Function`, or `Function - name` (Android Studio's).
    pub fn display_name(&self) -> String {
        if self.name.is_empty() { self.function.to_string() } else { format!("{} - {}", self.function, self.name) }
    }

    /// Its id, unique in the program: `module::Function`, with `#index` for the function's second preview on
    /// (`module::Function#1`).
    pub fn id(&self) -> String {
        if self.index == 0 { self.qualified_name() } else { format!("{}#{}", self.qualified_name(), self.index) }
    }

    /// Its id as a file's name (`module.Function.1`): what a PNG of it is called.
    pub fn file_stem(&self) -> String {
        let mut stem = self.qualified_name().replace("::", ".");
        if self.index > 0 {
            stem.push_str(&format!(".{}", self.index));
        }
        stem.chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '_' }).collect()
    }

    /// Whether `query` names it: its id, its function's path or name, its display name, or its `name`.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim();
        !query.is_empty()
            && (query == self.id()
                || query == self.qualified_name()
                || query == self.function
                || query == self.display_name()
                || query == self.name)
    }

    /// The device it is shown on (`device`, else a phone's screen; an unknown one: the phone's too).
    pub fn device(&self) -> Device {
        Device::parse(self.device).unwrap_or(Device::DEFAULT)
    }

    /// Whether `device` names one KompozR knows (an empty one does: the default).
    pub fn device_known(&self) -> bool {
        self.device.trim().is_empty() || Device::parse(self.device).is_some()
    }

    /// Whether it is in `file` (a path as the editor has it: absolute or from anywhere; compared from the end,
    /// as `file!()` is the package's relative path).
    pub fn is_in_file(&self, file: &str) -> bool {
        let ours: Vec<&str> = self.file.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".").collect();
        let theirs: Vec<&str> = file.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".").collect();
        !ours.is_empty() && theirs.ends_with(&ours)
    }
}

/// The program's previews, by file, line and order on the function (whatever order the linker put the crates'
/// sections in).
pub fn previews() -> Vec<&'static PreviewEntry> {
    let mut all = registry::entries();
    all.sort_by(|a, b| (a.file, a.line, a.index, a.module).cmp(&(b.file, b.line, b.index, b.module)));
    all
}

/// The previews `query` names ([`PreviewEntry::matches`]), in [`previews`]' order.
pub fn find(query: &str) -> Vec<&'static PreviewEntry> {
    previews().into_iter().filter(|p| p.matches(query)).collect()
}

/// The previews of a source file (as an editor names it).
pub fn in_file(file: &str) -> Vec<&'static PreviewEntry> {
    previews().into_iter().filter(|p| p.is_in_file(file)).collect()
}

/// The previews as lines of tab-separated fields (`id`, display name, group, file, line, width, height): what
/// `KOMPOZ_PREVIEW_LIST=1` prints (`cargo xtask preview`, kompoz-lsp read it).
pub fn listing() -> String {
    previews()
        .iter()
        .map(|p| {
            format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                p.id(),
                p.display_name(),
                p.group,
                p.file,
                p.line,
                p.width_dp,
                p.height_dp
            )
        })
        .collect()
}
