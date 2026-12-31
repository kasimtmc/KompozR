//! The serializers kotlinx has built in (`Int.serializer()`, `String.serializer()`, `ListSerializer`, `MapSerializer`,
//! the elements' …) as Rust's types have them: the numbers (an integer as written; a float as its shortest text),
//! `bool`, `char`, `String`, `Option` (nullable: `None` is `null`), the boxes, the lists and sets (arrays; the Kotlin
//! syntax's `KtSet` and mutable collections too), the maps (objects: a key is a primitive's text; `KtMap` too), the
//! elements (as they are), and as their text the paths and socket addresses (as serde writes them).

use super::{JsonDecoder, JsonEncoder, Serializable, SerializationException, literal};
use crate::element::{JsonArray, JsonElement, JsonObject, JsonPrimitive, Members};
use crate::number;
use kompoz_runtime::kt::{KtMap, KtSet, MutableList, MutableMap, MutableSet};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hash};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// `text` as a `u64`: an integer of any size that fits (kotlinx's `long` reading, an exponent allowed where it stays
/// an integer).
fn parse_u64(text: &str) -> Option<u64> {
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        return text.parse().ok();
    }
    number::parse_long(text).and_then(|n| u64::try_from(n).ok())
}

macro_rules! signed {
    ($($t:ty, $what:literal;)*) => {$(
        impl Serializable for $t {
            fn serialize(&self, _: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
                Ok(literal(self.to_string()))
            }
            fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<$t, SerializationException> {
                let text = decoder.literal(element, concat!("a number (", $what, ")"))?;
                number::parse_long(text)
                    .and_then(|n| <$t>::try_from(n).ok())
                    .ok_or_else(|| decoder.error(format!(concat!("Failed to parse literal '{}' as ", $what, " value"), text)))
            }
        }
    )*};
}

macro_rules! unsigned {
    ($($t:ty, $what:literal;)*) => {$(
        impl Serializable for $t {
            fn serialize(&self, _: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
                Ok(literal(self.to_string()))
            }
            fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<$t, SerializationException> {
                let text = decoder.literal(element, concat!("a number (", $what, ")"))?;
                parse_u64(text)
                    .and_then(|n| <$t>::try_from(n).ok())
                    .ok_or_else(|| decoder.error(format!(concat!("Failed to parse literal '{}' as ", $what, " value"), text)))
            }
        }
    )*};
}

signed! {
    i8, "a byte";
    i16, "a short";
    i32, "an int";
    i64, "a long";
    isize, "an isize";
}

unsigned! {
    u8, "a UByte";
    u16, "a UShort";
    u32, "a UInt";
    u64, "a ULong";
    usize, "a usize";
}

impl Serializable for f64 {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encoder.encode_double(*self)
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<f64, SerializationException> {
        let text = decoder.literal(element, "a number (a double)")?;
        number::parse_double(text)
            .filter(|d| d.is_finite() || decoder.json.allow_special_floating_point_values)
            .ok_or_else(|| decoder.error(format!("Failed to parse literal '{text}' as a double value")))
    }
}

impl Serializable for f32 {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encoder.encode_float(*self)
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<f32, SerializationException> {
        let text = decoder.literal(element, "a number (a float)")?;
        number::parse_float(text)
            .filter(|f| f.is_finite() || decoder.json.allow_special_floating_point_values)
            .ok_or_else(|| decoder.error(format!("Failed to parse literal '{text}' as a float value")))
    }
}

