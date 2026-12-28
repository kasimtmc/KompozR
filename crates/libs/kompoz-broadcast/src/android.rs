//! The broadcasts on Android: KompozBroadcasts (a Kotlin object of this crate's `android/` module) registers a
//! `BroadcastReceiver` with the app's context for each receiver registered here (`Context.registerReceiver`, its
//! permission and flags; ContextCompat's permission for a receiver not exported before Android 13), and its
//! `onReceive` — on Android's main thread, KompozR's UI thread — calls [`native_on_receive`]: the receiver's
//! `onReceive` here runs there and then, and what it leaves is the broadcast's result as Java's `onReceive` returns.
//!
//! What crosses JNI — a filter, an intent, a broadcast's result with its extras — is one byte array each, in the
//! format of kompoz-platform-sys's [`bundle_wire`](kompoz_platform_sys::bundle_wire) (the core's: numbers
//! big-endian, strings and bundles as its table says; plain Rust, tested on every host; the core Android module's
//! KompozBundleWire is its Kotlin half and KompozBroadcastWire builds this crate's records on it, tested on the JVM
//! against the same bytes). A bundle's values are KompozR's [`Bundle`]'s; a list of mixed values isn't sent (see
//! docs/limits.md).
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
use kompoz_platform_sys::bundle_wire::{WireReader, WireWriter};
use kompoz_runtime::SavedValue;
use std::sync::Arc;

// ---- Writing ----

/// The format's writer with this crate's records: a bundle (KompozR's), a filter, a result.
#[derive(Default)]
pub(crate) struct Writer(pub(crate) WireWriter);

impl Writer {
    pub(crate) fn bytes(self) -> Vec<u8> {
        self.0.into_bytes()
    }

    pub(crate) fn bundle(&mut self, b: Option<&Bundle>) {
        match b {
            None => self.0.bundle(None),
            Some(b) => self.0.bundle(b.to_saved_value().as_map()),
        }
    }

    // (the tests': Java writes the intents)
    #[cfg(test)]
    pub(crate) fn intent(&mut self, i: &IntentData) {
        self.0.string(i.action.as_deref());
        self.0.string(i.data.as_deref());
        self.0.string(i.package.as_deref());
        self.0.i32(i.flags);
        self.0.strings(&i.categories);
        self.bundle(i.extras.as_ref());
    }

    pub(crate) fn filter(&mut self, f: &IntentFilterData) {
        self.0.i32(f.priority);
        self.0.strings(&f.actions);
        self.0.strings(&f.categories);
        self.0.strings(&f.schemes);
    }

    pub(crate) fn result(&mut self, r: &BroadcastResult) {
        self.0.i32(r.code);
        self.0.string(r.data.as_deref());
        self.bundle(r.extras.as_ref());
        self.0.bool(r.aborted);
    }
}

// ---- Reading ----

/// The format's reader with this crate's records.
pub(crate) struct Reader<'a>(WireReader<'a>);

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader(WireReader::new(bytes))
    }

    pub(crate) fn bundle(&mut self) -> Option<Option<Bundle>> {
        Some(self.0.bundle()?.map(|m| Bundle::from_saved_value(&SavedValue::Map(Arc::new(m)))))
    }

    pub(crate) fn intent(&mut self) -> Option<IntentData> {
        Some(IntentData {
            action: self.0.string()?,
            data: self.0.string()?,
            package: self.0.string()?,
            flags: self.0.i32()?,
            categories: self.0.strings()?,
            extras: self.bundle()?,
        })
    }

    // (the tests': Rust writes the filters and Java reads the results)
    #[cfg(test)]
    pub(crate) fn filter(&mut self) -> Option<IntentFilterData> {
        Some(IntentFilterData {
            priority: self.0.i32()?,
            actions: self.0.strings()?,
            categories: self.0.strings()?,
            schemes: self.0.strings()?,
        })
    }

    #[cfg(test)]
    pub(crate) fn result(&mut self) -> Option<BroadcastResult> {
        Some(BroadcastResult {
            code: self.0.i32()?,
            data: self.0.string()?,
            extras: self.bundle()?,
            aborted: self.0.bool()?,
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
    let ordered = r.0.bool()?;
    let initial_sticky = r.0.bool()?;
    let initial = BroadcastResult { code: r.0.i32()?, data: r.0.string()?, extras: r.bundle()?, aborted: false };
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
    w.0.bool(ordered);
    w.0.bool(initial_sticky);
    w.0.i32(initial.code);
    w.0.string(initial.data.as_deref());
    w.bundle(initial.extras.as_ref());
    w.intent(intent);
    w.bytes()
}

/// What the receiver `id` leaves of the delivery `bytes` (none: not registered here, or bytes it can't read).
pub(crate) fn receive(id: u64, bytes: &[u8]) -> Option<Vec<u8>> {
    let d = decode_delivery(bytes)?;
    let result = crate::receiver::deliver_broadcast(id, &d.intent, d.initial, d.ordered, d.initial_sticky)?;
    let mut w = Writer::default();
    w.result(&result);
    Some(w.bytes())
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
            let bytes = env.new_bytes(&w.bytes())?;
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
    use kompoz_platform_sys::bundle_wire::tag::{BOOL, INT, STRING_LIST};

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
        assert_eq!(w.bytes(), SAMPLE);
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
        assert_eq!(Reader::new(&w.bytes()).filter(), Some(f));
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
        let back = Reader::new(&w.bytes()).bundle().flatten().expect("a bundle");
        assert_eq!(back.key_set(), ["kept"]);
        assert!(Reader::new(&SAMPLE[..SAMPLE.len() - 1]).result().is_none());
        assert!(Reader::new(&[0x7f, 0, 0, 0]).bundle().is_none());
        assert!(decode_delivery(&[1]).is_none());
    }
}
