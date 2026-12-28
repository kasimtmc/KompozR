//! (stage 15 closing) Android's configuration as Compose for Android gives it: [`Configuration`]
//! (`android.content.res.Configuration`: the window's size in dp, its orientation, the screen's density, the text
//! size, the night mode, the user's languages, the keyboard and the touchscreen), [`LocalConfiguration`] (Compose's
//! `androidx.compose.ui.platform.LocalConfiguration`), [`Context`] with its [`Resources`] (`android.content.Context`:
//! what `LocalContext` gives, its configuration and display metrics, `createConfigurationContext`) and
//! [`LocalContext`].
//!
//! Compose has them on Android only (androidMain; Compose for desktop and the web have no `LocalConfiguration`).
//! KompozR provides them on every platform, so the Android samples reading them run everywhere: on Android the
//! host's configuration is the activity's own (`resources.configuration`, told by the platform as it changes:
//! [`KompozHost::set_configuration`](crate::KompozHost::set_configuration)); elsewhere it is derived from the window
//! as Android derives its own ([`ConfigurationValues::of_window`]): its size in dp (`screenWidthDp`,
//! `screenHeightDp`, `smallestScreenWidthDp`), the orientation by its sides, `densityDpi` the density's 160ths,
//! `fontScale`, the night mode of the system's theme (`uiMode`, a normal device), the system's languages
//! (`locales`), the layout direction, the screen's size bucket and aspect (`screenLayout`), the keyboard and the
//! touchscreen of the media the platform reports (a physical keyboard: `KEYBOARD_QWERTY`; a coarse pointer:
//! `TOUCHSCREEN_FINGER`). A Java `Configuration` is a mutable object: [`Configuration`] is shared as one (clones are
//! the same object), its fields Kotlin's properties.
//!
//! Closely adapted, in whole or in part, from the Android Open Source Project's
//! `frameworks/base/core/java/android/content/res/Configuration.java` (Copyright The Android Open Source Project,
//! Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use kompoz_graphics::LayoutDirection;
use kompoz_runtime::kt::{AndroidLocaleList, JavaLocale};
use kompoz_runtime::{KompozitionLocal, SnapshotMutationPolicy};

use crate::media_query::{MediaInfo, PointerPrecision};

/// What a configuration holds (Android's `Configuration`'s public fields and its locales), as a value: what the
/// host keeps and the platform tells. [`Configuration`] is the shared object Kotlin code reads and writes.
#[derive(Clone, PartialEq, Debug)]
pub struct ConfigurationValues {
    pub font_scale: f32,
    pub mcc: i32,
    pub mnc: i32,
    pub locales: AndroidLocaleList,
    pub screen_layout: i32,
    pub color_mode: i32,
    pub touchscreen: i32,
    pub keyboard: i32,
    pub keyboard_hidden: i32,
    pub hard_keyboard_hidden: i32,
    pub navigation: i32,
    pub navigation_hidden: i32,
    pub orientation: i32,
    pub ui_mode: i32,
    pub screen_width_dp: i32,
    pub screen_height_dp: i32,
    pub smallest_screen_width_dp: i32,
    pub density_dpi: i32,
    pub font_weight_adjustment: i32,
}

impl Default for ConfigurationValues {
    /// Android's `Configuration()`: nothing defined (a delta, applied over a configuration by `updateFrom`).
    fn default() -> Self {
        ConfigurationValues {
            font_scale: 0.0,
            mcc: 0,
            mnc: 0,
            locales: AndroidLocaleList::get_empty_locale_list(),
            screen_layout: Configuration::SCREENLAYOUT_UNDEFINED,
            color_mode: Configuration::COLOR_MODE_UNDEFINED,
            touchscreen: Configuration::TOUCHSCREEN_UNDEFINED,
            keyboard: Configuration::KEYBOARD_UNDEFINED,
            keyboard_hidden: Configuration::KEYBOARDHIDDEN_UNDEFINED,
            hard_keyboard_hidden: Configuration::HARDKEYBOARDHIDDEN_UNDEFINED,
            navigation: Configuration::NAVIGATION_UNDEFINED,
            navigation_hidden: Configuration::NAVIGATIONHIDDEN_UNDEFINED,
            orientation: Configuration::ORIENTATION_UNDEFINED,
            ui_mode: Configuration::UI_MODE_TYPE_UNDEFINED,
            screen_width_dp: Configuration::SCREEN_WIDTH_DP_UNDEFINED,
            screen_height_dp: Configuration::SCREEN_HEIGHT_DP_UNDEFINED,
            smallest_screen_width_dp: Configuration::SMALLEST_SCREEN_WIDTH_DP_UNDEFINED,
            density_dpi: Configuration::DENSITY_DPI_UNDEFINED,
            font_weight_adjustment: Configuration::FONT_WEIGHT_ADJUSTMENT_UNDEFINED,
        }
    }
}

/// What a window is, for [`ConfigurationValues::of_window`].
#[derive(Clone, Copy, Debug)]
pub struct WindowFacts {
    /// The window's size, px.
    pub width_px: i32,
    pub height_px: i32,
    /// px per dp.
    pub density: f32,
    pub font_scale: f32,
    pub dark: bool,
    pub layout_direction: LayoutDirection,
}

impl ConfigurationValues {
    /// Android's `setToDefaults()`: the font scale 1, everything else undefined.
    pub fn defaults() -> ConfigurationValues {
        ConfigurationValues { font_scale: 1.0, ..ConfigurationValues::default() }
    }

