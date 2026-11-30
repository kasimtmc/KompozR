//! (stage 15 closing) The `android.os` classes Compose's samples write with: [`Build`] (`Build.VERSION.SDK_INT`, the
//! device's names), [`AndroidLocaleList`] (`android.os.LocaleList`: the user's languages as `java.util.Locale`s, what
//! an `android.content.res.Configuration` holds), [`Parcel`] and [`Parcelable`] (what a value saved in an Android
//! `Bundle` writes itself into: KompozR's saved state, [`save_parcelable`]).
//!
//! On Android they are the system's: `Build`'s values its system properties, as `android.os.Build` reads them
//! (`ro.build.version.sdk`, `ro.product.model`, …). Elsewhere there is no Android: `Build.VERSION.SDK_INT` is the API
//! level KompozR's Android side is compiled against ([`BuildVersion::SDK_INT`]: what KompozR's API matches, so a
//! sample's `if (Build.VERSION.SDK_INT >= O)` takes its newer branch), `RELEASE` that level's version, and the
//! device's names Android's `Build.UNKNOWN` (`"unknown"`), as Android reports a property the device doesn't set.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::OnceLock;

use super::java_util::JavaLocale;
use crate::{Saveable, SavedValue};

// ==== Build ==========================================================================================================

/// The device and its system (Android's `android.os.Build`): its names, [`BuildVersion`] (`Build.VERSION`) and
/// [`BuildVersionCodes`] (`Build.VERSION_CODES`).
///
/// Kotlin: `android.os.Build`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Build;

/// Android's `Build.UNKNOWN`: what a name the device doesn't tell is.
const UNKNOWN: &str = "unknown";

#[allow(non_snake_case)]
impl Build {
    /// What a name the system doesn't tell is (Android's `Build.UNKNOWN`).
    pub const UNKNOWN: &'static str = UNKNOWN;

    /// The device's maker (`ro.product.manufacturer`; `"unknown"` off Android).
    pub fn MANUFACTURER() -> String {
        property("ro.product.manufacturer")
    }

    /// The brand the device is sold under (`ro.product.brand`).
    pub fn BRAND() -> String {
        property("ro.product.brand")
    }

    /// The device's name for its user (`ro.product.model`).
    pub fn MODEL() -> String {
        property("ro.product.model")
    }

    /// The industrial design's name (`ro.product.device`).
    pub fn DEVICE() -> String {
        property("ro.product.device")
    }

    /// The product's name (`ro.product.name`).
    pub fn PRODUCT() -> String {
        property("ro.product.name")
    }

    /// The hardware's name, the kernel's (`ro.hardware`).
    pub fn HARDWARE() -> String {
        property("ro.hardware")
    }

    /// What identifies the build (`ro.build.fingerprint`).
    pub fn FINGERPRINT() -> String {
        property("ro.build.fingerprint")
    }
}

/// The system's version (Android's `Build.VERSION`).
///
/// Kotlin: `Build.VERSION`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildVersion;

/// The API level KompozR's Android side is compiled against (its Gradle project's `compileSdk`): `SDK_INT` off
/// Android.
const COMPILE_SDK: i32 = BuildVersionCodes::BAKLAVA;

#[allow(non_snake_case)]
impl BuildVersion {
    /// The system's API level (`ro.build.version.sdk`, Android's `Build.VERSION.SDK_INT`); off Android the level
    /// KompozR's Android side is compiled against, 36 (`BAKLAVA`): what KompozR's API matches.
    pub fn SDK_INT() -> i32 {
        static SDK: OnceLock<i32> = OnceLock::new();
        *SDK.get_or_init(|| system_property("ro.build.version.sdk").and_then(|v| v.parse().ok()).unwrap_or(COMPILE_SDK))
    }

    /// The system's version for its user (`ro.build.version.release`: `"16"`); off Android the version of
    /// [`SDK_INT`](Self::SDK_INT)'s level.
    pub fn RELEASE() -> String {
        system_property("ro.build.version.release").unwrap_or_else(|| "16".to_string())
    }

