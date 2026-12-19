//! (stage 19) macOS's desktop services for kompoz-ui (folders watched are kompoz-folder-watch's): the user's folders
//! (`NSFileManager`'s, a sandboxed app's its container's), files shown selected in Finder (`NSWorkspace`'s
//! `activateFileViewerSelectingURLs`) and links and files opened (`openURL`).

use kompoz_ui::shell::{ShellAnswer, ShellBackend, ShellError};
use kompoz_ui::user_dirs::{UserDirectory, UserDirsBackend};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSArray, NSFileManager, NSHomeDirectory, NSSearchPathDirectory, NSSearchPathDomainMask, NSString, NSURL,
};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

// ---- The user's folders ------------------------------------------------------------------------------------------

/// `NSFileManager`'s folders.
pub struct SearchPaths;

impl UserDirsBackend for SearchPaths {
    fn directory(&self, dir: UserDirectory) -> Option<PathBuf> {
        let which = match dir {
            UserDirectory::Home => return Some(PathBuf::from(NSHomeDirectory().to_string())),
            UserDirectory::Templates => return None,
            UserDirectory::Desktop => NSSearchPathDirectory::DesktopDirectory,
            UserDirectory::Documents => NSSearchPathDirectory::DocumentDirectory,
            UserDirectory::Downloads => NSSearchPathDirectory::DownloadsDirectory,
            UserDirectory::Music => NSSearchPathDirectory::MusicDirectory,
            UserDirectory::Pictures => NSSearchPathDirectory::PicturesDirectory,
            UserDirectory::Videos => NSSearchPathDirectory::MoviesDirectory,
            UserDirectory::Public => NSSearchPathDirectory::SharedPublicDirectory,
        };
        let urls =
            NSFileManager::defaultManager().URLsForDirectory_inDomains(which, NSSearchPathDomainMask::UserDomainMask);
        urls.firstObject().and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string()))
    }
}

// ---- Finder and the handlers -------------------------------------------------------------------------------------

/// `NSWorkspace`.
pub struct Workspace;

impl ShellBackend for Workspace {
    fn show_in_folder(&self, paths: &[PathBuf], answer: ShellAnswer) {
        let urls: Vec<_> =
            paths.iter().map(|p| NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()))).collect();
        NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
        answer.give(Ok(()));
    }

    fn open(&self, uri: &str, answer: ShellAnswer) {
        let is_path = !uri.contains(':') || uri.starts_with('/');
        if is_path && !Path::new(uri).exists() {
            answer.give(Err(ShellError::NotFound(PathBuf::from(uri))));
            return;
        }
        let opened = super::services::open_uri(uri);
        answer.give(if opened { Ok(()) } else { Err(ShellError::NoHandler(format!("nothing opens {uri}"))) });
    }
}

/// Sets macOS's desktop services (on the main thread).
pub fn install() {
    install_files();
    kompoz_ui::shell::set_shell_backend(Some(Rc::new(Workspace)));
}

/// Sets macOS's user folders alone: the files are the machine's, headless too (which opens no Finder).
pub(crate) fn install_files() {
    kompoz_ui::user_dirs::set_user_dirs_backend(Some(Arc::new(SearchPaths)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_folders_are_found() {
        assert!(SearchPaths.directory(UserDirectory::Home).is_some_and(|p| p.is_absolute()));
        assert!(SearchPaths.directory(UserDirectory::Pictures).is_some_and(|p| p.ends_with("Pictures")));
    }
}
