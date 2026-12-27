//! (stage 20) How an Android `Bundle` crosses JNI as bytes: the Rust half of the format KompozBundleWire (the core
//! Android module's `dev.kompozr.KompozBundleWire`, plain Kotlin tested on the JVM against the same bytes) reads and
//! writes. KompozR's libraries that hand bundles to Java and back — an intent's extras and a broadcast's result
//! (kompoz-broadcast), a content provider's call (kompoz-platform's `ContentResolver.call`) — write theirs with it.
//! Plain Rust, built and tested on every host.
//!
//! Numbers are big-endian (Java's `DataOutputStream`); a string is its UTF-8 bytes' count (an `i32`, -1 for null) and
//! the bytes; a bundle its entries' count (-1 for null), then each entry's key, a tag and its value:
//!
//! | tag | Java | value |
//! |---|---|---|
//! | 0 | null | — |
//! | 1 | `Boolean` | a byte |
//! | 2 / 3 | `Int` / `Long` | an `i32` / `i64` |
//! | 4 / 5 | `Float` / `Double` | an `f32` / `f64` |
//! | 6 | `String` (a `CharSequence`, a `Uri`, a `Char` as their text) | a string |
//! | 7 / 8 | `ArrayList<String>` / `String[]` | a count, the strings |
//! | 9 / 10 / 11 / 12 / 13 | `int[]` / `long[]` / `float[]` / `double[]` / `boolean[]` | a count, the values |
//! | 14 | `Bundle` | a bundle |
//! | 15 | `ArrayList<Bundle>` | a count, the bundles |
//! | 16 | `ArrayList<Integer>` | a count, the `i32`s |
//!
//! A bundle's values here are [`SavedValue`]s (KompozR's `Bundle`'s, kompoz-lifecycle's): a Java `Int`, `Long`,
//! `Short` or `Byte` is an integer, a `Float` or `Double` a number. Going to Java an integer is an `Int` where it fits
//! one (a `Long` otherwise), a number a `Double`, a list of strings an `ArrayList<String>`, of integers an `int[]` (a
//! `long[]`), of numbers a `double[]`, of booleans a `boolean[]`, of bundles an `ArrayList<Bundle>`; a list of mixed
//! values isn't sent (logged and left out: a `Bundle` can't hold one).

