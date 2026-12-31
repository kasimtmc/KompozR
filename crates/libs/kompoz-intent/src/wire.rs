//! What crosses JNI of an intent, a filter and a resolution: one byte array each, in the format of
//! kompoz-platform-sys's [`bundle_wire`](kompoz_platform_sys::bundle_wire) (the core's: numbers big-endian, strings
//! and bundles as its table says; plain Rust, tested on every host). This module's Android Gradle module has the
//! Kotlin half (KompozIntentWire, tested on the JVM against the same bytes); kompoz-broadcast writes and reads its
//! intents and filters with both halves.
//!
//! An intent: its action, data string, type, package and component (`package/class`) — strings —, its flags
//! (`i32`), its categories (a count, the strings), its extras (a bundle). A filter: its priority (`i32`), its actions,
//! categories, data schemes and data types (each a count and the strings). A resolution (Java to Rust): its kind (a
//! byte: 0 none, 1 one activity, 2 the chooser), the activity's component (a string), then the activities that take
//! the intent (a count; each one's component and label, strings, and whether it is the default, a byte).

use crate::activities::{IntentResolution, ResolvedActivity};
use crate::intent::{ComponentName, IntentData, IntentFilterData};
use kompoz_lifecycle::Bundle;
use kompoz_platform_sys::bundle_wire::{WireReader, WireWriter};
use kompoz_runtime::SavedValue;
use std::sync::Arc;

/// Writes `b` (KompozR's bundle: the saved state's values) as the format's bundle.
pub fn write_bundle(w: &mut WireWriter, b: Option<&Bundle>) {
    match b {
        None => w.bundle(None),
        Some(b) => w.bundle(b.to_saved_value().as_map()),
    }
}

/// Reads a bundle (none: broken bytes; `Some(None)`: a null bundle).
pub fn read_bundle(r: &mut WireReader<'_>) -> Option<Option<Bundle>> {
    Some(r.bundle()?.map(|m| Bundle::from_saved_value(&SavedValue::Map(Arc::new(m)))))
}

/// Writes the intent `i`.
pub fn write_intent(w: &mut WireWriter, i: &IntentData) {
    w.string(i.action.as_deref());
    w.string(i.data.as_deref());
    w.string(i.mime_type.as_deref());
    w.string(i.package.as_deref());
    w.string(i.component.as_ref().map(ComponentName::flatten_to_string).as_deref());
    w.i32(i.flags);
    w.strings(&i.categories);
    write_bundle(w, i.extras.as_ref());
}

/// Reads an intent (none: broken bytes, or a component that isn't `package/class`).
pub fn read_intent(r: &mut WireReader<'_>) -> Option<IntentData> {
    let action = r.string()?;
    let data = r.string()?;
    let mime_type = r.string()?;
    let package = r.string()?;
    let component = match r.string()? {
        Some(c) => Some(ComponentName::unflatten_from_string(&c)?),
        None => None,
    };
    Some(IntentData {
        action,
        data,
        mime_type,
        package,
        component,
        flags: r.i32()?,
        categories: r.strings()?,
        extras: read_bundle(r)?,
    })
}

/// Writes the filter `f`.
pub fn write_filter(w: &mut WireWriter, f: &IntentFilterData) {
    w.i32(f.priority);
    w.strings(&f.actions);
    w.strings(&f.categories);
    w.strings(&f.schemes);
    w.strings(&f.types);
}

/// Reads a filter.
pub fn read_filter(r: &mut WireReader<'_>) -> Option<IntentFilterData> {
    Some(IntentFilterData {
        priority: r.i32()?,
        actions: r.strings()?,
        categories: r.strings()?,
        schemes: r.strings()?,
        types: r.strings()?,
    })
}

/// An intent's bytes.
pub fn intent_bytes(i: &IntentData) -> Vec<u8> {
    let mut w = WireWriter::default();
    write_intent(&mut w, i);
    w.into_bytes()
}

/// A resolution's and its activities' bytes (what KompozIntents writes; the tests').
pub fn resolution_bytes(resolution: &IntentResolution, activities: &[ResolvedActivity]) -> Vec<u8> {
    let mut w = WireWriter::default();
    match resolution {
        IntentResolution::None => {
            w.u8(0);
            w.string(None);
        }
        IntentResolution::Package(c) => {
            w.u8(1);
            w.string(Some(&c.flatten_to_string()));
        }
        IntentResolution::Chooser => {
            w.u8(2);
            w.string(None);
        }
    }
    w.i32(activities.len() as i32);
    for a in activities {
        w.string(Some(&a.component.flatten_to_string()));
        w.string(Some(&a.label));
        w.bool(a.is_default);
    }
    w.into_bytes()
}

