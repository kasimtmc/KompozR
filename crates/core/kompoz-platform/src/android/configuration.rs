//! What the activity tells of the display and the system (KompozConfiguration.kt, read again at each configuration
//! change — `configChanges` keeps the activity across all of them, the density too —, and as the display's refresh
//! rate changes): the density, the text size, the refresh rate, the night mode, the touchscreen and keyboard, the
//! user's languages and time zone; the window's metrics from them. Also where an option is (Android has no
//! environment for an app: a file of its name). Pure: tested on the host.

use crate::app::Metrics;
use kompoz_runtime::kt::AndroidLocaleList;
use kompoz_ui::configuration::ConfigurationValues;

/// The configuration as KompozConfiguration's `values()` lays it out, then its languages and time zone.
#[derive(Clone, PartialEq, Debug)]
pub struct Configuration {
    /// px per dp (`DisplayMetrics.density`).
    pub density: f32,
    /// The system's text size (`Configuration.fontScale`).
    pub font_scale: f32,
    /// The display's refresh rate (`Display.getRefreshRate`), a second.
    pub refresh_rate: f32,
    /// The night mode is on (`UI_MODE_NIGHT_YES`).
    pub dark: bool,
    /// A touchscreen (`Configuration.touchscreen` is not `TOUCHSCREEN_NOTOUCH`).
    pub touchscreen: bool,
    /// A physical keyboard is there and open (`KEYBOARD_QWERTY`, not `HARDKEYBOARDHIDDEN_YES`).
    pub physical_keyboard: bool,
    /// What bold text adds to the fonts' weights (`Configuration.fontWeightAdjustment`, Android 12: 300 when on).
    pub font_weight_adjustment: i32,
    /// The display's fastest refresh rate (its modes'), a second: what a high refresh rate vote asks for.
    pub fastest_refresh_rate: f32,
    /// The user's languages, the first the most (`LocaleList`'s BCP 47 tags).
    pub languages: Vec<String>,
    /// The system's time zone (`TimeZone.getDefault().getID()`); empty: not told.
    pub time_zone: String,
    /// (stage 20) The user's clock (`Settings.System.TIME_12_24`): a 24-hour one, a 12-hour one; none: not chosen.
    pub hour_24: Option<bool>,
    /// (stage 15 closing) The activity's `resources.configuration` itself, its public fields and its locales: what
    /// LocalConfiguration gives (none: a side of KompozActivity that doesn't tell them, the host's window's then).
    pub android: Option<ConfigurationValues>,
}

impl Default for Configuration {
    fn default() -> Self {
        Configuration {
            density: 1.0,
            font_scale: 1.0,
            refresh_rate: 60.0,
            dark: false,
            touchscreen: true,
            physical_keyboard: false,
            font_weight_adjustment: 0,
            fastest_refresh_rate: 60.0,
            languages: Vec::new(),
            time_zone: String::new(),
            hour_24: None,
            android: None,
        }
    }
}

impl Configuration {
    /// KompozConfiguration's values (`[density, fontScale, refreshRate, dark, touchscreen, keyboard,
    /// fontWeightAdjustment, fastestRefreshRate]`, then the configuration's own fields, [`ANDROID_FIELDS`]'s; what is
    /// missing or out of range: the defaults'), its languages (one tag a line), its time zone and the user's clock
    /// (`hourFormat`: 1 24-hour, 0 12-hour, else not chosen).
    pub fn from_java(values: &[f32], languages: &str, time_zone: &str, hour_format: i32) -> Configuration {
        let d = Configuration::default();
        let at = |i: usize| values.get(i).copied().filter(|v| v.is_finite());
        let positive = |i: usize, default: f32| at(i).filter(|v| *v > 0.0).unwrap_or(default);
        Configuration {
            density: positive(0, d.density),
            font_scale: positive(1, d.font_scale),
            refresh_rate: positive(2, d.refresh_rate),
            dark: at(3).is_some_and(|v| v != 0.0),
            touchscreen: at(4).map_or(d.touchscreen, |v| v != 0.0),
            physical_keyboard: at(5).is_some_and(|v| v != 0.0),
            font_weight_adjustment: at(6).map_or(0, |v| v.clamp(-1000.0, 1000.0) as i32),
            fastest_refresh_rate: positive(7, d.fastest_refresh_rate).max(positive(2, d.refresh_rate)),
            languages: languages.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect(),
            time_zone: time_zone.trim().to_string(),
            hour_24: match hour_format {
                1 => Some(true),
                0 => Some(false),
                _ => None,
            },
            android: android_fields(values, languages),
        }
    }

