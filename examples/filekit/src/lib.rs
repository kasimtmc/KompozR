//! KompozR's FileKit: Notes as FileKit's README writes an app (`src/notes.kr`, Kotlin's syntax through
//! `kompoz_file!`), on the platform's own file dialogs; and a check of those dialogs (`KOMPOZ_FILEKIT_CHECK=1`, or a
//! file `kompoz-filekit-check` in the app's files on Android), driven from outside (`cargo xtask android
//! filekit-check` answers the system's pickers): a file saved where the save dialog says, written and read back, its
//! name, size and bookmark; opened again from the open dialog; a folder picked, a file made in a new folder of it,
//! read and deleted — each step logged ("kompoz: filekit check: …", "ready: <dialog>" as a dialog is shown), then
//! "passed" or "FAILED", and the app quits.

#![allow(non_snake_case)]
// (the app writes Material's value-based text field, the Compose code most apps still have, which Compose
// deprecated for the state-based one: its use warns since `#[deprecated]` reaches callers)
#![allow(deprecated)]

use kompoz::prelude::*;

kompoz_file!("src/notes.kr");

/// The app: Notes, or the dialogs' check.
#[kompozable]
pub fn FileKitApp() {
    if check_asked() { Check() } else { Notes() }
}

/// Whether the check was asked for.
fn check_asked() -> bool {
    kompoz::runtime::environment::var("KOMPOZ_FILEKIT_CHECK").is_some_and(|v| v == "1")
        || std::path::Path::new("kompoz-filekit-check").exists()
}

fn say(what: &str) {
    kompoz::platform::system::log(&format!("kompoz: filekit check: {what}"));
}

/// What the check writes.
const TEXT: &str = "merhaba dünya";

async fn steps() -> Result<(), String> {
    let settings = FileKitDialogSettings::default;
    // A file saved where the dialog says (the driver keeps the name it offers).
    say("ready: save");
    let saved = FileKit::open_file_saver("kompoz-check", Some("txt".into()), vec!["txt".into()], None, settings())
        .await
        .ok_or("the save dialog was closed")?;
    saved.write_string(TEXT).await;
    let back = saved.read_string().await;
    if back != TEXT {
        return Err(format!("read back {back:?}"));
    }
    if !saved.name().starts_with("kompoz-check") || saved.size() != TEXT.len() as i64 || !saved.exists() {
        return Err(format!("the saved file: {} of {} bytes", saved.name(), saved.size()));
    }
    let again = PlatformFile::from_bookmark_data(&saved.bookmark_data());
    if again != saved {
        return Err("its bookmark gives another file".into());
    }
    say(&format!("a file saved, written, read back ({})", saved.name()));
    // Opened again from the open dialog.
    say(&format!("ready: open {}", saved.name()));
    let opened = FileKit::open_file_picker(FileKitType::File(["txt"]), FileKitMode::Single, None, settings())
        .await
        .ok_or("the open dialog was closed")?;
    if opened.read_string().await != TEXT {
        return Err(format!("{} isn't the file saved", opened.name()));
    }
    say("the file opened from the open dialog");
    // A folder: a new folder made in it, a file written there, read, listed, deleted.
    say("ready: folder");
    let folder = FileKit::open_directory_picker(None, settings()).await.ok_or("the folder dialog was closed")?;
    if !folder.is_directory() {
        return Err(format!("{} isn't a folder", folder.name()));
    }
    let made = folder.resolve("kompoz-check-folder/b.txt");
    made.write_string("bayt").await;
    let inner = folder.resolve("kompoz-check-folder");
    let names: Vec<String> = inner.list().iter().map(|f| f.name()).collect();
    if names != ["b.txt"] || folder.resolve("kompoz-check-folder/b.txt").read_string().await != "bayt" {
        return Err(format!("the new folder holds {names:?}"));
    }
    inner.delete(true);
    if inner.exists() {
        return Err("the new folder is still there".into());
    }
    say("a folder picked, a file made in a new folder of it, read and deleted");
    // Its bookmark: the folder again, its access kept for later runs (on Android its tree's grant persisted, which
    // the driver looks for in the system's grants after the app ends).
    let bookmark = folder.bookmark_data();
    if PlatformFile::from_bookmark_data(&bookmark) != folder {
        return Err("the folder's bookmark gives another file".into());
    }
    say(&format!("bookmark: {}", String::from_utf8_lossy(&bookmark)));
    Ok(())
}

/// The dialogs' check.
#[kompozable]
fn Check() {
    LaunchedEffect((), {
        match kompoz::runtime::kt::catching_async(steps()).await {
            Ok(Ok(())) => say("passed"),
            Ok(Err(why)) => say(&format!("FAILED: {why}")),
            Err(thrown) => say(&format!("FAILED: {}", kompoz::runtime::kt::KtToString::kt_to_string(&thrown))),
        }
        exit_application();
    });
    Text("FileKit");
}

// On Android: this library built as the app's `libfilekit.so` (a cdylib, by cargo-ndk from the showcase's Gradle
// project with `-Pkompozr.crate=filekit`), its activity showing what the desktop program's window does.
kompoz::android_app!(kompoz::platform::App::new("KompozR FileKit"), FileKitApp);
