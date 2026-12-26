//! The preferences file's format: DataStore's own protocol buffer (androidx.datastore.preferences'
//! `preferences.proto`), read and written here without a protobuf library, so that a file of an app's androidx
//! DataStore is this library's and back:
//!
//! ```text
//! message PreferenceMap { map<string, Value> preferences = 1; }
//! message Value {
//!   oneof ValueCase {
//!     bool boolean = 1; float float = 2; int32 integer = 3; int64 long = 4;
//!     string string = 5; StringSet string_set = 6; double double = 7; bytes bytes = 8;
//!   }
//! }
//! message StringSet { repeated string strings = 1; }
//! ```
//!
//! A map's entry is a message of its key (field 1) and value (field 2). Written as protobuf-java writes it
//! (DataStore's `PreferencesSerializer`): the entries in the preferences' order, each entry's key and value always,
//! the value's one field always (a oneof's field is written even when it is its type's default). Read as protobuf
//! reads it: fields in any order, unknown ones skipped, a repeated key's last entry kept, a missing key or value
//! their defaults (an empty name, a value without its case: DataStore's "Value not set." corruption).

use crate::preferences::{Preferences, PreferencesValue};
use crate::{CorruptionException, DataStoreError, Serializer};
use std::io::{Read, Write};

/// The extension of a preferences store's file (DataStore's `PreferencesSerializer.fileExtension`).
pub const PREFERENCES_FILE_EXTENSION: &str = "preferences_pb";

/// The format of a preferences store's file (DataStore's `PreferencesSerializer`): DataStore's protocol buffer.
///
/// Kotlin: `PreferencesSerializer`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PreferencesSerializer;

impl Serializer<Preferences> for PreferencesSerializer {
    fn default_value(&self) -> Preferences {
        Preferences::default()
    }

    fn read_from(&self, input: &mut dyn Read) -> Result<Preferences, DataStoreError> {
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes).map_err(|e| DataStoreError::io("reading the preferences", &e))?;
        decode(&bytes).map_err(DataStoreError::Corruption)
    }

    fn write_to(&self, t: &Preferences, output: &mut dyn Write) -> Result<(), DataStoreError> {
        output.write_all(&encode(t)).map_err(|e| DataStoreError::io("writing the preferences", &e))
    }
}

// ---- Writing ----

const VARINT: u8 = 0;
const FIXED64: u8 = 1;
const LENGTH: u8 = 2;
const FIXED32: u8 = 5;

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_tag(out: &mut Vec<u8>, field: u32, wire: u8) {
    put_varint(out, ((field as u64) << 3) | wire as u64);
}

fn put_bytes(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    put_tag(out, field, LENGTH);
    put_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// A `Value` message's bytes.
fn value_bytes(value: &PreferencesValue) -> Vec<u8> {
    let mut out = Vec::new();
    match value {
        PreferencesValue::Boolean(v) => {
            put_tag(&mut out, 1, VARINT);
            put_varint(&mut out, *v as u64);
        }
        PreferencesValue::Float(v) => {
            put_tag(&mut out, 2, FIXED32);
            out.extend_from_slice(&v.to_le_bytes());
        }
        PreferencesValue::Int(v) => {
            // (an int32's negative value as a ten-byte varint: its sign extended, as protobuf writes it)
            put_tag(&mut out, 3, VARINT);
            put_varint(&mut out, *v as i64 as u64);
        }
        PreferencesValue::Long(v) => {
            put_tag(&mut out, 4, VARINT);
            put_varint(&mut out, *v as u64);
        }
        PreferencesValue::String(v) => put_bytes(&mut out, 5, v.as_bytes()),
        PreferencesValue::StringSet(set) => {
            let mut strings = Vec::new();
            for s in set {
                put_bytes(&mut strings, 1, s.as_bytes());
            }
            put_bytes(&mut out, 6, &strings);
        }
        PreferencesValue::Double(v) => {
            put_tag(&mut out, 7, FIXED64);
            out.extend_from_slice(&v.to_le_bytes());
        }
        PreferencesValue::ByteArray(v) => put_bytes(&mut out, 8, v),
    }
    out
}

/// The preferences as DataStore's `PreferenceMap` bytes.
pub(crate) fn encode(prefs: &Preferences) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, value) in prefs.entries() {
        let mut entry = Vec::new();
        put_bytes(&mut entry, 1, name.as_bytes());
        put_bytes(&mut entry, 2, &value_bytes(value));
        put_bytes(&mut out, 1, &entry);
    }
    out
}

// ---- Reading ----

/// What a message's bytes are read through: protobuf's wire format, an error its corruption.
struct Reader<'a> {
    bytes: &'a [u8],
}

/// A field's payload.
enum Field<'a> {
    Varint(u64),
    Fixed64([u8; 8]),
    Bytes(&'a [u8]),
    Fixed32([u8; 4]),
}

fn corrupt(why: &str) -> CorruptionException {
    CorruptionException::new("Unable to parse preferences proto.", Some(why.to_string()))
}

