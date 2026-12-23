//! Thread-locals that don't run out on Android: what [`thread_local!`](crate::tls::thread_local) makes there (elsewhere it is
//! std's).
//!
//! Rust's stable toolchain has no native thread-locals for Android: each of std's takes one of the process's pthread
//! keys at its first use, and Android has 128 of them, the system's own libraries' included. KompozR's and an app's
//! `.kr` files' thread-locals together are more, and past the last key std aborts the process. Here each takes a number
//! instead, and every thread keeps one table of its values by number: one key for all.
//!
//! As std's: a value is made at its thread's first use and dropped as the thread ends, the last made first;
//! [`LocalKey::try_with`] gives an error for one dropped so while the others are.

use std::cell::{Cell, RefCell};
use std::ffi::{c_int, c_void};
use std::fmt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(target_os = "android")]
type PthreadKey = c_int;
#[cfg(not(target_os = "android"))]
type PthreadKey = std::ffi::c_uint;

unsafe extern "C" {
    fn pthread_key_create(key: *mut PthreadKey, destructor: Option<unsafe extern "C" fn(*mut c_void)>) -> c_int;
    fn pthread_getspecific(key: PthreadKey) -> *mut c_void;
    fn pthread_setspecific(key: PthreadKey, value: *const c_void) -> c_int;
}

/// A thread-local of [`thread_local!`](crate::tls::thread_local), with std's `LocalKey`'s methods.
pub struct LocalKey<T: 'static> {
    /// Its number + 1 (0: none yet).
    number: AtomicUsize,
    init: fn() -> T,
}

/// The value was dropped: its thread is ending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessError;

impl fmt::Display for AccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("already destroyed")
    }
}

impl std::error::Error for AccessError {}

#[derive(Clone, Copy)]
enum Slot {
    Empty,
    /// A `Box<T>`'s pointer, and what drops it.
    Value(*mut (), unsafe fn(*mut ())),
    Dropped,
}

/// A thread's values by number, and the numbers in the order the values were made.
#[derive(Default)]
struct Table {
    slots: RefCell<Vec<Slot>>,
    made: RefCell<Vec<usize>>,
}

impl Table {
    /// (No code but this module's runs while `slots` is borrowed.)
    fn slot(&self, at: usize) -> Slot {
        self.slots.borrow().get(at).copied().unwrap_or(Slot::Empty)
    }

    fn set_slot(&self, at: usize, slot: Slot) -> Slot {
        let mut slots = self.slots.borrow_mut();
        if slots.len() <= at {
            slots.resize(at + 1, Slot::Empty);
        }
        std::mem::replace(&mut slots[at], slot)
    }
}

/// The one key every table is under.
fn key() -> PthreadKey {
    static KEY: OnceLock<PthreadKey> = OnceLock::new();
    *KEY.get_or_init(|| {
        let mut key = 0;
        // SAFETY: `key` is written to; the destructor takes what `table` stores under the key.
        let error = unsafe { pthread_key_create(&mut key, Some(end_thread)) };
        assert_eq!(error, 0, "no pthread key left for KompozR's thread-locals");
        key
    })
}

/// This thread's table, made at its first use: alive until `end_thread` has dropped every value.
fn table() -> *const Table {
    let key = key();
    // SAFETY: the key was made.
    let table = unsafe { pthread_getspecific(key) };
    if !table.is_null() {
        return table.cast();
    }
    let table = Box::into_raw(Box::<Table>::default());
    // SAFETY: the key was made; `end_thread` frees the table.
    let error = unsafe { pthread_setspecific(key, table.cast()) };
    assert_eq!(error, 0, "no memory for the thread's thread-locals");
    table
}

/// The thread ends: its values dropped, the last made first. A destructor still reaches the values left, and may make
/// new ones, dropped in turn. (One of another key's that runs later gets a new table, for which the system comes again.)
unsafe extern "C" fn end_thread(table: *mut c_void) {
    let key = key();
    // SAFETY: the system has set the key to null and hands over what `table()` stored, a Box's pointer; set again so that
    // the destructors find it, and freed once no value is left and the key no longer has it.
    unsafe {
        pthread_setspecific(key, table);
        let table = table.cast::<Table>();
        loop {
            let last = (*table).made.borrow_mut().pop();
            let Some(at) = last else { break };
            if let Slot::Value(value, drop_value) = (*table).set_slot(at, Slot::Dropped) {
                drop_value(value);
            }
        }
        pthread_setspecific(key, std::ptr::null());
        drop(Box::from_raw(table));
    }
}

/// # Safety
/// `value` is a `Box<T>`'s pointer, used no more.
unsafe fn drop_box<T>(value: *mut ()) {
    // SAFETY: the caller's.
    drop(unsafe { Box::from_raw(value.cast::<T>()) });
}

