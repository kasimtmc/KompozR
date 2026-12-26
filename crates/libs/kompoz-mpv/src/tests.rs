//! The crate's tests: over the fake mpv (its function table, [`crate::fake`]) — the instance's options, properties
//! and commands, the state's controls and observed properties, its events and async commands, the render thread's
//! frames —, and over the real libmpv where it is installed (skipped otherwise): a test source played, its frames
//! drawn by the render API.

use crate::client::{Mpv, MpvError, MpvEventKind};
use crate::fake::{self, API};
use crate::node::MpvNode;
use crate::render::{Placement, RenderThread, TargetKind};
use crate::state::MpvPlayerState;
use kompoz_coroutines::{AsFlow, Dispatcher};
use kompoz_video::VideoBitmap;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Poll, Wake, Waker};
use std::time::{Duration, Instant};

fn state(options: &[(&str, &str)]) -> (MpvPlayerState, Dispatcher) {
    let dispatcher = Dispatcher::new();
    let options: BTreeMap<String, String> = options.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    (MpvPlayerState::with_api(&API, &options, Some(&dispatcher)), dispatcher)
}

fn handle(state: &MpvPlayerState) -> *mut std::ffi::c_void {
    state.mpv().unwrap().handle()
}

#[test]
fn an_instance_starts_with_the_defaults_then_the_apps_options() {
    let (s, _d) = state(&[("hwdec", "no"), ("ytdl", "no")]);
    let f = fake::fake(handle(&s));
    assert!(f.initialized);
    let names: Vec<&str> = f.options.iter().map(|(n, _)| n.as_str()).collect();
    // (the start hook's first: the app's name for the sound system's mixers, then the defaults)
    assert_eq!(f.options[0], ("audio-client-name".to_string(), kompoz_platform_sys::system::app_name()));
    assert_eq!(names[1], "vo");
    assert_eq!(f.props.get("vo"), Some(&MpvNode::String("null".into())));
    // (the app's after the defaults: its hwdec wins)
    let hwdec: Vec<&str> = f.options.iter().filter(|(n, _)| n == "hwdec").map(|(_, v)| v.as_str()).collect();
    assert_eq!(hwdec, ["auto-safe", "no"]);
    // (no hardware decoding: no interops loaded by the render API either)
    assert!(f.options.iter().any(|(n, v)| n == "gpu-hwdec-interop" && v == "no"));
    assert!(f.observed.iter().any(|(_, n)| n == "time-pos"));
    drop(f);
    // (hardware decoding, or the app's own interops: mpv's choice, untouched)
    for options in [&[][..], &[("hwdec", "no"), ("gpu-hwdec-interop", "vaapi")][..]] {
        let (s, _d) = state(options);
        let f = fake::fake(handle(&s));
        let interops: Vec<&str> =
            f.options.iter().filter(|(n, _)| n == "gpu-hwdec-interop").map(|(_, v)| v.as_str()).collect();
        assert_eq!(
            interops,
            options.iter().filter(|(n, _)| *n == "gpu-hwdec-interop").map(|(_, v)| *v).collect::<Vec<_>>()
        );
    }
}

#[test]
fn an_instance_reports_the_apps_name_to_the_mixers_unless_the_app_names_another() {
    let (s, _d) = state(&[]);
    let f = fake::fake(handle(&s));
    assert_eq!(f.props.get("audio-client-name"), Some(&MpvNode::String(kompoz_platform_sys::system::app_name())));
    assert_ne!(f.props.get("audio-client-name"), Some(&MpvNode::String("mpv".into())));
    drop(f);
    let (s, _d) = state(&[("audio-client-name", "Night Radio")]);
    let f = fake::fake(handle(&s));
    assert_eq!(f.props.get("audio-client-name"), Some(&MpvNode::String("Night Radio".into())));
    drop(f);
    // (the client alone, without a player's state, too)
    let mpv = Mpv::with_api(&API, &[]).unwrap();
    let f = fake::fake(mpv.handle());
    assert_eq!(f.options.first().map(|(n, _)| n.as_str()), Some("audio-client-name"));
}