impl<'a> Reader<'a> {
    fn varint(&mut self) -> Result<u64, CorruptionException> {
        let mut v: u64 = 0;
        for i in 0..10 {
            let (&b, rest) = self.bytes.split_first().ok_or_else(|| corrupt("a varint ends early"))?;
            self.bytes = rest;
            v |= ((b & 0x7f) as u64) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(corrupt("a varint is longer than ten bytes"))
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], CorruptionException> {
        if self.bytes.len() < n {
            return Err(corrupt("a field ends early"));
        }
        let (taken, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Ok(taken)
    }

    /// The next field and its payload; none at the end.
    fn field(&mut self) -> Result<Option<(u32, Field<'a>)>, CorruptionException> {
        if self.bytes.is_empty() {
            return Ok(None);
        }
        let tag = self.varint()?;
        let number = u32::try_from(tag >> 3).map_err(|_| corrupt("a field number is too large"))?;
        if number == 0 {
            return Err(corrupt("a field numbered 0"));
        }
        let field = match (tag & 7) as u8 {
            VARINT => Field::Varint(self.varint()?),
            FIXED64 => Field::Fixed64(self.take(8)?.try_into().expect("eight bytes")),
            LENGTH => {
                let n = usize::try_from(self.varint()?).map_err(|_| corrupt("a length is too large"))?;
                Field::Bytes(self.take(n)?)
            }
            FIXED32 => Field::Fixed32(self.take(4)?.try_into().expect("four bytes")),
            // (protobuf's deprecated groups, which no message of these has, and the wire types that aren't)
            _ => return Err(corrupt("a field of a wire type the preferences don't use")),
        };
        Ok(Some((number, field)))
    }
}

fn text(bytes: &[u8]) -> Result<String, CorruptionException> {
    String::from_utf8(bytes.to_vec()).map_err(|_| corrupt("a string isn't UTF-8"))
}

/// A `Value` message: its case's field (the last one, as protobuf keeps a oneof's last); none if it has none.
fn decode_value(bytes: &[u8]) -> Result<Option<PreferencesValue>, CorruptionException> {
    let mut r = Reader { bytes };
    let mut value = None;
    while let Some((number, field)) = r.field()? {
        value = Some(match (number, field) {
            (1, Field::Varint(v)) => PreferencesValue::Boolean(v != 0),
            (2, Field::Fixed32(b)) => PreferencesValue::Float(f32::from_le_bytes(b)),
            (3, Field::Varint(v)) => PreferencesValue::Int(v as i32),
            (4, Field::Varint(v)) => PreferencesValue::Long(v as i64),
            (5, Field::Bytes(b)) => PreferencesValue::String(text(b)?),
            (6, Field::Bytes(b)) => {
                let mut set = kompoz_runtime::kt::KtSet::new();
                let mut s = Reader { bytes: b };
                while let Some((n, f)) = s.field()? {
                    match (n, f) {
                        (1, Field::Bytes(b)) => {
                            set.add(text(b)?);
                        }
                        (1, _) => return Err(corrupt("a string set's string isn't one")),
                        _ => {}
                    }
                }
                PreferencesValue::StringSet(set)
            }
            (7, Field::Fixed64(b)) => PreferencesValue::Double(f64::from_le_bytes(b)),
            (8, Field::Bytes(b)) => PreferencesValue::ByteArray(b.to_vec()),
            (1..=8, _) => return Err(corrupt("a value's field of another wire type than its own")),
            // (an unknown field: skipped, as protobuf does; the case stays what it was)
            _ => continue,
        });
    }
    Ok(value)
}

/// DataStore's `PreferenceMap` bytes as preferences, in the file's order; a corruption if they aren't one.
pub(crate) fn decode(bytes: &[u8]) -> Result<Preferences, CorruptionException> {
    let mut r = Reader { bytes };
    let mut entries: Vec<(String, PreferencesValue)> = Vec::new();
    while let Some((number, field)) = r.field()? {
        let entry = match (number, field) {
            (1, Field::Bytes(b)) => b,
            (1, _) => return Err(corrupt("a preference's entry isn't a message")),
            _ => continue,
        };
        let (mut name, mut value) = (String::new(), None);
        let mut e = Reader { bytes: entry };
        while let Some((n, f)) = e.field()? {
            match (n, f) {
                (1, Field::Bytes(b)) => name = text(b)?,
                (2, Field::Bytes(b)) => value = decode_value(b)?,
                (1 | 2, _) => return Err(corrupt("a preference's name or value of another wire type")),
                _ => {}
            }
        }
        // (DataStore's serializer: a value without its case is a corruption)
        let value = value.ok_or_else(|| CorruptionException::new("Value not set.", None))?;
        match entries.iter_mut().find(|(n, _)| *n == name) {
            Some(existing) => existing.1 = value,
            None => entries.push((name, value)),
        }
    }
    Ok(Preferences::from_entries(entries))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::*;
    use kompoz_runtime::kt::KtSet;

    /// What androidx DataStore writes for these preferences, byte for byte: made with datastore-preferences-proto
    /// 1.2.1's own classes (protobuf-javalite, as DataStore's PreferencesSerializer builds its PreferenceMap: each
    /// preference put in this order, its value set by its type, `writeTo`). The integration tests read it as a file.
    pub(crate) const DATASTORE_WRITTEN: &[u8] = include_bytes!("../tests/data/datastore-1.2.1.preferences_pb");

    /// The preferences [`DATASTORE_WRITTEN`] holds, in its order.
    pub(crate) fn datastore_written_preferences() -> Preferences {
        let set: KtSet<String> = ["/a", "/b c", "/ü"].into_iter().map(String::from).collect();
        preferences_of([
            boolean_preferences_key("dark_theme").to(true),
            boolean_preferences_key("show_hidden").to(false),
            int_preferences_key("grid_columns").to(4),
            int_preferences_key("offset").to(-2),
            long_preferences_key("last_opened").to(1_766_707_200_123),
            float_preferences_key("zoom").to(1.25),
            double_preferences_key("ratio").to(0.1),
            string_preferences_key("start_folder").to("/home/ş/Belgeler".into()),
            string_preferences_key("empty").to(String::new()),
            string_set_preferences_key("recent").to(set),
            byte_array_preferences_key("token").to(vec![0, 1, 0xfe, 0xff]),
        ])
    }

    #[test]
    fn a_file_datastore_wrote_is_read_and_written_back_byte_for_byte() {
        let prefs = decode(DATASTORE_WRITTEN).unwrap();
        assert_eq!(prefs, datastore_written_preferences());
        let names: Vec<&str> = prefs.entries().iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names[0], "dark_theme");
        assert_eq!(names[10], "token");
        assert_eq!(prefs.get(&int_preferences_key("offset")), Some(-2));
        assert_eq!(encode(&prefs), DATASTORE_WRITTEN);
        assert_eq!(encode(&datastore_written_preferences()), DATASTORE_WRITTEN);
    }

    #[test]
    fn empty_preferences_are_an_empty_file() {
        // (protobuf-java writes an empty PreferenceMap as no bytes)
        assert!(encode(&Preferences::default()).is_empty());
        assert!(decode(&[]).unwrap().is_empty());
    }

    #[test]
    fn extremes_round_trip() {
        let prefs = preferences_of([
            int_preferences_key("min").to(i32::MIN),
            int_preferences_key("max").to(i32::MAX),
            long_preferences_key("lmin").to(i64::MIN),
            float_preferences_key("nan").to(f32::NAN),
            double_preferences_key("inf").to(f64::NEG_INFINITY),
            string_set_preferences_key("none").to(KtSet::new()),
            byte_array_preferences_key("nothing").to(Vec::new()),
            string_preferences_key("").to("a nameless one".into()),
        ]);
        let back = decode(&encode(&prefs)).unwrap();
        assert_eq!(back, prefs);
        assert_eq!(encode(&back), encode(&prefs));
    }

    #[test]
    fn what_protobuf_tolerates_is_read() {
        // A value's key after its value, an unknown field in each message, a repeated key (the last kept).
        let mut bytes = vec![
            0x0a, 0x09, // entry, 9 bytes:
            0x12, 0x02, 0x18, 0x07, // value: integer 7
            0x0a, 0x01, b'n', // key "n"
            0x18, 0x05, // an unknown varint field 3
            0x50, 0x01, // an unknown top-level field 10
        ];
        bytes.extend([0x0a, 0x07, 0x0a, 0x01, b'n', 0x12, 0x02, 0x18, 0x09]);
        let prefs = decode(&bytes).unwrap();
        assert_eq!(prefs.len(), 1);
        assert_eq!(prefs.get(&int_preferences_key("n")), Some(9));
    }

    #[test]
    fn what_isnt_a_preferences_file_is_a_corruption() {
        // (as protobuf-java: an entry that says it is longer than the file)
        let short = decode(&[0x0a, 0x05, 0x0a]).unwrap_err();
        assert_eq!(short.message(), "Unable to parse preferences proto.");
        // (DataStore's own: a value without its case)
        let not_set = decode(&[0x0a, 0x05, 0x0a, 0x01, 0x6b, 0x12, 0x00]).unwrap_err();
        assert_eq!(not_set.message(), "Value not set.");
        assert!(decode(&[0x0a, 0x03, 0x12, 0x01, 0x2a]).is_err());
        assert!(decode(&[0x0b]).is_err());
        assert!(decode(b"{\"json\": true}").is_err());
        let not_utf8 = [0x0a, 0x07, 0x0a, 0x01, 0xff, 0x12, 0x02, 0x08, 0x01];
        assert!(decode(&not_utf8).is_err());
        let serializer = PreferencesSerializer;
        let e = serializer.read_from(&mut &[0x0a, 0x05, 0x0a][..]).unwrap_err();
        assert!(e.is_corruption() && e.is_io_exception());
    }
}
