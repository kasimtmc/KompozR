//! The stores on the disk (each test's files in a folder of its own under the target's temporary directory):
//! preferences written in DataStore's format and read back by another store, a file androidx DataStore wrote read
//! and changed, one store per file, edits from many coroutines and threads serialized, nothing written for an
//! unchanged transform, corruption with and without a handler, migrations, failed writes, the data flow's updates,
//! a composition's `collect_as_state`, typed stores.

use kompoz_coroutines::{CoroutineScope, Dispatcher, LocalDispatcher, background_work_in_flight};
use kompoz_datastore::*;
use kompoz_runtime::kt::{Throwable, catching};
use kompoz_runtime::*;
use std::cell::RefCell;
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

/// What androidx DataStore 1.2.1 wrote (see the unit tests' `DATASTORE_WRITTEN`).
const DATASTORE_WRITTEN: &[u8] = include_bytes!("data/datastore-1.2.1.preferences_pb");

struct Unpark(std::thread::Thread);
impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// `future` run to its end on this thread, parked while it waits (Kotlin's `runBlocking`).
fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        assert!(Instant::now() < deadline, "a store's call that never ends");
        std::thread::park_timeout(Duration::from_millis(50));
    }
}

/// A folder of the test's own, empty.
fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-datastore").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn preferences_store(file: &Path) -> DataStore<Preferences> {
    let file = file.to_path_buf();
    PreferenceDataStoreFactory::create(None, Vec::new(), move || file.clone())
}

/// The store's data now (its flow's first value).
fn data<T: Clone + PartialEq + Send + Sync + 'static>(store: &DataStore<T>) -> T {
    block_on(store.data().first())
}

/// What a call threw: its Kotlin exception.
fn thrown<R>(f: impl FnOnce() -> R) -> Throwable {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = catching(f);
    std::panic::set_hook(previous);
    match r {
        Ok(_) => panic!("it didn't throw"),
        Err(t) => t,
    }
}

/// The coroutines of a scope run (on a dispatcher of the test's) until each launched is done.
fn run_coroutines(launch: impl FnOnce(&CoroutineScope) -> Vec<kompoz_coroutines::Job>) {
    let dispatcher = Dispatcher::new();
    let scope = CoroutineScope::new(&dispatcher);
    let jobs = launch(&scope);
    let deadline = Instant::now() + Duration::from_secs(60);
    while !jobs.iter().all(|j| j.is_completed()) {
        assert!(Instant::now() < deadline, "coroutines that never end");
        dispatcher.run_ready();
        if !dispatcher.has_ready() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------

/// Preferences edited, kept in DataStore's format, read back by the next store of the file.
fn preferences_are_kept_in_the_file_and_read_back() {
    let dir = folder("kept");
    let file = dir.join("settings.preferences_pb");
    let (dark, columns, recent) = (
        boolean_preferences_key("dark_theme"),
        int_preferences_key("grid_columns"),
        string_set_preferences_key("recent"),
    );
    {
        let store = preferences_store(&file);
        assert!(data(&store).is_empty());
        assert!(!file.exists(), "a read writes nothing");
        let edited = block_on(store.try_edit(|p| {
            p.set(&dark, true);
            p.set(&columns, 4);
        }))
        .unwrap();
        assert_eq!(edited.get(&columns), Some(4));
        let (c, r) = (columns.clone(), recent.clone());
        let after = block_on(store.try_update_data(|p| async move {
            let mut m = p.to_mutable_preferences();
            m.set(&r, ["/a".to_string()].into_iter().collect());
            m.remove(&c);
            m.into()
        }))
        .unwrap();
        assert_eq!(after.len(), 2);
        assert_eq!(data(&store), after);
    }
    // (DataStore's bytes: the entries in the order they were put)
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(&bytes[..16], b"\x0a\x10\x0a\x0adark_theme\x12\x02");
    let again = preferences_store(&file);
    let prefs = data(&again);
    assert_eq!(prefs.get(&dark), Some(true));
    assert_eq!(prefs.get(&columns), None);
    assert_eq!(prefs.get(&recent).unwrap().as_slice(), ["/a"]);
    assert!(!dir.join("settings.preferences_pb.tmp").exists(), "the scratch file renamed");
}

/// A file androidx DataStore wrote is read as it is; changed, its other entries are written as DataStore wrote them.
fn a_file_androidx_datastore_wrote_is_read_and_changed() {
    let dir = folder("androidx");
    let file = dir.join("raf.preferences_pb");
    std::fs::write(&file, DATASTORE_WRITTEN).unwrap();
    let store = preferences_store(&file);
    let prefs = data(&store);
    assert_eq!(prefs.len(), 11);
    assert_eq!(prefs.get(&string_preferences_key("start_folder")).as_deref(), Some("/home/ş/Belgeler"));
    assert_eq!(prefs.get(&long_preferences_key("last_opened")), Some(1_766_707_200_123));
    assert_eq!(prefs.get(&float_preferences_key("zoom")), Some(1.25));
    assert_eq!(prefs.get(&byte_array_preferences_key("token")), Some(vec![0, 1, 0xfe, 0xff]));
    // An unchanged edit writes nothing; a change of the last entry keeps the bytes before it.
    block_on(store.try_edit(|p| p.set(&int_preferences_key("grid_columns"), 4))).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), DATASTORE_WRITTEN);
    block_on(store.try_edit(|p| p.set(&byte_array_preferences_key("token"), vec![7]))).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let kept = DATASTORE_WRITTEN.len() - 17;
    assert_eq!(bytes[..kept], DATASTORE_WRITTEN[..kept]);
    assert_eq!(&bytes[kept..], b"\x0a\x0c\x0a\x05token\x12\x03\x42\x01\x07");
}

