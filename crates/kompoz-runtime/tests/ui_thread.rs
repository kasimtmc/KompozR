//! Without `set_ui_thread`, several threads using states at once (libtest's threads, each test with a host; an app's
//! workers before its host is made): one of them is the UI thread all the same, the others read under the lock — none
//! reads a global snapshot's view another frees. (Every thread counted as the UI thread once: a read crashed on a view
//! freed meanwhile, now and then.) And a second thread made the UI thread: ignored, said, a panic in debug builds.

use kompoz_runtime::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn threads_writing_reading_and_applying_states_at_once_are_safe() {
    let states: Arc<Vec<MutableState<i64>>> = Arc::new((0..8).map(|_| mutable_state_of(0)).collect());
    let go = Arc::new(AtomicBool::new(false));
    let threads: Vec<_> = (0..4)
        .map(|t| {
            let (states, go) = (states.clone(), go.clone());
            std::thread::spawn(move || {
                while !go.load(Ordering::Acquire) {
                    std::hint::spin_loop();
                }
                for i in 0..4000i64 {
                    let s = &states[(i as usize + t) % states.len()];
                    s.set(i);
                    // (a frame: a new view of the global snapshot, the old one freed on the UI thread)
                    Snapshot::send_apply_notifications();
                    for s in states.iter() {
                        assert!((0..4000).contains(&s.peek()));
                    }
                }
            })
        })
        .collect();
    go.store(true, Ordering::Release);
    for t in threads {
        t.join().unwrap();
    }
}

#[test]
fn a_second_ui_thread_is_refused_and_said() {
    // (the UI thread: a thread of its own, named; it stays the UI thread after it ends)
    std::thread::Builder::new()
        .name("the-ui-thread".into())
        .spawn(|| {
            set_ui_thread();
            set_ui_thread(); // (again on the same thread: nothing)
        })
        .unwrap()
        .join()
        .unwrap();
    let again = std::thread::Builder::new()
        .name("a-worker".into())
        .spawn(|| std::panic::catch_unwind(set_ui_thread))
        .unwrap()
        .join()
        .unwrap();
    if cfg!(debug_assertions) {
        let panic = again.expect_err("a second UI thread panics in debug builds");
        let message = panic.downcast_ref::<String>().expect("the panic's message");
        assert!(message.contains("\"a-worker\"") && message.contains("\"the-ui-thread\""), "{message}");
    } else {
        assert!(again.is_ok());
    }
    // (states still work there, under the lock)
    let state = mutable_state_of(1);
    std::thread::spawn(move || {
        state.set(2);
        Snapshot::send_apply_notifications();
        assert_eq!(state.peek(), 2);
    })
    .join()
    .unwrap();
}