    /// The configuration of a window where the platform has none of its own (every platform but Android): derived
    /// as Android derives a window's — its size in dp rounded, portrait unless wider than tall, the density in
    /// 160ths of an inch, the screen's size bucket and aspect from its sides (`SCREENLAYOUT_SIZE_*`,
    /// `SCREENLAYOUT_LONG_*`), the night mode of the system's theme, the system's languages, the keyboard and the
    /// touchscreen of the media.
    pub fn of_window(w: WindowFacts, media: &MediaInfo) -> ConfigurationValues {
        let density = if w.density > 0.0 { w.density } else { 1.0 };
        let dp = |px: i32| (px.max(0) as f32 / density + 0.5) as i32;
        let (width, height) = (dp(w.width_px), dp(w.height_px));
        let (long, short) = (width.max(height), width.min(height));
        let size = if long >= 960 && short >= 720 {
            Configuration::SCREENLAYOUT_SIZE_XLARGE
        } else if long >= 640 && short >= 480 {
            Configuration::SCREENLAYOUT_SIZE_LARGE
        } else if long >= 470 && short >= 320 {
            Configuration::SCREENLAYOUT_SIZE_NORMAL
        } else {
            Configuration::SCREENLAYOUT_SIZE_SMALL
        };
        // (Android's: long when the longer side is at least 5/3 of the shorter one)
        let aspect = if (long * 3) / 5 >= short - 1 {
            Configuration::SCREENLAYOUT_LONG_YES
        } else {
            Configuration::SCREENLAYOUT_LONG_NO
        };
        let direction = match w.layout_direction {
            LayoutDirection::Ltr => Configuration::SCREENLAYOUT_LAYOUTDIR_LTR,
            LayoutDirection::Rtl => Configuration::SCREENLAYOUT_LAYOUTDIR_RTL,
        };
        let night = if w.dark { Configuration::UI_MODE_NIGHT_YES } else { Configuration::UI_MODE_NIGHT_NO };
        let (keyboard, hard_hidden) = if media.physical_keyboard {
            (Configuration::KEYBOARD_QWERTY, Configuration::HARDKEYBOARDHIDDEN_NO)
        } else {
            (Configuration::KEYBOARD_NOKEYS, Configuration::HARDKEYBOARDHIDDEN_YES)
        };
        ConfigurationValues {
            font_scale: if w.font_scale > 0.0 { w.font_scale } else { 1.0 },
            mcc: 0,
            mnc: 0,
            locales: AndroidLocaleList::get_default(),
            screen_layout: size | aspect | direction | Configuration::SCREENLAYOUT_ROUND_NO,
            color_mode: Configuration::COLOR_MODE_WIDE_COLOR_GAMUT_NO | Configuration::COLOR_MODE_HDR_NO,
            touchscreen: if media.pointer_precision == PointerPrecision::Coarse {
                Configuration::TOUCHSCREEN_FINGER
            } else {
                Configuration::TOUCHSCREEN_NOTOUCH
            },
            keyboard,
            // (an on-screen keyboard can always be shown: visible, as Android says of a phone's)
            keyboard_hidden: Configuration::KEYBOARDHIDDEN_NO,
            hard_keyboard_hidden: hard_hidden,
            navigation: Configuration::NAVIGATION_NONAV,
            navigation_hidden: Configuration::NAVIGATIONHIDDEN_YES,
            orientation: if width > height {
                Configuration::ORIENTATION_LANDSCAPE
            } else {
                Configuration::ORIENTATION_PORTRAIT
            },
            ui_mode: Configuration::UI_MODE_TYPE_NORMAL | night,
            screen_width_dp: width,
            screen_height_dp: height,
            smallest_screen_width_dp: short,
            density_dpi: (density * 160.0).round() as i32,
            font_weight_adjustment: 0,
        }
    }

    /// The fields `delta` defines that differ from these: Android's `diff(delta)`, its `ActivityInfo.CONFIG_*` bits.
    pub fn diff(&self, delta: &ConfigurationValues) -> i32 {
        self.clone().compare(delta, false)
    }

    /// Takes the fields `delta` defines (Android's `updateFrom`): the `ActivityInfo.CONFIG_*` bits of those that
    /// changed.
    pub fn update_from(&mut self, delta: &ConfigurationValues) -> i32 {
        self.compare(delta, true)
    }

