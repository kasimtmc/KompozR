//! (stage 20) `load_video_thumbnail` from any thread, as Android's `MediaMetadataRetriever`: a thread of the app's own
//! polling it with a plain `block_on` of its own (no KompozR coroutine, no host) decodes with the platform's engine —
//! the process's, set as the platform starts —, never a stand-in; before the platform started it is none. One test:
//! the platform's engine is the process's.

use kompoz_media_engine::engine::{EngineConfig, PlaybackEngine};
use kompoz_media_engine::test_engine::{TestEngine, solid_frame_decoder};
use kompoz_media_engine::{SeekMode, set_platform_playback_engine_factory, set_playback_engine_factory};
use kompoz_media_player::load_video_thumbnail;
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

/// A plain executor: `future` polled on this thread, which sleeps until it is woken.
fn block_on<F: Future>(future: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
        std::thread::park();
    }
}

/// The thumbnail of `uri` at `position_ms` fitted to `max_size`, asked on a new thread of its own: its size and its
/// first pixel, or none.
fn on_a_thread(uri: &str, position_ms: i64, max_size: i32, mode: SeekMode) -> Option<(i32, i32, [u8; 4])> {
    let uri = uri.to_string();
    std::thread::spawn(move || {
        block_on(async move {
            let bitmap = kompoz_runtime::named_args!(load_video_thumbnail(
                uri,
                position_ms,
                max_size = max_size,
                seek_mode = mode
            ))
            .await?;
            let first = bitmap.pixels()[..4].try_into().ok()?;
            Some((bitmap.width(), bitmap.height(), first))
        })
    })
    .join()
    .expect("the thread ends")
}

#[test]
fn a_thumbnail_comes_on_any_thread_from_the_platforms_engine() {
    // Before the platform started: no engine, so none (logged), never a stand-in engine's picture.
    assert_eq!(on_a_thread("a.mp4", 1_000, 64, SeekMode::EXACT), None);

    // The platform's engine set (as a platform does as it starts): a thread of the app's own decodes with it.
    set_platform_playback_engine_factory(Some(Arc::new(|_: &EngineConfig| {
        let engine = TestEngine::new();
        engine.set_frame_decoder(Some(solid_frame_decoder(8, 4)));
        engine as Rc<dyn PlaybackEngine>
    })));
    assert_eq!(on_a_thread("a.mp4", 1_400, 4, SeekMode::EXACT), Some((4, 2, [14, 0, 0, 255])));
    assert_eq!(on_a_thread("a.mp4", 1_400, 64, SeekMode::CLOSEST_SYNC), Some((8, 4, [10, 0, 0, 255])));
    // Many threads at once, each its own.
    let threads: Vec<_> =
        (0..4).map(|i| std::thread::spawn(move || on_a_thread("a.mp4", i * 1_000, 8, SeekMode::EXACT))).collect();
    for (i, t) in threads.into_iter().enumerate() {
        assert_eq!(t.join().unwrap(), Some((8, 4, [(i * 10) as u8, 0, 0, 255])));
    }

    // A thread with its own engine (a test's) decodes with that one, the others with the platform's.
    let own = std::thread::spawn(|| {
        let engine = TestEngine::new();
        engine.set_frame_decoder(Some(solid_frame_decoder(2, 2)));
        engine.install();
        let size = block_on(async {
            let bitmap = kompoz_runtime::named_args!(load_video_thumbnail("a.mp4", 0)).await;
            bitmap.map(|b| (b.width(), b.height()))
        });
        set_playback_engine_factory(None);
        size
    });
    assert_eq!(own.join().unwrap(), Some((2, 2)));
    assert_eq!(on_a_thread("a.mp4", 0, 64, SeekMode::EXACT).map(|t| (t.0, t.1)), Some((8, 4)));

    // A platform whose engine decodes no frames: none, as on its UI thread.
    set_platform_playback_engine_factory(Some(Arc::new(|_: &EngineConfig| {
        TestEngine::new() as Rc<dyn PlaybackEngine>
    })));
    assert_eq!(on_a_thread("a.mp4", 0, 64, SeekMode::EXACT), None);
    set_platform_playback_engine_factory(None);
}