impl Serializable for bool {
    fn serialize(&self, _: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        Ok(literal(if *self { "true" } else { "false" }))
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<bool, SerializationException> {
        match decoder.literal(element, "a boolean")? {
            "true" => Ok(true),
            "false" => Ok(false),
            text => Err(decoder.error(format!("Failed to parse literal '{text}' as a boolean value"))),
        }
    }
}

impl Serializable for String {
    fn serialize(&self, _: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        Ok(JsonElement::Primitive(JsonPrimitive::string(self.as_str())))
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<String, SerializationException> {
        decoder.string(element).map(str::to_string)
    }
}

impl Serializable for char {
    fn serialize(&self, _: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        Ok(JsonElement::Primitive(JsonPrimitive::from(*self)))
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<char, SerializationException> {
        let text = decoder.string(element)?;
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Ok(c),
            _ => Err(decoder.error(format!("Expected a single char, but had \"{text}\""))),
        }
    }
}

impl<T: Serializable> Serializable for Option<T> {
    const IS_NULLABLE: bool = true;
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        match self {
            Some(v) => v.serialize(encoder),
            None => Ok(crate::JsonNull),
        }
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<Option<T>, SerializationException> {
        if element.is_null() { Ok(None) } else { T::deserialize(decoder, element).map(Some) }
    }
    fn coerces(decoder: &JsonDecoder<'_>, element: &JsonElement) -> bool {
        !element.is_null() && T::coerces(decoder, element)
    }
}

macro_rules! boxes {
    ($($b:ident),*) => {$(
        impl<T: Serializable> Serializable for $b<T> {
            const IS_NULLABLE: bool = T::IS_NULLABLE;
            fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
                (**self).serialize(encoder)
            }
            fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<$b<T>, SerializationException> {
                T::deserialize(decoder, element).map($b::new)
            }
            fn coerces(decoder: &JsonDecoder<'_>, element: &JsonElement) -> bool {
                T::coerces(decoder, element)
            }
        }
    )*};
}

boxes!(Box, Rc, Arc);

/// `items` as an array.
fn encode_items<'v, T: Serializable + 'v>(
    encoder: &mut JsonEncoder<'_>,
    items: impl IntoIterator<Item = &'v T>,
) -> Result<JsonElement, SerializationException> {
    let items = items.into_iter().map(|v| v.serialize(encoder)).collect::<Result<Vec<_>, _>>()?;
    Ok(JsonElement::Array(JsonArray::from_vec(items)))
}

/// `element`'s items, an array's, each read as a `T`.
fn decode_items<T: Serializable>(
    decoder: &mut JsonDecoder<'_>,
    element: &JsonElement,
    what: &str,
) -> Result<Vec<T>, SerializationException> {
    let Some(array) = element.as_array() else {
        return Err(decoder
            .error(format!("Expected JsonArray, but had {} as the serialized body of {what}", super::shown(element))));
    };
    array.iter().enumerate().map(|(i, v)| decoder.decode_item::<T>(i, v)).collect()
}

impl<T: Serializable> Serializable for Vec<T> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_items(encoder, self)
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<Vec<T>, SerializationException> {
        decode_items(decoder, element, "a list")
    }
}

impl<T: Serializable> Serializable for VecDeque<T> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_items(encoder, self)
    }
    fn deserialize(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
    ) -> Result<VecDeque<T>, SerializationException> {
        Ok(decode_items(decoder, element, "a list")?.into())
    }
}

impl<T: Serializable, const N: usize> Serializable for [T; N] {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_items(encoder, self)
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<[T; N], SerializationException> {
        let items = decode_items::<T>(decoder, element, "an array")?;
        let len = items.len();
        items.try_into().map_err(|_| decoder.error(format!("Expected an array of {N} items, but had {len}")))
    }
}

impl<T: Serializable + Ord> Serializable for BTreeSet<T> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_items(encoder, self)
    }
    fn deserialize(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
    ) -> Result<BTreeSet<T>, SerializationException> {
        Ok(decode_items(decoder, element, "a set")?.into_iter().collect())
    }
}

impl<T: Serializable + Eq + Hash, S: BuildHasher + Default> Serializable for HashSet<T, S> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_items(encoder, self)
    }
    fn deserialize(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
    ) -> Result<HashSet<T, S>, SerializationException> {
        Ok(decode_items(decoder, element, "a set")?.into_iter().collect())
    }
}

/// `entries` as an object, each key a primitive's text (kotlinx's map of primitive keys; serde_json's quoted keys).
fn encode_entries<'v, K: Serializable + 'v, V: Serializable + 'v>(
    encoder: &mut JsonEncoder<'_>,
    entries: impl IntoIterator<Item = (&'v K, &'v V)>,
) -> Result<JsonElement, SerializationException> {
    let mut members = Members::default();
    for (k, v) in entries {
        let key = match k.serialize(encoder)? {
            JsonElement::Primitive(p) if !p.is_null() => p.content(),
            other => {
                return Err(SerializationException::new(format!(
                    "Value of type '{}' can't be used in JSON as a key in the map. It should have either primitive or enum kind, but its element is {}",
                    std::any::type_name::<K>(),
                    super::shown(&other)
                )));
            }
        };
        members.put(&key, v.serialize(encoder)?);
    }
    Ok(JsonElement::Object(JsonObject::from_members(members)))
}

/// `element`'s members, an object's, each key read as a `K` and value as a `V`.
fn decode_entries<K: Serializable, V: Serializable>(
    decoder: &mut JsonDecoder<'_>,
    element: &JsonElement,
) -> Result<Vec<(K, V)>, SerializationException> {
    let Some(object) = element.as_object() else {
        return Err(decoder
            .error(format!("Expected JsonObject, but had {} as the serialized body of a map", super::shown(element))));
    };
    object.iter().map(|(k, v)| Ok((decoder.decode_map_key::<K>(k)?, decoder.decode_member::<V>(k, v)?))).collect()
}

impl<K: Serializable + Eq + Hash, V: Serializable, S: BuildHasher + Default> Serializable for HashMap<K, V, S> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_entries(encoder, self)
    }
    fn deserialize(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
    ) -> Result<HashMap<K, V, S>, SerializationException> {
        Ok(decode_entries(decoder, element)?.into_iter().collect())
    }
}

