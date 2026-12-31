//! Without `set_ui_thread`, several threads using states at once (libtest's threads, each test with a host; an app's
//! workers before its host is made): one of them is the UI thread all the same, the others read under the lock — none
//! reads a global snapshot's view another frees. (Every thread counted as the UI thread once: a read crashed on a view
//! freed meanwhile, now and then.) And a second thread made the UI thread: ignored, said, a panic in debug builds.
//! And a thread's apply whose writes another thread's `send_apply_notifications` took returns only once their
//! observers know them.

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

#[test]
fn writes_another_thread_took_are_told_before_this_threads_apply_returns() {
    // (Stage 18's flakes of kompoz-material3's parallel lib tests: a parallel test's frame took this thread's global
    // write and told the observers after the lock was let go, so this thread's frame went on without it and composed
    // it late.) Another thread takes the write and is slow telling it: this thread's apply, called meanwhile, returns
    // only after the observers know it. (The other thread's sleep only makes a missing wait certain to show: with the
    // wait, this passes however the threads run.)
    let state = mutable_state_of(0);
    let key = state.key();
    let this = std::thread::current().id();
    let (taken, told) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (ta, to) = (taken.clone(), told.clone());
    let _observer = Snapshot::register_apply_observer(move |keys| {
        if keys.contains(&key) && std::thread::current().id() != this {
            ta.store(true, Ordering::Release);
            std::thread::sleep(std::time::Duration::from_millis(100));
            to.store(true, Ordering::Release);
        }
    });
    state.set(1);
    let taker = std::thread::spawn(Snapshot::send_apply_notifications);
    let start = std::time::Instant::now();
    while !taken.load(Ordering::Acquire) {
        assert!(start.elapsed().as_secs() < 20, "the other thread never took the write");
        std::thread::yield_now();
    }
    Snapshot::send_apply_notifications();
    assert!(told.load(Ordering::Acquire), "this thread's apply returned before its write was told");
    taker.join().unwrap();
}