/// One store per file: a second one on it fails as it reads or writes, until the first is gone.
fn a_file_has_one_store() {
    let dir = folder("one");
    let file = dir.join("one.preferences_pb");
    let first = preferences_store(&file);
    block_on(first.try_edit(|p| p.set(&int_preferences_key("n"), 1))).unwrap();
    let second = preferences_store(&dir.join(".").join("one.preferences_pb"));
    let e = block_on(second.try_edit(|p| p.set(&int_preferences_key("n"), 2))).unwrap_err();
    assert!(matches!(e, DataStoreError::IllegalState(_)), "{e}");
    assert!(e.to_string().contains("There are multiple DataStores active for the same file"), "{e}");
    let t = thrown(|| data(&second));
    assert!(t.is_a("IllegalStateException"), "{}", t.class_name());
    assert!(t.downcast::<DataStoreError>().is_some());
    drop((first, second));
    let third = preferences_store(&file);
    assert_eq!(data(&third).get(&int_preferences_key("n")), Some(1));
    // A clone is the same store, not a second one.
    let clone = third.clone();
    block_on(clone.try_edit(|p| p.set(&int_preferences_key("n"), 3))).unwrap();
    assert_eq!(data(&third).get(&int_preferences_key("n")), Some(3));
}

/// Edits from many coroutines (each suspending inside its transform) and from other threads are serialized: no
/// increment is lost.
fn concurrent_edits_are_serialized() {
    let dir = folder("concurrent");
    let store = preferences_store(&dir.join("count.preferences_pb"));
    let count = int_preferences_key("count");
    let threads: Vec<_> = (0..3)
        .map(|_| {
            let (store, count) = (store.clone(), count.clone());
            std::thread::spawn(move || {
                for _ in 0..20 {
                    block_on(store.try_edit(|p| p.set(&count, p.get(&count).unwrap_or(0) + 1))).unwrap();
                }
            })
        })
        .collect();
    let in_transform = Arc::new(AtomicUsize::new(0));
    run_coroutines(|scope| {
        (0..40)
            .map(|_| {
                let (store, count, inside) = (store.clone(), count.clone(), in_transform.clone());
                scope.launch(async move {
                    store
                        .edit_async(async |p: &mut MutablePreferences| {
                            assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0, "two transforms at once");
                            let n = p.get(&count).unwrap_or(0);
                            kompoz_coroutines::with_background(std::thread::yield_now).await;
                            p.set(&count, n + 1);
                            inside.fetch_sub(1, Ordering::SeqCst);
                        })
                        .await;
                })
            })
            .collect()
    });
    for t in threads {
        t.join().unwrap();
    }
    assert_eq!(data(&store).get(&count), Some(100));
    drop(store);
    assert_eq!(data(&preferences_store(&dir.join("count.preferences_pb"))).get(&count), Some(100));
}