impl<T: 'static> LocalKey<T> {
    /// (the macro's)
    #[doc(hidden)]
    pub const fn new(init: fn() -> T) -> LocalKey<T> {
        LocalKey { number: AtomicUsize::new(0), init }
    }

    fn at(&'static self) -> usize {
        static NUMBERS: AtomicUsize = AtomicUsize::new(0);
        // (Relaxed: only the number itself is shared; the values are each thread's own.)
        let mut number = self.number.load(Ordering::Relaxed);
        if number == 0 {
            let new = NUMBERS.fetch_add(1, Ordering::Relaxed) + 1;
            number = match self.number.compare_exchange(0, new, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => new,
                Err(first) => first,
            };
        }
        number - 1
    }

    /// This thread's value, made by `init` if there is none.
    fn value(&'static self, init: impl FnOnce() -> T) -> Result<*const T, AccessError> {
        let at = self.at();
        let table = table();
        // SAFETY: the table lives until every value was dropped, which the thread isn't done with while this runs.
        match unsafe { (*table).slot(at) } {
            Slot::Value(value, _) => return Ok(value.cast()),
            Slot::Dropped => return Err(AccessError),
            Slot::Empty => {}
        }
        let value = Box::into_raw(Box::new(init()));
        // SAFETY: as above. A value `init` itself made by using this thread-local is replaced, as std does: nothing
        // refers to it, its `with`s being over.
        unsafe {
            match (*table).set_slot(at, Slot::Value(value.cast(), drop_box::<T>)) {
                Slot::Value(old, drop_old) => drop_old(old),
                _ => (*table).made.borrow_mut().push(at),
            }
        }
        Ok(value)
    }

    /// `f` of this thread's value (made first if it wasn't), or an error if it was dropped as the thread ends.
    pub fn try_with<R>(&'static self, f: impl FnOnce(&T) -> R) -> Result<R, AccessError> {
        let value = self.value(self.init)?;
        // SAFETY: the value is this thread's, dropped only as it ends, and never lent mutably.
        Ok(f(unsafe { &*value }))
    }

    /// `f` of this thread's value (made first if it wasn't). Panics if it was dropped as the thread ends.
    #[track_caller]
    pub fn with<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
        match self.try_with(f) {
            Ok(r) => r,
            Err(e) => panic!("cannot access a thread-local during or after its destruction: {e}"),
        }
    }

    /// `f` of this thread's value and `value`, or of one made of `value` and nothing.
    #[track_caller]
    fn with_or_made<R>(&'static self, value: T, f: impl FnOnce(&T, Option<T>) -> R) -> R {
        let mut given = Some(value);
        let held = self.value(|| given.take().expect("given once"));
        let Ok(held) = held else { panic!("cannot access a thread-local during or after its destruction") };
        // SAFETY: as in `try_with`.
        f(unsafe { &*held }, given)
    }
}

impl<T: 'static> LocalKey<Cell<T>> {
    /// Sets the value (its first one isn't made).
    #[track_caller]
    pub fn set(&'static self, value: T) {
        self.with_or_made(Cell::new(value), |cell, value| {
            if let Some(value) = value {
                cell.set(value.into_inner());
            }
        });
    }

    #[track_caller]
    pub fn get(&'static self) -> T
    where
        T: Copy,
    {
        self.with(Cell::get)
    }

    #[track_caller]
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(Cell::take)
    }

    #[track_caller]
    pub fn replace(&'static self, value: T) -> T {
        self.with(|cell| cell.replace(value))
    }
}

impl<T: 'static> LocalKey<RefCell<T>> {
    #[track_caller]
    pub fn with_borrow<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
        self.with(|cell| f(&cell.borrow()))
    }

    #[track_caller]
    pub fn with_borrow_mut<R>(&'static self, f: impl FnOnce(&mut T) -> R) -> R {
        self.with(|cell| f(&mut cell.borrow_mut()))
    }

    /// Sets the value (its first one isn't made).
    #[track_caller]
    pub fn set(&'static self, value: T) {
        self.with_or_made(RefCell::new(value), |cell, value| {
            if let Some(value) = value {
                *cell.borrow_mut() = value.into_inner();
            }
        });
    }

    #[track_caller]
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(RefCell::take)
    }

    #[track_caller]
    pub fn replace(&'static self, value: T) -> T {
        self.with(|cell| cell.replace(value))
    }
}

impl<T: 'static> fmt::Debug for LocalKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalKey").finish_non_exhaustive()
    }
}

