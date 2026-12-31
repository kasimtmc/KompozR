//! (stage 21) Recent files on macOS ([`DocumentController`]): the app's own "Open Recent" list,
//! `NSDocumentController`'s (`noteNewRecentDocumentURL`, `recentDocumentURLs`, `clearRecentDocuments`), on the main
//! thread (AppKit's), the worker waiting for it. macOS has no list every app shares, and none to take one file out
//! of.

#![allow(unsafe_code)]

use crate::{RecentEntry, RecentFile, RecentFilesBackend, RecentFilesError, RecentFilesFeature};
use objc2::MainThreadMarker;
use objc2_app_kit::NSDocumentController;
use objc2_foundation::{NSString, NSURL};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// `work` done on the main thread, this (worker) thread waiting for what it gives.
fn on_main<T: Send + 'static>(
    work: impl FnOnce(MainThreadMarker) -> T + Send + 'static,
) -> Result<T, RecentFilesError> {
    let (tx, rx) = mpsc::channel();
    dispatch2::DispatchQueue::main().exec_async(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            let _ = tx.send(work(mtm));
        }
    });
    rx.recv().map_err(|_| RecentFilesError::Failed("the main thread didn't answer".into()))
}

/// The app's recent documents.
pub(crate) struct DocumentController;

impl RecentFilesBackend for DocumentController {
    fn is_available(&self, feature: RecentFilesFeature) -> bool {
        feature != RecentFilesFeature::Remove
    }

    fn add(&self, entry: &RecentEntry) -> Result<(), RecentFilesError> {
        let path = entry.path.to_string_lossy().into_owned();
        on_main(move |mtm| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path));
            NSDocumentController::sharedDocumentController(mtm).noteNewRecentDocumentURL(&url);
        })
    }

    fn list(&self) -> Result<Vec<RecentFile>, RecentFilesError> {
        let paths = on_main(|mtm| {
            let urls = NSDocumentController::sharedDocumentController(mtm).recentDocumentURLs();
            urls.iter().filter_map(|u| u.path().map(|p| p.to_string())).collect::<Vec<String>>()
        })?;
        Ok(paths
            .into_iter()
            .map(|p| {
                let path = PathBuf::from(p);
                let mime_type = if path.is_dir() {
                    "inode/directory".to_string()
                } else {
                    kompoz_mime::guess_content_type_from_name(&path.to_string_lossy()).unwrap_or_default().to_string()
                };
                RecentFile {
                    path,
                    mime_type,
                    added: None,
                    modified: None,
                    visited: None,
                    applications: Vec::new(),
                    groups: Vec::new(),
                    is_private: false,
                }
            })
            .collect())
    }

    fn remove(&self, _: &Path) -> Result<(), RecentFilesError> {
        Err(RecentFilesError::Unsupported)
    }

    fn clear(&self) -> Result<(), RecentFilesError> {
        on_main(|mtm| {
            // SAFETY: the sender may be none (the action's, called from code).
            unsafe { NSDocumentController::sharedDocumentController(mtm).clearRecentDocuments(None) };
        })
    }
}