#[test]
fn the_state_follows_what_mpv_says() {
    let (s, d) = state(&[]);
    assert!(s.is_available() && s.error().is_none());
    assert!(s.is_idle());
    s.load("/videos/clip.mkv");
    d.run_ready();
    assert_eq!(s.path(), "/videos/clip.mkv");
    assert_eq!(s.media_title(), "clip.mkv");
    assert_eq!(s.duration(), 60.0);
    assert_eq!((s.video_width(), s.video_height()), (640, 360));
    assert!((s.aspect_ratio() - 16.0 / 9.0).abs() < 1e-6);
    assert!(!s.is_idle() && s.is_playing() && s.is_seekable());
    s.seek_to(15.0);
    d.run_ready();
    assert_eq!(s.time_pos(), 15.0);
    assert_eq!(s.progress(), 0.25);
    s.seek_by(-5.0);
    d.run_ready();
    assert_eq!(s.time_pos(), 10.0);
    s.seek_to_percent(50.0);
    d.run_ready();
    assert_eq!(s.time_pos(), 30.0);
    s.pause();
    d.run_ready();
    assert!(s.is_paused() && !s.is_playing());
    s.toggle_pause();
    d.run_ready();
    assert!(!s.is_paused());
    s.set_volume(42.0);
    s.set_is_muted(true);
    s.set_speed(1.5);
    d.run_ready();
    assert_eq!((s.volume(), s.is_muted(), s.speed()), (42.0, true, 1.5));
    s.stop();
    d.run_ready();
    assert!(s.is_idle() && s.video_width() == 0);
    let commands = fake::fake(handle(&s)).commands.clone();
    assert_eq!(commands[0], ["loadfile", "/videos/clip.mkv", "replace"]);
    assert_eq!(commands[1], ["seek", "15", "absolute+exact"]);
    assert_eq!(commands[2], ["seek", "-5", "relative"]);
}

#[test]
fn a_file_that_fails_says_why_and_the_next_forgets_it() {
    let (s, d) = state(&[]);
    s.load("/videos/missing.mkv");
    d.run_ready();
    let e = s.error().expect("the failure");
    assert_eq!(e.code(), Some(crate::ffi::MPV_ERROR_LOADING_FAILED));
    assert!(e.message().contains("loading failed"), "{e}");
    s.load("/videos/clip.mkv");
    d.run_ready();
    assert_eq!(s.error(), None);
    // (a command mpv refuses: false, said as the state's error)
    assert!(!s.command(vec!["no-such-command"]));
    assert_eq!(s.error().and_then(|e| e.code()), Some(crate::ffi::MPV_ERROR_COMMAND));
    s.clear_error();
    assert_eq!(s.error(), None);
}

#[test]
fn any_property_is_observed_from_its_first_read() {
    let (s, d) = state(&[]);
    assert_eq!(s.property("chapter"), MpvNode::None);
    assert!(s.set_property("chapter", 3i64));
    d.run_ready();
    assert_eq!(s.property("chapter"), MpvNode::Int64(3));
    assert!(s.set_property_string("sub-delay", "0.5"));
    assert_eq!(s.get_property("sub-delay"), MpvNode::Double(0.5));
    assert_eq!(s.property("sub-delay"), MpvNode::Double(0.5));
    assert!(s.set_property("sub-delay", MpvNode::Double(1.0)));
    d.run_ready();
    assert_eq!(s.property("sub-delay"), MpvNode::Double(1.0));
    let f = fake::fake(handle(&s));
    assert_eq!(f.observed.iter().filter(|(_, n)| n == "chapter").count(), 1, "observed once");
}