/// [`thread_local!`](crate::tls::thread_local) over this module's [`LocalKey`] (Android's; the tests' anywhere).
#[macro_export]
#[doc(hidden)]
macro_rules! __kz_numbered_thread_local {
    () => {};
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = $init:expr; $($rest:tt)*) => {
        $crate::__kz_numbered_thread_local!($(#[$attr])* $vis static $name: $t = $init);
        $crate::__kz_numbered_thread_local!($($rest)*);
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = $init:expr) => {
        $(#[$attr])*
        $vis static $name: $crate::tls::LocalKey<$t> = {
            fn __kz_init() -> $t {
                $init
            }
            $crate::tls::LocalKey::new(__kz_init)
        };
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Log = Arc<Mutex<Vec<String>>>;

    /// Tells the log its name as it is dropped, and what `then` says.
    struct Told(&'static str, Log, fn() -> String);

    impl Drop for Told {
        fn drop(&mut self) {
            let then = (self.2)();
            self.1.lock().unwrap().push(format!("{}{then}", self.0));
        }
    }

    crate::__kz_numbered_thread_local! {
        static COUNT: Cell<u32> = const { Cell::new(7) };
        /// (a doc, a visibility, an initial value made at run time)
        pub(super) static NAMES: RefCell<Vec<String>> = RefCell::new(vec!["a".to_string()]);
        static NEVER: Cell<u32> = panic!("set first");
        static FIRST: RefCell<Option<Told>> = const { RefCell::new(None) };
        static SECOND: RefCell<Option<Told>> = const { RefCell::new(None) };
        static LATE: RefCell<Option<Told>> = const { RefCell::new(None) };
        static AGAIN: u32 = AGAIN_DEPTH.with(|d| if d.replace(true) { 1 } else { AGAIN.with(|a| a + 1) });
        static AGAIN_DEPTH: Cell<bool> = const { Cell::new(false) }
    }

    #[test]
    fn values_are_each_threads_own() {
        COUNT.set(8);
        NAMES.with_borrow_mut(|n| n.push("b".into()));
        std::thread::spawn(|| {
            assert_eq!((COUNT.get(), COUNT.replace(1), COUNT.take(), COUNT.get()), (7, 7, 1, 0));
            assert_eq!(NAMES.take(), ["a"]);
            NAMES.set(vec!["c".into()]);
            assert_eq!(NAMES.replace(Vec::new()), ["c"]);
        })
        .join()
        .unwrap();
        assert_eq!(COUNT.get(), 8);
        assert_eq!(NAMES.with_borrow(|n| n.join(" ")), "a b");
    }

    #[test]
    fn set_makes_no_first_value_and_an_initial_value_may_use_itself() {
        NEVER.set(3);
        assert_eq!(NEVER.get(), 3);
        assert_eq!(AGAIN.with(|a| *a), 2);
    }

    #[test]
    fn a_thread_ends_with_its_values_dropped_the_last_made_first() {
        let log = Log::default();
        let l = log.clone();
        std::thread::spawn(move || {
            let gone = || format!(": second {:?}", SECOND.try_with(|_| ()));
            FIRST.set(Some(Told("first", l.clone(), gone)));
            // (made while the values are dropped: dropped too; the first is still there)
            let late = || {
                let log = FIRST.with_borrow(|f| f.as_ref().unwrap().1.clone());
                LATE.set(Some(Told("late", log, String::new)));
                ": first there".to_string()
            };
            SECOND.set(Some(Told("second", l, late)));
        })
        .join()
        .unwrap();
        assert_eq!(*log.lock().unwrap(), ["second: first there", "late", "first: second Err(AccessError)"]);
    }

    /// More thread-locals than a process has pthread keys (Android's 128, glibc's 1024), in one thread.
    #[test]
    #[cfg_attr(miri, ignore = "its keys are leaked, as a static's live as long as the process")]
    fn there_is_no_limit() {
        let keys: Vec<&'static LocalKey<Cell<usize>>> =
            (0..2000).map(|_| &*Box::leak(Box::new(LocalKey::new(|| Cell::new(0))))).collect();
        for (i, key) in keys.iter().enumerate() {
            key.set(i);
        }
        assert!(keys.iter().enumerate().all(|(i, key)| key.get() == i));
    }

    /// KompozR's own code declares none of std's (each would take one of Android's keys).
    #[test]
    #[cfg_attr(miri, ignore = "reads the repository")]
    fn no_crate_uses_stds() {
        fn rust_files(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    rust_files(&path, files);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    files.push(path);
                }
            }
        }
        // (crates/core/* and crates/libs/*; editors/kompoz-lsp runs in the editor)
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        let groups = ["core", "libs"].map(|g| std::fs::read_dir(crates.join(g)).unwrap());
        for entry in groups.into_iter().flatten() {
            let entry = entry.unwrap();
            // (what runs at build time or in the editor)
            let host = ["kompoz-kotlin", "kompoz-kotlin-macro", "kompoz-lsp", "kompoz-macros"];
            if !host.iter().any(|h| entry.file_name() == *h) && entry.path().join("src").is_dir() {
                rust_files(&entry.path().join("src"), &mut files);
            }
        }
        assert!(files.len() > 500, "{}", files.len());
        for file in files.iter().filter(|f| !f.ends_with("kompoz-runtime/src/local_key.rs")) {
            for (n, line) in std::fs::read_to_string(file).unwrap().lines().enumerate() {
                let line = line.trim_start();
                let std = line.starts_with("thread_local!") || line.contains("std::thread_local!");
                assert!(!std, "{}:{}: kompoz_runtime::tls::thread_local! instead", file.display(), n + 1);
            }
        }
    }
}
