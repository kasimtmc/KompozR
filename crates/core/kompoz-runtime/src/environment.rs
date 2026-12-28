//! What the crates ask of the process's environment and the system, on every target: environment variables
//! ([`var`]: the options `KOMPOZ_*`, `TZ`, `LANG` …), the languages the user prefers ([`system_languages`]) and
//! the system's time zone and zone database ([`set_system_time_zone`], [`set_time_zone_database`]; the zones
//! themselves are [`kt::TimeZone`](crate::kt::TimeZone)'s and [`kt::ZoneId`](crate::kt::ZoneId)'s).
//!
//! Natively the variables are the process's. On the web (wasm32-unknown-unknown, which has no environment) they
//! are what the web platform hands over when it starts (`set_vars`: the page's query string,
//! `?KOMPOZ_GPU=…`); until it does there are none.
//!
//! What a platform knows better than the environment it says here: the languages (Android's `Locale` list, the
//! browser's own language and its `navigator.languages`, macOS's preferred languages) and the time zone (Java's `TimeZone.getDefault`, the
//! browser's `Intl` zone), with the zones' data where the system has no TZif files (the web's embedded database).
//! Without a platform's word: Windows' own calls (`GetUserDefaultLocaleName`, `GetDynamicTimeZoneInformation`),
//! Android's system properties and its tzdata bundle, the Unix files elsewhere.
//!
//! (stage 20) The user's 12/24-hour clock likewise ([`system_24_hour_format`], [`set_system_24_hour_format`]:
//! Android's `TIME_12_24`, macOS's, GNOME's `clock-format`; Windows' time format asked). The languages, the zone and
//! the clock are one observable state for what writes dates and times ([`observe_system_formats`]): a composition
//! that read any of them is composed again as one changes ([`system_formats_changed`]).

use std::borrow::Cow;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{OnceLock, RwLock};

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
static VARS: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());

/// The environment variable `name`, if it is set (to Unicode).
pub fn var(name: &str) -> Option<String> {
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        VARS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(n, _)| n == name).map(|(_, v)| v.clone())
    }
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    {
        std::env::var(name).ok()
    }
}

/// The environment variable `name` as the system has it (a path that needn't be Unicode), if it is set.
pub fn var_os(name: &str) -> Option<OsString> {
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        var(name).map(OsString::from)
    }
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    {
        std::env::var_os(name)
    }
}

/// Whether the environment variable `name` is set to `1` (a flag: `KOMPOZ_GPU_VALIDATION=1`).
pub fn flag(name: &str) -> bool {
    var_os(name).is_some_and(|v| v == "1")
}

/// The web's environment from now on: the web platform's, from the page's query string (`?KOMPOZ_GPU_VALIDATION=1
/// &LANG=tr_TR`), set when it starts; a name given twice is the last one's.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub fn set_vars(vars: impl IntoIterator<Item = (String, String)>) {
    let mut all: Vec<(String, String)> = Vec::new();
    for (name, value) in vars {
        all.retain(|(n, _)| *n != name);
        all.push((name, value));
    }
    *VARS.write().unwrap_or_else(|e| e.into_inner()) = all;
}

// ---- Temporary files ----------------------------------------------------------------------------------------

static TEMP_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// The directory for temporary files (a resource written out for its URI): the platform's where it knows better
/// (Android's app's cache directory: std's `/data/local/tmp` there is the shell's, not an app's to write), else the
/// system's (`std::env::temp_dir`). The web has none: an empty path, where nothing can be written.
pub fn temp_dir() -> PathBuf {
    if let Some(dir) = TEMP_DIR.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return dir;
    }
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        PathBuf::new()
    }
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    {
        std::env::temp_dir()
    }
}

/// The platform's directory for temporary files from now on (none: the system's again).
pub fn set_temp_dir(dir: Option<PathBuf>) {
    *TEMP_DIR.write().unwrap_or_else(|e| e.into_inner()) = dir;
}

// ---- Languages ------------------------------------------------------------------------------------------------

static LANGUAGES: RwLock<Option<Vec<String>>> = RwLock::new(None);