    fn compare(&mut self, d: &ConfigurationValues, take: bool) -> i32 {
        let mut changed = 0;
        macro_rules! field {
            ($f:ident, $undefined:expr, $bit:expr) => {
                if d.$f != $undefined && self.$f != d.$f {
                    changed |= $bit;
                    if take {
                        self.$f = d.$f.clone();
                    }
                }
            };
        }
        if d.font_scale > 0.0 && self.font_scale != d.font_scale {
            changed |= CONFIG_FONT_SCALE;
            if take {
                self.font_scale = d.font_scale;
            }
        }
        field!(mcc, 0, CONFIG_MCC);
        field!(mnc, 0, CONFIG_MNC);
        if !d.locales.is_empty() && self.locales != d.locales {
            changed |= CONFIG_LOCALE;
            if take {
                self.locales = d.locales.clone();
            }
        }
        // (the screen layout's parts each by itself, its direction a change of its own)
        for (mask, bit) in [
            (Configuration::SCREENLAYOUT_SIZE_MASK, CONFIG_SCREEN_LAYOUT),
            (Configuration::SCREENLAYOUT_LONG_MASK, CONFIG_SCREEN_LAYOUT),
            (Configuration::SCREENLAYOUT_ROUND_MASK, CONFIG_SCREEN_LAYOUT),
            (Configuration::SCREENLAYOUT_LAYOUTDIR_MASK, CONFIG_LAYOUT_DIRECTION),
        ] {
            let part = d.screen_layout & mask;
            if part != 0 && self.screen_layout & mask != part {
                changed |= bit;
                if take {
                    self.screen_layout = (self.screen_layout & !mask) | part;
                }
            }
        }
        for mask in [Configuration::COLOR_MODE_WIDE_COLOR_GAMUT_MASK, Configuration::COLOR_MODE_HDR_MASK] {
            let part = d.color_mode & mask;
            if part != 0 && self.color_mode & mask != part {
                changed |= CONFIG_COLOR_MODE;
                if take {
                    self.color_mode = (self.color_mode & !mask) | part;
                }
            }
        }
        field!(touchscreen, Configuration::TOUCHSCREEN_UNDEFINED, CONFIG_TOUCHSCREEN);
        field!(keyboard, Configuration::KEYBOARD_UNDEFINED, CONFIG_KEYBOARD);
        field!(keyboard_hidden, Configuration::KEYBOARDHIDDEN_UNDEFINED, CONFIG_KEYBOARD_HIDDEN);
        field!(hard_keyboard_hidden, Configuration::HARDKEYBOARDHIDDEN_UNDEFINED, CONFIG_KEYBOARD_HIDDEN);
        field!(navigation, Configuration::NAVIGATION_UNDEFINED, CONFIG_NAVIGATION);
        field!(navigation_hidden, Configuration::NAVIGATIONHIDDEN_UNDEFINED, CONFIG_KEYBOARD_HIDDEN);
        field!(orientation, Configuration::ORIENTATION_UNDEFINED, CONFIG_ORIENTATION);
        // (the mode's type and its night part each by itself)
        for mask in [Configuration::UI_MODE_TYPE_MASK, Configuration::UI_MODE_NIGHT_MASK] {
            let part = d.ui_mode & mask;
            if part != 0 && self.ui_mode & mask != part {
                changed |= CONFIG_UI_MODE;
                if take {
                    self.ui_mode = (self.ui_mode & !mask) | part;
                }
            }
        }
        field!(screen_width_dp, Configuration::SCREEN_WIDTH_DP_UNDEFINED, CONFIG_SCREEN_SIZE);
        field!(screen_height_dp, Configuration::SCREEN_HEIGHT_DP_UNDEFINED, CONFIG_SCREEN_SIZE);
        field!(
            smallest_screen_width_dp,
            Configuration::SMALLEST_SCREEN_WIDTH_DP_UNDEFINED,
            CONFIG_SMALLEST_SCREEN_SIZE
        );
        field!(density_dpi, Configuration::DENSITY_DPI_UNDEFINED, CONFIG_DENSITY);
        field!(font_weight_adjustment, Configuration::FONT_WEIGHT_ADJUSTMENT_UNDEFINED, CONFIG_FONT_WEIGHT_ADJUSTMENT);
        changed
    }
}

// (android.content.pm.ActivityInfo's CONFIG_* bits: what a configuration's change is made of)
const CONFIG_MCC: i32 = 0x0001;
const CONFIG_MNC: i32 = 0x0002;
const CONFIG_LOCALE: i32 = 0x0004;
const CONFIG_TOUCHSCREEN: i32 = 0x0008;
const CONFIG_KEYBOARD: i32 = 0x0010;
const CONFIG_KEYBOARD_HIDDEN: i32 = 0x0020;
const CONFIG_NAVIGATION: i32 = 0x0040;
const CONFIG_ORIENTATION: i32 = 0x0080;
const CONFIG_SCREEN_LAYOUT: i32 = 0x0100;
const CONFIG_UI_MODE: i32 = 0x0200;
const CONFIG_SCREEN_SIZE: i32 = 0x0400;
const CONFIG_SMALLEST_SCREEN_SIZE: i32 = 0x0800;
const CONFIG_DENSITY: i32 = 0x1000;
const CONFIG_LAYOUT_DIRECTION: i32 = 0x2000;
const CONFIG_COLOR_MODE: i32 = 0x4000;
const CONFIG_FONT_WEIGHT_ADJUSTMENT: i32 = 0x1000_0000;
const CONFIG_FONT_SCALE: i32 = 0x4000_0000;

/// The device's configuration (Android's `android.content.res.Configuration`): what Compose's `LocalConfiguration`
/// gives (see the module's doc for where its values come from on each platform). A mutable Java object: clones are
/// the same object, its fields Kotlin's properties (`configuration.screenHeightDp`, `config.setLocales(…)`); equal
/// when what they hold is.
///
/// Kotlin: `android.content.res.Configuration`
#[derive(Clone, Default)]
pub struct Configuration(Rc<RefCell<ConfigurationValues>>);

impl Configuration {
    /// An empty configuration (Android's `Configuration()`: nothing defined, a delta to apply over another).
    ///
    /// Kotlin: `Configuration()`
    pub fn new() -> Configuration {
        Configuration::default()
    }

    /// A copy of `o` (Android's `Configuration(o)`): another object.
    ///
    /// Kotlin: `Configuration(o: Configuration)`
    pub fn of(o: Configuration) -> Configuration {
        Configuration::of_values(o.values())
    }

    /// A configuration holding `values`.
    pub fn of_values(values: ConfigurationValues) -> Configuration {
        Configuration(Rc::new(RefCell::new(values)))
    }

    /// What it holds now.
    pub fn values(&self) -> ConfigurationValues {
        self.0.borrow().clone()
    }

    /// The text size the user chose, a factor (0: undefined).
    pub fn font_scale(&self) -> f32 {
        self.0.borrow().font_scale
    }

    pub fn set_font_scale(&self, value: f32) {
        self.0.borrow_mut().font_scale = value;
    }

    /// The mobile country code (0: undefined).
    pub fn mcc(&self) -> i32 {
        self.0.borrow().mcc
    }

    pub fn set_mcc(&self, value: i32) {
        self.0.borrow_mut().mcc = value;
    }

    /// The mobile network code (0: undefined).
    pub fn mnc(&self) -> i32 {
        self.0.borrow().mnc
    }