#[test]
fn events_reach_collectors_and_async_commands_their_results() {
    let (s, d) = state(&[]);
    let scope = kompoz_coroutines::CoroutineScope::new(&d);
    let kinds = Rc::new(RefCell::new(Vec::new()));
    let (k, events) = (kinds.clone(), s.events());
    scope.launch(async move {
        events.as_flow().collect(move |e| k.borrow_mut().push(e.kind)).await;
    });
    d.run_ready();
    s.load("/videos/clip.mkv");
    d.run_ready();
    let got = kinds.borrow().clone();
    assert!(got.contains(&MpvEventKind::StartFile) && got.contains(&MpvEventKind::FileLoaded), "{got:?}");
    assert!(got.contains(&MpvEventKind::PropertyChange));
    let result = Rc::new(RefCell::new(None));
    let (r, s2) = (result.clone(), s.clone());
    scope.launch(async move {
        *r.borrow_mut() = Some(s2.try_command_async(vec!["expand-path", "~~/x"]).await);
    });
    d.run_ready();
    assert_eq!(*result.borrow(), Some(Ok(MpvNode::String("/home/test/x".into()))));
    let failed = Rc::new(RefCell::new(None));
    let (r, s2) = (failed.clone(), s.clone());
    scope.launch(async move {
        *r.borrow_mut() = Some(s2.command_async(vec!["no-such-command"]).await);
    });
    d.run_ready();
    // (failed: none, the state's error saying why)
    assert_eq!(*failed.borrow(), Some(MpvNode::None));
    assert_eq!(s.error().and_then(|e| e.code()), Some(crate::ffi::MPV_ERROR_COMMAND));
    assert!(s.command(vec!["quit"]));
    d.run_ready();
    assert!(kinds.borrow().contains(&MpvEventKind::Shutdown));
}

#[test]
fn a_disposed_state_does_nothing_more() {
    let (s, d) = state(&[]);
    s.dispose();
    assert!(s.is_disposed());
    s.load("/videos/clip.mkv");
    d.run_ready();
    assert!(s.path().is_empty(), "no event read after dispose");
    assert!(!s.pump());
}

#[test]
fn without_mpv_the_state_says_why() {
    let s = MpvPlayerState::unavailable(MpvError::Unavailable { message: "libmpv isn't installed".into() });
    assert!(!s.is_available());
    assert_eq!(s.error().unwrap().message(), "libmpv isn't installed");
    s.load("x");
    s.play();
    assert_eq!(s.property("chapter"), MpvNode::None);
    assert!(!s.command(vec!["stop"]));
    assert_eq!(s.get_property("path"), MpvNode::None);
}

#[test]
fn turned_off_by_the_environment_mpv_isnt_loaded() {
    // (the load happens once per process: only where nothing loaded it before is the answer this one)
    if crate::ffi::load().is_err() {
        assert!(!crate::is_mpv_available());
        assert!(crate::mpv_unavailable_reason().is_some());
    }
}