/// The languages the user prefers, as the system says them (BCP 47 tags: `tr-TR`, `en`), the first the most: the
/// platform's (set with [`set_system_languages`]), else the system's own where it can be asked without one
/// (Windows' `GetUserDefaultLocaleName`); none if neither says. The environment's POSIX variables (`LANG` …) are
/// read by those who ask before this, each its own way (they are the user's word over the system's, as on Linux).
pub fn system_languages() -> Vec<String> {
    if let Some(set) = LANGUAGES.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return set.clone();
    }
    own::languages()
}

/// The languages the user prefers, as the platform knows them (Android's `LocaleList`, the browser's own language
/// then its `navigator.languages`, macOS's `preferredLanguages`), from now on (when it starts and when the user changes
/// them); none to ask the system again. Java's default locale is the system's again ([`JavaLocale::get_default`]
/// (crate::kt::JavaLocale::get_default), unless one was set), and those reading it hear of the change
/// ([`observe_system_formats`]).
pub fn set_system_languages(languages: Option<Vec<String>>) {
    *LANGUAGES.write().unwrap_or_else(|e| e.into_inner()) = languages.map(given_languages);
    crate::kt::forget_system_locale();
    system_formats_changed();
}

/// The tags a platform gave, the empty ones left out.
fn given_languages(tags: Vec<String>) -> Vec<String> {
    tags.into_iter().filter(|t| !t.is_empty()).collect()
}

// ---- Time zones -----------------------------------------------------------------------------------------------

/// A zone database: the TZif bytes (RFC 8536) of a zone by its IANA ID (`Europe/Istanbul`), none for one it hasn't.
pub type TimeZoneDatabase = Box<dyn Fn(&str) -> Option<Cow<'static, [u8]>> + Send + Sync>;

static ZONE_ID: RwLock<Option<String>> = RwLock::new(None);
static ZONE_DATABASE: RwLock<Option<TimeZoneDatabase>> = RwLock::new(None);

/// The system's time zone by its IANA ID, as the platform knows it (Java's `TimeZone.getDefault().getID()` on
/// Android, `Intl.DateTimeFormat().resolvedOptions().timeZone` on the web), from now on; none to find it as the
/// system has it again. `TZ` in the environment is still the user's word over it (as the JDK reads it).
pub fn set_system_time_zone(id: Option<String>) {
    *ZONE_ID.write().unwrap_or_else(|e| e.into_inner()) = id.filter(|id| !id.is_empty());
    crate::kt::forget_system_time_zone();
    system_formats_changed();
}

/// The zone database zones are looked up in first from now on (the web's, embedded: it has no zoneinfo files);
/// none for the system's own alone.
pub fn set_time_zone_database(database: Option<TimeZoneDatabase>) {
    *ZONE_DATABASE.write().unwrap_or_else(|e| e.into_inner()) = database;
    crate::kt::forget_system_time_zone();
    system_formats_changed();
}

// ---- The clock: 12 or 24 hours ------------------------------------------------------------------------------------

/// What the platform said of the user's clock: 0 not said, 1 12-hour, 2 24-hour (and, in the crate's tests, 3: the
/// system has no such choice, its own word not asked).
static HOUR_FORMAT: AtomicU8 = AtomicU8::new(0);

/// Held by the crate's tests that set the clock and by those that write times by it.
#[cfg(test)]
pub(crate) static HOUR_FORMAT_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// For a test of the locales' own clocks (holding [`HOUR_FORMAT_TESTS`]): until the guard is dropped, the system has
/// no 12/24-hour choice — Windows' own word (its user's time format) isn't asked —, as on a system without one.
#[cfg(test)]
pub(crate) fn locales_own_clocks() -> impl Drop {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            set_system_24_hour_format(None);
        }
    }
    HOUR_FORMAT.store(3, Ordering::Relaxed);
    system_formats_changed();
    Restore
}