    /// The display's beat, ns.
    pub fn frame_period_ns(&self) -> i64 {
        (1e9 / self.refresh_rate.max(1.0) as f64) as i64
    }

    /// The window's metrics at `width` by `height` px: its pixels are its points (the events' positions are in
    /// them), a dp the density's pixels (`scale`: `KOMPOZ_SCALE` instead, for a run compared with another's), the
    /// insets told to the host apart (no safe area here).
    pub fn metrics(&self, width: i32, height: i32, scale: Option<f32>, font_scale: Option<f32>) -> Metrics {
        Metrics {
            pixel_width: width.max(1),
            pixel_height: height.max(1),
            point_width: width.max(1),
            point_height: height.max(1),
            scale: scale.filter(|s| *s > 0.0).unwrap_or(self.density),
            point_to_px: 1.0,
            font_scale: font_scale.filter(|s| *s > 0.0).unwrap_or(self.font_scale),
            refresh_rate: self.refresh_rate,
            safe_area: None,
            dark_theme: self.dark,
            language: self.languages.first().map(|tag| language_of(tag)).unwrap_or_default(),
            title_bar: None,
            shadow_margin: [0; 4],
        }
    }
}

/// Where the configuration's own fields start in KompozConfiguration's values, and how many there are:
/// `screenWidthDp, screenHeightDp, smallestScreenWidthDp, densityDpi, orientation, uiMode, keyboard, keyboardHidden,
/// hardKeyboardHidden, navigation, navigationHidden, touchscreen, screenLayout, colorMode, mcc, mnc,
/// fontWeightAdjustment` (NaN for its undefined, `Integer.MAX_VALUE`, which a float can't hold), `fontScale` at 1.
pub const ANDROID_FIELDS: (usize, usize) = (8, 17);

/// The configuration's own fields, its locales `languages`' tags; none when they aren't all there.
fn android_fields(values: &[f32], languages: &str) -> Option<ConfigurationValues> {
    let (start, count) = ANDROID_FIELDS;
    let fields = values.get(start..start + count)?;
    let int = |i: usize| fields[i] as i32;
    let tags: Vec<&str> = languages.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    Some(ConfigurationValues {
        font_scale: values.get(1).copied().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0),
        mcc: int(14),
        mnc: int(15),
        locales: AndroidLocaleList::for_language_tags(&tags.join(",")),
        screen_layout: int(12),
        color_mode: int(13),
        touchscreen: int(11),
        keyboard: int(6),
        keyboard_hidden: int(7),
        hard_keyboard_hidden: int(8),
        navigation: int(9),
        navigation_hidden: int(10),
        orientation: int(4),
        ui_mode: int(5),
        screen_width_dp: int(0),
        screen_height_dp: int(1),
        smallest_screen_width_dp: int(2),
        density_dpi: int(3),
        font_weight_adjustment: if fields[16].is_finite() {
            int(16)
        } else {
            kompoz_ui::configuration::Configuration::FONT_WEIGHT_ADJUSTMENT_UNDEFINED
        },
    })
}

/// A BCP 47 tag's language ("tr-TR": "tr"; "und": none).
fn language_of(tag: &str) -> String {
    let language: String = tag.chars().take_while(|c| !matches!(c, '-' | '_')).collect();
    if language == "und" { String::new() } else { language }
}

/// The file an option is read from in the app's files: its name in lower case, '-' for '_'
/// (`KOMPOZ_SCRIPT`: `kompoz-script`), written with `adb shell run-as <app> …`, or into the app's external files
/// where run-as is refused.
pub fn option_file(name: &str) -> String {
    name.chars().map(|c| if c == '_' { '-' } else { c.to_ascii_lowercase() }).collect()
}