    /// The development codename, `"REL"` for a release (`ro.build.version.codename`).
    pub fn CODENAME() -> String {
        system_property("ro.build.version.codename").unwrap_or_else(|| "REL".to_string())
    }

    /// The build's own number (`ro.build.version.incremental`).
    pub fn INCREMENTAL() -> String {
        property("ro.build.version.incremental")
    }

    /// The security patch level, `YYYY-MM-DD` (`ro.build.version.security_patch`; empty off Android, as Android's
    /// when it isn't set).
    pub fn SECURITY_PATCH() -> String {
        system_property("ro.build.version.security_patch").unwrap_or_default()
    }

    /// A preview's API level above [`SDK_INT`](Self::SDK_INT), 0 for a release (`ro.build.version.preview_sdk`).
    pub fn PREVIEW_SDK_INT() -> i32 {
        system_property("ro.build.version.preview_sdk").and_then(|v| v.parse().ok()).unwrap_or(0)
    }
}

/// The API levels (Android's `Build.VERSION_CODES`), what `Build.VERSION.SDK_INT` is compared with.
///
/// Kotlin: `Build.VERSION_CODES`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildVersionCodes;

impl BuildVersionCodes {
    pub const BASE: i32 = 1;
    pub const BASE_1_1: i32 = 2;
    pub const CUPCAKE: i32 = 3;
    pub const DONUT: i32 = 4;
    pub const ECLAIR: i32 = 5;
    pub const ECLAIR_0_1: i32 = 6;
    pub const ECLAIR_MR1: i32 = 7;
    pub const FROYO: i32 = 8;
    pub const GINGERBREAD: i32 = 9;
    pub const GINGERBREAD_MR1: i32 = 10;
    pub const HONEYCOMB: i32 = 11;
    pub const HONEYCOMB_MR1: i32 = 12;
    pub const HONEYCOMB_MR2: i32 = 13;
    pub const ICE_CREAM_SANDWICH: i32 = 14;
    pub const ICE_CREAM_SANDWICH_MR1: i32 = 15;
    pub const JELLY_BEAN: i32 = 16;
    pub const JELLY_BEAN_MR1: i32 = 17;
    pub const JELLY_BEAN_MR2: i32 = 18;
    pub const KITKAT: i32 = 19;
    pub const KITKAT_WATCH: i32 = 20;
    pub const LOLLIPOP: i32 = 21;
    pub const LOLLIPOP_MR1: i32 = 22;
    pub const M: i32 = 23;
    pub const N: i32 = 24;
    pub const N_MR1: i32 = 25;
    pub const O: i32 = 26;
    pub const O_MR1: i32 = 27;
    pub const P: i32 = 28;
    pub const Q: i32 = 29;
    pub const R: i32 = 30;
    pub const S: i32 = 31;
    pub const S_V2: i32 = 32;
    pub const TIRAMISU: i32 = 33;
    pub const UPSIDE_DOWN_CAKE: i32 = 34;
    pub const VANILLA_ICE_CREAM: i32 = 35;
    pub const BAKLAVA: i32 = 36;
    /// A build of the next release, not out yet (Android's `CUR_DEVELOPMENT`).
    pub const CUR_DEVELOPMENT: i32 = 10000;
}

/// A system property's value, `"unknown"` when it isn't there (`Build.getString`).
fn property(name: &str) -> String {
    system_property(name).unwrap_or_else(|| UNKNOWN.to_string())
}

/// A system property's value (`__system_property_get`, what `android.os.SystemProperties` reads); none when it
/// is empty or not set.
#[cfg(target_os = "android")]
fn system_property(name: &str) -> Option<String> {
    #![allow(unsafe_code)]
    let name = std::ffi::CString::new(name).ok()?;
    let mut value = [0u8; 92]; // (PROP_VALUE_MAX)
    // SAFETY: `name` is NUL-terminated; `value` is PROP_VALUE_MAX bytes, at most what the call writes (its NUL
    // counted); it returns the value's length.
    let n = unsafe { libc::__system_property_get(name.as_ptr(), value.as_mut_ptr().cast()) };
    let n = usize::try_from(n).ok().filter(|n| *n > 0)?.min(value.len());
    Some(String::from_utf8_lossy(&value[..n]).into_owned())
}

