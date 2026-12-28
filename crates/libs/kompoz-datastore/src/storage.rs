//! Where a store's bytes live and how they are read and written: a file, written atomically (a scratch file beside
//! it, synced, renamed over it: DataStore's `FileStorage`), or on the web the page's `localStorage`; and the rule that
//! one file has one active store (DataStore's `activeFiles`).

use crate::{DataStoreError, Serializer};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The files active stores have (their absolute paths, or the web's keys): a second store on one is refused.
static ACTIVE: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// A store's place: its file, registered as active until it is dropped.
#[derive(Debug)]
pub(crate) struct Place {
    pub(crate) path: PathBuf,
    key: String,
}

impl Place {
    /// `path`'s place, registered: an error if another store has it.
    pub(crate) fn claim(path: PathBuf) -> Result<Place, DataStoreError> {
        let path = absolute(&path);
        let key = backend::key(&path);
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if !active.get_or_insert_with(HashSet::new).insert(key.clone()) {
            return Err(DataStoreError::IllegalState(format!(
                "There are multiple DataStores active for the same file: {}. You should either maintain your \
                 DataStore as a singleton or confirm that there is no two DataStore's active on the same file (by \
                 confirming that the scope is cancelled).",
                path.display()
            )));
        }
        Ok(Place { path, key })
    }

    /// The data in the file: the serializer's default where there is none.
    pub(crate) fn read<T: 'static>(&self, serializer: &dyn Serializer<T>) -> Result<T, DataStoreError> {
        match backend::read(self)? {
            Some(bytes) => serializer.read_from(&mut &bytes[..]),
            None => Ok(serializer.default_value()),
        }
    }

    /// `value` written in the file's place, atomically.
    pub(crate) fn write<T: 'static>(&self, serializer: &dyn Serializer<T>, value: &T) -> Result<(), DataStoreError> {
        backend::write(self, serializer, value)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = active.as_mut() {
            active.remove(&self.key);
        }
    }
}

/// `path` made absolute against the current directory, its `.` and `..` resolved by name (DataStore's
/// `canonicalFile`, without needing the file to exist: the same file named two ways is one store's).
fn absolute(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(path)).unwrap_or_else(|_| path.to_path_buf())
    };
    let mut out = PathBuf::new();
    for part in joined.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    // (a parent that exists resolved through its links, as canonicalFile does: the same file by a linked folder)
    match (out.parent(), out.file_name()) {
        (Some(parent), Some(name)) => match std::fs::canonicalize(parent) {
            Ok(parent) => parent.join(name),
            Err(_) => out,
        },
        _ => out,
    }
}

/// Files on the disk.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
mod backend {
    use super::Place;
    use crate::{DataStoreError, Serializer};
    use std::fs::{self, File};
    use std::io::{BufWriter, ErrorKind};
    use std::path::{Path, PathBuf};

    pub(super) fn key(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    /// The file's bytes; none if there is no file.
    pub(super) fn read(place: &Place) -> Result<Option<Vec<u8>>, DataStoreError> {
        match fs::read(&place.path) {
            Ok(bytes) => Ok(Some(bytes)),
            // (no file — none at its path, or a part of its path not a folder: Java's FileNotFoundException, which
            // DataStore reads as no data —; but one made meanwhile is read again, and a file there that can't be read
            // is an error)
            Err(e) if e.kind() == ErrorKind::NotFound || e.kind() == ErrorKind::NotADirectory => {
                if place.path.exists() {
                    fs::read(&place.path)
                        .map(Some)
                        .map_err(|e| DataStoreError::io(&format!("{}", place.path.display()), &e))
                } else {
                    Ok(None)
                }
            }
            Err(e) => Err(DataStoreError::io(&format!("{}", place.path.display()), &e)),
        }
    }

    /// The scratch file a write goes to first (DataStore's: the file's name and `.tmp`).
    fn scratch(path: &Path) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(".tmp");
        PathBuf::from(name)
    }

    /// `value` written to the scratch file, synced to the disk, then renamed over the file (atomic: a reader, or a
    /// crash, sees the old data or the new, never a part), the directory synced after (the rename itself durable,
    /// where the system lets a directory be synced). On a failure the scratch file is removed and the file is as it
    /// was.
    pub(super) fn write<T: 'static>(
        place: &Place,
        serializer: &dyn Serializer<T>,
        value: &T,
    ) -> Result<(), DataStoreError> {
        let path = &place.path;
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|e| {
                DataStoreError::io(&format!("Unable to create parent directories of {}", path.display()), &e)
            })?;
        }
        let scratch = scratch(path);
        let written = (|| {
            let file = File::create(&scratch).map_err(|e| DataStoreError::io(&format!("{}", scratch.display()), &e))?;
            let mut out = BufWriter::new(file);
            serializer.write_to(value, &mut out)?;
            let file =
                out.into_inner().map_err(|e| DataStoreError::io(&format!("{}", scratch.display()), e.error()))?;
            file.sync_all().map_err(|e| DataStoreError::io(&format!("{}", scratch.display()), &e))?;
            drop(file);
            fs::rename(&scratch, path).map_err(|e| {
                DataStoreError::io(
                    &format!(
                        "Unable to rename {} to {}. This likely means that there are multiple instances of DataStore \
                         for this file. Ensure that you are only creating a single instance of datastore for this file",
                        scratch.display(),
                        path.display()
                    ),
                    &e,
                )
            })
        })();
        if written.is_err() {
            let _ = fs::remove_file(&scratch);
            return written;
        }
        #[cfg(unix)]
        if let Some(parent) = path.parent() {
            let _ = File::open(parent).and_then(|d| d.sync_all());
        }
        Ok(())
    }
}

/// The page's `localStorage` (datastore.js): a file's bytes under its key, which has the app's id (one origin may
/// serve several apps).
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod backend {
    use super::Place;
    use crate::web::sys;
    use crate::{DataStoreError, Serializer};
    use std::path::Path;

    pub(super) fn key(path: &Path) -> String {
        format!("kompoz-datastore:{}:{}", kompoz_platform_sys::system::app_id(), path.to_string_lossy())
    }

    pub(super) fn read(place: &Place) -> Result<Option<Vec<u8>>, DataStoreError> {
        sys::get(&place.key)
    }

    pub(super) fn write<T: 'static>(
        place: &Place,
        serializer: &dyn Serializer<T>,
        value: &T,
    ) -> Result<(), DataStoreError> {
        let mut bytes = Vec::new();
        serializer.write_to(value, &mut bytes)?;
        sys::set(&place.key, &bytes)
    }
}