struct Flag(std::sync::atomic::AtomicBool);
impl Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// The next frame of a render thread (waiting up to `within`).
fn next_frame(t: &RenderThread, seen: &mut u64, within: Duration) -> Option<Arc<kompoz_video::GpuVideoFrame>> {
    let waker = Waker::from(Arc::new(Flag(std::sync::atomic::AtomicBool::new(false))));
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        if let Poll::Ready((g, frame)) = t.poll_frame(*seen, &waker) {
            *seen = g;
            if frame.is_some() {
                return frame;
            }
            continue;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

fn first_pixel(frame: &kompoz_video::GpuVideoFrame) -> [u8; 4] {
    let kompoz_video::VideoBuffer::Planes { data, planes } = &frame.buffer else { panic!("not in memory") };
    let bytes: &[u8] = (**data).as_ref();
    let at = planes[0].offset;
    [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
}

#[test]
fn the_render_thread_draws_mpvs_frames_at_the_size_asked() {
    let mpv = Mpv::with_api(&API, &[("vo", "libmpv")]).unwrap();
    fake::fake(mpv.handle()).props.insert("fake-color".into(), MpvNode::Int64(0xff8000));
    let t = RenderThread::start(mpv.clone(), TargetKind::Frames);
    t.place(Placement { width: 64, height: 36, ..Placement::default() });
    let mut seen = 0;
    let frame = next_frame(&t, &mut seen, Duration::from_secs(10)).expect("a frame");
    // (the fake has no GL: mpv's software renderer, as on Windows and macOS)
    assert_eq!(t.backend(), Some(Ok("mpv's software renderer".to_string())));
    assert_eq!((frame.width, frame.height), (64, 36));
    assert_eq!(frame.format, kompoz_video::VideoPixelFormat::Rgba8);
    assert!(frame.planes_fit());
    assert_eq!(first_pixel(&frame), [0xff, 0x80, 0x00, 0xff], "opaque");
    // A new size: drawn again at it; mpv's frame due: drawn again.
    t.place(Placement { width: 32, height: 18, ..Placement::default() });
    let frame = next_frame(&t, &mut seen, Duration::from_secs(10)).expect("a frame at the new size");
    assert_eq!((frame.width, frame.height), (32, 18));
    fake::fake(mpv.handle()).props.insert("fake-color".into(), MpvNode::Int64(0x0000ff));
    fake::frame_due(mpv.handle());
    let frame = next_frame(&t, &mut seen, Duration::from_secs(10)).expect("the next frame");
    assert_eq!(first_pixel(&frame), [0, 0, 0xff, 0xff]);
    assert_eq!(fake::fake(mpv.handle()).render.as_ref().map(|r| r.api_type.clone()).unwrap(), "sw");
    let swaps = fake::fake(mpv.handle()).render.as_ref().map(|r| r.swaps).unwrap();
    assert!(swaps >= 3);
    drop(t);
    assert!(fake::fake(mpv.handle()).render.is_none(), "the context freed as the thread stopped");
}

// ---- The composable (over the fake) ---------------------------------------------------------------------------------

mod composable {
    use super::*;
    use crate::player::{MpvPlayer, MpvSurfaceType};
    use kompoz_foundation::prelude::*;
    use kompoz_graphics::{ContentScale, Rect, UnitExt};
    use kompoz_runtime::kompozable_lambda;
    use kompoz_test::KompozTestRule;
    use kompoz_ui::Modifier;
    use kompoz_ui::platform::LocalInspectionMode;

    /// Waits (the rule idle between real sleeps: the render thread's frames take real time) until `done`.
    fn settle(rule: &KompozTestRule, done: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            rule.wait_for_idle();
            if done() {
                return true;
            }
            if Instant::now() > end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn player(rule: &KompozTestRule, state: MpvPlayerState, scale: ContentScale, surface: MpvSurfaceType) {
        rule.set_content(kompozable_lambda!(move || {
            MpvPlayer(
                state.clone(),
                modifier = Modifier.size_wh(200.dp(), 100.dp()),
                content_scale = scale.clone(),
                surface_type = surface,
            );
        }));
    }

    /// A state of the fake's, its events read on the test's main dispatcher (a rule's: made before the state).
    fn fake_state() -> (KompozTestRule, MpvPlayerState) {
        let rule = KompozTestRule::empty();
        let state = MpvPlayerState::with_api(&API, &BTreeMap::new(), Dispatcher::try_main().as_ref());
        (rule, state)
    }

    #[test]
    fn mpvs_frames_are_drawn_as_content_at_the_pictures_size() {
        // (on the tests' one UI thread: libtest runs the tests on threads side by side)
        kompoz_test::on_the_ui_thread(|| {
            let (rule, s) = fake_state();
            fake::fake(handle(&s)).props.insert("fake-color".into(), MpvNode::Int64(0x00ff00));
            player(&rule, s.clone(), ContentScale::Fit, MpvSurfaceType::Texture);
            rule.wait_for_idle();
            assert!(rule.draw().drawn_images.is_empty(), "nothing before a video");
            s.load("/videos/clip.mkv");
            assert!(settle(&rule, || !rule.draw().drawn_images.is_empty()), "the frame is drawn");
            let canvas = rule.draw();
            // 640 × 360 fitted in 200 × 100: 178 × 100, centred — mpv drew at that size.
            let image = &canvas.drawn_images[0];
            assert_eq!((image.width(), image.height()), (178, 100));
            // (mpv's frame itself in the bitmap: the renderer uploads and draws it)
            let frame = image.video_frame().expect("mpv's frame");
            assert_eq!(first_pixel(&frame), [0, 255, 0, 255], "mpv's pixels");
            assert_eq!(canvas.image_destinations[0], Rect::new(11.0, 0.0, 189.0, 100.0));
            assert_eq!(s.video_output(), "mpv's software renderer");
            assert_eq!(fake::fake(handle(&s)).props.get("vo"), Some(&MpvNode::String("libmpv".into())));
            // Gone: no output (mpv plays on). Then Crop: the picture filling the box, drawn past it (clipped).
            rule.set_content(kompozable_lambda!(|| {}));
            rule.wait_for_idle();
            assert_eq!(
                fake::fake(handle(&s)).props.get("vo"),
                Some(&MpvNode::String("null".into())),
                "no output after"
            );
            assert_eq!(s.video_output(), "");
            player(&rule, s.clone(), ContentScale::Crop, MpvSurfaceType::Texture);
            assert!(settle(&rule, || rule.draw().drawn_images.first().is_some_and(|i| i.width() == 200)));
            let canvas = rule.draw();
            // (200 × 113 centred in 100: half of the 13 past it above, rounded as the layout rounds)
            assert_eq!(canvas.image_destinations[0], Rect::new(0.0, -6.0, 200.0, 107.0));
            drop(rule);
            s.dispose();
        });
    }

    #[test]
    fn a_native_layer_where_there_is_none_is_content() {
        // (on the tests' one UI thread: libtest runs the tests on threads side by side)
        kompoz_test::on_the_ui_thread(|| {
            let (rule, s) = fake_state();
            player(&rule, s.clone(), ContentScale::Fit, MpvSurfaceType::NativeLayer);
            s.load("/videos/clip.mkv");
            assert!(settle(&rule, || !rule.draw().drawn_images.is_empty()), "drawn as content: no layer headless");
            drop(rule);
            s.dispose();
        });
    }

    #[test]
    fn one_player_at_a_time_shows_a_states_video() {
        // (on the tests' one UI thread: libtest runs the tests on threads side by side)
        kompoz_test::on_the_ui_thread(|| {
            let (rule, s) = fake_state();
            let (a, b) = (s.clone(), s.clone());
            rule.set_content(kompozable_lambda!(move || {
                Row(content = {
                    let (a, b) = (a.clone(), b.clone());
                    move || {
                        MpvPlayer(a.clone(), modifier = Modifier.size_wh(100.dp(), 100.dp()));
                        MpvPlayer(b.clone(), modifier = Modifier.size_wh(100.dp(), 100.dp()));
                    }
                });
            }));
            s.load("/videos/clip.mkv");
            assert!(settle(&rule, || !rule.draw().drawn_images.is_empty()));
            std::thread::sleep(Duration::from_millis(100));
            rule.wait_for_idle();
            assert_eq!(rule.draw().drawn_images.len(), 1, "the first only");
            drop(rule);
            s.dispose();
        });
    }

    #[test]
    fn where_mpv_isnt_its_place_says_why_and_a_preview_what_it_is() {
        // (on the tests' one UI thread: libtest runs the tests on threads side by side)
        kompoz_test::on_the_ui_thread(|| {
            let s = MpvPlayerState::unavailable(MpvError::Unavailable { message: "libmpv isn't installed".into() });
            let rule = KompozTestRule::empty();
            player(&rule, s, ContentScale::Fit, MpvSurfaceType::Texture);
            rule.wait_for_idle();
            assert_eq!(rule.drawn_texts(), ["libmpv isn't installed"]);
            drop(rule);
            let (rule, s) = fake_state();
            let s2 = s.clone();
            rule.set_content(kompozable_lambda!(move || {
                let s = s2.clone();
                kompoz_runtime::KompozitionLocalProvider(&[LocalInspectionMode.provides(true)], move || {
                    MpvPlayer(s.clone());
                });
            }));
            rule.wait_for_idle();
            assert_eq!(rule.drawn_texts(), ["MpvPlayer (preview)"]);
            assert!(fake::fake(handle(&s)).render.is_none(), "nothing drawn by mpv in a preview");
            drop(rule);
            s.dispose();
        });
    }
}

// ---- The real libmpv (where it is installed) -------------------------------------------------------------------

/// The real tests one at a time (the dmabuf one sets the renderer's imports, the process's).
static REAL: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// The real libmpv (the tests' turn held while the guard lives), or none (the test skipped, saying why).
fn real() -> Option<parking_lot::MutexGuard<'static, ()>> {
    match crate::ffi::load() {
        Ok(_) => Some(REAL.lock()),
        Err(why) => {
            eprintln!("skipped: {why}");
            None
        }
    }
}

/// Pumps a state's events until `done` (up to `within`).
fn pump_until(s: &MpvPlayerState, within: Duration, done: impl Fn(&MpvPlayerState) -> bool) -> bool {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        s.pump();
        if done(s) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

const TEST_SOURCE: &str = "av://lavfi:testsrc2=size=320x180:rate=25";

#[test]
fn real_mpv_plays_a_test_source_and_its_frames_are_drawn() {
    let Some(_one) = real() else {
        return;
    };
    let api = crate::ffi::load().unwrap();
    let options: BTreeMap<String, String> =
        [("ao", "null"), ("hwdec", "no")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let s = MpvPlayerState::with_api(api, &options, None);
    assert!(s.is_available(), "{:?}", s.error());
    let mpv = s.mpv().unwrap();
    assert_eq!(mpv.client_api_version() >> 16, 2);
    assert_eq!(mpv.get_property_string("vo").unwrap(), "null");
    let t = RenderThread::start(mpv.clone(), TargetKind::Frames);
    s.load(TEST_SOURCE);
    assert!(pump_until(&s, Duration::from_secs(20), |s| s.video_width() > 0), "no video: {:?}", s.error());
    assert_eq!((s.video_width(), s.video_height()), (320, 180));
    assert!(s.is_playing());
    t.place(Placement { width: 160, height: 90, ..Placement::default() });
    let mut seen = 0;
    assert!(pump_until(&s, Duration::from_secs(10), |s| s
        .mpv()
        .unwrap()
        .get_property_string("vo")
        .is_ok_and(|v| v == "libmpv")));
    // (testsrc2 isn't black: something of it drawn, in a frame or a few — the first may be before the video's)
    let mut lit = false;
    for _ in 0..30 {
        let frame = next_frame(&t, &mut seen, Duration::from_secs(20)).expect("a frame of mpv's");
        assert_eq!((frame.width, frame.height), (160, 90));
        let kompoz_video::VideoBuffer::Planes { data, planes } = &frame.buffer else {
            panic!("frames in memory here: no renderer imports dmabufs")
        };
        let bytes: &[u8] = (**data).as_ref();
        let p = planes[0];
        assert!((0..90).all(|y| (0..160).all(|x| bytes[p.offset + y * p.stride + x * 4 + 3] == 255)), "opaque");
        lit = (0..90).any(|y| {
            let row = &bytes[p.offset + y * p.stride..p.offset + y * p.stride + 160 * 4];
            row.chunks(4).any(|px| px[0] > 64 || px[1] > 64 || px[2] > 64)
        });
        if lit {
            // (the right way up: testsrc2's time in a dark box at its top left — its text a good part of it, this
            // small — and nothing dark at its bottom left: its first bar's red, the rainbow crossing it)
            let dark = |y0: usize| {
                (y0..y0 + 8)
                    .flat_map(|y| (0..24).map(move |x| (x, y)))
                    .filter(|&(x, y)| bytes[p.offset + y * p.stride + x * 4..][..3].iter().all(|&c| c < 100))
                    .count()
            };
            assert!(
                dark(1) > 24 * 8 / 4 && dark(81) < 24 * 8 / 10,
                "upside down: {} dark at the top, {} at the bottom",
                dark(1),
                dark(81)
            );
            break;
        }
    }
    eprintln!("drawn with {:?}", t.backend());
    assert!(lit, "only black frames");
    // A file (testsrc2 can't be seeked in): its size, seeks while paused, the property followed.
    let clip = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/clip.mkv");
    s.load(clip);
    assert!(
        pump_until(&s, Duration::from_secs(20), |s| s.video_height() == 240 && s.path().ends_with("clip.mkv")),
        "{:?}",
        s.error()
    );
    assert_eq!(s.video_width(), 320);
    assert!(pump_until(&s, Duration::from_secs(5), |s| s.duration() > 2.9));
    s.pause();
    assert!(pump_until(&s, Duration::from_secs(5), |s| s.is_paused()));
    s.seek_to(1.5);
    assert!(pump_until(&s, Duration::from_secs(10), |s| (s.time_pos() - 1.5).abs() < 0.05), "at {}", s.time_pos());
    t.place(Placement { width: 64, height: 48, ..Placement::default() });
    // (a frame drawn before the new size may come first)
    let resized = (0..10)
        .any(|_| next_frame(&t, &mut seen, Duration::from_secs(10)).is_some_and(|f| (f.width, f.height) == (64, 48)));
    assert!(resized, "no frame at the new size");
    assert_eq!(
        s.property("estimated-vf-fps").as_double().map(|v| v > 0.0),
        s.property("estimated-vf-fps").as_double().map(|_| true)
    );
    s.set_volume(30.0);
    assert!(pump_until(&s, Duration::from_secs(5), |s| s.volume() == 30.0));
    drop(t);
    s.dispose();
}

#[test]
fn real_mpv_says_why_a_file_fails() {
    let Some(_one) = real() else {
        return;
    };
    let api = crate::ffi::load().unwrap();
    let options: BTreeMap<String, String> =
        [("ao", "null")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let s = MpvPlayerState::with_api(api, &options, None);
    s.load("/nonexistent/kompoz-mpv-test.mkv");
    assert!(pump_until(&s, Duration::from_secs(10), |s| s.error().is_some()));
    assert!(s.error().unwrap().code().is_some());
    assert!(!s.command(vec!["no-such-command"]));
    let mpv = s.mpv().unwrap();
    // (libmpv took the app's name for the mixers)
    assert_eq!(mpv.get_property_string("audio-client-name").unwrap(), kompoz_platform_sys::system::app_name());
    assert!(matches!(mpv.get_property("no-such-property"), Err(MpvError::Api { .. })));
    let r = mpv.command_node(MpvNode::Array(vec!["expand-path".into(), "~/x".into()])).unwrap();
    assert!(r.as_str().is_some_and(|p| p.ends_with("/x")), "{r:?}");
    s.dispose();
}

/// The DRM render node (major, minor) of `/dev/dri/renderD128`, if there is one.
#[cfg(target_os = "linux")]
fn render_node() -> Option<(i64, i64)> {
    use std::os::unix::fs::MetadataExt;
    let rdev = std::fs::metadata("/dev/dri/renderD128").ok()?.rdev();
    Some((i64::from(libc::major(rdev)), i64::from(libc::minor(rdev))))
}

#[cfg(target_os = "linux")]
#[test]
fn real_mpv_draws_into_dmabufs_the_renderer_imports() {
    use kompoz_video::{VideoBuffer, VideoImports, set_video_imports};
    let Some(_one) = real() else {
        return;
    };
    let Some(node) = render_node() else {
        eprintln!("skipped: no /dev/dri/renderD128");
        return;
    };
    // What the driver exports, then a renderer said to import it (as KompozR's Vulkan renderer says its formats).
    set_video_imports(VideoImports { drm_render_node: Some(node), ..VideoImports::default() });
    // (the probe's size and the test's: the modifier may depend on the size)
    let formats = std::thread::spawn(|| {
        let t = crate::gl::FramesTarget::open(true, crate::render::Shared::new(), false)?;
        Ok::<_, String>([t.exported_format(64, 64)?, t.exported_format(160, 90)?])
    })
    .join()
    .unwrap();
    let [probe, (fourcc, modifier)] = match formats {
        Ok(f) => f,
        Err(why) => {
            set_video_imports(VideoImports::default());
            eprintln!("skipped: {why}");
            return;
        }
    };
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            set_video_imports(VideoImports::default());
        }
    }
    let _reset = Reset;
    set_video_imports(VideoImports {
        drm_render_node: Some(node),
        dmabuf_formats: vec![probe, (fourcc, modifier)],
        ..VideoImports::default()
    });
    let api = crate::ffi::load().unwrap();
    let options: BTreeMap<String, String> =
        [("ao", "null"), ("hwdec", "no")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let s = MpvPlayerState::with_api(api, &options, None);
    let t = RenderThread::start(s.mpv().unwrap(), TargetKind::Frames);
    s.load(TEST_SOURCE);
    assert!(pump_until(&s, Duration::from_secs(20), |s| s.video_width() > 0), "no video: {:?}", s.error());
    t.place(Placement { width: 160, height: 90, ..Placement::default() });
    let mut seen = 0;
    let frame = next_frame(&t, &mut seen, Duration::from_secs(20));
    let frame = frame.unwrap_or_else(|| panic!("no frame of mpv's, with {:?}", t.backend()));
    assert_eq!(t.backend(), Some(Ok("OpenGL into dmabufs".to_string())));
    let VideoBuffer::DmaBuf { planes, fourcc: f, modifier: m } = &frame.buffer else { panic!("not a dmabuf") };
    assert_eq!((*f, *m), (fourcc, modifier));
    assert!(planes[0].fd >= 0 && planes[0].stride as usize >= 160 * 4);
    assert!(frame.buffer_id.is_some());
    eprintln!("dmabuf {fourcc:#x} modifier {modifier:#x}, {} plane(s)", planes.len());
    drop(frame);
    drop(t);
    s.dispose();
}

#[test]
fn real_mpv_events_reach_the_ui_thread_by_themselves() {
    // (on the tests' one UI thread: libtest runs the tests on threads side by side)
    kompoz_test::on_the_ui_thread(|| {
        let Some(_one) = real() else {
            return;
        };
        let rule = kompoz_test::KompozTestRule::empty();
        let api = crate::ffi::load().unwrap();
        let options: BTreeMap<String, String> =
            [("ao", "null")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let s = MpvPlayerState::with_api(api, &options, Dispatcher::try_main().as_ref());
        s.load("av://lavfi:testsrc2=size=320x180:rate=25:duration=3");
        let deadline = Instant::now() + Duration::from_secs(20);
        while s.duration() < 2.9 && Instant::now() < deadline {
            rule.wait_for_idle();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(s.duration() > 2.9, "duration {} (mpv's events not read on the UI thread)", s.duration());
        s.dispose();
    });
}

#[cfg(target_os = "linux")]
#[test]
fn the_libraries_shipped_with_libmpv_are_the_ones_loaded() {
    // (a library the tests don't load, with only libc's beneath it: zlib, its copy shipped "with libmpv")
    let dirs =
        ["/usr/lib", "/usr/lib64", "/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/lib/x86_64-linux-gnu"];
    let Some(system) = dirs.iter().map(|d| std::path::Path::new(d).join("libz.so.1")).find(|p| p.exists()) else {
        eprintln!("skipped: no libz.so.1");
        return;
    };
    let dir = std::env::temp_dir().join(format!("kompoz-mpv-shipped-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&system, dir.join("libz.so.1")).unwrap();
    std::fs::write(dir.join(crate::ffi::SHIPPED_LIST), "# shipped\nlibz.so.1\n").unwrap();
    assert!(crate::ffi::open_shipped(&dir.join("libmpv.so.2")).is_empty());
    // (a library asking for libz.so.1 by name now gets the shipped one: the name is taken)
    let by_name = crate::ffi::library::Library::open("libz.so.1");
    assert!(by_name.is_ok());
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    let shipped = dir.join("libz.so.1").to_string_lossy().into_owned();
    assert!(maps.lines().any(|l| l.ends_with(&shipped)), "the shipped copy is mapped");
    assert!(!maps.lines().any(|l| l.ends_with(&*system.to_string_lossy())), "not the system's");
    assert!(crate::ffi::open_shipped(&dir.join("nothing-here/libmpv.so.2")).is_empty(), "no list: nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The names an app's packages ship libmpv's files by are the packaging's (kompoz-api-index's `shipped`, which the
/// kompoz tool writes them by), and the list reads as it writes it.
#[test]
fn the_shipped_files_are_named_and_read_as_the_packaging_writes_them() {
    use kompoz_api_index::shipped;
    assert_eq!(crate::ffi::SHIPPED_FOLDER, shipped::MPV_FOLDER);
    assert_eq!(crate::ffi::SHIPPED_LIST, shipped::MPV_LIBRARIES);
    let libraries = ["libavutil.so.60".to_string(), "libz.so.1".to_string()];
    let text = shipped::libraries_text(&libraries);
    assert_eq!(crate::ffi::shipped_names(&text).collect::<Vec<_>>(), libraries);
}