#[cfg(not(target_os = "android"))]
fn system_property(_name: &str) -> Option<String> {
    None
}

// ==== LocaleList =====================================================================================================

/// The user's languages, the first the most preferred (Android's `android.os.LocaleList`): an immutable list of
/// `java.util.Locale`s, what an `android.content.res.Configuration` holds. Kotlin's `LocaleList` in a file importing
/// `android.os.LocaleList` (Compose's text `LocaleList` otherwise, as in Kotlin).
///
/// Kotlin: `android.os.LocaleList`
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct AndroidLocaleList {
    locales: Arc<[JavaLocale]>,
}

impl AndroidLocaleList {
    /// A list of `locales` (Android's `LocaleList(vararg locales)`): a locale given twice panics, as Android's
    /// `IllegalArgumentException`.
    ///
    /// Kotlin: `AndroidLocaleList(vararg list: Locale)`
    pub fn new(list: impl IntoIterator<Item = JavaLocale>) -> AndroidLocaleList {
        let locales: Vec<JavaLocale> = list.into_iter().collect();
        for (i, l) in locales.iter().enumerate() {
            if locales[..i].contains(l) {
                super::panic_kt("IllegalArgumentException", &format!("list[{i}] is a repetition"));
            }
        }
        AndroidLocaleList { locales: locales.into() }
    }

    /// The list of comma-separated BCP 47 tags (Android's `LocaleList.forLanguageTags`: `"he,en-US"`); an empty
    /// string the empty list.
    ///
    /// Kotlin: `AndroidLocaleList.forLanguageTags(list: String)`
    pub fn for_language_tags(list: &str) -> AndroidLocaleList {
        if list.is_empty() {
            return AndroidLocaleList::get_empty_locale_list();
        }
        AndroidLocaleList::new(list.split(',').map(JavaLocale::for_language_tag))
    }

    /// The empty list (Android's `LocaleList.getEmptyLocaleList()`).
    ///
    /// Kotlin: `AndroidLocaleList.getEmptyLocaleList()`
    pub fn get_empty_locale_list() -> AndroidLocaleList {
        AndroidLocaleList::default()
    }

    /// The user's languages (Android's `LocaleList.getDefault()`: the system's, [`system_languages`]; else the
    /// default `java.util.Locale` alone).
    ///
    /// [`system_languages`]: crate::environment::system_languages
    ///
    /// Kotlin: `AndroidLocaleList.getDefault()`
    pub fn get_default() -> AndroidLocaleList {
        let tags = crate::environment::system_languages();
        if tags.is_empty() {
            return AndroidLocaleList::new([JavaLocale::get_default()]);
        }
        let mut locales: Vec<JavaLocale> = Vec::new();
        for l in tags.iter().map(|t| JavaLocale::for_language_tag(t)) {
            if !locales.contains(&l) {
                locales.push(l);
            }
        }
        AndroidLocaleList { locales: locales.into() }
    }

    /// The user's languages with the default `java.util.Locale` first (Android's
    /// `LocaleList.getAdjustedDefault()`).
    ///
    /// Kotlin: `AndroidLocaleList.getAdjustedDefault()`
    pub fn get_adjusted_default() -> AndroidLocaleList {
        let first = JavaLocale::get_default();
        let rest = AndroidLocaleList::get_default();
        let mut locales = vec![first.clone()];
        locales.extend(rest.locales.iter().filter(|l| **l != first).cloned());
        AndroidLocaleList { locales: locales.into() }
    }

    /// The locale at `index` (Android's `get`). Out of the list Android's is `null`, a platform type Kotlin uses as
    /// a `Locale`: a `NullPointerException` where it is used, here at once.
    #[track_caller]
    pub fn get(&self, index: i32) -> JavaLocale {
        match self.get_or_null(index) {
            Some(l) => l,
            None => super::panic_kt("NullPointerException", &format!("no locale at {index} of {self}")),
        }
    }

