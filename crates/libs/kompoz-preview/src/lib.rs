//! KompozR's previews (Compose's `@Preview`, androidx.compose.ui.tooling.preview): a composable of no arguments (or
//! of one a provider gives the values of: below) marked `#[preview]` (Kotlin's syntax: `@Preview`) is shown on its own — in a window (`KOMPOZ_PREVIEW=<name>`, or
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
//! A preview's function may take one parameter whose values a provider gives (Compose's `@PreviewParameter`):
//! `#[preview_parameter(Provider)]` on it, the provider a [`PreviewParameterProvider`] of the parameter's type made
//! with `Default` (Compose's provider class's constructor of no arguments), `limit = n` to show its first `n` values
//! only. Each value is a preview of its own, as Android Studio shows them: named by the provider's
//! `get_display_name(index)`, else by the parameter and the value's index (`UserPreview (user 0)`).
//!
//! ```ignore
//! #[derive(Default)]
//! struct UserProvider;
//!
//! impl PreviewParameterProvider<User> for UserProvider {
//!     fn values(&self) -> Vec<User> {
//!         vec![User::new("Ada"), User::new("Linus")]
//!     }
//! }
//!
//! #[preview]
//! #[kompozable]
//! fn UserPreview(#[preview_parameter(UserProvider)] user: User) {
//!     UserCard(user);
//! }
//! ```
//!
//! The previews of a program are gathered by the linker into a section of its own ([`registry`]: no constructors,
//! nothing registered at run time), whichever of its crates they are in; [`previews`] lists them, sorted, a
//! [`Preview`] for each preview of each function (for each value of a parameter's).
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
//!
//! **Run by the app's entry.** This library registers itself as it is linked (kompoz-platform-sys's `library!`; the
//! umbrella `kompoz` links it, an app on the crates names it once: `kompoz_platform::link_libraries!(kompoz_preview)`)
//! and sets the core's entry hook (kompoz-platform's `backend::set_entry_hook`; stage 20: the previews left the core
//! platform): `KOMPOZ_PREVIEW=<name>` shows a preview instead of the app, `KOMPOZ_PREVIEW_LIST=1` lists them,
//! `KOMPOZ_PREVIEW_RENDER=<dir>` draws them headless into PNGs ([`render`]: one, as kompoz-lsp's editor shows it).

// (the macros name this crate `::kompoz_preview` in it too)
extern crate self as kompoz_preview;

mod content;
mod device;
mod entry;
pub mod registry;

pub use content::PreviewContent;
pub use device::{Device, Devices};
pub use entry::render;
pub use kompoz_macros::{
    preview, preview_dynamic_colors, preview_font_scale, preview_light_dark, preview_screen_sizes,
};
// (Compose's package androidx.compose.ui.tooling.preview has the providers beside `@Preview`: so has this crate, the
// Kotlin syntax's `plyg.kompozr.preview`)
pub use kompoz_ui::tooling::preview::{PreviewParameterProvider, datasource};

/// What `#[preview]`'s expansion names (not for apps).
#[doc(hidden)]
pub mod __private {
    pub use crate::registry::Slot;
    pub use kompoz_platform_sys as sys;
    pub use kompoz_runtime::{Content, kompozable_block};
    pub use kompoz_ui::tooling::preview::PreviewParameterProvider;

    /// The value at `index` of `provider`'s: what a preview of a value composes its function with.
    pub fn value<T>(provider: &impl PreviewParameterProvider<T>, index: i32, preview: &str) -> T {
        let mut values = provider.values().into_iter();
        let count = values.len();
        // (an index the listing gave: out of range only if the provider gives fewer values now)
        values
            .nth(index.max(0) as usize)
            .unwrap_or_else(|| panic!("kompoz: preview {preview}: no value {index} (its provider gives {count})"))
    }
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
    /// The parameter whose values a provider gives (`#[preview_parameter]`, Compose's `@PreviewParameter`): a
    /// preview for each value.
    pub parameter: Option<&'static PreviewParameter>,
    /// Composes the preview's function: with the value at this index of its parameter's provider (without a
    /// parameter: unused).
    pub content: fn(i32),
}

/// A preview's parameter given by a provider (Compose's `@PreviewParameter(provider, limit)`), as `#[preview]` read
/// it: what lists its values.
#[derive(Debug)]
pub struct PreviewParameter {
    /// The parameter's name (`user`): Android Studio's name of a value's preview without one of the provider's.
    pub name: &'static str,
    /// The provider's type, as written (`UserProvider`).
    pub provider: &'static str,
    /// How many of its values are shown, at most (Compose's `limit`; `i32::MAX`, Kotlin's `Int.MAX_VALUE`, when not
    /// given).
    pub limit: i32,
    /// How many values the provider gives (its `count`).
    pub count: fn() -> i32,
    /// The provider's name of the value at an index (its `get_display_name`).
    pub display_name: fn(i32) -> Option<String>,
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