/// A resolution and its activities as KompozIntents writes them (none: broken bytes).
pub fn read_resolution(bytes: &[u8]) -> Option<(IntentResolution, Vec<ResolvedActivity>)> {
    let mut r = WireReader::new(bytes);
    let kind = r.u8()?;
    let component = r.string()?;
    let resolution = match (kind, component) {
        (0, _) => IntentResolution::None,
        (1, Some(c)) => IntentResolution::Package(ComponentName::unflatten_from_string(&c)?),
        (2, _) => IntentResolution::Chooser,
        _ => return None,
    };
    let count = usize::try_from(r.i32()?).ok()?;
    let mut activities = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let component = ComponentName::unflatten_from_string(&r.string()??)?;
        let label = r.string()?.unwrap_or_default();
        activities.push(ResolvedActivity { component, label, is_default: r.bool()? });
    }
    Some((resolution, activities))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_lifecycle::{BundleGetters, BundleSetters};

    /// The bytes of the sample both halves of the format are tested with (KompozIntentWireTest's `SAMPLE` holds the
    /// same): an intent — action "a.V", data "geo:0", type "t/p", no package, component "p.q/p.q.A", flags 0x10000000,
    /// categories ["c"], extras { "n": 2 }.
    pub(crate) const SAMPLE: &[u8] = &[
        0,
        0,
        0,
        3,
        b'a',
        b'.',
        b'V', // action
        0,
        0,
        0,
        5,
        b'g',
        b'e',
        b'o',
        b':',
        b'0', // data
        0,
        0,
        0,
        3,
        b't',
        b'/',
        b'p', // type
        0xff,
        0xff,
        0xff,
        0xff, // no package
        0,
        0,
        0,
        9,
        b'p',
        b'.',
        b'q',
        b'/',
        b'p',
        b'.',
        b'q',
        b'.',
        b'A', // component
        0x10,
        0,
        0,
        0, // flags
        0,
        0,
        0,
        1,
        0,
        0,
        0,
        1,
        b'c', // categories
        0,
        0,
        0,
        1,
        0,
        0,
        0,
        1,
        b'n',
        kompoz_platform_sys::bundle_wire::tag::INT,
        0,
        0,
        0,
        2, // extras
    ];

    fn sample() -> IntentData {
        let extras = Bundle::new();
        extras.put_int("n", 2);
        IntentData {
            action: Some("a.V".into()),
            data: Some("geo:0".into()),
            mime_type: Some("t/p".into()),
            package: None,
            component: Some(ComponentName::new("p.q", ".A")),
            categories: vec!["c".into()],
            flags: 0x1000_0000,
            extras: Some(extras),
        }
    }

    #[test]
    fn an_intent_crosses_as_the_formats_bytes() {
        assert_eq!(intent_bytes(&sample()), SAMPLE);
        let back = read_intent(&mut WireReader::new(SAMPLE)).expect("read back");
        assert_eq!(back, sample());
        assert_eq!(back.extras.unwrap().get_int("n"), 2);
        assert!(read_intent(&mut WireReader::new(&SAMPLE[..SAMPLE.len() - 1])).is_none());
    }

    #[test]
    fn a_filter_and_a_resolution_cross_whole() {
        let f = IntentFilterData {
            actions: vec!["a".into(), "b".into()],
            categories: vec!["c".into()],
            schemes: vec!["file".into()],
            types: vec!["image/*".into()],
            priority: -3,
        };
        let mut w = WireWriter::default();
        write_filter(&mut w, &f);
        assert_eq!(read_filter(&mut WireReader::new(&w.into_bytes())), Some(f));
        let maps = ComponentName::new("com.example.maps", ".MapActivity");
        let found = vec![
            ResolvedActivity { component: maps.clone(), label: "Maps".into(), is_default: true },
            ResolvedActivity {
                component: ComponentName::new("org.osm", "org.osm.Main"),
                label: "OSM".into(),
                is_default: false,
            },
        ];
        for r in [IntentResolution::Package(maps), IntentResolution::Chooser, IntentResolution::None] {
            let bytes = resolution_bytes(&r, &found);
            assert_eq!(read_resolution(&bytes), Some((r, found.clone())));
        }
        assert_eq!(read_resolution(&[1, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]), None, "one activity without its name");
        assert_eq!(read_resolution(&[0]), None);
    }
}
