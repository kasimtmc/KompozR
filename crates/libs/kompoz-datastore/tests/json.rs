//! (feature `serde`) A typed store of the app's own structure through `JsonSerializer`: its default without a file,
//! its edits written as JSON and read back, a file of an older version (a field missing) read with its default, bytes
//! that aren't its JSON a corruption.

use kompoz_datastore::*;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
struct Places {
    bookmarks: Vec<String>,
    #[serde(default)]
    recent: Vec<String>,
}

struct Unpark(std::thread::Thread);
impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park_timeout(Duration::from_millis(50));
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-datastore-json").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn store(file: &Path, handler: Option<ReplaceFileCorruptionHandler<Places>>) -> DataStore<Places> {
    let file = file.to_path_buf();
    DataStoreFactory::create(JsonSerializer::<Places>::default(), handler, Vec::new(), move || file.clone())
}

fn structures_are_kept_as_json() {
    let dir = folder("kept");
    let file = dir.join("places.json");
    {
        let places = store(&file, None);
        assert_eq!(block_on(places.data().first()), Places::default());
        block_on(places.try_update_data(|mut p| async move {
            p.bookmarks.push("/home/ş".into());
            p
        }))
        .unwrap();
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"bookmarks":["/home/ş"],"recent":[]}"#);
    std::fs::write(&file, r#"{"bookmarks":["/old"]}"#).unwrap();
    let places = store(&file, None);
    assert_eq!(block_on(places.data().first()), Places { bookmarks: vec!["/old".into()], recent: vec![] });
}

fn what_isnt_its_json_is_a_corruption() {
    let dir = folder("corrupt");
    let file = dir.join("places.json");
    std::fs::write(&file, "{not json").unwrap();
    let e = block_on(store(&file, None).try_update_data(|p| async move { p })).unwrap_err();
    assert!(e.is_corruption(), "{e}");
    let handler = ReplaceFileCorruptionHandler::new(|_: &CorruptionException| Places {
        bookmarks: vec!["/".into()],
        recent: vec![],
    });
    let places = store(&file, Some(handler));
    assert_eq!(block_on(places.data().first()).bookmarks, ["/"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"bookmarks":["/"],"recent":[]}"#);
}

fn main() {
    kompoz_runtime::set_ui_thread();
    kompoz_test_runner::run(&[
        ("structures_are_kept_as_json", structures_are_kept_as_json),
        ("what_isnt_its_json_is_a_corruption", what_isnt_its_json_is_a_corruption),
    ]);
}