    /// The locale at `index`, none out of the list (Android's `get` read as nullable: `list.get(i) ?: …`).
    pub fn get_or_null(&self, index: i32) -> Option<JavaLocale> {
        usize::try_from(index).ok().and_then(|i| self.locales.get(i)).cloned()
    }

    /// How many locales (Android's `size()`).
    pub fn size(&self) -> i32 {
        self.locales.len() as i32
    }

    /// No locale (Android's `isEmpty()`).
    pub fn is_empty(&self) -> bool {
        self.locales.is_empty()
    }

    /// Where `locale` is, -1 when it isn't (Android's `indexOf`).
    pub fn index_of(&self, locale: JavaLocale) -> i32 {
        self.locales.iter().position(|l| *l == locale).map_or(-1, |i| i as i32)
    }

    /// The tags, comma-separated (Android's `toLanguageTags()`: `"he,en-US"`).
    pub fn to_language_tags(&self) -> String {
        self.locales.iter().map(JavaLocale::to_language_tag).collect::<Vec<_>>().join(",")
    }

    /// The locales, in their order.
    pub fn locales(&self) -> &[JavaLocale] {
        &self.locales
    }
}

/// Android's `toString`: `[he, en_US]`.
impl fmt::Display for AndroidLocaleList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[")?;
        for (i, l) in self.locales.iter().enumerate() {
            if i > 0 {
                f.write_str(",")?;
            }
            write!(f, "{l}")?;
        }
        f.write_str("]")
    }
}

impl fmt::Debug for AndroidLocaleList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

// ==== Parcel =========================================================================================================

/// What a [`Parcelable`] writes itself into and is read back from (Android's `android.os.Parcel`): values written
/// one after another, read back in the same order from a position. KompozR's parcel holds them as saved values (a
/// parcel saved is the list of them: [`save_parcelable`]); as Android's, a read past the end gives 0, `false` or
/// `null`. Clones are the same parcel (Kotlin's reference).
///
/// Kotlin: `android.os.Parcel`
#[derive(Clone, Default)]
pub struct Parcel(Rc<RefCell<ParcelData>>);

#[derive(Default)]
struct ParcelData {
    values: Vec<SavedValue>,
    position: usize,
}

impl Parcel {
    /// An empty parcel (Android's `Parcel.obtain()`).
    ///
    /// Kotlin: `Parcel.obtain()`
    pub fn obtain() -> Parcel {
        Parcel::default()
    }

    /// A parcel of the values a saved one holds, read from its start.
    pub fn of_saved_value(saved: &SavedValue) -> Option<Parcel> {
        let SavedValue::List(values) = saved else { return None };
        Some(Parcel(Rc::new(RefCell::new(ParcelData { values: values.to_vec(), position: 0 }))))
    }

    /// What it holds, as a saved value: the list of its values.
    pub fn to_saved_value(&self) -> SavedValue {
        SavedValue::list(self.0.borrow().values.iter().cloned())
    }

    /// Done with it (Android's `recycle()`): its values dropped.
    pub fn recycle(&self) {
        let mut d = self.0.borrow_mut();
        d.values.clear();
        d.position = 0;
    }

    /// How many values it holds (Android's `dataSize()`, which counts bytes).
    pub fn data_size(&self) -> i32 {
        self.0.borrow().values.len() as i32
    }

    /// Where the next read or write is (Android's `dataPosition()`).
    pub fn data_position(&self) -> i32 {
        self.0.borrow().position as i32
    }

    /// Moves where the next read or write is (Android's `setDataPosition`: `0` reads back what was written).
    pub fn set_data_position(&self, pos: i32) {
        let mut d = self.0.borrow_mut();
        d.position = usize::try_from(pos).unwrap_or(0).min(d.values.len());
    }

    /// Writes a saved value at the position (over what is there, as Android's writes are), moving past it.
    pub fn write_value(&self, value: SavedValue) {
        let mut d = self.0.borrow_mut();
        let at = d.position;
        if at < d.values.len() {
            d.values[at] = value;
        } else {
            d.values.push(value);
        }
        d.position = at + 1;
    }

