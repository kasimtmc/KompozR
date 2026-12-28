//! The stores on Android: their folder is DataStore's own, `filesDir/datastore` — the app's `Context.getFilesDir()`,
//! read as the app's runtime starts (this library's installer) —, their files written natively in DataStore's format
//! (no androidx DataStore, no Gradle module: an app built without Gradle has them too, and a file androidx DataStore
//! wrote is read as it is).

use kompoz_platform_sys::library::Start;
use std::path::PathBuf;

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

/// The installer's part on Android: the files directory kept for [`data_store_directory`](crate::data_store_directory).
pub(crate) fn start(start: &Start) {
    match files_dir(start) {
        Some(dir) => crate::location::set_files_dir(dir),
        None => kompoz_platform_sys::system::log(
            "kompoz-datastore: the app's files directory couldn't be read: the stores are in the working directory's \
             datastore/",
        ),
    }
}