    pub fn set_mnc(&self, value: i32) {
        self.0.borrow_mut().mnc = value;
    }

    /// The screen's size bucket, aspect, direction and roundness (`SCREENLAYOUT_*` bits).
    pub fn screen_layout(&self) -> i32 {
        self.0.borrow().screen_layout
    }

    pub fn set_screen_layout(&self, value: i32) {
        self.0.borrow_mut().screen_layout = value;
    }

    /// The screen's color gamut and dynamic range (`COLOR_MODE_*` bits).
    pub fn color_mode(&self) -> i32 {
        self.0.borrow().color_mode
    }

    pub fn set_color_mode(&self, value: i32) {
        self.0.borrow_mut().color_mode = value;
    }

    /// The kind of touchscreen (`TOUCHSCREEN_*`).
    pub fn touchscreen(&self) -> i32 {
        self.0.borrow().touchscreen
    }

    pub fn set_touchscreen(&self, value: i32) {
        self.0.borrow_mut().touchscreen = value;
    }

    /// The kind of keyboard attached (`KEYBOARD_*`).
    pub fn keyboard(&self) -> i32 {
        self.0.borrow().keyboard
    }

    pub fn set_keyboard(&self, value: i32) {
        self.0.borrow_mut().keyboard = value;
    }

    /// Whether a keyboard, any, can be used (`KEYBOARDHIDDEN_*`).
    pub fn keyboard_hidden(&self) -> i32 {
        self.0.borrow().keyboard_hidden
    }

    pub fn set_keyboard_hidden(&self, value: i32) {
        self.0.borrow_mut().keyboard_hidden = value;
    }

    /// Whether the physical keyboard is hidden (`HARDKEYBOARDHIDDEN_*`).
    pub fn hard_keyboard_hidden(&self) -> i32 {
        self.0.borrow().hard_keyboard_hidden
    }

    pub fn set_hard_keyboard_hidden(&self, value: i32) {
        self.0.borrow_mut().hard_keyboard_hidden = value;
    }

    /// The kind of navigation (`NAVIGATION_*`).
    pub fn navigation(&self) -> i32 {
        self.0.borrow().navigation
    }

    pub fn set_navigation(&self, value: i32) {
        self.0.borrow_mut().navigation = value;
    }

    /// Whether the navigation is hidden (`NAVIGATIONHIDDEN_*`).
    pub fn navigation_hidden(&self) -> i32 {
        self.0.borrow().navigation_hidden
    }

    pub fn set_navigation_hidden(&self, value: i32) {
        self.0.borrow_mut().navigation_hidden = value;
    }

    /// The orientation (`ORIENTATION_*`).
    pub fn orientation(&self) -> i32 {
        self.0.borrow().orientation
    }

    pub fn set_orientation(&self, value: i32) {
        self.0.borrow_mut().orientation = value;
    }

    /// The device's mode, its type and its night part (`UI_MODE_TYPE_*` | `UI_MODE_NIGHT_*`).
    pub fn ui_mode(&self) -> i32 {
        self.0.borrow().ui_mode
    }

    pub fn set_ui_mode(&self, value: i32) {
        self.0.borrow_mut().ui_mode = value;
    }

    /// The window's width, dp.
    pub fn screen_width_dp(&self) -> i32 {
        self.0.borrow().screen_width_dp
    }

    pub fn set_screen_width_dp(&self, value: i32) {
        self.0.borrow_mut().screen_width_dp = value;
    }

    /// The window's height, dp.
    pub fn screen_height_dp(&self) -> i32 {
        self.0.borrow().screen_height_dp
    }

    pub fn set_screen_height_dp(&self, value: i32) {
        self.0.borrow_mut().screen_height_dp = value;
    }

    /// The window's shorter side, dp.
    pub fn smallest_screen_width_dp(&self) -> i32 {
        self.0.borrow().smallest_screen_width_dp
    }

    pub fn set_smallest_screen_width_dp(&self, value: i32) {
        self.0.borrow_mut().smallest_screen_width_dp = value;
    }

    /// The screen's density, dots an inch (160: a dp a pixel).
    pub fn density_dpi(&self) -> i32 {
        self.0.borrow().density_dpi
    }

    pub fn set_density_dpi(&self, value: i32) {
        self.0.borrow_mut().density_dpi = value;
    }

    /// What bold text adds to the fonts' weights (300 when it is on).
    pub fn font_weight_adjustment(&self) -> i32 {
        self.0.borrow().font_weight_adjustment
    }

    pub fn set_font_weight_adjustment(&self, value: i32) {
        self.0.borrow_mut().font_weight_adjustment = value;
    }

    /// The user's languages (Android's `getLocales()`).
    pub fn locales(&self) -> AndroidLocaleList {
        self.0.borrow().locales.clone()
    }

    /// Sets the languages, and the layout direction of the first (Android's `setLocales`).
    pub fn set_locales(&self, locales: AndroidLocaleList) {
        let first = locales.get_or_null(0);
        self.0.borrow_mut().locales = locales;
        self.set_layout_direction(first);
    }

    /// The first language (Android's deprecated `locale` field).
    pub fn locale(&self) -> Option<JavaLocale> {
        self.0.borrow().locales.get_or_null(0)
    }

    /// Sets the one language (Android's `setLocale`).
    pub fn set_locale(&self, loc: Option<JavaLocale>) {
        self.set_locales(match loc {
            Some(l) => AndroidLocaleList::new([l]),
            None => AndroidLocaleList::get_empty_locale_list(),
        });
    }

    /// The layout direction, Android's `View.LAYOUT_DIRECTION_LTR` (0) or `LAYOUT_DIRECTION_RTL` (1).
    pub fn layout_direction(&self) -> i32 {
        if self.0.borrow().screen_layout & Configuration::SCREENLAYOUT_LAYOUTDIR_MASK
            == Configuration::SCREENLAYOUT_LAYOUTDIR_RTL
        {
            1
        } else {
            0
        }
    }