/// Whether the user chose a 24-hour clock (`Some(true)`) or a 12-hour one (`Some(false)`) for the whole system;
/// none: the system has no such choice, or it follows the language (the locale's own clock then). The platform's
/// word ([`set_system_24_hour_format`]: Android's `Settings.System.TIME_12_24`, macOS's, GNOME's `clock-format`),
/// else the system's own where it is asked without one (Windows' time format, `LOCALE_STIMEFORMAT`). Read in a
/// composition, it is heard to change ([`observe_system_formats`]).
pub fn system_24_hour_format() -> Option<bool> {
    observe_system_formats();
    match HOUR_FORMAT.load(Ordering::Relaxed) {
        1 => Some(false),
        2 => Some(true),
        #[cfg(test)]
        3 => None,
        _ => own::hour_24(),
    }
}

/// Whether a time pattern's hours are a 24-hour clock's: `H` or `k` outside quotes (ICU's, Java's and Windows'
/// letters: `HH:mm`, `H 'h' mm`; not `h:mm a`, `K:mm`, `h 'H' mm`).
pub fn is_24_hour_pattern(pattern: &str) -> bool {
    let mut quoted = false;
    pattern.chars().any(|c| {
        if c == '\'' {
            quoted = !quoted;
        }
        !quoted && matches!(c, 'H' | 'k')
    })
}

/// The user's clock as the platform knows it, from now on (when it starts and when the user changes it); none: it
/// says nothing (the language's clock, or the system's own word where it has one: Windows asked again). Readers
/// hear of it when it changes (always with none: the system's own word may have).
pub fn set_system_24_hour_format(hour_24: Option<bool>) {
    let said = match hour_24 {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    if HOUR_FORMAT.swap(said, Ordering::Relaxed) != said || said == 0 {
        system_formats_changed();
    }
}

// ---- Changes ------------------------------------------------------------------------------------------------------

/// How many times the system's languages, time zone or clock changed (a snapshot state: its readers are told).
fn formats_state() -> &'static crate::MutableState<u64> {
    static STATE: OnceLock<crate::MutableState<u64>> = OnceLock::new();
    STATE.get_or_init(|| crate::MutableState::new(0u64, crate::structural_equality_policy()))
}

/// Reads what changes as the system's languages, time zone or 12/24-hour clock do: a composition (or a snapshot
/// observer) reading it is told when one changes, and reads them again. The getters of those read it themselves
/// ([`system_24_hour_format`], [`JavaLocale::get_default`](crate::kt::JavaLocale::get_default),
/// [`TimeZone::get_default`](crate::kt::TimeZone::get_default)): what formats dates with them in a composition
/// formats them again.
pub fn observe_system_formats() {
    formats_state().get();
}

/// The system's languages, time zone or clock changed: those reading them are told (a write to a snapshot state,
/// global: the UI thread recomposes its readers at its next frame).
pub fn system_formats_changed() {
    let state = formats_state();
    state.set(state.peek().wrapping_add(1));
}

/// What [`set_system_time_zone`] said.
pub(crate) fn platform_time_zone() -> Option<String> {
    ZONE_ID.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A zone's TZif bytes from what [`set_time_zone_database`] gave, if it has the zone.
pub(crate) fn platform_zone_data(id: &str) -> Option<Cow<'static, [u8]>> {
    ZONE_DATABASE.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|database| database(id))
}

/// The system's own word, where it is asked without a platform.
#[cfg(windows)]
mod own {
    #![allow(unsafe_code)]

    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;

    /// `LOCALE_NAME_MAX_LENGTH`, with its terminating 0.
    const LOCALE_NAME_MAX_LENGTH: usize = 85;

    /// The user's default locale (`GetUserDefaultLocaleName`: `tr-TR`).
    pub(super) fn languages() -> Vec<String> {
        let mut name = [0u16; LOCALE_NAME_MAX_LENGTH];
        // SAFETY: `name` is LOCALE_NAME_MAX_LENGTH writable UTF-16 units, the length passed; the call writes at most
        // that many (its terminating 0 counted) and returns how many, 0 on failure.
        let n = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
        if n <= 1 {
            return Vec::new();
        }
        let tag = String::from_utf16_lossy(&name[..n as usize - 1]);
        // (`x-IV-mathan`, the invariant locale's, names no language)
        if tag.is_empty() || tag.starts_with("x-") { Vec::new() } else { vec![tag] }
    }