/// A transform giving the data back writes nothing (no file made); a nested update is DataStore's error; a
/// transform's panic aborts its transaction and the next one runs.
fn transactions_write_only_changes() {
    let dir = folder("unchanged");
    let file = dir.join("u.preferences_pb");
    let store = preferences_store(&file);
    block_on(store.try_edit(|_| {})).unwrap();
    assert!(!file.exists());
    let inner = store.clone();
    let nested = block_on(store.try_update_data(|p| async move {
        let e = inner.try_edit(|_| {}).await.unwrap_err();
        assert!(e.to_string().starts_with("Calling updateData inside updateData"), "{e}");
        p
    }));
    assert!(nested.is_ok());
    let t = thrown(|| block_on(store.try_edit(|_| panic!("a transform's failure (expected in this test)"))));
    assert!(t.message().unwrap_or_default().contains("expected in this test"));
    block_on(store.try_edit(|p| p.set(&int_preferences_key("after"), 1))).unwrap();
    assert!(file.exists());
}

/// A corrupted file: without a handler, reads and writes fail (CorruptionException); with one, its data replaces the
/// file's.
fn corrupted_files_fail_or_are_replaced() {
    let dir = folder("corrupt");
    let file = dir.join("c.preferences_pb");
    std::fs::write(&file, [0x0a, 0x05, 0x0a]).unwrap();
    {
        let store = preferences_store(&file);
        let e = block_on(store.try_edit(|p| p.set(&int_preferences_key("n"), 1))).unwrap_err();
        assert!(e.is_corruption() && e.is_io_exception(), "{e}");
        let t = thrown(|| data(&store));
        assert!(t.is_a("CorruptionException") && t.is_a("IOException"), "{}", t.class_name());
        // (Kotlin's edit and updateData throw it)
        let t = thrown(|| block_on(store.edit(|p| p.set(&int_preferences_key("n"), 1))));
        assert!(t.is_a("CorruptionException"), "{}", t.class_name());
        assert!(matches!(t.downcast::<DataStoreError>(), Some(DataStoreError::Corruption(_))));
        let t = thrown(|| block_on(store.update_data(|p| async move { p })));
        assert!(t.is_a("IOException"), "{}", t.class_name());
        // A flow's catch { } takes it.
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let caught = block_on(
            store
                .data()
                .catch(|emit, _| async move { emit.emit(preferences_of([int_preferences_key("n").to(-1)])).await })
                .first(),
        );
        std::panic::set_hook(previous);
        assert_eq!(caught.get(&int_preferences_key("n")), Some(-1));
    }
    assert_eq!(std::fs::read(&file).unwrap(), [0x0a, 0x05, 0x0a], "a failed read leaves the file");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let handler = ReplaceFileCorruptionHandler::new(move |e: &CorruptionException| {
        s.lock().unwrap().push(e.message().to_string());
        preferences_of([boolean_preferences_key("reset").to(true)])
    });
    let f = file.clone();
    let store = PreferenceDataStoreFactory::create(Some(handler), Vec::new(), move || f.clone());
    assert_eq!(data(&store).get(&boolean_preferences_key("reset")), Some(true));
    assert_eq!(*seen.lock().unwrap(), ["Unable to parse preferences proto."]);
    assert_eq!(std::fs::read(&file).unwrap(), b"\x0a\x0b\x0a\x05reset\x12\x02\x08\x01");
}

struct AddDefaults {
    cleaned: Arc<AtomicUsize>,
}