    /// Reads the saved value at the position, moving past it; `Null` past the end.
    pub fn read_value(&self) -> SavedValue {
        let mut d = self.0.borrow_mut();
        let v = d.values.get(d.position).cloned().unwrap_or_default();
        if d.position < d.values.len() {
            d.position += 1;
        }
        v
    }

    pub fn write_int(&self, value: i32) {
        self.write_value(SavedValue::Int(value as i64));
    }

    pub fn read_int(&self) -> i32 {
        self.read_value().as_int().map_or(0, |v| v as i32)
    }

    pub fn write_long(&self, value: i64) {
        self.write_value(SavedValue::Int(value));
    }

    pub fn read_long(&self) -> i64 {
        self.read_value().as_int().unwrap_or(0)
    }

    pub fn write_float(&self, value: f32) {
        self.write_value(SavedValue::Double(value as f64));
    }

    pub fn read_float(&self) -> f32 {
        self.read_value().as_f64().map_or(0.0, |v| v as f32)
    }

    pub fn write_double(&self, value: f64) {
        self.write_value(SavedValue::Double(value));
    }

    pub fn read_double(&self) -> f64 {
        self.read_value().as_f64().unwrap_or(0.0)
    }

    pub fn write_boolean(&self, value: bool) {
        self.write_value(SavedValue::Bool(value));
    }

    pub fn read_boolean(&self) -> bool {
        self.read_value().as_bool().unwrap_or(false)
    }

    pub fn write_byte(&self, value: i8) {
        self.write_value(SavedValue::Int(value as i64));
    }

    pub fn read_byte(&self) -> i8 {
        self.read_value().as_int().map_or(0, |v| v as i8)
    }

    /// Writes a string or `null` (Android's `writeString`).
    pub fn write_string(&self, value: Option<String>) {
        self.write_value(value.map_or(SavedValue::Null, SavedValue::String));
    }

    /// Reads a string, `null` for none (Android's `readString`).
    pub fn read_string(&self) -> Option<String> {
        match self.read_value() {
            SavedValue::String(s) => Some(s),
            _ => None,
        }
    }

    /// Writes a parcelable or `null` (Android's `writeParcelable`): its own values, nested.
    pub fn write_parcelable<T: Parcelable + ?Sized>(&self, p: Option<&T>, parcelable_flags: i32) {
        let nested = p.map_or(SavedValue::Null, |p| {
            let inner = Parcel::obtain();
            p.write_to_parcel(inner.clone(), parcelable_flags);
            inner.to_saved_value()
        });
        self.write_value(nested);
    }

    /// Reads a parcelable `write_parcelable` wrote, made by `creator` (Android's `readParcelable(loader, clazz)`).
    pub fn read_parcelable<T>(&self, creator: &dyn ParcelableCreator<T>) -> Option<T> {
        Parcel::of_saved_value(&self.read_value()).map(|p| creator.create_from_parcel(p))
    }
}

impl fmt::Debug for Parcel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let d = self.0.borrow();
        f.debug_struct("Parcel").field("values", &d.values).field("position", &d.position).finish()
    }
}

/// What writes itself into a [`Parcel`] (Android's `android.os.Parcelable`): a value an Android app keeps in a
/// `Bundle` across its process's end (an adaptive navigator's key). KompozR saves it as its parcel's values
/// ([`save_parcelable`]); its class's `CREATOR` (a [`ParcelableCreator`]) reads it back.
pub trait Parcelable: crate::kt::KtClassOf {
    /// What special objects it holds (Android's `CONTENTS_FILE_DESCRIPTOR`): 0 for none.
    fn describe_contents(&self) -> i32;
    /// Writes its values into `dest`, read back in the same order by its creator.
    fn write_to_parcel(&self, dest: Parcel, flags: i32);
}

