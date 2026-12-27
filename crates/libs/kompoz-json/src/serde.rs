//! (feature `serde`) An element as a serde value and back: `Serialize` writes it into any serde format, `Deserialize`
//! reads one from any (a struct of the app's own turned into an element: `serde_json::from_value` isn't needed, a
//! serde format's deserializer gives an element). A number goes to serde as an `i64` or a `u64` where it is an integer
//! that fits one, an `f64` otherwise (serde has no number of any size); a number from serde is written as Kotlin
//! writes it (`1.0` for a float).

use crate::element::{JsonArray, JsonElement, JsonObject, JsonPrimitive};
use crate::number;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};
use std::fmt;

impl Serialize for JsonPrimitive {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.is_null() {
            return s.serialize_unit();
        }
        if self.is_string() {
            return s.serialize_str(self.as_str());
        }
        let text = self.as_str();
        match text {
            "true" => return s.serialize_bool(true),
            "false" => return s.serialize_bool(false),
            _ => {}
        }
        if let Some(n) = number::parse_long(text).filter(|_| !text.contains(['.', 'e', 'E'])) {
            return s.serialize_i64(n);
        }
        if let Ok(n) = text.parse::<u64>() {
            return s.serialize_u64(n);
        }
        s.serialize_f64(number::parse_double(text).unwrap_or(f64::NAN))
    }
}

impl Serialize for JsonObject {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.len()))?;
        for (k, v) in self.iter() {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

impl Serialize for JsonArray {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(self.len()))?;
        for v in self.iter() {
            seq.serialize_element(v)?;
        }
        seq.end()
    }
}

impl Serialize for JsonElement {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            JsonElement::Primitive(p) => p.serialize(s),
            JsonElement::Object(o) => o.serialize(s),
            JsonElement::Array(a) => a.serialize(s),
        }
    }
}

struct ElementVisitor;

impl<'de> Visitor<'de> for ElementVisitor {
    type Value = JsonElement;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_bool<E: de::Error>(self, v: bool) -> Result<JsonElement, E> {
        Ok(v.into())
    }
    fn visit_i64<E: de::Error>(self, v: i64) -> Result<JsonElement, E> {
        Ok(v.into())
    }
    fn visit_u64<E: de::Error>(self, v: u64) -> Result<JsonElement, E> {
        Ok(v.into())
    }
    fn visit_i128<E: de::Error>(self, v: i128) -> Result<JsonElement, E> {
        Ok(v.into())
    }
    fn visit_u128<E: de::Error>(self, v: u128) -> Result<JsonElement, E> {
        Ok(v.into())
    }
    fn visit_f64<E: de::Error>(self, v: f64) -> Result<JsonElement, E> {
        Ok(v.into())
    }
    fn visit_str<E: de::Error>(self, v: &str) -> Result<JsonElement, E> {
        Ok(v.into())
    }
    fn visit_string<E: de::Error>(self, v: String) -> Result<JsonElement, E> {
        Ok(v.into())
    }
    fn visit_unit<E: de::Error>(self) -> Result<JsonElement, E> {
        Ok(crate::JsonNull)
    }
    fn visit_none<E: de::Error>(self) -> Result<JsonElement, E> {
        Ok(crate::JsonNull)
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<JsonElement, D::Error> {
        JsonElement::deserialize(d)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<JsonElement, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(item) = seq.next_element::<JsonElement>()? {
            items.push(item);
        }
        Ok(JsonElement::Array(JsonArray::from_vec(items)))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<JsonElement, A::Error> {
        let mut members = crate::element::Members::default();
        while let Some((k, v)) = map.next_entry::<String, JsonElement>()? {
            members.put(&k, v);
        }
        Ok(JsonElement::Object(JsonObject::from_members(members)))
    }
}

impl<'de> Deserialize<'de> for JsonElement {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<JsonElement, D::Error> {
        d.deserialize_any(ElementVisitor)
    }
}

impl<'de> Deserialize<'de> for JsonObject {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<JsonObject, D::Error> {
        match JsonElement::deserialize(d)? {
            JsonElement::Object(o) => Ok(o),
            other => Err(de::Error::custom(format!("expected a JSON object, had {other}"))),
        }
    }
}

impl<'de> Deserialize<'de> for JsonArray {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<JsonArray, D::Error> {
        match JsonElement::deserialize(d)? {
            JsonElement::Array(a) => Ok(a),
            other => Err(de::Error::custom(format!("expected a JSON array, had {other}"))),
        }
    }
}
