//! A check of kompoz-datastore on the platform (`KOMPOZ_DATASTORE_CHECK=1`, or a file `kompoz-datastore-check` in the
//! app's files on Android: `cargo xtask android datastore-check`), each step logged ("kompoz: datastore check: …"),
//! then "passed" or "FAILED", and the app quits.
//!
//! The app's preferences store `kompoz-check` is read: in the stores' folder of the platform (on Android DataStore's
//! own, `filesDir/datastore`), a file androidx DataStore 1.2.1 wrote (the xtask pushes it there; elsewhere it is
//! written here first, the same bytes), its eleven preferences as DataStore wrote them; then ten edits from as many
//! coroutines (serialized: a count of ten), the data flow seeing the last, no scratch file left beside the file. The
//! xtask then reads the file back from the device: DataStore's bytes, the new preferences after the old.

use kompoz::coroutines::CoroutineScope;
use kompoz::datastore::*;
use kompoz::prelude::*;
use std::path::Path;

const FILE: &str = "kompoz-datastore-check";
/// The bytes androidx DataStore 1.2.1 wrote (kompoz-datastore's test fixture).
const ANDROIDX_WRITTEN: &[u8] =
    include_bytes!("../../../crates/libs/kompoz-datastore/tests/data/datastore-1.2.1.preferences_pb");

pub fn asked() -> bool {
    kompoz::runtime::environment::var("KOMPOZ_DATASTORE_CHECK").is_some_and(|v| v == "1") || Path::new(FILE).exists()
}

fn say(what: &str) {
    kompoz::platform::system::log(&format!("kompoz: datastore check: {what}"));
}

/// The check's steps; what failed.
async fn steps(scope: CoroutineScope) -> Result<(), String> {
    let dir = data_store_directory();
    say(&format!("the stores' folder: {}", dir.display()));
    if cfg!(target_os = "android") && !dir.ends_with("files/datastore") {
        return Err(format!("{} isn't DataStore's folder (filesDir/datastore)", dir.display()));
    }
    let file = preferences_data_store_file("kompoz-check");
    if !cfg!(target_os = "android") {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        std::fs::write(&file, ANDROIDX_WRITTEN).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    if !file.is_file() {
        return Err(format!("no file androidx DataStore wrote at {}", file.display()));
    }
    let store = preferences_data_store("kompoz-check");
    let prefs = store.data().first().await;
    say(&format!("read {} preferences", prefs.len()));
    let folder = prefs.get(&string_preferences_key("start_folder"));
    let token = prefs.get(&byte_array_preferences_key("token"));
    if prefs.len() != 11 || folder.as_deref() != Some("/home/ş/Belgeler") || token != Some(vec![0, 1, 0xfe, 0xff]) {
        return Err(format!("the file androidx DataStore wrote read as {prefs}"));
    }
    let runs = int_preferences_key("runs");
    let jobs: Vec<_> = (0..10)
        .map(|_| {
            let (store, runs) = (store.clone(), runs.clone());
            scope.launch(async move {
                store.edit(|p| p.set(&runs, p.get(&runs).unwrap_or(0) + 1)).await;
            })
        })
        .collect();
    for job in jobs {
        job.join().await;
    }
    store.try_edit(|p| p.set(&boolean_preferences_key("checked"), true)).await.map_err(|e| e.to_string())?;
    let last = store.data().first().await;
    if last.get(&runs) != Some(10) || last.get(&boolean_preferences_key("checked")) != Some(true) {
        return Err(format!("after the edits: {last}"));
    }
    say("ten edits from as many coroutines, serialized");
    let mut scratch = file.as_os_str().to_owned();
    scratch.push(".tmp");
    if Path::new(&scratch).exists() {
        return Err("a scratch file left beside the store's".into());
    }
    say(&format!("written: {} bytes", std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0)));
    Ok(())
}

/// The check: its steps, then the verdict and the app's end.
#[kompozable]
pub fn DataStoreCheck() {
    let scope = remember_coroutine_scope();
    LaunchedEffect((), {
        match steps(scope.clone()).await {
            Ok(()) => say("passed"),
            Err(why) => say(&format!("FAILED: {why}")),
        }
        exit_application();
    });
    Text("KompozR datastore check");
}
