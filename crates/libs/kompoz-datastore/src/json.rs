//! (feature `serde`) A ready serializer of serde's types: a typed store of the app's own structures, kept as JSON.

use crate::{CorruptionException, DataStoreError, Serializer};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::{Read, Write};
use std::marker::PhantomData;
use std::sync::Arc;

/// A [`Serializer`] of any serde type, its file JSON (serde_json): what a typed store of the app's own structures
/// takes (bookmarks, recent folders), `#[derive(Serialize, Deserialize)]` on them. Bytes that aren't the type's JSON
/// are a corruption (a store's corruption handler replaces them); a field added with `#[serde(default)]` reads older
/// files. The file is written compact (no indentation).
///
/// ```ignore
/// #[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
/// struct Places { bookmarks: Vec<String>, recent: Vec<String> }
///
/// let places = data_store("places.json", JsonSerializer::new(Places::default));
/// ```
pub struct JsonSerializer<T> {
    default_value: Arc<dyn Fn() -> T + Send + Sync>,
    _type: PhantomData<fn() -> T>,
}

impl<T> JsonSerializer<T> {
    /// A serializer whose data without a file is what `default_value` gives.
    pub fn new(default_value: impl Fn() -> T + Send + Sync + 'static) -> JsonSerializer<T> {
        JsonSerializer { default_value: Arc::new(default_value), _type: PhantomData }
    }
}

impl<T: Default + 'static> Default for JsonSerializer<T> {
    /// The type's default as its data without a file.
    fn default() -> JsonSerializer<T> {
        JsonSerializer::new(T::default)
    }
}

impl<T> Clone for JsonSerializer<T> {
    fn clone(&self) -> Self {
        JsonSerializer { default_value: self.default_value.clone(), _type: PhantomData }
    }
}

impl<T: Serialize + DeserializeOwned + 'static> Serializer<T> for JsonSerializer<T> {
    fn default_value(&self) -> T {
        (self.default_value)()
    }

    fn read_from(&self, input: &mut dyn Read) -> Result<T, DataStoreError> {
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes).map_err(|e| DataStoreError::io("reading the JSON", &e))?;
        serde_json::from_slice(&bytes).map_err(|e| {
            DataStoreError::Corruption(CorruptionException::new("Unable to parse the JSON.", Some(e.to_string())))
        })
    }

    fn write_to(&self, t: &T, output: &mut dyn Write) -> Result<(), DataStoreError> {
        serde_json::to_writer(output, t).map_err(|e| {
            if e.is_io() {
                DataStoreError::Io { message: format!("writing the JSON: {e}"), kind: std::io::ErrorKind::Other }
            } else {
                // (a type serde can't write as JSON: a map with keys that aren't strings — the app's to fix)
                DataStoreError::IllegalState(format!("the data can't be written as JSON: {e}"))
            }
        })
    }
}