use kompoz_runtime::SavedValue;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The tags of the values (the module's table).
pub mod tag {
    pub const NULL: u8 = 0;
    pub const BOOL: u8 = 1;
    pub const INT: u8 = 2;
    pub const LONG: u8 = 3;
    pub const FLOAT: u8 = 4;
    pub const DOUBLE: u8 = 5;
    pub const STRING: u8 = 6;
    pub const STRING_LIST: u8 = 7;
    pub const STRING_ARRAY: u8 = 8;
    pub const INT_ARRAY: u8 = 9;
    pub const LONG_ARRAY: u8 = 10;
    pub const FLOAT_ARRAY: u8 = 11;
    pub const DOUBLE_ARRAY: u8 = 12;
    pub const BOOLEAN_ARRAY: u8 = 13;
    pub const BUNDLE: u8 = 14;
    pub const BUNDLE_LIST: u8 = 15;
    pub const INT_LIST: u8 = 16;
}

use tag::*;

/// A bundle's entries as the format holds them (KompozR's `Bundle`'s saved value's map).
pub type BundleMap = BTreeMap<String, SavedValue>;

/// Bytes written in the format: its numbers, strings and bundles, in the order the reader reads them.
#[derive(Default, Debug)]
pub struct WireWriter(pub Vec<u8>);

impl WireWriter {
    pub fn new() -> WireWriter {
        WireWriter::default()
    }

    /// The bytes written.
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }

    /// A boolean as a byte (Java's `writeBoolean`).
    pub fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }

    pub fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    pub fn i64(&mut self, v: i64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    pub fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    /// A string or null.
    pub fn string(&mut self, s: Option<&str>) {
        match s {
            None => self.i32(-1),
            Some(s) => {
                self.i32(s.len() as i32);
                self.0.extend_from_slice(s.as_bytes());
            }
        }
    }

    /// A list of strings: its count, the strings.
    pub fn strings(&mut self, list: &[String]) {
        self.i32(list.len() as i32);
        for s in list {
            self.string(Some(s));
        }
    }

    /// A value as Java takes it (the module's table); false for a list of mixed values (not written).
    fn value(&mut self, v: &SavedValue) -> bool {
        let fits = |n: i64| i32::try_from(n).is_ok();
        match v {
            SavedValue::Null => self.u8(NULL),
            SavedValue::Bool(b) => {
                self.u8(BOOL);
                self.bool(*b);
            }
            SavedValue::Int(n) if fits(*n) => {
                self.u8(INT);
                self.i32(*n as i32);
            }
            SavedValue::Int(n) => {
                self.u8(LONG);
                self.i64(*n);
            }
            SavedValue::Double(d) => {
                self.u8(DOUBLE);
                self.f64(*d);
            }
            SavedValue::String(s) => {
                self.u8(STRING);
                self.string(Some(s));
            }
            SavedValue::Map(m) => {
                self.u8(BUNDLE);
                self.bundle(Some(m));
            }
            SavedValue::List(items) => {
                let all = |f: fn(&SavedValue) -> bool| items.iter().all(f);
                if all(|v| matches!(v, SavedValue::String(_))) {
                    self.u8(STRING_LIST);
                    self.i32(items.len() as i32);
                    for v in items.iter() {
                        self.string(v.as_str());
                    }
                } else if all(|v| matches!(v, SavedValue::Int(n) if i32::try_from(*n).is_ok())) {
                    self.u8(INT_ARRAY);
                    self.i32(items.len() as i32);
                    for v in items.iter() {
                        self.i32(v.as_int().unwrap_or(0) as i32);
                    }
                } else if all(|v| matches!(v, SavedValue::Int(_))) {
                    self.u8(LONG_ARRAY);
                    self.i32(items.len() as i32);
                    for v in items.iter() {
                        self.i64(v.as_int().unwrap_or(0));
                    }
                } else if all(|v| matches!(v, SavedValue::Int(_) | SavedValue::Double(_))) {
                    self.u8(DOUBLE_ARRAY);
                    self.i32(items.len() as i32);
                    for v in items.iter() {
                        self.f64(v.as_f64().unwrap_or(0.0));
                    }
                } else if all(|v| matches!(v, SavedValue::Bool(_))) {
                    self.u8(BOOLEAN_ARRAY);
                    self.i32(items.len() as i32);
                    for v in items.iter() {
                        self.bool(v.as_bool().unwrap_or(false));
                    }
                } else if all(|v| matches!(v, SavedValue::Map(_))) {
                    self.u8(BUNDLE_LIST);
                    self.i32(items.len() as i32);
                    for v in items.iter() {
                        self.bundle(v.as_map());
                    }
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// A bundle or null: its entries' count, each entry's key, tag and value (an entry whose value is a list of mixed
    /// values left out, and logged).
    pub fn bundle(&mut self, m: Option<&BundleMap>) {
        let Some(m) = m else {
            self.i32(-1);
            return;
        };
        let mut body = WireWriter::default();
        let mut count = 0;
        for (k, v) in m {
            let mut entry = WireWriter::default();
            entry.string(Some(k));
            if entry.value(v) {
                body.0.extend_from_slice(&entry.0);
                count += 1;
            } else {
                crate::system::log(&format!(
                    "kompoz: the extra \"{k}\" is a list of mixed values, which a Bundle can't hold: left out"
                ));
            }
        }
        self.i32(count);
        self.0.extend_from_slice(&body.0);
    }
}

/// Bytes of the format read back: each read is none when the bytes end early or hold what the format hasn't.
pub struct WireReader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> WireReader<'a> {
    pub fn new(bytes: &'a [u8]) -> WireReader<'a> {
        WireReader { bytes, at: 0 }
    }

    /// Whether every byte has been read.
    pub fn is_at_end(&self) -> bool {
        self.at >= self.bytes.len()
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let out = self.bytes.get(self.at..self.at.checked_add(N)?)?.try_into().ok()?;
        self.at += N;
        Some(out)
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }

    /// A boolean (a byte, true unless 0).
    pub fn bool(&mut self) -> Option<bool> {
        self.u8().map(|b| b != 0)
    }

    pub fn i32(&mut self) -> Option<i32> {
        self.take().map(i32::from_be_bytes)
    }

    pub fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_be_bytes)
    }

    pub fn f32(&mut self) -> Option<f32> {
        self.take().map(f32::from_be_bytes)
    }

    pub fn f64(&mut self) -> Option<f64> {
        self.take().map(f64::from_be_bytes)
    }

    /// A count (none for a negative one but -1, which is `Some(None)`: null; none too for more than the bytes left
    /// could hold).
    fn count(&mut self) -> Option<Option<usize>> {
        match self.i32()? {
            -1 => Some(None),
            n => usize::try_from(n).ok().filter(|&n| n <= self.bytes.len() - self.at).map(Some),
        }
    }

    /// A string or null (invalid UTF-8 read as U+FFFD).
    pub fn string(&mut self) -> Option<Option<String>> {
        let Some(n) = self.count()? else { return Some(None) };
        let bytes = self.bytes.get(self.at..self.at + n)?;
        self.at += n;
        Some(Some(String::from_utf8_lossy(bytes).into_owned()))
    }

    /// A list of strings (a null one empty, a null string "").
    pub fn strings(&mut self) -> Option<Vec<String>> {
        let n = self.count()?.unwrap_or(0);
        (0..n).map(|_| self.string().map(Option::unwrap_or_default)).collect()
    }

    fn list(&mut self, each: impl Fn(&mut Self) -> Option<SavedValue>) -> Option<SavedValue> {
        let n = self.count()?.unwrap_or(0);
        let items: Option<Vec<SavedValue>> = (0..n).map(|_| each(self)).collect();
        Some(SavedValue::list(items?))
    }

    fn value(&mut self) -> Option<SavedValue> {
        let bundle = |m: Option<BundleMap>| m.map_or(SavedValue::Null, |m| SavedValue::Map(Arc::new(m)));
        Some(match self.u8()? {
            NULL => SavedValue::Null,
            BOOL => SavedValue::Bool(self.bool()?),
            INT => SavedValue::Int(self.i32()? as i64),
            LONG => SavedValue::Int(self.i64()?),
            // (a Float as the decimal Java writes it: 0.1f is 0.1, not 0.10000000149)
            FLOAT => SavedValue::Double(float(self.f32()?)),
            DOUBLE => SavedValue::Double(self.f64()?),
            STRING => self.string()?.map_or(SavedValue::Null, SavedValue::String),
            STRING_LIST | STRING_ARRAY => {
                self.list(|r| Some(r.string()?.map_or(SavedValue::Null, SavedValue::String)))?
            }
            INT_ARRAY | INT_LIST => self.list(|r| Some(SavedValue::Int(r.i32()? as i64)))?,
            LONG_ARRAY => self.list(|r| Some(SavedValue::Int(r.i64()?)))?,
            FLOAT_ARRAY => self.list(|r| Some(SavedValue::Double(float(r.f32()?))))?,
            DOUBLE_ARRAY => self.list(|r| Some(SavedValue::Double(r.f64()?)))?,
            BOOLEAN_ARRAY => self.list(|r| Some(SavedValue::Bool(r.bool()?)))?,
            BUNDLE => bundle(self.bundle()?),
            BUNDLE_LIST => self.list(|r| Some(bundle(r.bundle()?)))?,
            _ => return None,
        })
    }

    /// A bundle or null.
    pub fn bundle(&mut self) -> Option<Option<BundleMap>> {
        let Some(n) = self.count()? else { return Some(None) };
        let mut m = BTreeMap::new();
        for _ in 0..n {
            let key = self.string()?.unwrap_or_default();
            let value = self.value()?;
            m.insert(key, value);
        }
        Some(Some(m))
    }
}

/// A Java `float` as the decimal Java writes it, widened.
fn float(f: f32) -> f64 {
    f.to_string().parse().unwrap_or(0.0)
}

/// What a content provider's call gave: the bundle it answered (none: null), or what Java threw — its class's
/// qualified name and its message.
pub type ProviderAnswer = Result<Option<BundleMap>, (String, Option<String>)>;

/// (stage 20) A content provider's call's bytes (`ContentResolver.call`: KompozBundleWire's `readProviderCall` reads them): the authority, the method, the arg,
/// the extras.
pub fn provider_call(authority: &str, method: &str, arg: Option<&str>, extras: Option<&BundleMap>) -> Vec<u8> {
    let mut w = WireWriter::new();
    w.string(Some(authority));
    w.string(Some(method));
    w.string(arg);
    w.bundle(extras);
    w.into_bytes()
}

/// A provider's answer as KompozBundleWire writes it: 0 and the bundle, or 1 and what was thrown (its class, its
/// message).
pub fn read_provider_answer(bytes: &[u8]) -> Option<ProviderAnswer> {
    let mut r = WireReader::new(bytes);
    match r.u8()? {
        0 => Some(Ok(r.bundle()?)),
        1 => Some(Err((r.string()?.unwrap_or_default(), r.string()?))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: &[(&str, SavedValue)]) -> BundleMap {
        entries.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    #[test]
    fn every_value_comes_back_as_it_went() {
        let inner = map(&[("k", SavedValue::Int(1))]);
        let m = map(&[
            ("b", SavedValue::Bool(true)),
            ("i", SavedValue::Int(-7)),
            ("l", SavedValue::Int(1 << 40)),
            ("d", SavedValue::Double(2.5)),
            ("s", SavedValue::String("ş".into())),
            ("n", SavedValue::Null),
            ("strings", SavedValue::list(vec![SavedValue::String("a".into()), SavedValue::String("b".into())])),
            ("ints", SavedValue::list(vec![SavedValue::Int(1), SavedValue::Int(-2)])),
            ("longs", SavedValue::list(vec![SavedValue::Int(1 << 40)])),
            ("doubles", SavedValue::list(vec![SavedValue::Double(0.5), SavedValue::Int(1)])),
            ("bools", SavedValue::list(vec![SavedValue::Bool(false)])),
            ("inner", SavedValue::Map(Arc::new(inner.clone()))),
            ("bundles", SavedValue::list(vec![SavedValue::Map(Arc::new(inner))])),
        ]);
        let mut w = WireWriter::new();
        w.bundle(Some(&m));
        w.bundle(None);
        w.string(None);
        let bytes = w.into_bytes();
        let mut r = WireReader::new(&bytes);
        let back = r.bundle().unwrap().unwrap();
        assert_eq!(r.bundle(), Some(None));
        assert_eq!(r.string(), Some(None));
        assert!(r.is_at_end());
        let mut expected = m.clone();
        // (a list of numbers goes as a double[]: its integers come back as numbers)
        expected.insert("doubles".into(), SavedValue::list(vec![SavedValue::Double(0.5), SavedValue::Double(1.0)]));
        assert_eq!(back, expected);
    }

    #[test]
    fn the_bytes_are_javas() {
        let mut w = WireWriter::new();
        w.bundle(Some(&map(&[("ok", SavedValue::Bool(true)), ("response", SavedValue::String("{}".into()))])));
        let mut expected = vec![0, 0, 0, 2];
        expected.extend([0, 0, 0, 2, b'o', b'k', BOOL, 1]);
        expected.extend([0, 0, 0, 8]);
        expected.extend(b"response");
        expected.extend([STRING, 0, 0, 0, 2, b'{', b'}']);
        assert_eq!(w.0, expected);
        // a Java Float as the decimal it writes
        let mut bytes = vec![0, 0, 0, 1, 0, 0, 0, 1, b'f', FLOAT];
        bytes.extend(0.1f32.to_be_bytes());
        let back = WireReader::new(&bytes).bundle().unwrap().unwrap();
        assert_eq!(back["f"], SavedValue::Double(0.1));
    }

    #[test]
    fn a_list_of_mixed_values_is_left_out_and_broken_bytes_are_refused() {
        let mixed = SavedValue::list(vec![SavedValue::Int(1), SavedValue::String("x".into())]);
        let mut w = WireWriter::new();
        w.bundle(Some(&map(&[("kept", SavedValue::Int(1)), ("mixed", mixed)])));
        let back = WireReader::new(&w.0).bundle().unwrap().unwrap();
        assert_eq!(back, map(&[("kept", SavedValue::Int(1))]));
        let bytes = w.into_bytes();
        for end in 0..bytes.len() {
            assert_eq!(WireReader::new(&bytes[..end]).bundle(), None, "{end} bytes");
        }
        assert_eq!(WireReader::new(&[0, 0, 0, 1, 0, 0, 0, 0, 99]).bundle(), None);
        assert_eq!(WireReader::new(&[0x7f, 0, 0, 0]).bundle(), None);
        assert_eq!(WireReader::new(&[0xff, 0xff, 0xff, 0xfe]).bundle(), None);
    }

    #[test]
    fn a_provider_call_crosses_as_kotlins_bytes() {
        let extras: BundleMap = [("v".to_string(), SavedValue::Int(1))].into_iter().collect();
        let bytes = provider_call("com.plyg.airlink.api", "request", Some("{}"), Some(&extras));
        let mut r = WireReader::new(&bytes);
        assert_eq!(r.string(), Some(Some("com.plyg.airlink.api".into())));
        assert_eq!(r.string(), Some(Some("request".into())));
        assert_eq!(r.string(), Some(Some("{}".into())));
        assert_eq!(r.bundle(), Some(Some(extras.clone())));
        assert!(r.is_at_end());
        // the answers KompozBundleWire's providerAnswer and providerFailure write
        let mut answer = vec![0];
        let mut w = WireWriter::new();
        w.bundle(Some(&extras));
        answer.extend(w.into_bytes());
        assert_eq!(read_provider_answer(&answer), Some(Ok(Some(extras))));
        assert_eq!(read_provider_answer(&[0, 0xff, 0xff, 0xff, 0xff]), Some(Ok(None)));
        let mut failure = WireWriter::new();
        failure.u8(1);
        failure.string(Some("java.lang.SecurityException"));
        failure.string(None);
        assert_eq!(
            read_provider_answer(&failure.into_bytes()),
            Some(Err(("java.lang.SecurityException".into(), None)))
        );
        assert_eq!(read_provider_answer(&[2]), None);
        assert_eq!(read_provider_answer(&[]), None);
    }
}
