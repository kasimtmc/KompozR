//! The broadcasts on Android: KompozBroadcasts (a Kotlin object of this crate's `android/` module) registers a
//! `BroadcastReceiver` with the app's context for each receiver registered here (`Context.registerReceiver`, its
//! permission and flags; ContextCompat's permission for a receiver not exported before Android 13), and its
//! `onReceive` — on Android's main thread, KompozR's UI thread — calls [`native_on_receive`]: the receiver's
//! `onReceive` here runs there and then, and what it leaves is the broadcast's result as Java's `onReceive` returns.
//!
//! What crosses JNI — a filter, an intent, a broadcast's result with its extras — is one byte array each, in the
//! format below (plain Rust, tested on every host; KompozBroadcastWire is its Kotlin half, tested on the JVM against
//! the same bytes). Numbers are big-endian (Java's `DataOutputStream`); a string is its UTF-8 bytes' count (an
//! `i32`, -1 for null) and the bytes; a bundle its entries' count (-1 for null), then each entry's key, a tag and its
//! value:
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
//! A bundle's values here are KompozR's [`Bundle`]'s ([`SavedValue`]s): a Java `Int`, `Long`, `Short` or `Byte` is an
//! integer, a `Float` or `Double` a number. Going to Java an integer is an `Int` where it fits one (a `Long`
//! otherwise), a number a `Double`, a list of strings an `ArrayList<String>`, of integers an `int[]` (a `long[]`), of
//! numbers a `double[]`, of booleans a `boolean[]`, of bundles an `ArrayList<Bundle>`; a list of mixed values isn't
//! sent (see docs/limits.md).
//!
//! An intent: its action, data string and package (strings), its flags (`i32`), its categories (a count, the
//! strings), its extras (a bundle). A filter: its priority (`i32`), its actions, categories and data schemes (each a
//! count and the strings). A delivery (Java to Rust): whether the broadcast is ordered and the initial sticky one
//! (two bytes), its result so far — its code (`i32`), data (a string), extras (a bundle) —, the intent. A result
//! (Rust to Java): its code, data, extras, whether it aborted the broadcast (a byte).

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::intent::{Intent, IntentData, IntentFilterData};
use crate::receiver::BroadcastResult;
use kompoz_lifecycle::Bundle;
use kompoz_runtime::SavedValue;
use std::collections::BTreeMap;
use std::sync::Arc;

const NULL: u8 = 0;
const BOOL: u8 = 1;
const INT: u8 = 2;
const LONG: u8 = 3;
const FLOAT: u8 = 4;
const DOUBLE: u8 = 5;
const STRING: u8 = 6;
const STRING_LIST: u8 = 7;
const STRING_ARRAY: u8 = 8;
const INT_ARRAY: u8 = 9;
const LONG_ARRAY: u8 = 10;
const FLOAT_ARRAY: u8 = 11;
const DOUBLE_ARRAY: u8 = 12;
const BOOLEAN_ARRAY: u8 = 13;
const BUNDLE: u8 = 14;
const BUNDLE_LIST: u8 = 15;
const INT_LIST: u8 = 16;

// ---- Writing ----

