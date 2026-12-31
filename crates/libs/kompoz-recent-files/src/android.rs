//! (stage 21) Recent files on Android: Android keeps no list of recent files for apps, so the app has its own, an
//! XBEL list ([`XbelFile`]) in its files folder (`Context.getFilesDir()`, read as the runtime starts): the same list,
//! the same API as Linux's, the app's alone (the user's decision, stage 21).

use crate::XbelFile;
use kompoz_platform_sys::library::Start;
use std::path::PathBuf;
use std::sync::Arc;

/// The app's files directory, as its context says (`context.getFilesDir().getPath()`); none if JNI failed.
fn files_dir(start: &Start) -> Option<PathBuf> {
    let (env, context) = start.android_context()?;
    let class = env.class_of(context)?;
    let get_files_dir = env.method(&class, c"getFilesDir", c"()Ljava/io/File;")?;
    let file = env.call_object(context, get_files_dir, &[])?;
    let file_class = env.class_of(file.object())?;
    let get_path = env.method(&file_class, c"getPath", c"()Ljava/lang/String;")?;
    let path = env.call_object(file.object(), get_path, &[])?;
    env.string(path.object()).filter(|p| !p.is_empty()).map(PathBuf::from)
}

/// The installer's part on Android: the app's list in its files folder.
pub(crate) fn start(start: &Start) {
    match files_dir(start) {
        Some(dir) => crate::set_recent_files_backend(Some(Arc::new(XbelFile::at(dir.join("recently-used.xbel"))))),
        None => kompoz_platform_sys::system::log(
            "kompoz-recent-files: the app's files directory couldn't be read: no recent files list",
        ),
    }
}