    /// Sets the layout direction from a locale's script (Android's `setLayoutDirection(locale)`: right to left for
    /// Arabic, Hebrew, Persian, …; undefined for none).
    pub fn set_layout_direction(&self, loc: Option<JavaLocale>) {
        let dir = match loc {
            None => Configuration::SCREENLAYOUT_LAYOUTDIR_UNDEFINED,
            Some(l) if is_rtl(&l) => Configuration::SCREENLAYOUT_LAYOUTDIR_RTL,
            Some(_) => Configuration::SCREENLAYOUT_LAYOUTDIR_LTR,
        };
        let mut v = self.0.borrow_mut();
        v.screen_layout = (v.screen_layout & !Configuration::SCREENLAYOUT_LAYOUTDIR_MASK) | dir;
    }

    /// The night mode is on (Android's `isNightModeActive()`).
    pub fn is_night_mode_active(&self) -> bool {
        self.0.borrow().ui_mode & Configuration::UI_MODE_NIGHT_MASK == Configuration::UI_MODE_NIGHT_YES
    }

    /// The screen is round (Android's `isScreenRound()`).
    pub fn is_screen_round(&self) -> bool {
        self.0.borrow().screen_layout & Configuration::SCREENLAYOUT_ROUND_MASK == Configuration::SCREENLAYOUT_ROUND_YES
    }

    /// The screen shows a wide color gamut (Android's `isScreenWideColorGamut()`).
    pub fn is_screen_wide_color_gamut(&self) -> bool {
        self.0.borrow().color_mode & Configuration::COLOR_MODE_WIDE_COLOR_GAMUT_MASK
            == Configuration::COLOR_MODE_WIDE_COLOR_GAMUT_YES
    }

    /// The screen shows a high dynamic range (Android's `isScreenHdr()`).
    pub fn is_screen_hdr(&self) -> bool {
        self.0.borrow().color_mode & Configuration::COLOR_MODE_HDR_MASK == Configuration::COLOR_MODE_HDR_YES
    }

    /// The screen's size bucket is at least `size` (Android's `isLayoutSizeAtLeast`: a `SCREENLAYOUT_SIZE_*`).
    pub fn is_layout_size_at_least(&self, size: i32) -> bool {
        let cur = self.0.borrow().screen_layout & Configuration::SCREENLAYOUT_SIZE_MASK;
        cur != Configuration::SCREENLAYOUT_SIZE_UNDEFINED && cur >= size
    }

    /// Android's `setToDefaults()`: the font scale 1, everything else undefined.
    pub fn set_to_defaults(&self) {
        *self.0.borrow_mut() = ConfigurationValues::defaults();
    }

    /// Takes all of `o`'s values (Android's `setTo`).
    pub fn set_to(&self, o: Configuration) {
        let values = o.values();
        *self.0.borrow_mut() = values;
    }

    /// Takes the values `delta` defines (Android's `updateFrom`): the `ActivityInfo.CONFIG_*` bits of what changed.
    pub fn update_from(&self, delta: Configuration) -> i32 {
        let delta = delta.values();
        self.0.borrow_mut().update_from(&delta)
    }

    /// What `delta` defines otherwise (Android's `diff`): `ActivityInfo.CONFIG_*` bits.
    pub fn diff(&self, delta: Configuration) -> i32 {
        let delta = delta.values();
        self.0.borrow().diff(&delta)
    }

    pub const ORIENTATION_UNDEFINED: i32 = 0;
    pub const ORIENTATION_PORTRAIT: i32 = 1;
    pub const ORIENTATION_LANDSCAPE: i32 = 2;

    pub const UI_MODE_TYPE_MASK: i32 = 0x0f;
    pub const UI_MODE_TYPE_UNDEFINED: i32 = 0x00;
    pub const UI_MODE_TYPE_NORMAL: i32 = 0x01;
    pub const UI_MODE_TYPE_DESK: i32 = 0x02;
    pub const UI_MODE_TYPE_CAR: i32 = 0x03;
    pub const UI_MODE_TYPE_TELEVISION: i32 = 0x04;
    pub const UI_MODE_TYPE_APPLIANCE: i32 = 0x05;
    pub const UI_MODE_TYPE_WATCH: i32 = 0x06;
    pub const UI_MODE_TYPE_VR_HEADSET: i32 = 0x07;
    pub const UI_MODE_NIGHT_MASK: i32 = 0x30;
    pub const UI_MODE_NIGHT_UNDEFINED: i32 = 0x00;
    pub const UI_MODE_NIGHT_NO: i32 = 0x10;
    pub const UI_MODE_NIGHT_YES: i32 = 0x20;

    pub const TOUCHSCREEN_UNDEFINED: i32 = 0;
    pub const TOUCHSCREEN_NOTOUCH: i32 = 1;
    pub const TOUCHSCREEN_FINGER: i32 = 3;

    pub const KEYBOARD_UNDEFINED: i32 = 0;
    pub const KEYBOARD_NOKEYS: i32 = 1;
    pub const KEYBOARD_QWERTY: i32 = 2;
    pub const KEYBOARD_12KEY: i32 = 3;
    pub const KEYBOARDHIDDEN_UNDEFINED: i32 = 0;
    pub const KEYBOARDHIDDEN_NO: i32 = 1;
    pub const KEYBOARDHIDDEN_YES: i32 = 2;
    pub const HARDKEYBOARDHIDDEN_UNDEFINED: i32 = 0;
    pub const HARDKEYBOARDHIDDEN_NO: i32 = 1;
    pub const HARDKEYBOARDHIDDEN_YES: i32 = 2;

