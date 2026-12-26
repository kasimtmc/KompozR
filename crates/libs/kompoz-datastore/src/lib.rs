//! KompozR's app settings and data store, a KompozR library: Jetpack DataStore (androidx.datastore 1.1+) for
//! KompozR's apps. Small data kept in a file of the app's — its settings, its state, structured data —, read as a
//! flow of the latest durably written value and changed by atomic, serialized read-modify-writes; the file work off
//! the UI thread (the coroutines' workers, Kotlin's `Dispatchers.IO`), each write atomic (a scratch file synced, then
//! renamed over the file).
//!
//! **Preferences DataStore**: typed keys to values, no schema ([`preferences_data_store`], [`Preferences`],
//! [`MutablePreferences`], the keys of [`boolean_preferences_key`] to [`byte_array_preferences_key`]):
//!
//! ```text
//! val DARK = booleanPreferencesKey("dark_theme")
//! val settings = preferencesDataStore("settings")         // the app's, a singleton by name
//!
//! @Composable fun Screen() {
//!     val dark by settings.data.map { it[DARK] ?: false }.collectAsState(false)
//!     val scope = rememberCoroutineScope()
//!     Switch(dark, onCheckedChange = { on -> scope.launch { settings.edit { it[DARK] = on } } })
//! }
//! ```
//!
//! **Typed DataStore**: one value of the app's own type in a file, in the format of a [`Serializer`]
//! ([`DataStoreFactory::create`], [`data_store`]; with the `serde` feature `JsonSerializer`, any serde type as JSON).
//!
//! Read one snapshot with `data().first().await`; collect it in a composable with `collect_as_state(initial)`
//! (DataStore has no composable API of its own: the guide's chapter says the pattern). A corrupted file is replaced
//! by a [`ReplaceFileCorruptionHandler`]'s data; [`DataMigration`]s run before the first read. One store per file
//! (a second is an error), one process (see [`DataStore`]).
//!
//! **Where**: [`data_store_directory`]: Android's `filesDir/datastore` (DataStore's own: the files are compatible both
//! ways, written in DataStore's protocol buffer format), `$XDG_CONFIG_HOME/<app id>/datastore` on Linux,
//! `%APPDATA%\<app id>\datastore` on Windows, `~/Library/Application Support/<app id>/datastore` on macOS, the page's
//! `localStorage` on the web.
//!
//! (stage 20) A KompozR library: the umbrella `kompoz` has it with its feature `datastore` (`kompoz::datastore`, its
//! names in the prelude; `datastore-serde` for the JSON serializer); an app on the crates directly names it once:
//! `kompoz_platform::link_libraries!(kompoz_datastore);`.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(target_os = "android")]
mod android;
mod error;
mod factory;
#[cfg(feature = "serde")]
mod json;
mod location;
mod lock;
mod preferences;
mod proto;
mod serializer;
mod storage;
mod store;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod web;

pub use error::{CorruptionException, DataStoreError};
pub use factory::{
    DataStoreFactory, PreferenceDataStoreFactory, data_store, data_store_with, preferences_data_store,
    preferences_data_store_with,
};
#[cfg(feature = "serde")]
pub use json::JsonSerializer;
pub use location::{data_store_directory, data_store_file, preferences_data_store_file};
pub use preferences::{
    MutablePreferences, PreferenceValue, Preferences, PreferencesKey, PreferencesPair, PreferencesValue,
    boolean_preferences_key, byte_array_preferences_key, double_preferences_key, empty_preferences,
    float_preferences_key, int_preferences_key, long_preferences_key, mutable_preferences_of, preferences_of,
    string_preferences_key, string_set_preferences_key,
};
pub use proto::{PREFERENCES_FILE_EXTENSION, PreferencesSerializer};
pub use serializer::{CorruptionHandler, DataMigration, ReplaceFileCorruptionHandler, Serializer};
pub use store::DataStore;

// (stage 20) The library's installer: on Android the app's files directory, read from its context as the runtime
// starts (the stores' folder is in it); nothing to install elsewhere (the folders are the environment's).
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(target_os = "android")]
    if start.platform == kompoz_platform_sys::library::PlatformKind::Android {
        android::start(start);
    }
    let _ = start;
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-datastore").on_start(start));

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A test's serializer: a string as its UTF-8 bytes, "corrupt" bytes a corruption.
    #[derive(Clone, Copy)]
    pub(crate) struct Text;

    impl Serializer<String> for Text {
        fn default_value(&self) -> String {
            "default".into()
        }
        fn read_from(&self, input: &mut dyn Read) -> Result<String, DataStoreError> {
            let mut s = String::new();
            input.read_to_string(&mut s).map_err(|e| DataStoreError::io("text", &e))?;
            if s == "corrupt" {
                return Err(CorruptionException::new("corrupt text", None).into());
            }
            Ok(s)
        }
        fn write_to(&self, t: &String, output: &mut dyn Write) -> Result<(), DataStoreError> {
            output.write_all(t.as_bytes()).map_err(|e| DataStoreError::io("text", &e))
        }
    }
}