#[derive(Default)]
pub(crate) struct Writer(pub(crate) Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn i64(&mut self, v: i64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn string(&mut self, s: Option<&str>) {
        match s {
            None => self.i32(-1),
            Some(s) => {
                self.i32(s.len() as i32);
                self.0.extend_from_slice(s.as_bytes());
            }
        }
    }
    fn strings(&mut self, list: &[String]) {
        self.i32(list.len() as i32);
        for s in list {
            self.string(Some(s));
        }
    }

    /// A value as Java takes it (see the module's table); false for a list of mixed values (not written).
    fn value(&mut self, v: &SavedValue) -> bool {
        let fits = |n: i64| i32::try_from(n).is_ok();
        match v {
            SavedValue::Null => self.u8(NULL),
            SavedValue::Bool(b) => {
                self.u8(BOOL);
                self.u8(u8::from(*b));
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
                self.map(Some(m));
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
                        self.u8(u8::from(v.as_bool().unwrap_or(false)));
                    }
                } else if all(|v| matches!(v, SavedValue::Map(_))) {
                    self.u8(BUNDLE_LIST);
                    self.i32(items.len() as i32);
                    for v in items.iter() {
                        self.map(v.as_map());
                    }
                } else {
                    return false;
                }
            }
        }
        true
    }

    fn map(&mut self, m: Option<&BTreeMap<String, SavedValue>>) {
        let Some(m) = m else {
            self.i32(-1);
            return;
        };
        let mut body = Writer::default();
        let mut count = 0;
        for (k, v) in m {
            let mut entry = Writer::default();
            entry.string(Some(k));
            if entry.value(v) {
                body.0.extend_from_slice(&entry.0);
                count += 1;
            } else {
                kompoz_platform_sys::system::log(&format!(
                    "kompoz: the extra \"{k}\" is a list of mixed values, which a Bundle can't hold: left out"
                ));
            }
        }
        self.i32(count);
        self.0.extend_from_slice(&body.0);
    }

    pub(crate) fn bundle(&mut self, b: Option<&Bundle>) {
        match b {
            None => self.i32(-1),
            Some(b) => self.map(b.to_saved_value().as_map()),
        }
    }

    // (the tests': Java writes the intents)
    #[cfg(test)]
    pub(crate) fn intent(&mut self, i: &IntentData) {
        self.string(i.action.as_deref());
        self.string(i.data.as_deref());
        self.string(i.package.as_deref());
        self.i32(i.flags);
        self.strings(&i.categories);
        self.bundle(i.extras.as_ref());
    }

    pub(crate) fn filter(&mut self, f: &IntentFilterData) {
        self.i32(f.priority);
        self.strings(&f.actions);
        self.strings(&f.categories);
        self.strings(&f.schemes);
    }

    pub(crate) fn result(&mut self, r: &BroadcastResult) {
        self.i32(r.code);
        self.string(r.data.as_deref());
        self.bundle(r.extras.as_ref());
        self.u8(u8::from(r.aborted));
    }
}

// ---- Reading ----

pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let out = self.bytes.get(self.at..self.at + N)?.try_into().ok()?;
        self.at += N;
        Some(out)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn i32(&mut self) -> Option<i32> {
        self.take().map(i32::from_be_bytes)
    }
    fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_be_bytes)
    }
    fn f32(&mut self) -> Option<f32> {
        self.take().map(f32::from_be_bytes)
    }
    fn f64(&mut self) -> Option<f64> {
        self.take().map(f64::from_be_bytes)
    }
    /// A count (none for a negative one but -1, which is `Some(None)`: null).
    fn count(&mut self) -> Option<Option<usize>> {
        match self.i32()? {
            -1 => Some(None),
            n => usize::try_from(n).ok().filter(|&n| n <= self.bytes.len()).map(Some),
        }
    }
    fn string(&mut self) -> Option<Option<String>> {
        let Some(n) = self.count()? else { return Some(None) };
        let bytes = self.bytes.get(self.at..self.at + n)?;
        self.at += n;
        Some(Some(String::from_utf8_lossy(bytes).into_owned()))
    }
    fn strings(&mut self) -> Option<Vec<String>> {
        let n = self.count()?.unwrap_or(0);
        (0..n).map(|_| self.string().map(Option::unwrap_or_default)).collect()
    }
    fn list(&mut self, each: impl Fn(&mut Self) -> Option<SavedValue>) -> Option<SavedValue> {
        let n = self.count()?.unwrap_or(0);
        let items: Option<Vec<SavedValue>> = (0..n).map(|_| each(self)).collect();
        Some(SavedValue::list(items?))
    }

    fn value(&mut self) -> Option<SavedValue> {
        Some(match self.u8()? {
            NULL => SavedValue::Null,
            BOOL => SavedValue::Bool(self.u8()? != 0),
            INT => SavedValue::Int(self.i32()? as i64),
            LONG => SavedValue::Int(self.i64()?),
            // (a Float as the decimal Java writes it: 0.1f is 0.1, not 0.10000000149)
            FLOAT => SavedValue::Double(self.f32()?.to_string().parse().unwrap_or(0.0)),
            DOUBLE => SavedValue::Double(self.f64()?),
            STRING => self.string()?.map_or(SavedValue::Null, SavedValue::String),
            STRING_LIST | STRING_ARRAY => {
                self.list(|r| Some(r.string()?.map_or(SavedValue::Null, SavedValue::String)))?
            }
            INT_ARRAY | INT_LIST => self.list(|r| Some(SavedValue::Int(r.i32()? as i64)))?,
            LONG_ARRAY => self.list(|r| Some(SavedValue::Int(r.i64()?)))?,
            FLOAT_ARRAY => self.list(|r| Some(SavedValue::Double(r.f32()?.to_string().parse().unwrap_or(0.0))))?,
            DOUBLE_ARRAY => self.list(|r| Some(SavedValue::Double(r.f64()?)))?,
            BOOLEAN_ARRAY => self.list(|r| Some(SavedValue::Bool(r.u8()? != 0)))?,
            BUNDLE => self.map()?.map_or(SavedValue::Null, |m| SavedValue::Map(Arc::new(m))),
            BUNDLE_LIST => self.list(|r| Some(r.map()?.map_or(SavedValue::Null, |m| SavedValue::Map(Arc::new(m)))))?,
            _ => return None,
        })
    }

    fn map(&mut self) -> Option<Option<BTreeMap<String, SavedValue>>> {
        let Some(n) = self.count()? else { return Some(None) };
        let mut m = BTreeMap::new();
        for _ in 0..n {
            let key = self.string()?.unwrap_or_default();
            let value = self.value()?;
            m.insert(key, value);
        }
        Some(Some(m))
    }

    pub(crate) fn bundle(&mut self) -> Option<Option<Bundle>> {
        Some(self.map()?.map(|m| Bundle::from_saved_value(&SavedValue::Map(Arc::new(m)))))
    }

    pub(crate) fn intent(&mut self) -> Option<IntentData> {
        Some(IntentData {
            action: self.string()?,
            data: self.string()?,
            package: self.string()?,
            flags: self.i32()?,
            categories: self.strings()?,
            extras: self.bundle()?,
        })
    }

    // (the tests': Rust writes the filters and Java reads the results)
    #[cfg(test)]
    pub(crate) fn filter(&mut self) -> Option<IntentFilterData> {
        Some(IntentFilterData {
            priority: self.i32()?,
            actions: self.strings()?,
            categories: self.strings()?,
            schemes: self.strings()?,
        })
    }

    #[cfg(test)]
    pub(crate) fn result(&mut self) -> Option<BroadcastResult> {
        Some(BroadcastResult {
            code: self.i32()?,
            data: self.string()?,
            extras: self.bundle()?,
            aborted: self.u8()? != 0,
        })
    }
}

/// A delivery as Java sends it: whether the broadcast is ordered and the initial sticky one, its result so far, the
/// intent.
pub(crate) struct Delivery {
    pub(crate) ordered: bool,
    pub(crate) initial_sticky: bool,
    pub(crate) initial: BroadcastResult,
    pub(crate) intent: Intent,
}

pub(crate) fn decode_delivery(bytes: &[u8]) -> Option<Delivery> {
    let mut r = Reader::new(bytes);
    let ordered = r.u8()? != 0;
    let initial_sticky = r.u8()? != 0;
    let initial = BroadcastResult { code: r.i32()?, data: r.string()?, extras: r.bundle()?, aborted: false };
    let intent = Intent::from_data(r.intent()?);
    Some(Delivery { ordered, initial_sticky, initial, intent })
}

/// A delivery's bytes (what KompozBroadcasts sends; the tests').
#[cfg(test)]
pub(crate) fn encode_delivery(
    ordered: bool,
    initial_sticky: bool,
    initial: &BroadcastResult,
    intent: &IntentData,
) -> Vec<u8> {
    let mut w = Writer::default();
    w.u8(u8::from(ordered));
    w.u8(u8::from(initial_sticky));
    w.i32(initial.code);
    w.string(initial.data.as_deref());
    w.bundle(initial.extras.as_ref());
    w.intent(intent);
    w.0
}

/// What the receiver `id` leaves of the delivery `bytes` (none: not registered here, or bytes it can't read).
pub(crate) fn receive(id: u64, bytes: &[u8]) -> Option<Vec<u8>> {
    let d = decode_delivery(bytes)?;
    let result = crate::receiver::deliver_broadcast(id, &d.intent, d.initial, d.ordered, d.initial_sticky)?;
    let mut w = Writer::default();
    w.result(&result);
    Some(w.0)
}

