//! How stores are made: the factories (a store of a file given), and the app's singletons by name (Kotlin's property
//! delegates `preferencesDataStore(name)` and `dataStore(fileName, serializer)`).

use crate::{
    DataMigration, DataStore, DataStoreError, Preferences, PreferencesSerializer, ReplaceFileCorruptionHandler,
    Serializer,
};
use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The factory of typed stores (DataStore's `DataStoreFactory`).
#[derive(Clone, Copy, Debug)]
pub struct DataStoreFactory;

impl DataStoreFactory {
    /// A store of `T` in the file `produce_file` gives (called as the store first reads or writes:
    /// [`data_store_file`](crate::data_store_file)`("bookmarks.json")` for the app's own folder), in the format of
    /// `serializer`; `corruption_handler` replaces a corrupted file's data (none: the read fails), `migrations` run
    /// before the first read gives its data. Keep it as the file's one store (a singleton: [`data_store`] makes one by
    /// name).
    ///
    /// Kotlin: `DataStoreFactory.create(serializer: Serializer<T>, corruptionHandler: ReplaceFileCorruptionHandler<T>? = null, migrations: List<DataMigration<T>> = listOf(), produceFile: () -> File)`
    pub fn create<T: Clone + PartialEq + Send + Sync + 'static>(
        serializer: impl Serializer<T>,
        corruption_handler: Option<ReplaceFileCorruptionHandler<T>>,
        migrations: Vec<Arc<dyn DataMigration<T>>>,
        produce_file: impl Fn() -> PathBuf + Send + Sync + 'static,
    ) -> DataStore<T> {
        DataStore::new(
            Box::new(serializer),
            corruption_handler.map(|h| Box::new(h) as Box<dyn crate::CorruptionHandler<T>>),
            migrations,
            Box::new(produce_file),
            None,
        )
    }
}

/// The factory of preferences stores (DataStore's `PreferenceDataStoreFactory`).
#[derive(Clone, Copy, Debug)]
pub struct PreferenceDataStoreFactory;

impl PreferenceDataStoreFactory {
    /// A preferences store in the file `produce_file` gives, which must have the extension `preferences_pb`
    /// ([`preferences_data_store_file`](crate::preferences_data_store_file)`("settings")`: else its first read or
    /// write fails with [`DataStoreError::IllegalState`], as DataStore's check); `corruption_handler` and
    /// `migrations` as [`DataStoreFactory::create`]'s. Keep it as the file's one store ([`preferences_data_store`]
    /// makes one by name).
    ///
    /// Kotlin: `PreferenceDataStoreFactory.create(corruptionHandler: ReplaceFileCorruptionHandler<Preferences>? = null, migrations: List<DataMigration<Preferences>> = listOf(), produceFile: () -> File)`
    pub fn create(
        corruption_handler: Option<ReplaceFileCorruptionHandler<Preferences>>,
        migrations: Vec<Arc<dyn DataMigration<Preferences>>>,
        produce_file: impl Fn() -> PathBuf + Send + Sync + 'static,
    ) -> DataStore<Preferences> {
        DataStore::new(
            Box::new(PreferencesSerializer),
            corruption_handler.map(|h| Box::new(h) as Box<dyn crate::CorruptionHandler<Preferences>>),
            migrations,
            Box::new(produce_file),
            Some(check_preferences_file),
        )
    }
}

/// DataStore's check of a preferences store's file: its extension.
fn check_preferences_file(file: &std::path::Path) -> Result<(), DataStoreError> {
    if file.extension().is_some_and(|e| e == crate::PREFERENCES_FILE_EXTENSION) {
        Ok(())
    } else {
        Err(DataStoreError::IllegalState(format!(
            "File extension for file: {} does not match required extension for Preferences file: {}",
            file.display(),
            crate::PREFERENCES_FILE_EXTENSION
        )))
    }
}

/// The app's stores made by name (the delegates' singletons), by their files' names.
static SINGLETONS: Mutex<Option<HashMap<String, Box<dyn Any + Send + Sync>>>> = Mutex::new(None);

/// The store `key` names, made by `make` the first time.
fn singleton<T: Send + Sync + 'static>(key: String, make: impl FnOnce() -> DataStore<T>) -> DataStore<T> {
    let mut singletons = SINGLETONS.lock().unwrap_or_else(|e| e.into_inner());
    let singletons = singletons.get_or_insert_with(HashMap::new);
    if let Some(store) = singletons.get(&key) {
        return match store.downcast_ref::<DataStore<T>>() {
            Some(store) => store.clone(),
            None => panic!(
                "kompoz-datastore: the store {key:?} is already a store of another type: one file, one store (a \
                 DataStore of one type)"
            ),
        };
    }
    let store = make();
    singletons.insert(key, Box::new(store.clone()));
    store
}