impl DataMigration<Preferences> for AddDefaults {
    fn should_migrate(&self, current: &Preferences) -> Result<bool, DataStoreError> {
        Ok(!current.contains(&int_preferences_key("version")))
    }
    fn migrate(&self, current: Preferences) -> Result<Preferences, DataStoreError> {
        let mut m = current.to_mutable_preferences();
        m.set(&int_preferences_key("version"), 2);
        m.set(&string_preferences_key("view"), "grid".into());
        Ok(m.into())
    }
    fn clean_up(&self) -> Result<(), DataStoreError> {
        self.cleaned.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// Migrations run before the first read gives its data, their result written; once done, not again.
fn migrations_run_before_the_first_read() {
    let dir = folder("migrations");
    let file = dir.join("m.preferences_pb");
    let cleaned = Arc::new(AtomicUsize::new(0));
    let make = |cleaned: &Arc<AtomicUsize>| {
        let f = file.clone();
        let migration: Arc<dyn DataMigration<Preferences>> = Arc::new(AddDefaults { cleaned: cleaned.clone() });
        PreferenceDataStoreFactory::create(None, vec![migration], move || f.clone())
    };
    {
        let store = make(&cleaned);
        let prefs = data(&store);
        assert_eq!(prefs.get(&string_preferences_key("view")).as_deref(), Some("grid"));
        assert_eq!(cleaned.load(Ordering::SeqCst), 1);
        block_on(store.try_edit(|p| p.set(&string_preferences_key("view"), "list".into()))).unwrap();
        assert_eq!(cleaned.load(Ordering::SeqCst), 1);
    }
    let store = make(&cleaned);
    assert_eq!(data(&store).get(&string_preferences_key("view")).as_deref(), Some("list"));
    assert_eq!(cleaned.load(Ordering::SeqCst), 1, "its should_migrate said no");
}

/// A write that fails (the file's folder is a file) is an IOException; the data stays what it was.
fn failed_writes_leave_the_data() {
    let dir = folder("failed");
    std::fs::write(dir.join("blocker"), b"a file").unwrap();
    let store = preferences_store(&dir.join("blocker").join("s.preferences_pb"));
    let e = block_on(store.try_edit(|p| p.set(&int_preferences_key("n"), 1))).unwrap_err();
    assert!(matches!(e, DataStoreError::Io { .. }), "{e}");
    assert!(data(&store).is_empty());
    // The preferences factory's file needs its extension.
    let wrong = preferences_store(&dir.join("settings.json"));
    let e = block_on(wrong.try_edit(|_| {})).unwrap_err();
    assert!(e.to_string().contains("does not match required extension"), "{e}");
}

/// The data flow gives the data, then each new value written (not unchanged ones), to each of its collectors; the
/// same flow each time on a thread.
fn the_data_flow_follows_the_writes() {
    let dir = folder("flow");
    let store = preferences_store(&dir.join("f.preferences_pb"));
    let n = int_preferences_key("n");
    let seen = Rc::new(RefCell::new(Vec::new()));
    run_coroutines(|scope| {
        let (s, st, key) = (seen.clone(), store.clone(), n.clone());
        let collector = scope.launch(async move {
            st.data().take(4).collect(move |p: Preferences| s.borrow_mut().push(p.get(&key))).await;
        });
        let (st, key) = (store.clone(), n.clone());
        let writer = scope.launch(async move {
            for v in [1, 1, 2, 3] {
                st.try_edit(|p| p.set(&key, v)).await.unwrap();
                kompoz_coroutines::with_background(|| std::thread::sleep(Duration::from_millis(5))).await;
            }
        });
        vec![collector, writer]
    });
    assert_eq!(*seen.borrow(), [None, Some(1), Some(2), Some(3)]);
}

/// A composable's `collect_as_state(initial)` of the data: the initial value, then the file's, then each edit's.
fn a_composition_collects_the_data_as_state() {
    let dir = folder("compose");
    let file = dir.join("c.preferences_pb");
    std::fs::write(&file, b"\x0a\x07\x0a\x01n\x12\x02\x18\x05").unwrap();
    let store = preferences_store(&file);
    let n = int_preferences_key("n");
    let shown = Rc::new(RefCell::new(Vec::<i32>::new()));
    let dispatcher = Dispatcher::new();
    let composition = Composition::new(None);
    let (s, st, key, d) = (shown.clone(), store.clone(), n.clone(), dispatcher.clone());
    composition.set_content(kompozable_lambda!(move || {
        let (s, st, key) = (s.clone(), st.clone(), key.clone());
        KompozitionLocalProvider(&[LocalDispatcher.provides(Some(d.clone()))], move || {
            let prefs = st.data().collect_as_state(Preferences::default());
            s.borrow_mut().push(prefs.value().get(&key).unwrap_or(0));
        })
    }));
    let settle = |until: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut t = 0;
        while !until() {
            assert!(Instant::now() < deadline, "a composition that never shows it: {:?}", shown.borrow());
            Snapshot::send_apply_notifications();
            dispatcher.run(t);
            composition.recompose(t);
            dispatcher.run_ready();
            t += 16_000_000;
            if background_work_in_flight() > 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    };
    settle(&|| shown.borrow().last() == Some(&5));
    assert_eq!(shown.borrow()[0], 0);
    block_on(store.try_edit(|p| p.set(&n, 6))).unwrap();
    settle(&|| shown.borrow().last() == Some(&6));
}

/// A store's value as a string, "corrupt" a corruption.
#[derive(Clone, Copy)]
struct Text;

impl Serializer<String> for Text {
    fn default_value(&self) -> String {
        "default".into()
    }
    fn read_from(&self, input: &mut dyn Read) -> Result<String, DataStoreError> {
        let mut s = String::new();
        input.read_to_string(&mut s).map_err(|e| DataStoreError::Io { message: e.to_string(), kind: e.kind() })?;
        if s == "corrupt" {
            return Err(CorruptionException::new("corrupt text", None).into());
        }
        Ok(s)
    }
    fn write_to(&self, t: &String, output: &mut dyn Write) -> Result<(), DataStoreError> {
        output.write_all(t.as_bytes()).map_err(|e| DataStoreError::Io { message: e.to_string(), kind: e.kind() })
    }
}

/// A typed store: its serializer's default without a file, its value written in its format; corruption replaced.
fn typed_stores_use_their_serializer() {
    let dir = folder("typed");
    let file = dir.join("note.txt");
    let f = file.clone();
    let store = DataStoreFactory::create(Text, None, Vec::new(), move || f.clone());
    assert_eq!(data(&store), "default");
    let v = block_on(store.try_update_data(|s| async move { format!("{s}, edited") })).unwrap();
    assert_eq!(v, "default, edited");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "default, edited");
    drop(store);
    std::fs::write(&file, "corrupt").unwrap();
    let f = file.clone();
    let handler = ReplaceFileCorruptionHandler::new(|_: &CorruptionException| "replaced".to_string());
    let store = DataStoreFactory::create(Text, Some(handler), Vec::new(), move || f.clone());
    assert_eq!(data(&store), "replaced");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "replaced");
}

