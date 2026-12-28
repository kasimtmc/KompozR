//! (stage 19) Android's desktop services for kompoz-ui, as KompozActivity's services come: the user's folders (the
//! shared storage's public folders, `Environment.getExternalStoragePublicDirectory`; an app reads them with the
//! storage permissions or the media store), links and files opened with their answer (KompozServices' `openUri`: a
//! local file handed over as a `content://` URI of KompozFileProvider's). Android has no file manager to show a
//! file selected in: `show_in_folder` answers `Unsupported`. Folders are watched with inotify (`unix::folder_watch`,
//! set as the library loads). (stage 20) Another installed app opened by its package name, as the launcher opens it
//! (KompozServices' `openApp`: `getLaunchIntentForPackage`, `startActivity` in a new task).

use super::services::Services;
use kompoz_ui::shell::{OpenAppResult, ShellAnswer, ShellBackend, ShellError};
use kompoz_ui::user_dirs::{UserDirectory, UserDirsBackend};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// The folders KompozServices told (in `UserDirectory::ALL`'s order).
struct PublicFolders(Vec<Option<PathBuf>>);

impl UserDirsBackend for PublicFolders {
    fn directory(&self, dir: UserDirectory) -> Option<PathBuf> {
        let i = UserDirectory::ALL.iter().position(|d| *d == dir)?;
        self.0.get(i).cloned().flatten()
    }
}

/// KompozServices' `openUri` and `openApp`.
struct Intents(Rc<Services>);

impl ShellBackend for Intents {
    fn show_in_folder(&self, _: &[PathBuf], answer: ShellAnswer) {
        answer.give(Err(ShellError::Unsupported));
    }

    fn open(&self, uri: &str, answer: ShellAnswer) {
        answer.give(match self.0.open_uri(uri) {
            Some(0) => Ok(()),
            Some(1) => Err(ShellError::NoHandler(format!("nothing opens {uri}"))),
            Some(2) => Err(ShellError::NotFound(PathBuf::from(uri))),
            Some(_) => Err(ShellError::Failed(format!("{uri} didn't open"))),
            None => Err(ShellError::Failed("KompozServices didn't answer".into())),
        });
    }

    fn open_app(&self, package_name: &str) -> OpenAppResult {
        match self.0.open_app(package_name).as_deref() {
            Some("opened") => OpenAppResult::Opened,
            Some("not found") => OpenAppResult::NotFound,
            Some(answer) => OpenAppResult::Failed(answer.strip_prefix("failed: ").unwrap_or(answer).to_string()),
            None => OpenAppResult::Failed("KompozServices didn't answer".into()),
        }
    }
}

/// Sets the user's folders and the shell (on the UI thread, as the activity's services come).
pub(super) fn install(services: &Rc<Services>) {
    if let Some(dirs) = services.user_directories() {
        let dirs = dirs.into_iter().map(|d| (!d.is_empty()).then(|| PathBuf::from(d))).collect();
        kompoz_ui::user_dirs::set_user_dirs_backend(Some(Arc::new(PublicFolders(dirs))));
    }
    kompoz_ui::shell::set_shell_backend(Some(Rc::new(Intents(services.clone()))));
}