#[cfg(target_os = "android")]
pub(crate) use java::load;

#[cfg(target_os = "android")]
mod java {
    use super::{Reader, Writer};
    use crate::intent::{Intent, IntentFilterData};
    use crate::receiver::PlatformBroadcastReceivers;
    use kompoz_platform_sys::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jlong, jvalue, native};
    use kompoz_platform_sys::android::{env, guard, log_error, thread_env};
    use std::ffi::c_void;
    use std::sync::{Arc, OnceLock};

    struct Java {
        class: Global,
        register: MethodId,
        unregister: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped).
    unsafe impl Send for Java {}
    // SAFETY: as above; its method ids are plain identifiers.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();

    /// KompozBroadcasts found and its native registered (JNI_OnLoad); the broadcasts set as the process's.
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/broadcast/KompozBroadcasts")?;
            let java = Java {
                register: env.static_method(&class, c"register", c"(J[BLjava/lang/String;I)[B")?,
                unregister: env.static_method(&class, c"unregister", c"(J)V")?,
                class: env.new_global(class.object())?,
            };
            let natives = [native(c"nativeOnReceive", c"(J[B)[B", native_on_receive as *mut c_void)];
            env.register_natives(&class, &natives).then_some(java)
        })();
        let Some(java) = found else {
            log_error("kompoz: KompozBroadcasts isn't there: no broadcast receivers");
            return;
        };
        let _ = JAVA.set(java);
        crate::set_broadcast_receivers_backend(Some(Arc::new(AndroidBroadcasts)));
    }

    struct AndroidBroadcasts;

    impl PlatformBroadcastReceivers for AndroidBroadcasts {
        fn register(
            &self,
            id: u64,
            filter: &IntentFilterData,
            broadcast_permission: Option<&str>,
            flags: i32,
        ) -> Option<Intent> {
            let (env, java) = (thread_env()?, JAVA.get()?);
            let mut w = Writer::default();
            w.filter(filter);
            let bytes = env.new_bytes(&w.0)?;
            let permission = match broadcast_permission {
                Some(p) => Some(env.new_string(p)?),
                None => None,
            };
            let args = [
                jvalue::from(id as jlong),
                jvalue::from(bytes.object()),
                jvalue::from(permission.as_ref().map_or(JObject::null(), |p| p.object())),
                jvalue::from(flags),
            ];
            let sticky = env.call_static_object(java.class.object(), java.register, &args)?;
            let sticky = env.bytes(sticky.object())?;
            Reader::new(&sticky).intent().map(Intent::from_data)
        }

        fn unregister(&self, id: u64) {
            if let (Some(env), Some(java)) = (thread_env(), JAVA.get()) {
                env.call_static_void(java.class.object(), java.unregister, &[jvalue::from(id as jlong)]);
            }
        }
    }

    /// `nativeOnReceive(id, delivery): ByteArray?`: a broadcast for the receiver `id`, on Android's main thread (the
    /// UI thread, where the receivers are registered): its `onReceive` run now, the result it leaves (null: no such
    /// receiver here).
    extern "system" fn native_on_receive(raw: *mut JNIEnv, _: JObject, id: jlong, delivery: JObject) -> JObject {
        guard("KompozBroadcasts.nativeOnReceive", JObject::null(), || {
            // SAFETY: a native method's env.
            let env = unsafe { env(raw) };
            let Some(bytes) = env.bytes(delivery) else { return JObject::null() };
            let Some(result) = super::receive(id as u64, &bytes) else { return JObject::null() };
            // (The local reference goes back to Java, which deletes it.)
            env.new_bytes(&result).map_or(JObject::null(), |array| array.into_object())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_lifecycle::{BundleGetters, BundleSetters};

    /// The bytes of the sample both halves of the format are tested with (KompozBroadcastWireTest's `SAMPLE` holds
    /// the same): a result — code -1, data "ok", extras { "count": 2, "ok": true, "uris": ["file:///a"] }, not aborted.
    pub(crate) const SAMPLE: &[u8] = &[
        0xff,
        0xff,
        0xff,
        0xff, // code -1
        0,
        0,
        0,
        2,
        b'o',
        b'k', // data "ok"
        0,
        0,
        0,
        3, // three extras, by key
        0,
        0,
        0,
        5,
        b'c',
        b'o',
        b'u',
        b'n',
        b't',
        INT,
        0,
        0,
        0,
        2, // "count": 2
        0,
        0,
        0,
        2,
        b'o',
        b'k',
        BOOL,
        1, // "ok": true
        0,
        0,
        0,
        4,
        b'u',
        b'r',
        b'i',
        b's',
        STRING_LIST,
        0,
        0,
        0,
        1,
        0,
        0,
        0,
        9,
        b'f',
        b'i',
        b'l',
        b'e',
        b':',
        b'/',
        b'/',
        b'/',
        b'a', // "uris": ["file:///a"]
        0,    // not aborted
    ];

    fn sample() -> BroadcastResult {
        let extras = Bundle::new();
        extras.put_int("count", 2);
        extras.put_boolean("ok", true);
        extras.put_string_array_list("uris", Some(vec!["file:///a".into()]));
        BroadcastResult { code: -1, data: Some("ok".into()), extras: Some(extras), aborted: false }
    }

    #[test]
    fn a_result_crosses_as_the_formats_bytes() {
        let mut w = Writer::default();
        w.result(&sample());
        assert_eq!(w.0, SAMPLE);
        assert_eq!(Reader::new(SAMPLE).result(), Some(sample()));
    }

    #[test]
    fn every_value_comes_back_as_it_went() {
        let extras = Bundle::new();
        extras.write(|w| {
            w.put_long("big", 1 << 40);
            w.put_double("d", 2.5);
            w.put_null("none");
            w.put_string("s", "ş");
            w.put_int_array("ints", [1, -2]);
            w.put_long_array("longs", [1 << 33]);
            w.put_double_array("ds", [0.5]);
            w.put_boolean_array("bs", [true, false]);
            w.put_saved_state("inner", &kompoz_lifecycle::saved_state(|i| i.put_int("n", 1)));
            w.put_saved_state_list("inners", [kompoz_lifecycle::saved_state(|i| i.put_string("k", "v"))]);
        });
        let intent = IntentData {
            action: Some("com.plyg.airlink.action.FLUNG".into()),
            data: Some("file:///sdcard/a.txt".into()),
            package: None,
            categories: vec!["android.intent.category.DEFAULT".into()],
            flags: 0x10,
            extras: Some(extras),
        };
        let bytes = encode_delivery(true, false, &BroadcastResult { code: 3, ..Default::default() }, &intent);
        let d = decode_delivery(&bytes).expect("read back");
        assert!(d.ordered && !d.initial_sticky);
        assert_eq!(d.initial, BroadcastResult { code: 3, ..Default::default() });
        assert_eq!(d.intent.to_data(), intent);
        // (a Float as the decimal Java writes)
        let mut r = Reader::new(&[FLOAT, 0x3d, 0xcc, 0xcc, 0xcd]);
        assert_eq!(r.value(), Some(SavedValue::Double(0.1)));
    }

    #[test]
    fn a_filter_crosses_whole() {
        let f = IntentFilterData {
            actions: vec!["a".into(), "b".into()],
            categories: vec!["c".into()],
            schemes: vec!["file".into()],
            priority: -3,
        };
        let mut w = Writer::default();
        w.filter(&f);
        assert_eq!(Reader::new(&w.0).filter(), Some(f));
    }

    #[test]
    fn a_list_of_mixed_values_is_left_out_and_broken_bytes_are_refused() {
        let b = Bundle::new();
        b.write(|w| {
            w.put_value("mixed", SavedValue::list([SavedValue::Int(1), SavedValue::String("x".into())]));
            w.put_int("kept", 1);
        });
        let mut w = Writer::default();
        w.bundle(Some(&b));
        let back = Reader::new(&w.0).bundle().flatten().expect("a bundle");
        assert_eq!(back.key_set(), ["kept"]);
        assert!(Reader::new(&SAMPLE[..SAMPLE.len() - 1]).result().is_none());
        assert!(Reader::new(&[0x7f, 0, 0, 0]).bundle().is_none());
        assert!(decode_delivery(&[1]).is_none());
    }
}
