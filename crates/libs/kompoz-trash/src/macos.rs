//! (stage 21) The trash on macOS ([`FinderTrash`]): `NSFileManager`'s `trashItemAtURL` (the Finder's Move to Trash:
//! the trash of the item's own volume, a name of its own there where it is taken); what the user's trash `~/.Trash`
//! holds listed (each item's size, when it was put there: its `NSURLAddedToDirectoryDateKey`; reading `~/.Trash`
//! needs the app to have Full Disk Access, else the list is an error saying so), deleted for good and emptied.
//! macOS keeps an item's original place only for the Finder ("Put Back", in the trash's `.DS_Store`): an item has no
//! [`TrashItem::original_path`] here and is restored only to a place the app gives ([`TrashFeature::Restore`] isn't
//! available; [`TrashFeature::RestoreTo`] is).
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{TrashBackend, TrashError, TrashFeature, TrashItem};
use objc2_foundation::{NSArray, NSDate, NSFileManager, NSString, NSURL, NSURLAddedToDirectoryDateKey};
use std::path::{Path, PathBuf};

/// The Finder's trash.
pub(crate) struct FinderTrash;

fn url_of(path: &Path) -> objc2::rc::Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

/// The user's trash, `~/.Trash`.
fn trash_dir() -> Result<PathBuf, TrashError> {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".Trash"))
        .ok_or_else(|| TrashError::Failed("no home folder ($HOME)".into()))
}

/// When `path` was put in its folder (`NSURLAddedToDirectoryDateKey`), milliseconds since 1970.
fn added_at(path: &Path) -> Option<i64> {
    let url = url_of(path);
    // SAFETY: the key is Foundation's own constant, valid for the process's life.
    let key = unsafe { NSURLAddedToDirectoryDateKey };
    let values = url.resourceValuesForKeys_error(&NSArray::from_slice(&[key])).ok()?;
    let date = values.objectForKey(key)?.downcast::<NSDate>().ok()?;
    Some((date.timeIntervalSince1970() * 1000.0) as i64)
}

/// What `path` holds in bytes: a file's (or a link's own) length, a folder's of everything in it.
fn size_of(path: &Path) -> Option<u64> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_dir() {
        return Some(meta.len());
    }
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).ok()?.flatten() {
            let Ok(m) = entry.metadata() else { continue };
            if m.is_dir() { stack.push(entry.path()) } else { total += m.len() }
        }
    }
    Some(total)
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

impl FinderTrash {
    fn listed(&self) -> Result<Vec<TrashItem>, TrashError> {
        let dir = trash_dir()?;
        let entries = std::fs::read_dir(&dir).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => TrashError::Failed("no trash yet".into()),
            std::io::ErrorKind::PermissionDenied => {
                TrashError::Failed(format!("{}: the app needs Full Disk Access to read the trash", dir.display()))
            }
            _ => TrashError::Failed(format!("{}: {e}", dir.display())),
        })?;
        let mut items = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".DS_Store" || name == ".localized" {
                continue;
            }
            let path = entry.path();
            items.push(TrashItem {
                id: path.to_string_lossy().into_owned(),
                name,
                original_path: None,
                deleted_at: added_at(&path),
                size: size_of(&path),
                is_directory: std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()),
            });
        }
        Ok(crate::latest_first(items))
    }
}

impl TrashBackend for FinderTrash {
    fn is_available(&self, feature: TrashFeature) -> bool {
        feature != TrashFeature::Restore
    }

    fn move_to_trash(&self, paths: &[PathBuf]) -> Result<(), TrashError> {
        let manager = NSFileManager::defaultManager();
        for path in paths {
            manager.trashItemAtURL_resultingItemURL_error(&url_of(path), None).map_err(|e| {
                // (NSFeatureUnsupportedError: a volume without a trash)
                if e.code() == 3328 {
                    TrashError::NoTrash(path.clone())
                } else {
                    TrashError::Failed(e.localizedDescription().to_string())
                }
            })?;
        }
        Ok(())
    }

    fn items(&self) -> Result<Vec<TrashItem>, TrashError> {
        self.listed()
    }

    fn restore(&self, item: &TrashItem, to: Option<&Path>) -> Result<PathBuf, TrashError> {
        let Some(to) = to else { return Err(TrashError::Unsupported) };
        let from = PathBuf::from(&item.id);
        if std::fs::symlink_metadata(&from).is_err() {
            return Err(TrashError::NoSuchItem(item.id.clone()));
        }
        if std::fs::symlink_metadata(to).is_ok() {
            return Err(TrashError::AlreadyExists(to.to_path_buf()));
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| TrashError::Failed(format!("{}: {e}", parent.display())))?;
        }
        let manager = NSFileManager::defaultManager();
        // (a move across volumes too, as the Finder's)
        manager
            .moveItemAtURL_toURL_error(&url_of(&from), &url_of(to))
            .map_err(|e| TrashError::Failed(e.localizedDescription().to_string()))?;
        Ok(to.to_path_buf())
    }

    fn delete_permanently(&self, items: &[TrashItem]) -> Result<(), TrashError> {
        let dir = trash_dir()?;
        for item in items {
            let path = PathBuf::from(&item.id);
            if !path.starts_with(&dir) || std::fs::symlink_metadata(&path).is_err() {
                return Err(TrashError::NoSuchItem(item.id.clone()));
            }
            remove(&path).map_err(|e| TrashError::Failed(format!("{}: {e}", path.display())))?;
        }
        Ok(())
    }

    fn empty(&self) -> Result<(), TrashError> {
        for item in self.listed()? {
            let path = PathBuf::from(&item.id);
            remove(&path).map_err(|e| TrashError::Failed(format!("{}: {e}", path.display())))?;
        }
        Ok(())
    }
}