    pub const NAVIGATION_UNDEFINED: i32 = 0;
    pub const NAVIGATION_NONAV: i32 = 1;
    pub const NAVIGATION_DPAD: i32 = 2;
    pub const NAVIGATION_TRACKBALL: i32 = 3;
    pub const NAVIGATION_WHEEL: i32 = 4;
    pub const NAVIGATIONHIDDEN_UNDEFINED: i32 = 0;
    pub const NAVIGATIONHIDDEN_NO: i32 = 1;
    pub const NAVIGATIONHIDDEN_YES: i32 = 2;

    pub const SCREENLAYOUT_UNDEFINED: i32 = 0;
    pub const SCREENLAYOUT_SIZE_MASK: i32 = 0x0f;
    pub const SCREENLAYOUT_SIZE_UNDEFINED: i32 = 0x00;
    pub const SCREENLAYOUT_SIZE_SMALL: i32 = 0x01;
    pub const SCREENLAYOUT_SIZE_NORMAL: i32 = 0x02;
    pub const SCREENLAYOUT_SIZE_LARGE: i32 = 0x03;
    pub const SCREENLAYOUT_SIZE_XLARGE: i32 = 0x04;
    pub const SCREENLAYOUT_LONG_MASK: i32 = 0x30;
    pub const SCREENLAYOUT_LONG_UNDEFINED: i32 = 0x00;
    pub const SCREENLAYOUT_LONG_NO: i32 = 0x10;
    pub const SCREENLAYOUT_LONG_YES: i32 = 0x20;
    pub const SCREENLAYOUT_LAYOUTDIR_MASK: i32 = 0xC0;
    pub const SCREENLAYOUT_LAYOUTDIR_SHIFT: i32 = 6;
    pub const SCREENLAYOUT_LAYOUTDIR_UNDEFINED: i32 = 0x00;
    pub const SCREENLAYOUT_LAYOUTDIR_LTR: i32 = 0x40;
    pub const SCREENLAYOUT_LAYOUTDIR_RTL: i32 = 0x80;
    pub const SCREENLAYOUT_ROUND_MASK: i32 = 0x300;
    pub const SCREENLAYOUT_ROUND_UNDEFINED: i32 = 0x00;
    pub const SCREENLAYOUT_ROUND_NO: i32 = 0x100;
    pub const SCREENLAYOUT_ROUND_YES: i32 = 0x200;

    pub const COLOR_MODE_UNDEFINED: i32 = 0;
    pub const COLOR_MODE_WIDE_COLOR_GAMUT_MASK: i32 = 0x3;
    pub const COLOR_MODE_WIDE_COLOR_GAMUT_UNDEFINED: i32 = 0x0;
    pub const COLOR_MODE_WIDE_COLOR_GAMUT_NO: i32 = 0x1;
    pub const COLOR_MODE_WIDE_COLOR_GAMUT_YES: i32 = 0x2;
    pub const COLOR_MODE_HDR_MASK: i32 = 0xc;
    pub const COLOR_MODE_HDR_UNDEFINED: i32 = 0x0;
    pub const COLOR_MODE_HDR_NO: i32 = 0x4;
    pub const COLOR_MODE_HDR_YES: i32 = 0x8;

    pub const SCREEN_WIDTH_DP_UNDEFINED: i32 = 0;
    pub const SCREEN_HEIGHT_DP_UNDEFINED: i32 = 0;
    pub const SMALLEST_SCREEN_WIDTH_DP_UNDEFINED: i32 = 0;
    pub const DENSITY_DPI_UNDEFINED: i32 = 0;
    pub const FONT_WEIGHT_ADJUSTMENT_UNDEFINED: i32 = i32::MAX;
    pub const MNC_ZERO: i32 = 0xffff;
}

/// Whether a locale is written right to left (Android's `TextUtils.getLayoutDirectionFromLocale`: its script's
/// direction, the likely one of its language when none is given).
fn is_rtl(l: &JavaLocale) -> bool {
    match l.script().as_str() {
        "Arab" | "Hebr" | "Thaa" | "Syrc" | "Nkoo" | "Adlm" | "Rohg" | "Mand" | "Samr" => true,
        "" => matches!(
            l.language().as_str(),
            "ar" | "fa" | "he" | "iw" | "ur" | "ps" | "sd" | "ug" | "yi" | "dv" | "ku" | "ckb" | "syr" | "ks"
        ),
        _ => false,
    }
}

impl PartialEq for Configuration {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || *self.0.borrow() == *other.0.borrow()
    }
}