    /// Whether the user's time format (Settings > Time & language > Region, `LOCALE_STIMEFORMAT` of the user's
    /// locale: `HH:mm:ss`, `h:mm:ss tt`) has a 24-hour clock (`H`); none if Windows doesn't say.
    pub(super) fn hour_24() -> Option<bool> {
        use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_STIMEFORMAT};
        let mut format = [0u16; 80];
        // SAFETY: a null locale name is the user's default locale (LOCALE_NAME_USER_DEFAULT); `format` is that many
        // writable UTF-16 units, its length passed; the call returns how many it wrote, its 0 counted, 0 on failure.
        let n = unsafe { GetLocaleInfoEx(std::ptr::null(), LOCALE_STIMEFORMAT, format.as_mut_ptr(), 80) };
        if n <= 1 {
            return None;
        }
        Some(super::is_24_hour_pattern(&String::from_utf16_lossy(&format[..n as usize - 1])))
    }
}

#[cfg(not(windows))]
mod own {
    /// None here: Linux says it in the environment; Android, the web and macOS through their platforms.
    pub(super) fn languages() -> Vec<String> {
        Vec::new()
    }

    /// None here: Android, macOS and GNOME say it through their platforms.
    pub(super) fn hour_24() -> Option<bool> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_platform_says_where_temporary_files_go() {
        // (nothing else in this crate's tests reads it)
        assert_eq!(temp_dir(), std::env::temp_dir());
        set_temp_dir(Some(PathBuf::from("/data/user/0/app/cache")));
        assert_eq!(temp_dir(), PathBuf::from("/data/user/0/app/cache"));
        set_temp_dir(None);
        assert_eq!(temp_dir(), std::env::temp_dir());
    }

    #[test]
    fn the_platform_says_the_languages() {
        // (not set here: the process's other tests read them, and Java's default locale is kept once read)
        assert_eq!(given_languages(vec!["tr-TR".into(), String::new(), "en".into()]), ["tr-TR", "en"]);
        if cfg!(not(windows)) {
            assert!(system_languages().is_empty());
        }
    }

    #[test]
    #[cfg(windows)]
    fn windows_says_the_users_locale() {
        let tags = own::languages();
        assert_eq!(tags.len(), 1);
        assert!(tags[0].parse::<icu_locale_core::Locale>().is_ok(), "{tags:?}");
    }

    #[test]
    fn patterns_say_their_clocks() {
        assert!(is_24_hour_pattern("HH:mm:ss"));
        assert!(is_24_hour_pattern("H 'h' mm"));
        assert!(is_24_hour_pattern("kk:mm"));
        assert!(!is_24_hour_pattern("h:mm:ss tt"));
        assert!(!is_24_hour_pattern("h 'H' mm"));
        assert!(!is_24_hour_pattern("K:mm a"));
    }

    #[test]
    #[cfg(windows)]
    fn windows_says_the_users_clock() {
        assert!(own::hour_24().is_some());
    }

    #[test]
    fn the_platform_says_the_clock_and_readers_hear_of_changes() {
        // (the only test setting it: the tests writing times hold the lock meanwhile)
        let _clock = HOUR_FORMAT_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let changes = || formats_state().peek();
        let before = changes();
        set_system_24_hour_format(Some(true));
        assert_eq!(system_24_hour_format(), Some(true));
        set_system_24_hour_format(Some(false));
        assert_eq!(system_24_hour_format(), Some(false));
        set_system_24_hour_format(None);
        assert_eq!(system_24_hour_format(), own::hour_24());
        assert!(changes().wrapping_sub(before) >= 3);
    }

    #[test]
    fn variables_are_the_processes() {
        assert_eq!(var("KOMPOZ_SURELY_NOT_SET_ANYWHERE"), None);
        assert!(!flag("KOMPOZ_SURELY_NOT_SET_ANYWHERE"));
        assert_eq!(var("PATH"), std::env::var("PATH").ok());
    }
}