/// An option file's text as the option's value (an `echo`'s line end dropped).
pub fn option_value(text: &str) -> String {
    text.trim_end_matches(['\n', '\r']).to_string()
}

/// An option's value turns what it names off ("0", "false", "off", "no"): `KOMPOZ_SYSTEM_INSETS=0`,
/// `KOMPOZ_SYSTEM_PALETTE=0` and `KOMPOZ_SYSTEM_DEVICES=0` for a run compared with the headless platform's (which has neither: `cargo xtask
/// android ci-emulator`'s shots), as `KOMPOZ_SCALE` gives it the same density.
pub fn turned_off(value: Option<&str>) -> bool {
    matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "false" | "off" | "no"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_activitys_values_are_read() {
        let c = Configuration::from_java(
            &[2.625, 1.15, 120.0, 1.0, 1.0, 0.0, 300.0, 120.0],
            "tr-TR\nen-US\n",
            " Europe/Istanbul ",
            1,
        );
        assert_eq!(c.density, 2.625);
        assert_eq!((c.font_weight_adjustment, c.fastest_refresh_rate), (300, 120.0));
        assert_eq!(c.font_scale, 1.15);
        assert!(c.dark && c.touchscreen && !c.physical_keyboard);
        assert_eq!(c.languages, vec!["tr-TR".to_string(), "en-US".to_string()]);
        assert_eq!(c.time_zone, "Europe/Istanbul");
        assert_eq!(c.hour_24, Some(true));
        assert_eq!(c.frame_period_ns(), 8_333_333);
        let m = c.metrics(1080, 2400, None, None);
        assert_eq!((m.pixel_width, m.point_height, m.scale, m.point_to_px), (1080, 2400, 2.625, 1.0));
        assert_eq!(m.language, "tr");
        assert!(m.safe_area.is_none() && m.title_bar.is_none());
        assert_eq!(c.android, None);
        // (the configuration's own fields after the app's)
        let mut values = vec![2.625, 1.15, 120.0, 1.0, 1.0, 0.0, 300.0, 120.0];
        values.extend([411.0, 914.0, 411.0, 420.0, 1.0, 0x21 as f32, 1.0, 1.0, 2.0, 1.0, 2.0, 3.0, 0x122 as f32]);
        values.extend([5.0, 286.0, 1.0, f32::NAN]);
        let android = Configuration::from_java(&values, "he\nen-US", "", 0).android.expect("its fields");
        assert_eq!((android.screen_width_dp, android.screen_height_dp, android.density_dpi), (411, 914, 420));
        assert_eq!((android.ui_mode, android.screen_layout, android.mcc, android.mnc), (0x21, 0x122, 286, 1));
        assert_eq!(android.locales.to_language_tags(), "he,en-US");
        assert_eq!(android.font_scale, 1.15);
        assert_eq!(android.font_weight_adjustment, i32::MAX);
        let m = c.metrics(1080, 2400, Some(1.0), Some(2.0));
        assert_eq!((m.scale, m.font_scale), (1.0, 2.0));
    }

    #[test]
    fn what_is_missing_is_the_defaults() {
        let c = Configuration::from_java(&[0.0, f32::NAN], "", "", -1);
        assert_eq!(c.hour_24, None);
        assert_eq!(c, Configuration::default());
        assert_eq!(Configuration::from_java(&[], "und", "", 7).metrics(0, 0, None, None).language, "");
    }

    #[test]
    fn options_are_files() {
        assert_eq!(option_file("KOMPOZ_SCRIPT"), "kompoz-script");
        assert_eq!(option_file("KOMPOZ_GPU_VALIDATION"), "kompoz-gpu-validation");
        assert_eq!(option_value("1\n"), "1");
        assert_eq!(option_value("wait 10; quit\r\n"), "wait 10; quit");
        assert!(turned_off(Some("0")) && turned_off(Some("Off\n")) && turned_off(Some(" false")));
        assert!(!turned_off(None) && !turned_off(Some("1")) && !turned_off(Some("")));
    }
}