/// Android's `toString`, its main parts: `{1.0 ?mcc?mnc [en_US] ldltr sw411dp w411dp h891dp 420dpi nrml long port
/// finger -keyb/v/h -nav/h}`.
impl fmt::Display for Configuration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0.borrow();
        f.write_str("{")?;
        if v.font_scale > 0.0 {
            write!(f, "{}", kompoz_runtime::kt::to_string(&v.font_scale))?;
        } else {
            f.write_str("?fontScale")?;
        }
        if v.mcc != 0 {
            write!(f, " {}mcc", v.mcc)?;
        } else {
            f.write_str(" ?mcc")?;
        }
        if v.mnc != 0 {
            write!(f, "{}mnc", if v.mnc == Configuration::MNC_ZERO { 0 } else { v.mnc })?;
        } else {
            f.write_str("?mnc")?;
        }
        if v.locales.is_empty() {
            f.write_str(" ?localeList")?;
        } else {
            write!(f, " {}", v.locales)?;
        }
        f.write_str(match v.screen_layout & Configuration::SCREENLAYOUT_LAYOUTDIR_MASK {
            Configuration::SCREENLAYOUT_LAYOUTDIR_LTR => " ldltr",
            Configuration::SCREENLAYOUT_LAYOUTDIR_RTL => " ldrtl",
            0 => " ?layoutDir",
            _ => " layoutDir=?",
        })?;
        let dp = |f: &mut fmt::Formatter<'_>, prefix: &str, n: i32, what: &str| {
            if n != 0 { write!(f, " {prefix}{n}dp") } else { write!(f, " ?{what}") }
        };
        dp(f, "sw", v.smallest_screen_width_dp, "swdp")?;
        dp(f, "w", v.screen_width_dp, "wdp")?;
        dp(f, "h", v.screen_height_dp, "hdp")?;
        if v.density_dpi != 0 {
            write!(f, " {}dpi", v.density_dpi)?;
        } else {
            f.write_str(" ?density")?;
        }
        f.write_str(match v.screen_layout & Configuration::SCREENLAYOUT_SIZE_MASK {
            0 => " ?lsize",
            1 => " smll",
            2 => " nrml",
            3 => " lrg",
            4 => " xlrg",
            _ => " layoutSize=?",
        })?;
        f.write_str(match v.screen_layout & Configuration::SCREENLAYOUT_LONG_MASK {
            0 => " ?long",
            Configuration::SCREENLAYOUT_LONG_NO => "",
            Configuration::SCREENLAYOUT_LONG_YES => " long",
            _ => " layoutLong=?",
        })?;
        f.write_str(match v.orientation {
            0 => " ?orien",
            1 => " port",
            2 => " land",
            _ => " orien=?",
        })?;
        f.write_str(match v.ui_mode & Configuration::UI_MODE_TYPE_MASK {
            0 => " ?uimode",
            1 => "",
            2 => " desk",
            3 => " car",
            4 => " television",
            5 => " appliance",
            6 => " watch",
            7 => " vrheadset",
            _ => " uimode=?",
        })?;
        f.write_str(match v.ui_mode & Configuration::UI_MODE_NIGHT_MASK {
            0 => " ?night",
            Configuration::UI_MODE_NIGHT_NO => "",
            Configuration::UI_MODE_NIGHT_YES => " night",
            _ => " night=?",
        })?;
        f.write_str(match v.touchscreen {
            0 => " ?touch",
            1 => " -touch",
            2 => " stylus",
            3 => " finger",
            _ => " touch=?",
        })?;
        f.write_str(match v.keyboard {
            0 => " ?keyb",
            1 => " -keyb",
            2 => " qwerty",
            3 => " 12key",
            _ => " keys=?",
        })?;
        let hidden = |n: i32| match n {
            0 => "/?",
            1 => "/v",
            2 => "/h",
            3 => "/s",
            _ => "/?",
        };
        f.write_str(hidden(v.keyboard_hidden))?;
        f.write_str(hidden(v.hard_keyboard_hidden))?;
        f.write_str(match v.navigation {
            0 => " ?nav",
            1 => " -nav",
            2 => " dpad",
            3 => " tball",
            4 => " wheel",
            _ => " nav=?",
        })?;
        f.write_str(hidden(v.navigation_hidden))?;
        if v.font_weight_adjustment != Configuration::FONT_WEIGHT_ADJUSTMENT_UNDEFINED {
            write!(f, " fontWeightAdjustment={}", v.font_weight_adjustment)?;
        } else {
            f.write_str(" ?fontWeightAdjustment")?;
        }
        f.write_str("}")
    }
}

impl fmt::Debug for Configuration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

fn same_configuration(a: &Configuration, b: &Configuration) -> bool {
    a == b
}

/// The configuration of where the composition is shown (Compose's `LocalConfiguration`, an Android
/// `Configuration`): the host's — the activity's on Android, the window's elsewhere (see the module's doc) —, a
/// new one as it changes (readers are told only when what it holds changes). Outside a host: a window's of
/// nothing yet (0 by 0 dp).
pub static LocalConfiguration: KompozitionLocal<Configuration> =
    KompozitionLocal::with_policy(SnapshotMutationPolicy::new(same_configuration), no_window_configuration);

fn no_window_configuration() -> Configuration {
    let facts = WindowFacts {
        width_px: 0,
        height_px: 0,
        density: 1.0,
        font_scale: 1.0,
        dark: false,
        layout_direction: LayoutDirection::Ltr,
    };
    Configuration::of_values(ConfigurationValues::of_window(facts, &MediaInfo::default()))
}

// ==== Context ========================================================================================================

/// The display's metrics (Android's `android.util.DisplayMetrics`), as a [`Resources`] gives them.
///
/// Kotlin: `android.util.DisplayMetrics`
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct DisplayMetrics {
    /// px per dp.
    pub density: f32,
    /// The density, dots an inch.
    pub density_dpi: i32,
    /// px per sp: the density times the font scale.
    pub scaled_density: f32,
    /// The window's size, px.
    pub width_pixels: i32,
    pub height_pixels: i32,
}

impl DisplayMetrics {
    pub fn density(&self) -> f32 {
        self.density
    }
    pub fn density_dpi(&self) -> i32 {
        self.density_dpi
    }
    pub fn scaled_density(&self) -> f32 {
        self.scaled_density
    }
    pub fn width_pixels(&self) -> i32 {
        self.width_pixels
    }
    pub fn height_pixels(&self) -> i32 {
        self.height_pixels
    }

    /// Android's `DENSITY_DEFAULT`: 160 dots an inch, a dp a pixel.
    pub const DENSITY_DEFAULT: i32 = 160;
}

/// A context's resources (Android's `android.content.res.Resources`): its [`Configuration`] and [`DisplayMetrics`].
///
/// Kotlin: `android.content.res.Resources`
#[derive(Clone, PartialEq, Debug)]
pub struct Resources {
    configuration: Configuration,
    display_metrics: DisplayMetrics,
}