    /// What an IDE shows: `Function`, or `Function - name` (Android Studio's; a value's preview adds the value's
    /// name: [`Preview::display_name`]).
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

/// A preview as an IDE lists it: one of a function's `#[preview]`s, and for a function taking a provider's values
/// (`#[preview_parameter]`) which of them (Android Studio's preview instance). Its entry's fields are its own
/// (`Deref`).
///
/// (The entries are what the linker gathers, one per attribute; the values are known only when the program runs
/// — a provider's `values()` is code — so a function's previews of values are listed then, from its one entry.)
#[derive(Clone, Copy, Debug)]
pub struct Preview {
    pub entry: &'static PreviewEntry,
    /// The parameter's value it shows (none: its function takes none).
    pub value: Option<PreviewValue>,
}

/// Which of a provider's values a preview shows: its index, of how many are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewValue {
    pub index: i32,
    pub of: i32,
}

/// (The same entry and value: what a composable taking a preview compares it by.)
impl PartialEq for Preview {
    fn eq(&self, other: &Preview) -> bool {
        std::ptr::eq(self.entry, other.entry) && self.value == other.value
    }
}

impl std::ops::Deref for Preview {
    type Target = PreviewEntry;
    fn deref(&self) -> &PreviewEntry {
        self.entry
    }
}

impl Preview {
    /// An entry's previews: its own, or one for each value its parameter's provider gives, up to the parameter's
    /// `limit` (Android Studio's `values.take(limit)`; none for a provider of no values).
    pub fn all_of(entry: &'static PreviewEntry) -> Vec<Preview> {
        match entry.parameter {
            None => vec![Preview { entry, value: None }],
            Some(parameter) => {
                let of = (parameter.count)().min(parameter.limit).max(0);
                (0..of).map(|index| Preview { entry, value: Some(PreviewValue { index, of }) }).collect()
            }
        }
    }

    /// Its id, unique in the program: its entry's ([`PreviewEntry::id`]), with `[index]` for a value
    /// (`module::Function[2]`, `module::Function#1[2]`).
    pub fn id(&self) -> String {
        match self.value {
            None => self.entry.id(),
            Some(v) => format!("{}[{}]", self.entry.id(), v.index),
        }
    }

    /// What an IDE shows: its entry's name ([`PreviewEntry::display_name`]), and a value's as Android Studio names
    /// it — the provider's `get_display_name(index)` in parentheses (`UserPreview (Ada)`), else (none, or blank)
    /// the parameter's name and the index, of as many digits as the last index so that the names sort
    /// (`UserPreview (user 07)`).
    pub fn display_name(&self) -> String {
        let base = self.entry.display_name();
        let (Some(v), Some(parameter)) = (self.value, self.entry.parameter) else { return base };
        match (parameter.display_name)(v.index).filter(|n| !n.trim().is_empty()) {
            Some(name) => format!("{base} ({name})"),
            None => {
                let digits = (v.of - 1).max(0).to_string().len();
                format!("{base} ({} {:0digits$})", parameter.name, v.index)
            }
        }
    }

    /// Its id as a file's name: its entry's ([`PreviewEntry::file_stem`]), a value's with the entry's index and
    /// the value's (`module.Function.0.2`, `module.Function.1.2`: never one of a function without a parameter).
    pub fn file_stem(&self) -> String {
        match self.value {
            None => self.entry.file_stem(),
            Some(v) if self.entry.index == 0 => format!("{}.0.{}", self.entry.file_stem(), v.index),
            Some(v) => format!("{}.{}", self.entry.file_stem(), v.index),
        }
    }

    /// Whether `query` names it: its id, its display name, or what names its entry ([`PreviewEntry::matches`]:
    /// each of a function's values).
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim();
        !query.is_empty() && (query == self.id() || query == self.display_name() || self.entry.matches(query))
    }

    /// Composes its function (with its value).
    pub fn compose(&self) {
        (self.entry.content)(self.value.map_or(0, |v| v.index))
    }
}

/// The program's previews, by file, line and order on the function (whatever order the linker put the crates'
/// sections in), a function's values in their order.
pub fn previews() -> Vec<Preview> {
    let mut all = registry::entries();
    all.sort_by(|a, b| (a.file, a.line, a.index, a.module).cmp(&(b.file, b.line, b.index, b.module)));
    all.into_iter().flat_map(Preview::all_of).collect()
}

/// The previews `query` names ([`Preview::matches`]), in [`previews`]' order.
pub fn find(query: &str) -> Vec<Preview> {
    previews().into_iter().filter(|p| p.matches(query)).collect()
}

/// The previews of a source file (as an editor names it).
pub fn in_file(file: &str) -> Vec<Preview> {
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

// (stage 20) A KompozR library: the previews run by the app's entry instead of the app (`KOMPOZ_PREVIEW…`), its hook
// set as the program links it (once per process, before any platform starts).
fn register() {
    kompoz_platform::backend::set_entry_hook(Some(entry::intercept));
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-preview").on_register(register));
