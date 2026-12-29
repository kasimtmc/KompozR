//! (tests) The desktop the crate's own tests share: libtest runs them in threads of one process, at once, and a
//! window one of them shows (activated, as a plain window is) takes the foreground from another's. Every window made
//! through [`sys::create_window`](super::sys::create_window) in a test's thread takes a share of the desktop for the
//! rest of that thread (the test: libtest runs each in a thread of its own), so the tests' windows are on it together
//! as before; a test about the foreground takes the desktop [`alone`]: it waits for the tests with windows to end, and
//! the others wait for it to end before they make one.

use std::cell::RefCell;
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

static DESKTOP: RwLock<()> = RwLock::new(());

enum Held {
    Shared { _guard: RwLockReadGuard<'static, ()> },
    Alone { _guard: RwLockWriteGuard<'static, ()> },
}

kompoz_runtime::tls::thread_local! {
    // (dropped as the test's thread ends, a panicking one too)
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
}

/// A share of the desktop for this thread, if it has none yet (nothing if it has the desktop alone): called as a
/// window is made.
pub(crate) fn share() {
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        if held.is_none() {
            // (a test that panicked with the desktop alone left it as it was: nothing to recover)
            *held = Some(Held::Shared { _guard: DESKTOP.read().unwrap_or_else(|e| e.into_inner()) });
        }
    });
}

/// The desktop for this thread alone, until it ends: no other test's window on it meanwhile. Called by a test about
/// the foreground before it makes a window.
pub(crate) fn alone() {
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        assert!(held.is_none(), "the desktop taken alone before the test's first window");
        *held = Some(Held::Alone { _guard: DESKTOP.write().unwrap_or_else(|e| e.into_inner()) });
    });
}