impl Resources {
    /// The configuration they are for (Android's `getConfiguration()`).
    pub fn configuration(&self) -> Configuration {
        self.configuration.clone()
    }

    /// The display's metrics (Android's `getDisplayMetrics()`).
    pub fn display_metrics(&self) -> DisplayMetrics {
        self.display_metrics
    }
}

/// Where the app runs (Android's `android.content.Context`, what Compose's `LocalContext` gives): its [`Resources`]
/// — the configuration and the display's metrics of where it is shown —, and contexts of other configurations made
/// from it ([`create_configuration_context`](Self::create_configuration_context)). KompozR's context is these;
/// Android's system services are KompozR's own APIs (the clipboard, the URI handler, …).
///
/// Kotlin: `android.content.Context`
#[derive(Clone, PartialEq, Debug)]
pub struct Context {
    resources: Resources,
}

impl Context {
    /// A context of `configuration` and `display_metrics` (the host's).
    pub fn new(configuration: Configuration, display_metrics: DisplayMetrics) -> Context {
        Context { resources: Resources { configuration, display_metrics } }
    }

    /// Its resources (Android's `getResources()`).
    pub fn resources(&self) -> Resources {
        self.resources.clone()
    }

    /// A context whose resources are of this one's configuration with what `override_configuration` defines
    /// taken over it (Android's `createConfigurationContext`: a delta's `updateFrom`, the display's metrics its
    /// density's).
    pub fn create_configuration_context(&self, override_configuration: Configuration) -> Context {
        let mut values = self.resources.configuration.values();
        values.update_from(&override_configuration.values());
        let mut metrics = self.resources.display_metrics;
        if values.density_dpi > 0 {
            metrics.density = values.density_dpi as f32 / DisplayMetrics::DENSITY_DEFAULT as f32;
            metrics.density_dpi = values.density_dpi;
        }
        metrics.scaled_density = metrics.density * if values.font_scale > 0.0 { values.font_scale } else { 1.0 };
        Context::new(Configuration::of_values(values), metrics)
    }
}

fn no_window_context() -> Context {
    let configuration = no_window_configuration();
    let metrics =
        DisplayMetrics { density: 1.0, density_dpi: 160, scaled_density: 1.0, width_pixels: 0, height_pixels: 0 };
    Context::new(configuration, metrics)
}

/// The app's context (Compose's `LocalContext`, an Android `Context`): the host's — its resources' configuration
/// [`LocalConfiguration`]'s, its display metrics the window's —, a new one as they change. Outside a host: a
/// window's of nothing yet.
pub static LocalContext: KompozitionLocal<Context> = KompozitionLocal::new(no_window_context);

#[cfg(test)]
mod tests {
    use super::*;

    fn window(w: i32, h: i32, density: f32) -> ConfigurationValues {
        let facts = WindowFacts {
            width_px: w,
            height_px: h,
            density,
            font_scale: 1.15,
            dark: true,
            layout_direction: LayoutDirection::Ltr,
        };
        ConfigurationValues::of_window(facts, &MediaInfo::default())
    }

    #[test]
    fn a_window_is_configured_as_android_configures_one() {
        // (a phone: 1080×2400 px at 2.625)
        let c = window(1080, 2400, 2.625);
        assert_eq!((c.screen_width_dp, c.screen_height_dp, c.smallest_screen_width_dp), (411, 914, 411));
        assert_eq!(c.density_dpi, 420);
        assert_eq!(c.orientation, Configuration::ORIENTATION_PORTRAIT);
        assert_eq!(c.screen_layout & Configuration::SCREENLAYOUT_SIZE_MASK, Configuration::SCREENLAYOUT_SIZE_NORMAL);
        assert_eq!(c.screen_layout & Configuration::SCREENLAYOUT_LONG_MASK, Configuration::SCREENLAYOUT_LONG_YES);
        assert_eq!(c.ui_mode, Configuration::UI_MODE_TYPE_NORMAL | Configuration::UI_MODE_NIGHT_YES);
        assert_eq!(c.font_scale, 1.15);
        let c = window(1920, 1080, 1.0);
        assert_eq!(c.orientation, Configuration::ORIENTATION_LANDSCAPE);
        assert_eq!(c.screen_layout & Configuration::SCREENLAYOUT_SIZE_MASK, Configuration::SCREENLAYOUT_SIZE_XLARGE);
        assert_eq!(c.keyboard, Configuration::KEYBOARD_NOKEYS);
        assert_eq!(c.touchscreen, Configuration::TOUCHSCREEN_NOTOUCH);
    }

    #[test]
    fn a_configuration_context_takes_what_the_delta_defines() {
        let base = Context::new(
            Configuration::of_values(window(1080, 2400, 2.625)),
            DisplayMetrics {
                density: 2.625,
                density_dpi: 420,
                scaled_density: 2.625,
                width_pixels: 1080,
                height_pixels: 2400,
            },
        );
        let config = Configuration::new();
        config.set_locales(AndroidLocaleList::for_language_tags("HE"));
        assert_eq!(config.layout_direction(), 1);
        let he = base.create_configuration_context(config.clone());
        let c = he.resources().configuration();
        assert_eq!(c.locales().get(0), JavaLocale::new("he"));
        assert_eq!(c.screen_width_dp(), 411);
        assert_eq!(c.layout_direction(), 1);
        assert_eq!(base.resources().configuration().diff(config), 0x4 | 0x2000);
        assert_eq!(he.resources().display_metrics().density_dpi(), 420);
        // (a Java object: a clone is the same one)
        let shared = c.clone();
        shared.set_screen_height_dp(10);
        assert_eq!(c.screen_height_dp(), 10);
        assert!(c.to_string().contains("[he] ldrtl sw411dp w411dp h10dp 420dpi nrml long port"));
    }
}
