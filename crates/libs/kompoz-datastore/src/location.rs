//! Where an app's stores are: DataStore's `datastore/` folder in the app's own files, found by the app's id on each
//! platform.

use std::path::PathBuf;
use std::sync::RwLock;

/// Android's `Context.getFilesDir()`, as this library's installer read it when the app's runtime started.
static FILES_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// (Android) The app's files directory from now on: its installer's, as the runtime starts.
#[cfg(target_os = "android")]
pub(crate) fn set_files_dir(dir: PathBuf) {
    *FILES_DIR.write().unwrap_or_else(|e| e.into_inner()) = Some(dir);
}

/// The app's id as a folder's name: what would make a path of it (`/`, `\`, `:`…) replaced, never empty or hidden.
fn folder_name(app_id: &str) -> String {
    let mut name: String =
        app_id
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                    '_'
                } else {
                    c
                }
            })
            .collect();
    if name.is_empty() || name.starts_with('.') {
        name.insert_str(0, "app");
    }
    name
}

/// The folder an app's stores are in (KompozR's, DataStore's `datastore/` in the app's own files):
///
/// - Android: `context.filesDir/datastore` (DataStore's own folder: a file of an app's androidx DataStore is this
///   library's, and back);
/// - Linux: `$XDG_CONFIG_HOME/<app id>/datastore` (`~/.config/<app id>/datastore` without it);
/// - Windows: `%APPDATA%\<app id>\datastore`;
/// - macOS: `~/Library/Application Support/<app id>/datastore`;
/// - the web: `datastore`, a name in the page's `localStorage` (under the app's id), not a folder.
///
/// The app's id is `kompoz_platform_sys::system::app_id()`: its reverse-DNS id (`App::id`, `kompoz::app_id!()`),
/// Android's package name. Not made here: a store's first write makes it.
pub fn data_store_directory() -> PathBuf {
    if cfg!(target_os = "android") {
        let set = FILES_DIR.read().unwrap_or_else(|e| e.into_inner()).clone();
        // (before the runtime started, its working directory: the runtime makes the files directory that too)
        let files = set.or_else(|| std::env::current_dir().ok()).unwrap_or_default();
        return files.join("datastore");
    }
    if cfg!(target_family = "wasm") {
        return PathBuf::from("datastore");
    }
    let app = folder_name(&kompoz_platform_sys::system::app_id());
    let var = |v: &str| kompoz_runtime::environment::var_os(v).filter(|s| !s.is_empty()).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library").join("Application Support"))
    } else if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
    };
    // (no home at all: a relative folder, the working directory's)
    base.unwrap_or_default().join(app).join("datastore")
}

/// The file of a typed store named `file_name` in the app's stores' folder ([`data_store_directory`]); DataStore's
/// `Context.dataStoreFile(fileName)`. Use it with [`DataStoreFactory::create`](crate::DataStoreFactory::create); do
/// not use the file outside the store.
///
/// Kotlin: `dataStoreFile(fileName: String): File`
pub fn data_store_file(file_name: &str) -> PathBuf {
    data_store_directory().join(file_name)
}

/// The file of the preferences store `name`: `<name>.preferences_pb` in the app's stores' folder; DataStore's
/// `Context.preferencesDataStoreFile(name)`, what [`preferences_data_store`](crate::preferences_data_store) uses.
///
/// Kotlin: `preferencesDataStoreFile(name: String): File`
pub fn preferences_data_store_file(name: &str) -> PathBuf {
    data_store_file(&format!("{name}.{}", crate::PREFERENCES_FILE_EXTENSION))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apps_id_names_its_folder() {
        assert_eq!(folder_name("dev.kompozr.raf"), "dev.kompozr.raf");
        assert_eq!(folder_name("a/b:c"), "a_b_c");
        assert_eq!(folder_name(""), "app");
        assert_eq!(folder_name(".hidden"), "app.hidden");
    }

    #[test]
    fn the_stores_files_are_in_the_apps_folder() {
        let dir = data_store_directory();
        assert!(dir.ends_with("datastore"));
        assert_eq!(preferences_data_store_file("settings"), dir.join("settings.preferences_pb"));
        assert_eq!(data_store_file("bookmarks.json"), dir.join("bookmarks.json"));
        #[cfg(target_os = "linux")]
        {
            let app = folder_name(&kompoz_platform_sys::system::app_id());
            assert!(dir.ends_with(std::path::Path::new(&app).join("datastore")), "{dir:?}");
        }
    }
}