impl<K: Serializable + Ord, V: Serializable> Serializable for BTreeMap<K, V> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_entries(encoder, self)
    }
    fn deserialize(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
    ) -> Result<BTreeMap<K, V>, SerializationException> {
        Ok(decode_entries(decoder, element)?.into_iter().collect())
    }
}

// ---- the Kotlin syntax's collections (kompoz-runtime's) ----

/// Kotlin's `Set` (`setOf`): an array, its elements in their order.
impl<T: Serializable + PartialEq> Serializable for KtSet<T> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_items(encoder, self)
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<KtSet<T>, SerializationException> {
        Ok(decode_items(decoder, element, "a set")?.into_iter().collect())
    }
}

/// Kotlin's `Map` (`mapOf`): an object, its entries in their order.
impl<K: Serializable + PartialEq, V: Serializable> Serializable for KtMap<K, V> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_entries(encoder, self.as_slice().iter().map(|(k, v)| (k, v)))
    }
    fn deserialize(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
    ) -> Result<KtMap<K, V>, SerializationException> {
        Ok(decode_entries(decoder, element)?.into_iter().collect())
    }
}

/// Kotlin's `MutableList` (`mutableListOf`): an array; read back as a list of its own.
impl<T: Serializable + Clone + 'static> Serializable for MutableList<T> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encode_items(encoder, &self.to_vec())
    }
    fn deserialize(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
    ) -> Result<MutableList<T>, SerializationException> {
        Ok(decode_items(decoder, element, "a list")?.into())
    }
}

/// Kotlin's `MutableSet` (`mutableSetOf`): an array, its elements in their order.
impl<T: Serializable + PartialEq + Clone + 'static> Serializable for MutableSet<T> {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        let items: Vec<T> = self.into_iter().collect();
        encode_items(encoder, &items)
    }
    fn deserialize(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
    ) -> Result<MutableSet<T>, SerializationException> {
        Ok(decode_items(decoder, element, "a set")?.into_iter().collect())
    }
}

/// Kotlin's `MutableMap` (`mutableMapOf`): an object, its entries in their order.
impl<K: Serializable + PartialEq + Clone + 'static, V: Serializable + Clone + 'static> Serializable
    for MutableMap<K, V>
{
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        let entries: Vec<(K, V)> = self.into_iter().collect();
        encode_entries(encoder, entries.iter().map(|(k, v)| (k, v)))
    }
    fn deserialize(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
    ) -> Result<MutableMap<K, V>, SerializationException> {
        Ok(decode_entries(decoder, element)?.into_iter().collect())
    }
}

impl Serializable for JsonElement {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        if !encoder.json.allow_special_floating_point_values
            && let Some(special) = crate::format::special_number(self)
        {
            return Err(SerializationException::new(crate::format::special_number_message(&special)));
        }
        Ok(self.clone())
    }
    fn deserialize(_: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<JsonElement, SerializationException> {
        Ok(element.clone())
    }
    fn coerces(_: &JsonDecoder<'_>, _: &JsonElement) -> bool {
        false
    }
}

macro_rules! element_kind {
    ($($t:ident, $as:ident;)*) => {$(
        impl Serializable for $t {
            fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
                JsonElement::from(self.clone()).serialize(encoder)
            }
            fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<$t, SerializationException> {
                element.$as().cloned().ok_or_else(|| {
                    decoder.error(format!(concat!("Expected ", stringify!($t), ", but had {} instead"), super::shown(element)))
                })
            }
        }
    )*};
}

element_kind! {
    JsonObject, as_object;
    JsonArray, as_array;
    JsonPrimitive, as_primitive;
}

/// A value written as its text (`Display`) and read back from it (`FromStr`), as serde writes these for a
/// human-readable format.
macro_rules! as_text {
    ($($t:ty, $what:literal;)*) => {$(
        impl Serializable for $t {
            fn serialize(&self, _: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
                Ok(JsonElement::Primitive(JsonPrimitive::string(self.to_string())))
            }
            fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<$t, SerializationException> {
                let text = decoder.string(element)?;
                text.parse().map_err(|_| decoder.error(format!(concat!("'{}' is not ", $what), text)))
            }
        }
    )*};
}

as_text! {
    IpAddr, "an IP address";
    Ipv4Addr, "an IPv4 address";
    Ipv6Addr, "an IPv6 address";
    SocketAddr, "a socket address";
    SocketAddrV4, "an IPv4 socket address";
    SocketAddrV6, "an IPv6 socket address";
}

impl Serializable for PathBuf {
    /// Its text; a path that isn't UTF-8 can't be written (serde's "path contains invalid UTF-8 characters").
    fn serialize(&self, _: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        match self.to_str() {
            Some(s) => Ok(JsonElement::Primitive(JsonPrimitive::string(s))),
            None => Err(SerializationException::new("path contains invalid UTF-8 characters")),
        }
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<PathBuf, SerializationException> {
        decoder.string(element).map(PathBuf::from)
    }
}