/// The app's folders: `data_store_file` is in `data_store_directory`, a preferences file has its extension.
fn files_are_in_the_apps_folder() {
    let dir = data_store_directory();
    assert!(dir.ends_with("datastore"), "{}", dir.display());
    assert_eq!(data_store_file("a.json"), dir.join("a.json"));
    assert_eq!(preferences_data_store_file("settings"), dir.join("settings.preferences_pb"));
}

fn main() {
    set_ui_thread();
    kompoz_test_runner::run(&[
        ("preferences_are_kept_in_the_file_and_read_back", preferences_are_kept_in_the_file_and_read_back),
        ("a_file_androidx_datastore_wrote_is_read_and_changed", a_file_androidx_datastore_wrote_is_read_and_changed),
        ("a_file_has_one_store", a_file_has_one_store),
        ("concurrent_edits_are_serialized", concurrent_edits_are_serialized),
        ("transactions_write_only_changes", transactions_write_only_changes),
        ("corrupted_files_fail_or_are_replaced", corrupted_files_fail_or_are_replaced),
        ("migrations_run_before_the_first_read", migrations_run_before_the_first_read),
        ("failed_writes_leave_the_data", failed_writes_leave_the_data),
        ("the_data_flow_follows_the_writes", the_data_flow_follows_the_writes),
        ("a_composition_collects_the_data_as_state", a_composition_collects_the_data_as_state),
        ("typed_stores_use_their_serializer", typed_stores_use_their_serializer),
        ("files_are_in_the_apps_folder", files_are_in_the_apps_folder),
    ]);
}