/// The app's preferences store `name`: its file `<name>.preferences_pb` in the app's stores' folder
/// ([`preferences_data_store_file`](crate::preferences_data_store_file)), the same store each time it is asked for
/// (in any thread, any composition: DataStore's `preferencesDataStore` delegate, a singleton). Ask for it anywhere,
/// a composable's body too (`val dataStore = preferencesDataStore("settings")`): it is made once.
///
/// ```text
/// val DARK = booleanPreferencesKey("dark_theme")
/// val settings = preferencesDataStore("settings")
/// val dark by settings.data.map { it[DARK] ?: false }.collectAsState(false)
/// scope.launch { settings.edit { it[DARK] = !dark } }
/// ```
pub fn preferences_data_store(name: &str) -> DataStore<Preferences> {
    preferences_data_store_with(name, None, Vec::new())
}

/// [`preferences_data_store`] with its corruption handler and migrations (taken when the store is made, its first
/// call: later calls give that store).
///
/// Kotlin: `preferencesDataStore(name: String, corruptionHandler: ReplaceFileCorruptionHandler<Preferences>? = null, produceMigrations: List<DataMigration<Preferences>> = listOf())`
pub fn preferences_data_store_with(
    name: &str,
    corruption_handler: Option<ReplaceFileCorruptionHandler<Preferences>>,
    produce_migrations: Vec<Arc<dyn DataMigration<Preferences>>>,
) -> DataStore<Preferences> {
    let file = format!("{name}.{}", crate::PREFERENCES_FILE_EXTENSION);
    let n = name.to_string();
    singleton(file, move || {
        PreferenceDataStoreFactory::create(corruption_handler, produce_migrations, move || {
            crate::preferences_data_store_file(&n)
        })
    })
}

/// The app's typed store in the file `file_name` of the app's stores' folder
/// ([`data_store_file`](crate::data_store_file)), in `serializer`'s format: the same store each time it is asked for
/// (DataStore's `dataStore(fileName, serializer)` delegate, a singleton; the serializer of its first call). Asking for
/// it again as a store of another type is a programming error (a panic: one file, one store).
pub fn data_store<T: Clone + PartialEq + Send + Sync + 'static>(
    file_name: &str,
    serializer: impl Serializer<T>,
) -> DataStore<T> {
    data_store_with(file_name, serializer, None, Vec::new())
}

/// [`data_store`] with its corruption handler and migrations (taken when the store is made).
///
/// Kotlin: `dataStore(fileName: String, serializer: Serializer<T>, corruptionHandler: ReplaceFileCorruptionHandler<T>? = null, produceMigrations: List<DataMigration<T>> = listOf())`
pub fn data_store_with<T: Clone + PartialEq + Send + Sync + 'static>(
    file_name: &str,
    serializer: impl Serializer<T>,
    corruption_handler: Option<ReplaceFileCorruptionHandler<T>>,
    produce_migrations: Vec<Arc<dyn DataMigration<T>>>,
) -> DataStore<T> {
    let n = file_name.to_string();
    singleton(file_name.to_string(), move || {
        DataStoreFactory::create(serializer, corruption_handler, produce_migrations, move || crate::data_store_file(&n))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preferences_file_has_its_extension() {
        assert!(check_preferences_file(std::path::Path::new("/a/settings.preferences_pb")).is_ok());
        let e = check_preferences_file(std::path::Path::new("/a/settings.json")).unwrap_err();
        assert!(matches!(e, DataStoreError::IllegalState(_)));
        assert!(e.to_string().contains("does not match required extension"));
    }

    #[test]
    fn a_stores_name_gives_the_same_store() {
        let a = preferences_data_store("kompoz-unit-singleton");
        let b = preferences_data_store_with("kompoz-unit-singleton", None, Vec::new());
        assert_eq!(a, b);
        assert_ne!(a, preferences_data_store("kompoz-unit-other"));
        let typed = data_store("kompoz-unit-typed.pb", crate::tests::Text);
        assert_eq!(typed, data_store("kompoz-unit-typed.pb", crate::tests::Text));
        let wrong = std::panic::catch_unwind(|| {
            let _: DataStore<Preferences> = data_store("kompoz-unit-typed.pb", PreferencesSerializer);
        });
        assert!(wrong.is_err());
    }
}