/// What makes a [`Parcelable`]'s values from a [`Parcel`] (Android's `Parcelable.Creator<T>`, a class's `CREATOR`).
///
/// Kotlin: `Parcelable.Creator`
pub trait ParcelableCreator<T>: crate::kt::KtClassOf {
    /// A value of what `source` holds, read from its position.
    fn create_from_parcel(&self, source: Parcel) -> T;
    /// An array of `size` of them, null (Kotlin's `newArray(size): Array<T?>`, `arrayOfNulls(size)`).
    fn new_array(&self, size: i32) -> Vec<Option<T>>;
}

/// (stage 16 K3) Kotlin's `Array<T?>` of a `T` that is nullable itself (`Parcelable.Creator<P?>`'s `newArray` giving
/// an `Array<P?>`): Kotlin's `P??` is `P?`, Rust's `Option<Option<P>>` another type — the array given as either.
pub trait KtNullArray<Target> {
    fn kt_null_array(self) -> Target;
}

impl<T> KtNullArray<Vec<Option<T>>> for Vec<Option<T>> {
    fn kt_null_array(self) -> Vec<Option<T>> {
        self
    }
}

impl<T> KtNullArray<Vec<Option<Option<T>>>> for Vec<Option<T>> {
    fn kt_null_array(self) -> Vec<Option<Option<T>>> {
        self.into_iter().map(Some).collect()
    }
}

/// A parcelable's saved value: what it writes into a parcel (`writeToParcel(parcel, 0)`), its values a list (what
/// a value of a class implementing `Parcelable` saves, as Android keeps it in a `Bundle`).
pub fn save_parcelable<T: Parcelable + ?Sized>(value: &T) -> SavedValue {
    let parcel = Parcel::obtain();
    value.write_to_parcel(parcel.clone(), 0);
    parcel.to_saved_value()
}

/// A parcelable read back from what [`save_parcelable`] gave, by its class's creator (`CREATOR.createFromParcel`);
/// none for a saved value that isn't a parcel's.
pub fn restore_parcelable<T>(saved: &SavedValue, create: impl FnOnce(Parcel) -> T) -> Option<T> {
    Parcel::of_saved_value(saved).map(create)
}

/// A parcel's values are a parcelable's saved value (KompozR's `Bundle`): a `Parcel` itself saved as them.
impl Saveable for Parcel {
    fn save(&self) -> SavedValue {
        self.to_saved_value()
    }

    fn restore(saved: &SavedValue) -> Option<Self> {
        Parcel::of_saved_value(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_lists_are_androids() {
        let l = AndroidLocaleList::for_language_tags("HE,en-US");
        assert_eq!(l.size(), 2);
        assert_eq!(l.get(0), JavaLocale::new("he"));
        assert_eq!(l.get_or_null(2), None);
        assert_eq!(l.to_language_tags(), "he,en-US");
        assert_eq!(l.to_string(), "[he,en_US]");
        assert_eq!(l.index_of(JavaLocale::with_country("en", "US")), 1);
        assert!(AndroidLocaleList::for_language_tags("").is_empty());
        assert!(!AndroidLocaleList::get_adjusted_default().is_empty());
    }

    #[test]
    fn a_parcel_reads_back_what_was_written() {
        let p = Parcel::obtain();
        p.write_int(7);
        p.write_boolean(true);
        p.write_string(Some("a".into()));
        p.write_string(None);
        p.set_data_position(0);
        assert_eq!((p.read_int(), p.read_boolean()), (7, true));
        assert_eq!((p.read_string(), p.read_string()), (Some("a".into()), None));
        // (past the end: Android's zero)
        assert_eq!((p.read_int(), p.read_long(), p.read_boolean()), (0, 0, false));
        let again = Parcel::of_saved_value(&p.to_saved_value()).unwrap();
        assert_eq!(again.read_int(), 7);
    }

    #[test]
    fn off_android_the_build_is_the_compiled_against_one() {
        if cfg!(not(target_os = "android")) {
            assert_eq!(BuildVersion::SDK_INT(), BuildVersionCodes::BAKLAVA);
            assert_eq!(BuildVersion::RELEASE(), "16");
            assert_eq!(Build::MODEL(), Build::UNKNOWN);
        }
        assert!(BuildVersion::SDK_INT() >= BuildVersionCodes::Q);
    }
}
