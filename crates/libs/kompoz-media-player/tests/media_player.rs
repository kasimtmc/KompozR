//! Nucleus's media-player tests over the scripted test engine — VideoPlayerStateTest (a state's defaults, volume,
//! loop, fullscreen, an error and its clearing), VideoPlayerSurfaceTest, SrtParserTest, WebVttParserTest,
//! SubtitleTrackTest — and KompozR's own of the surface (Nucleus's checks it on a desktop's screen): its frames drawn
//! as content with each content scale, the media's cues and an external subtitle track over them, the overlay, the
//! fullscreen dialog, the preview's placeholder, the state disposed of with its composition, and a thumbnail.

#![allow(non_snake_case)]

use kompoz_coroutines::LaunchedEffect;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_media_engine::test_engine::{TestEngine, solid_frame_decoder};
use kompoz_media_engine::{
    GpuVideoFrame, MediaTrack, NativeVideoSurface, PicturePart, TrackType, VideoBuffer, VideoColor, VideoPixelFormat,
    VideoPlayerError, set_playback_engine_factory,
};
use kompoz_media_player::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::platform::LocalInspectionMode;
use kompoz_ui::*;
use kompoz_video::VideoBitmap;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

type Slot = Rc<RefCell<Option<Rc<dyn VideoPlayerState>>>>;

fn state_of(slot: &Slot) -> Rc<dyn VideoPlayerState> {
    slot.borrow().clone().expect("the state was made")
}

/// Waits (the rule idle between real sleeps) until `done`: what background work (a subtitle file read) needs.
fn wait_until(rule: &KompozTestRule, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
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

/// A player of the test engine's in a 200 × 100 dp surface, its overlay a tagged box.
fn player_rule(engine: &Rc<TestEngine>, scale: ContentScale) -> (KompozTestRule, Slot) {
    engine.install();
    let slot: Slot = Rc::default();
    let s = slot.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let state = remember_video_player_state();
        *s.borrow_mut() = Some(state.clone());
        VideoPlayerSurface(
            state.clone(),
            modifier = Modifier.size_wh(200.dp(), 100.dp()).test_tag("yüzey"),
            content_scale = scale.clone(),
            overlay = || {
                Box(modifier = Modifier.size(10.dp()).test_tag("katman"));
            },
        );
    }));
    (rule, slot)
}

fn open(state: &Rc<dyn VideoPlayerState>, uri: &str) {
    state.open_uri(uri);
}

// ---- VideoPlayerStateTest ----

fn a_new_state_says_nothing_is_open() {
    let (rule, slot) = player_rule(&TestEngine::new(), ContentScale::Fit);
    let p = state_of(&slot);
    assert!(!p.has_media());
    assert!(!p.is_playing());
    assert_eq!(p.slider_pos(), 0.0);
    assert_eq!(p.volume(), 1.0);
    assert!(!p.r#loop());
    assert_eq!(p.position_text(), "00:00");
    assert_eq!(p.duration_text(), "00:00");
    assert!(!p.is_fullscreen());
    assert_eq!(p.aspect_ratio(), 16.0 / 9.0);
    drop(rule);
    set_playback_engine_factory(None);
}

fn volume_loop_and_fullscreen() {
    let (rule, slot) = player_rule(&TestEngine::new(), ContentScale::Fit);
    let p = state_of(&slot);
    p.set_volume(0.5);
    assert_eq!(p.volume(), 0.5);
    p.set_volume(-0.1);
    assert_eq!(p.volume(), 0.0, "clamped to 0");
    p.set_volume(1.5);
    assert_eq!(p.volume(), 1.0, "clamped to 1");
    p.set_loop(true);
    assert!(p.r#loop());
    assert_eq!(p.repeat_mode(), RepeatMode::ONE);
    p.set_loop(false);
    assert!(!p.r#loop());
    p.toggle_fullscreen();
    assert!(p.is_fullscreen());
    p.toggle_fullscreen();
    assert!(!p.is_fullscreen());
    drop(rule);
    set_playback_engine_factory(None);
}

fn an_error_is_kept_until_cleared() {
    let engine = TestEngine::new();
    let (rule, slot) = player_rule(&engine, ContentScale::Fit);
    let p = state_of(&slot);
    assert_eq!(p.error(), None);
    open(&p, "non_existent_file.mp4");
    rule.wait_for_idle();
    engine.last().listener().on_error(kompoz_media_engine::SessionErrorKind::Source, "No such file");
    assert!(wait_until(&rule, || p.error().is_some()));
    assert_eq!(p.error(), Some(VideoPlayerError::SourceError { message: "No such file".into() }));
    p.clear_error();
    assert_eq!(p.error(), None);
    drop(rule);
    set_playback_engine_factory(None);
}

/// A future that is ready at once (the state's `enter_pip`), its value.
fn at_once<T>(f: std::pin::Pin<Box<dyn std::future::Future<Output = T> + '_>>) -> T {
    let mut f = f;
    match f.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
        std::task::Poll::Ready(v) => v,
        std::task::Poll::Pending => panic!("ready at once"),
    }
}

/// (stage 19) Picture-in-picture: the video's own where its session has one (the player's picture-in-picture
/// enabled first: `NotEnabled` before), active as the session tells it is, closed again by `isPipActive = false`;
/// without one, the activity's — none in a test's host (its platform has none): `NotSupported`.
fn picture_in_picture_is_the_videos_own_else_the_activitys() {
    let engine = TestEngine::with_video();
    let (rule, slot) = player_rule(&engine, ContentScale::Fit);
    let p = state_of(&slot);
    open(&p, "video.mp4");
    rule.wait_for_idle();
    engine.last().ready(10_000, 1920, 1080);
    rule.wait_for_idle();
    assert!(!p.is_pip_supported() && !p.is_pip_active());
    assert_eq!(at_once(p.enter_pip()), PipResult::NotSupported);
    engine.last().set_picture_in_picture_supported(true);
    assert!(p.is_pip_supported());
    assert_eq!(at_once(p.enter_pip()), PipResult::NotEnabled);
    p.set_is_pip_enabled(true);
    assert!(p.is_pip_enabled());
    assert_eq!(at_once(p.enter_pip()), PipResult::Success);
    assert!(wait_until(&rule, || p.is_pip_active()));
    p.set_is_pip_active(false);
    assert!(wait_until(&rule, || !p.is_pip_active()));
    let commands = engine.last().commands();
    let pip: Vec<&String> = commands.iter().filter(|c| c.starts_with("pip:")).collect();
    assert_eq!(pip, ["pip:true", "pip:false"]);
    drop(rule);
    set_playback_engine_factory(None);
}

// ---- The surface ----

fn the_surface_draws_its_frames_scaled_with_the_overlay_over_them() {
    for (scale, destination) in [
        // (a 4 × 2 frame in 200 × 100: Fit and FillBounds fill it; Crop too; Inside leaves it as it is, centred)
        (ContentScale::Fit, Rect::new(0.0, 0.0, 200.0, 100.0)),
        (ContentScale::Inside, Rect::new(98.0, 49.0, 102.0, 51.0)),
        (ContentScale::FillBounds, Rect::new(0.0, 0.0, 200.0, 100.0)),
    ] {
        let engine = TestEngine::with_video();
        let (rule, slot) = player_rule(&engine, scale.clone());
        let p = state_of(&slot);
        rule.on_node_with_tag("katman").assert_exists();
        open(&p, "a.mp4");
        rule.wait_for_idle();
        let session = engine.last();
        session.ready(10_000, 4, 2);
        assert!(wait_until(&rule, || p.has_media()));
        assert_eq!(p.aspect_ratio(), 2.0);
        session.publish_frame(4, 2, [255, 0, 0, 255]);
        assert!(wait_until(&rule, || !rule.draw().drawn_images.is_empty()), "the frame is drawn ({scale:?})");
        let canvas = rule.draw();
        let image = &canvas.drawn_images[0];
        assert_eq!((image.width(), image.height()), (4, 2));
        assert_eq!(image.pixels()[..4], [255, 0, 0, 255], "the frame's pixels");
        assert_eq!(canvas.image_destinations[0], destination, "{scale:?}");
        // The next frame replaces it, in the same bitmap.
        session.publish_frame(4, 2, [0, 0, 255, 255]);
        assert!(wait_until(&rule, || rule.draw().drawn_images.first().is_some_and(|i| i.pixels()[2] == 255)));
        drop(rule);
        set_playback_engine_factory(None);
    }
}

/// Where the surface draws a frame of `width` × `height` pixels `pixel_aspect_ratio` wide (the video `shown_width`
/// wide as the session reports it) with `scale`: the destination of the one picture drawn.
fn destination_of(scale: ContentScale, width: i32, height: i32, pixel_aspect_ratio: f32, shown_width: i32) -> Rect {
    let engine = TestEngine::with_video();
    let (rule, slot) = player_rule(&engine, scale.clone());
    let p = state_of(&slot);
    open(&p, "a.mp4");
    rule.wait_for_idle();
    let session = engine.last();
    session.ready(10_000, shown_width, height);
    assert!(wait_until(&rule, || p.has_media()));
    session.publish_frame_of_pixels(width, height, [0, 200, 0, 255], pixel_aspect_ratio);
    assert!(wait_until(&rule, || !rule.draw().drawn_images.is_empty()), "the frame is drawn ({scale:?})");
    let canvas = rule.draw();
    assert_eq!(canvas.drawn_images.len(), 1, "{scale:?}");
    let destination = canvas.image_destinations[0];
    drop(rule);
    set_playback_engine_factory(None);
    destination
}

fn every_content_scale_places_the_picture_as_composes_does() {
    // (a square 4 × 4 picture in the 200 × 100 surface, centred: what Compose's Image does with each ContentScale —
    // the picture's shape kept by all but FillBounds, cut by the surface where it goes past)
    for (scale, destination) in [
        (ContentScale::Fit, Rect::new(50.0, 0.0, 150.0, 100.0)),
        (ContentScale::Inside, Rect::new(98.0, 48.0, 102.0, 52.0)),
        (ContentScale::None, Rect::new(98.0, 48.0, 102.0, 52.0)),
        (ContentScale::Crop, Rect::new(0.0, -50.0, 200.0, 150.0)),
        (ContentScale::FillWidth, Rect::new(0.0, -50.0, 200.0, 150.0)),
        (ContentScale::FillHeight, Rect::new(50.0, 0.0, 150.0, 100.0)),
        (ContentScale::FillBounds, Rect::new(0.0, 0.0, 200.0, 100.0)),
        (ContentScale::FixedScale(10.0), Rect::new(80.0, 30.0, 120.0, 70.0)),
    ] {
        assert_eq!(destination_of(scale.clone(), 4, 4, 1.0, 4), destination, "{scale:?}");
        // An anamorphic picture of the same shape (3 × 4 pixels, each 4:3 wide: shown 4 × 4) lands the same: scaled
        // as it is shown, never as it is stored.
        assert_eq!(destination_of(scale.clone(), 3, 4, 4.0 / 3.0, 4), destination, "{scale:?} (anamorphic)");
    }
    // A picture taller than the surface (a phone's upright video): Fit keeps it whole and its shape, Crop fills the
    // width and cuts the top and bottom.
    assert_eq!(destination_of(ContentScale::Fit, 9, 16, 1.0, 9), Rect::new(72.0, 0.0, 128.0, 100.0));
    assert_eq!(destination_of(ContentScale::Crop, 9, 16, 1.0, 9), Rect::new(0.0, -128.0, 200.0, 228.0));
}

fn an_anamorphic_picture_is_shown_as_wide_as_its_pixels_say() {
    // 3 × 2 pixels each twice as wide as high: a 3:1 picture (6 × 2 shown), never 3:2.
    let engine = TestEngine::with_video();
    let (rule, slot) = player_rule(&engine, ContentScale::Fit);
    let p = state_of(&slot);
    open(&p, "a.mp4");
    rule.wait_for_idle();
    let session = engine.last();
    session.ready(10_000, 6, 2);
    assert!(wait_until(&rule, || p.has_media()));
    assert_eq!(p.aspect_ratio(), 3.0, "the size the session reports is the shown one");
    session.publish_frame_of_pixels(3, 2, [0, 0, 255, 255], 2.0);
    assert!(wait_until(&rule, || !rule.draw().drawn_images.is_empty()));
    let canvas = rule.draw();
    // (the stored pixels drawn, stretched: 200 × 66.7 in the middle of the 200 × 100 surface)
    assert_eq!((canvas.drawn_images[0].width(), canvas.drawn_images[0].height()), (3, 2));
    assert_eq!(canvas.image_destinations[0], Rect::new(0.0, 17.0, 200.0, 84.0));
    // Square pixels again (an adaptive stream's next variant): the same bitmap size, drawn at its own shape.
    session.publish_frame(3, 2, [0, 0, 255, 255]);
    assert!(wait_until(&rule, || rule.draw().image_destinations.first() == Some(&Rect::new(25.0, 0.0, 175.0, 100.0))));
    drop(rule);
    set_playback_engine_factory(None);
}

fn a_variant_of_another_shape_reaches_the_layout() {
    // An app sizes its surface by the player's aspect ratio (Nucleus's way); a variant of another shape (an adaptive
    // stream switching) changes it, and the surface's box with it.
    let engine = TestEngine::with_video();
    engine.install();
    let slot: Slot = Rc::default();
    let s = slot.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let state = remember_video_player_state();
        *s.borrow_mut() = Some(state.clone());
        VideoPlayerSurface(
            state.clone(),
            modifier = Modifier.width(320.dp()).aspect_ratio(state.aspect_ratio()).test_tag("yüzey"),
        );
    }));
    let p = state_of(&slot);
    open(&p, "a.m3u8");
    rule.wait_for_idle();
    let session = engine.last();
    session.ready(10_000, 320, 180);
    assert!(wait_until(&rule, || p.has_media()));
    rule.on_node_with_tag("yüzey").assert_height_is_equal_to(180.dp());
    session.publish_frame(320, 180, [200, 0, 0, 255]);
    assert!(wait_until(&rule, || !rule.draw().drawn_images.is_empty()));
    assert_eq!(rule.draw().image_destinations[0], Rect::new(0.0, 0.0, 320.0, 180.0));
    // The 4:3 variant: the size reported, the box 240 high, the picture filling it.
    session.listener().on_video_size(240, 180);
    session.publish_frame(240, 180, [0, 200, 0, 255]);
    assert!(wait_until(&rule, || p.aspect_ratio() == 4.0 / 3.0));
    rule.on_node_with_tag("yüzey").assert_height_is_equal_to(240.dp());
    assert!(wait_until(&rule, || rule.draw().image_destinations.first() == Some(&Rect::new(0.0, 0.0, 320.0, 240.0))));
    drop(rule);
    set_playback_engine_factory(None);
}

fn fullscreen_on_an_upright_phone_keeps_the_pictures_shape() {
    // A phone held upright (360 × 720): the 16:9 video fullscreen is as wide as the screen, its shape kept, black
    // above and below — never stretched to the screen's shape; Crop fills the screen's height and cuts the sides.
    // (in the page: a box of 360 × 203 — 202.5 laid out whole — at the top)
    for (scale, in_page, destination) in [
        (ContentScale::Fit, Rect::new(0.0, 0.0, 360.0, 203.0), Rect::new(0.0, 259.0, 360.0, 462.0)),
        (ContentScale::Crop, Rect::new(0.0, 0.0, 361.0, 203.0), Rect::new(-460.0, 0.0, 820.0, 720.0)),
        (ContentScale::FillWidth, Rect::new(0.0, 0.0, 360.0, 203.0), Rect::new(0.0, 259.0, 360.0, 462.0)),
    ] {
        let engine = TestEngine::with_video();
        engine.install();
        let slot: Slot = Rc::default();
        let s = slot.clone();
        let sc = scale.clone();
        let rule = KompozTestRule::with_viewport(
            kompozable_lambda!(move || {
                let state = remember_video_player_state();
                *s.borrow_mut() = Some(state.clone());
                VideoPlayerSurface(
                    state.clone(),
                    modifier = Modifier.fill_max_width().aspect_ratio(state.aspect_ratio()),
                    content_scale = sc.clone(),
                );
            }),
            IntSize::new(360, 720),
        );
        let p = state_of(&slot);
        open(&p, "a.mp4");
        rule.wait_for_idle();
        let session = engine.last();
        session.ready(10_000, 16, 9);
        assert!(wait_until(&rule, || p.has_media()));
        // (an anamorphic 12 × 9 of pixels 4:3 wide: shown 16 × 9)
        session.publish_frame_of_pixels(12, 9, [0, 200, 0, 255], 4.0 / 3.0);
        assert!(wait_until(&rule, || !rule.draw().drawn_images.is_empty()));
        assert_eq!(rule.draw().image_destinations[0], in_page, "{scale:?} in the page");
        p.toggle_fullscreen();
        assert!(
            wait_until(&rule, || rule.draw().image_destinations.first() == Some(&destination)),
            "{scale:?} fullscreen: {:?}",
            rule.draw().image_destinations
        );
        assert_eq!(rule.draw().drawn_images.len(), 1, "the picture only in the fullscreen dialog");
        drop(rule);
        set_playback_engine_factory(None);
    }
}

/// (stage 18) A native layer of the test's (a Wayland one's handle: cut to the part that shows), where it was placed.
#[derive(Default)]
struct TestLayer {
    placed: RefCell<Vec<(IntRect, Option<IntRect>)>>,
}

impl kompoz_ui::platform::NativeLayer for TestLayer {
    fn handle(&self) -> kompoz_ui::platform::NativeLayerHandle {
        kompoz_ui::platform::NativeLayerHandle::Wayland { display: 1, surface: 2 }
    }
    fn place(&self, bounds: IntRect, visible: Option<IntRect>) {
        self.placed.borrow_mut().push((bounds, visible));
    }
    fn size(&self) -> (i32, i32) {
        match self.placed.borrow().last() {
            Some((_, Some(v))) => (v.width(), v.height()),
            _ => (0, 0),
        }
    }
}

/// A platform whose windows have native layers: [`TestLayer`]s, the last one made kept.
#[derive(Default)]
struct LayerPlatform {
    layer: RefCell<Option<Rc<TestLayer>>>,
}

impl kompoz_ui::platform::PlatformCallbacks for LayerPlatform {
    fn native_layer(&self) -> Option<Rc<dyn kompoz_ui::platform::NativeLayer>> {
        let layer = Rc::new(TestLayer::default());
        *self.layer.borrow_mut() = Some(layer.clone());
        Some(layer)
    }
}

/// Where a native layer is placed for a `width` × `height` video (shown size) with `scale` in the 200 × 100 surface:
/// the layer's last place, and the part of the picture the session was told shows.
fn native_place_of(scale: ContentScale, width: i32, height: i32) -> (IntRect, Option<IntRect>, PicturePart) {
    native_place_with(scale, move |session| session.ready(10_000, width, height))
}

/// [`native_place_of`] with the session made ready by `ready`.
fn native_place_with(
    scale: ContentScale,
    ready: impl FnOnce(&kompoz_media_engine::test_engine::TestSession),
) -> (IntRect, Option<IntRect>, PicturePart) {
    let engine = TestEngine::with_video();
    engine.install();
    let slot: Slot = Rc::default();
    let s = slot.clone();
    let shown = Rc::new(mutable_state_of(false));
    let on = shown.clone();
    let sc = scale.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let state = remember_video_player_state();
        *s.borrow_mut() = Some(state.clone());
        // (composed once the platform with layers is the host's: the layer is made as the surface first is)
        if on.get() {
            VideoPlayerSurface(
                state.clone(),
                modifier = Modifier.size_wh(200.dp(), 100.dp()),
                content_scale = sc.clone(),
                surface_type = VideoSurfaceType::NativeLayer,
            );
        }
    }));
    let platform = Rc::new(LayerPlatform::default());
    rule.host().set_callbacks(platform.clone());
    shown.set(true);
    let p = state_of(&slot);
    open(&p, "a.mp4");
    rule.wait_for_idle();
    let session = engine.last();
    ready(&session);
    assert!(wait_until(&rule, || p.has_media()));
    rule.wait_for_idle();
    let layer = platform.layer.borrow().clone().expect("a native layer was made");
    let (bounds, visible) = *layer.placed.borrow().last().expect("the layer was placed");
    assert!(rule.draw().drawn_images.is_empty(), "no frame drawn as content ({scale:?})");
    let told = session.native_surfaces();
    let part = match told.last() {
        Some(Some(NativeVideoSurface::Wayland { width, height, part, .. })) => {
            let v = visible.expect("shown");
            assert_eq!((*width, *height), (v.width(), v.height()), "{scale:?}: the surface's size is the shown part's");
            *part
        }
        other => panic!("{scale:?}: the session was told {other:?}"),
    };
    drop(rule);
    set_playback_engine_factory(None);
    (bounds, visible, part)
}

fn a_native_layer_is_placed_as_each_content_scale_says() {
    // (a square video in the 200 × 100 surface: the layer where the frames would be drawn as content —
    // `every_content_scale_places_the_picture_as_composes_does`' places —, the part that shows what the surface
    // leaves of it)
    let whole = |w: i32, h: i32| Some(IntRect::new(0, 0, w, h));
    for (scale, bounds, visible) in [
        (ContentScale::Fit, IntRect::new(50, 0, 150, 100), whole(100, 100)),
        (ContentScale::Inside, IntRect::new(98, 48, 102, 52), whole(4, 4)),
        (ContentScale::None, IntRect::new(98, 48, 102, 52), whole(4, 4)),
        (ContentScale::Crop, IntRect::new(0, -50, 200, 150), Some(IntRect::new(0, 50, 200, 150))),
        (ContentScale::FillWidth, IntRect::new(0, -50, 200, 150), Some(IntRect::new(0, 50, 200, 150))),
        (ContentScale::FillHeight, IntRect::new(50, 0, 150, 100), whole(100, 100)),
        (ContentScale::FillBounds, IntRect::new(0, 0, 200, 100), whole(200, 100)),
        (ContentScale::FixedScale(10.0), IntRect::new(80, 30, 120, 70), whole(40, 40)),
    ] {
        let (b, v, part) = native_place_of(scale.clone(), 4, 4);
        assert_eq!((b, v), (bounds, visible), "{scale:?}");
        // (the session told the picture's size and its part that shows: a cut layer's video cut the same)
        let v = visible.unwrap();
        let expected = PicturePart {
            width: bounds.width(),
            height: bounds.height(),
            left: v.left,
            top: v.top,
            right: v.right,
            bottom: v.bottom,
        };
        assert_eq!(part, expected, "{scale:?}");
    }
    // An upright video: Fit keeps it whole and narrow, Crop as wide as the surface and cut above and below,
    // FillBounds the whole surface (stretched).
    let (b, v, _) = native_place_of(ContentScale::Fit, 9, 16);
    assert_eq!((b, v), (IntRect::new(72, 0, 128, 100), Some(IntRect::new(0, 0, 56, 100))));
    let (b, v, part) = native_place_of(ContentScale::Crop, 9, 16);
    assert_eq!((b, v), (IntRect::new(0, -128, 200, 228), Some(IntRect::new(0, 128, 200, 228))));
    assert!(!part.is_whole());
    let (b, _, part) = native_place_of(ContentScale::FillBounds, 9, 16);
    assert_eq!(b, IntRect::new(0, 0, 200, 100));
    assert!(part.is_whole());
}

fn a_turned_videos_native_layer_has_the_turned_pictures_shape() {
    // (a phone's portrait clip: stored 1920 × 1080, turned a quarter clockwise — shown 1080 × 1920, as the engines
    // report it; the native layer laid out by that shape, as the frames drawn as content are)
    let turned = |session: &kompoz_media_engine::test_engine::TestSession| session.ready_turned(10_000, 1920, 1080, 1);
    // Fit: a narrow upright picture in the middle of the 200 × 100 surface, all of it shown.
    let (b, v, part) = native_place_with(ContentScale::Fit, turned);
    assert_eq!((b, v), (IntRect::new(72, 0, 128, 100), Some(IntRect::new(0, 0, 56, 100))));
    assert_eq!((part.width, part.height), (56, 100), "the part is one of the turned picture");
    assert!(part.is_whole());
    assert_eq!(part.cut_of_turned(1920, 1080, 1, false), (0, 0, 0, 0));
    // Crop: as wide as the surface, cut above and below — of the stored picture, its left and right (a sink that
    // turns after cutting is given those; one that cuts after turning, the turned picture's top and bottom).
    let (b, v, part) = native_place_with(ContentScale::Crop, turned);
    assert_eq!((b, v), (IntRect::new(0, -128, 200, 228), Some(IntRect::new(0, 128, 200, 228))));
    assert_eq!(part, PicturePart { width: 200, height: 356, left: 0, top: 128, right: 200, bottom: 228 });
    assert_eq!(part.cut_of(1080, 1920), (0, 690, 0, 690), "cut after the turn");
    assert_eq!(part.cut_of_turned(1920, 1080, 1, false), (690, 0, 690, 0), "cut before the turn");
    // Turned half way: the stored shape (wide), the cut the same sides turned over.
    let half = |session: &kompoz_media_engine::test_engine::TestSession| session.ready_turned(10_000, 1920, 1080, 2);
    let (b, _, part) = native_place_with(ContentScale::Fit, half);
    assert_eq!(b, IntRect::new(11, 0, 189, 100));
    assert!(part.is_whole());
}

fn a_native_layer_follows_the_videos_size() {
    // (an adaptive stream's variant of another shape: the layer placed again at the new picture's place)
    let engine = TestEngine::with_video();
    engine.install();
    let slot: Slot = Rc::default();
    let s = slot.clone();
    let shown = Rc::new(mutable_state_of(false));
    let on = shown.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let state = remember_video_player_state();
        *s.borrow_mut() = Some(state.clone());
        if on.get() {
            VideoPlayerSurface(
                state.clone(),
                modifier = Modifier.size_wh(200.dp(), 100.dp()),
                surface_type = VideoSurfaceType::NativeLayer,
            );
        }
    }));
    let platform = Rc::new(LayerPlatform::default());
    rule.host().set_callbacks(platform.clone());
    shown.set(true);
    let p = state_of(&slot);
    open(&p, "a.m3u8");
    rule.wait_for_idle();
    let session = engine.last();
    session.ready(10_000, 4, 4);
    assert!(wait_until(&rule, || p.has_media()));
    rule.wait_for_idle();
    let layer = platform.layer.borrow().clone().expect("a native layer was made");
    assert_eq!(layer.placed.borrow().last().map(|p| p.0), Some(IntRect::new(50, 0, 150, 100)));
    session.listener().on_video_size(8, 4);
    assert!(wait_until(&rule, || layer.placed.borrow().last().map(|p| p.0) == Some(IntRect::new(0, 0, 200, 100))));
    drop(rule);
    set_playback_engine_factory(None);
}

/// A decoder's frame (`source`'s element on the web, else its planes): `w` × `h` shown, converted on the GPU.
fn gpu_frame(w: i32, h: i32, source: u32) -> GpuVideoFrame {
    GpuVideoFrame::new(w, h, VideoPixelFormat::Rgba8, VideoColor::BT709, VideoBuffer::Web { source }, None)
}

/// The web frame a bitmap holds, if any: its element's handle.
fn web_source(image: &ImageBitmap) -> Option<u32> {
    image.video_frame().and_then(|f| match f.buffer {
        VideoBuffer::Web { source } => Some(source),
        _ => None,
    })
}

fn a_decoders_frame_is_drawn_as_one_decoded() {
    // (every platform's engine's way: the session hands the decoder's frame, the renderer converts it on the GPU)
    let engine = TestEngine::with_video();
    let (rule, slot) = player_rule(&engine, ContentScale::Fit);
    let p = state_of(&slot);
    open(&p, "a.mp4");
    rule.wait_for_idle();
    let session = engine.last();
    session.ready(10_000, 4, 2);
    assert!(wait_until(&rule, || p.has_media()));
    session.publish_video_frame(gpu_frame(4, 2, 9));
    assert!(wait_until(&rule, || !rule.draw().drawn_images.is_empty()), "the frame is drawn");
    let canvas = rule.draw();
    let image = canvas.drawn_images[0].clone();
    assert_eq!((image.width(), image.height(), web_source(&image)), (4, 2, Some(9)));
    assert_eq!(canvas.image_destinations[0], Rect::new(0.0, 0.0, 200.0, 100.0));
    // Each new frame: the same bitmap, a new version (copied again as it is drawn).
    let version = image.version();
    session.publish_video_frame(gpu_frame(4, 2, 9));
    assert!(wait_until(&rule, || rule.draw().drawn_images.first().is_some_and(|i| i.version() > version)));
    assert_eq!(rule.draw().drawn_images[0].id(), image.id());
    // Another size: another bitmap of it.
    session.publish_video_frame(gpu_frame(8, 2, 9));
    assert!(wait_until(&rule, || rule.draw().drawn_images.first().is_some_and(|i| i.width() == 8)));
    // Another media, another session: its element's frames.
    open(&p, "b.mp4");
    rule.wait_for_idle();
    let next = engine.last();
    next.ready(10_000, 8, 2);
    next.publish_video_frame(gpu_frame(8, 2, 11));
    assert!(wait_until(&rule, || rule.draw().drawn_images.first().is_some_and(|i| web_source(i) == Some(11))));
    drop(rule);
    set_playback_engine_factory(None);
}

fn a_thumbnail_comes_from_the_engines_loader_where_it_has_one() {
    let engine = TestEngine::new();
    // (the decoder, off the UI thread, is the loader's fallback: the loader is asked first)
    engine.set_frame_decoder(Some(solid_frame_decoder(640, 360)));
    let asked: Rc<RefCell<Vec<(String, i64, SeekMode, i32)>>> = Rc::default();
    let a = asked.clone();
    engine.set_frame_loader(Some(Rc::new(
        move |uri: &str, position_ms, seek_mode, max_size, _: &std::collections::BTreeMap<String, String>| {
            a.borrow_mut().push((uri.to_string(), position_ms, seek_mode, max_size));
            let fail = uri == "kayıp.mp4";
            Box::pin(async move {
                // (already fitted, as the web's canvas draws it)
                (!fail).then(|| kompoz_media_engine::VideoFrame::new(2, 1, vec![0, 200, 0, 255, 0, 200, 0, 255]))
            })
        },
    )));
    engine.install();
    let got: Rc<RefCell<Vec<Option<ImageBitmap>>>> = Rc::default();
    let g = got.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let g = g.clone();
        LaunchedEffect((), async move {
            let found = load_video_thumbnail("a.webm", -5, max_size = 64).await;
            let missing = load_video_thumbnail("kayıp.mp4", 1_000, seek_mode = SeekMode::CLOSEST_SYNC).await;
            g.borrow_mut().extend([found, missing]);
        });
    }));
    assert!(wait_until(&rule, || got.borrow().len() == 2));
    let got = got.borrow();
    let bitmap = got[0].clone().expect("a thumbnail");
    assert_eq!((bitmap.width(), bitmap.height()), (2, 1));
    assert_eq!(bitmap.pixels()[..4], [0, 200, 0, 255]);
    assert!(got[1].is_none(), "a media that can't be read: none");
    assert_eq!(
        *asked.borrow(),
        [
            ("a.webm".to_string(), 0, SeekMode::EXACT, 64),
            ("kayıp.mp4".to_string(), 1_000, SeekMode::CLOSEST_SYNC, DEFAULT_THUMBNAIL_SIZE)
        ]
    );
    drop(rule);
    set_playback_engine_factory(None);
}

/// (stage 20) A decoder's panic on a corrupt video: none, as a media that can't be read, the app going on — the
/// background decoder's (the desktops', Android's, the headless platform's) and the web's loader's (its call and its
/// polling); a thumbnail after it decoded as before.
fn a_decoders_panic_gives_no_thumbnail() {
    let engine = TestEngine::new();
    let good = solid_frame_decoder(640, 360);
    engine.set_frame_decoder(Some(Arc::new(
        move |uri: &str, position_ms, seek, headers: &BTreeMap<String, String>| {
            if uri == "bozuk.mp4" {
                panic!("a decoder's panic (expected in this test)");
            }
            good(uri, position_ms, seek, headers)
        },
    )));
    engine.install();
    let got: Rc<RefCell<Vec<Option<ImageBitmap>>>> = Rc::default();
    let g = got.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let g = g.clone();
        LaunchedEffect((), async move {
            let corrupt = load_video_thumbnail("bozuk.mp4", 0).await;
            let after = load_video_thumbnail("a.mp4", 0).await;
            g.borrow_mut().extend([corrupt, after]);
        });
    }));
    assert!(wait_until(&rule, || got.borrow().len() == 2));
    assert!(got.borrow()[0].is_none(), "the decoder's panic: none");
    assert!(got.borrow()[1].is_some(), "the next one decoded");
    drop(rule);
    // The web's loader: panicking as it is called, and as it is polled.
    engine.set_frame_loader(Some(Rc::new(|uri: &str, _: i64, _: SeekMode, _: i32, _: &BTreeMap<String, String>| {
        if uri == "bozuk.webm" {
            panic!("a loader's panic (expected in this test)");
        }
        let polled = uri == "bozuk-sonra.webm";
        Box::pin(async move {
            if polled {
                panic!("a loader's panic as it is polled (expected in this test)");
            }
            Some(kompoz_media_engine::VideoFrame::new(1, 1, vec![0, 200, 0, 255]))
        })
    })));
    let got: Rc<RefCell<Vec<Option<ImageBitmap>>>> = Rc::default();
    let g = got.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let g = g.clone();
        LaunchedEffect((), async move {
            let called = load_video_thumbnail("bozuk.webm", 0).await;
            let polled = load_video_thumbnail("bozuk-sonra.webm", 0).await;
            let fine = load_video_thumbnail("a.webm", 0).await;
            g.borrow_mut().extend([called, polled, fine]);
        });
    }));
    assert!(wait_until(&rule, || got.borrow().len() == 3));
    let got = got.borrow();
    assert!(got[0].is_none() && got[1].is_none(), "the loader's panics: none");
    assert!(got[2].is_some(), "the next one loaded");
    drop(rule);
    set_playback_engine_factory(None);
}

fn the_medias_cues_and_an_external_track_are_drawn_over_the_picture() {
    let engine = TestEngine::with_video();
    let (rule, slot) = player_rule(&engine, ContentScale::Fit);
    let p = state_of(&slot);
    open(&p, "a.mp4");
    rule.wait_for_idle();
    let session = engine.last();
    session.ready(10_000, 4, 2);
    session.listener().on_tracks(vec![MediaTrack::new("t:0", TrackType::TEXT)]);
    session.listener().on_cues(vec!["Merhaba".into(), "dünya".into()]);
    assert!(wait_until(&rule, || p.cues().len() == 2));
    rule.on_node_with_text("Merhaba\ndünya").assert_exists();
    p.clear_track_selection(TrackType::TEXT);
    rule.on_node_with_text("Merhaba\ndünya").assert_does_not_exist();

    // An SRT file of the app's, its cue at the position shown.
    let dir = std::env::temp_dir().join(format!("kompoz-media-player-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let srt = dir.join("tr.srt");
    std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:05,000\nAltyazı\n").unwrap();
    let track = SubtitleTrack("Türkçe", "tr", srt.display().to_string());
    p.available_subtitle_tracks().add(track.clone());
    p.select_subtitle_track(Some(track.clone()));
    assert!(p.subtitles_enabled());
    assert!(wait_until(&rule, || !rule.on_all_nodes_with_text("Altyazı").fetch_semantics_nodes().is_empty()));
    p.disable_subtitles();
    assert!(p.current_subtitle_track().is_none());
    rule.on_node_with_text("Altyazı").assert_does_not_exist();
    let _ = std::fs::remove_dir_all(&dir);
    drop(rule);
    set_playback_engine_factory(None);
}

fn fullscreen_moves_the_video_into_a_dialog() {
    let engine = TestEngine::with_video();
    let (rule, slot) = player_rule(&engine, ContentScale::Fit);
    let p = state_of(&slot);
    open(&p, "a.mp4");
    rule.wait_for_idle();
    engine.last().ready(10_000, 4, 2);
    assert!(wait_until(&rule, || p.has_media()));
    rule.on_all_nodes_with_tag("katman").assert_count_equals(1);
    p.toggle_fullscreen();
    // (the overlay in the dialog too, the video only there)
    assert!(wait_until(&rule, || rule.on_all_nodes_with_tag("katman").fetch_semantics_nodes().len() == 2));
    p.set_is_fullscreen(false);
    rule.on_all_nodes_with_tag("katman").assert_count_equals(1);
    drop(rule);
    set_playback_engine_factory(None);
}

fn the_state_goes_with_its_composition() {
    let engine = TestEngine::new();
    engine.install();
    let shown = mutable_state_of(true);
    let s = shown.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if s.get() {
            let state = remember_video_player_state();
            let state2 = state.clone();
            LaunchedEffect((), async move { state2.open_uri("a.mp4") });
            VideoPlayerSurface(state, modifier = Modifier.size(50.dp()).test_tag("v"));
        }
    }));
    assert!(wait_until(&rule, || !engine.sessions().is_empty()));
    let session = engine.last();
    assert!(!session.released());
    shown.set(false);
    assert!(wait_until(&rule, || session.released()), "disposed of with its composition");
    drop(rule);
    set_playback_engine_factory(None);
}

fn a_preview_shows_a_placeholder() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        KompozitionLocalProvider(&[LocalInspectionMode.provides(true)], || {
            let state: Rc<dyn VideoPlayerState> = remember(|| Rc::new(PreviewableVideoPlayerState::default()));
            VideoPlayerSurface(state, modifier = Modifier.size(100.dp()));
        });
    }));
    rule.on_node_with_text("VideoPlayerSurface (preview)").assert_exists();
    let preview = named_args!(PreviewableVideoPlayerState(is_playing = false, duration_text = "01:00".to_string()));
    assert!(preview.has_media() && !preview.is_playing());
    assert_eq!(preview.duration_text(), "01:00");
    assert_eq!(preview.slider_pos(), 500.0);
    preview.set_volume(0.3);
    assert_eq!(preview.volume(), 0.3);
}

fn a_thumbnail_is_a_frame_fitted() {
    let engine = TestEngine::new();
    engine.set_frame_decoder(Some(solid_frame_decoder(640, 360)));
    engine.install();
    let got: Rc<RefCell<Option<[Option<ImageBitmap>; 2]>>> = Rc::default();
    let g = got.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let g = g.clone();
        LaunchedEffect((), async move {
            let bitmap = load_video_thumbnail("a.mp4", 1_400, max_size = 320).await;
            // (stage 20) a gallery's cover: the key frame nearest (the test decoder's: one each second)
            let cover = load_video_thumbnail("a.mp4", 1_400, max_size = 96, seek_mode = SeekMode::CLOSEST_SYNC).await;
            *g.borrow_mut() = Some([bitmap, cover]);
        });
    }));
    assert!(wait_until(&rule, || got.borrow().is_some()));
    let [bitmap, cover] = got.borrow().clone().unwrap();
    let bitmap = bitmap.expect("a thumbnail");
    assert_eq!((bitmap.width(), bitmap.height()), (320, 180));
    assert_eq!(bitmap.pixels()[..4], [14, 0, 0, 255], "the frame at 1.4 s");
    let cover = cover.expect("a cover");
    assert_eq!((cover.width(), cover.height()), (96, 54), "fitted, its aspect ratio kept");
    assert_eq!(cover.pixels()[..4], [10, 0, 0, 255], "the key frame at 1 s");
    drop(rule);
    set_playback_engine_factory(None);
}

fn a_media_the_reader_doesnt_know_is_probed_by_a_silent_session() {
    let engine = TestEngine::with_video();
    engine.install();
    let got: Rc<RefCell<Vec<Option<MediaProbe>>>> = Rc::default();
    let g = got.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        // (two at once: one session after the other)
        for uri in ["data:bir", "data:iki"] {
            let g = g.clone();
            LaunchedEffect(uri, async move {
                let probe = probe_media(uri).await;
                g.borrow_mut().push(probe);
            });
        }
    }));
    assert!(wait_until(&rule, || !engine.sessions().is_empty()));
    let session = engine.last();
    session.ready(10_000, 320, 240);
    let mut french = MediaTrack::new("a:0", TrackType::AUDIO);
    (french.language, french.selected) = (Some("fr".into()), true);
    session.listener().on_tracks(vec![french]);
    rule.wait_for_idle();
    assert_eq!((engine.sessions().len(), got.borrow().len()), (1, 0), "its first frame is waited for");
    session.publish_frame(4, 2, [0, 0, 0, 255]);
    assert!(wait_until(&rule, || got.borrow().len() == 1 && engine.sessions().len() == 2));
    let probe = got.borrow()[0].clone().expect("a probe");
    let video = probe.video.expect("its video");
    assert_eq!((probe.duration_ms, video.width, video.height), (Some(10_000), 320, 240));
    assert_eq!(probe.audio_tracks[0].language.as_deref(), Some("fr"));
    assert!(session.released() && !session.used_after_release());
    let commands = session.commands();
    assert!(commands.iter().all(|c| !c.contains("play")), "never played: {commands:?}");

    // One that can't be opened: none, released too.
    let failed = engine.last();
    failed.listener().on_error(kompoz_media_engine::SessionErrorKind::Source, "no");
    assert!(wait_until(&rule, || got.borrow().len() == 2));
    assert!(got.borrow()[1].is_none() && failed.released());
    drop(rule);
    set_playback_engine_factory(None);
}

// ---- SrtParserTest, WebVttParserTest, SubtitleTrackTest ----

fn srt_files_are_read() {
    let srt = "1\n00:00:01,000 --> 00:00:04,000\nThis is the first subtitle\n\n2\n00:00:05,500 --> 00:00:07,500\n\
               This is the second subtitle\n\n3\n00:01:00,000 --> 00:01:30,000\nThis is the third subtitle\n\
               with multiple lines";
    let list = SrtParser.parse(srt);
    assert_eq!(list.cues.len(), 3);
    assert_eq!((list.cues[0].start_time, list.cues[0].end_time), (1000, 4000));
    assert_eq!(list.cues[0].text, "This is the first subtitle");
    assert_eq!((list.cues[1].start_time, list.cues[1].end_time), (5500, 7500));
    assert_eq!((list.cues[2].start_time, list.cues[2].end_time), (60000, 90000));
    assert_eq!(list.cues[2].text, "This is the third subtitle\nwith multiple lines");

    let invalid = "Invalid line\n\n1\n00:00:01,000 --> 00:00:04,000\nValid subtitle\n\nNot a sequence number\n\
                   00:00:05,500 --> 00:00:07,500\nThis should be skipped\n\n2\nInvalid timing line\n\
                   This should be skipped\n\n3\n00:01:00,000 --> 00:01:30,000\nValid subtitle again";
    let list = SrtParser.parse(invalid);
    assert_eq!(
        list.cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
        ["Valid subtitle", "Valid subtitle again"]
    );

    let list = SrtParser
        .parse("1\n00:00:01,000 --> 00:00:04,000\nFirst subtitle\n\n2\n00:00:05,000 --> 00:00:08,000\nSecond subtitle");
    assert!(list.get_active_cues(500).is_empty());
    assert_eq!(list.get_active_cues(2000)[0].text, "First subtitle");
    assert!(list.get_active_cues(4500).is_empty());
    assert_eq!(list.get_active_cues(6000)[0].text, "Second subtitle");
}

fn webvtt_files_are_read_with_their_cue_settings() {
    let vtt = "WEBVTT\n\nSTYLE\n::cue(.combine) { text-combine-upright: all; }\n\n00:00:01.000 --> 00:00:03.000 line:0\n\
               Top\n\n00:00:04.000 --> 00:00:06.000 vertical:rl line:5%\nVertical";
    let list = WebVttParser.parse(vtt);
    assert_eq!(list.cues.len(), 2);
    assert_eq!((list.cues[0].start_time, list.cues[0].end_time, list.cues[0].text.as_str()), (1000, 3000, "Top"));
    assert_eq!((list.cues[1].start_time, list.cues[1].end_time, list.cues[1].text.as_str()), (4000, 6000, "Vertical"));
    let short = WebVttParser.parse("WEBVTT\n\n01:02.500 --> 01:03.000\nKısa");
    assert_eq!((short.cues[0].start_time, short.cues[0].end_time), (62_500, 63_000));
    assert!(WebVttParser.parse("1\n00:00:01,000 --> 00:00:02,000\nnot vtt").cues.is_empty());
}

fn subtitle_tracks_are_values() {
    let track = SubtitleTrack("English", "en", "subtitles/en.vtt");
    assert_eq!(
        (track.label.as_str(), track.language.as_str(), track.src.as_str()),
        ("English", "en", "subtitles/en.vtt")
    );
    assert_eq!(track, SubtitleTrack("English", "en", "subtitles/en.vtt"));
    assert_ne!(track, SubtitleTrack("French", "fr", "subtitles/fr.vtt"));
    let copy = SubtitleTrack { label: "English (US)".into(), ..track.clone() };
    assert_eq!((copy.label.as_str(), copy.language.as_str()), ("English (US)", "en"));
    assert_eq!(track.label, "English");
    let text = format!("{track:?}");
    assert!(text.contains("English") && text.contains("en") && text.contains("subtitles/en.vtt"));
}

// ---- (stage 19) The engine on the clock ----

/// A player of the clocked engine's (no platform engine: a test rule's thread), its frames shown in a surface.
fn clocked_rule() -> (KompozTestRule, Slot) {
    let slot: Slot = Rc::default();
    let s = slot.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let state = remember_video_player_state();
        *s.borrow_mut() = Some(state.clone());
        VideoPlayerSurface(state.clone(), modifier = Modifier.size_wh(200.dp(), 100.dp()).test_tag("yüzey"));
    }));
    (rule, slot)
}

/// With no platform engine, a test's media play on its clock: an H.264 file (what no KompozR decoder reads) is ready
/// with its length and size from its header, its position follows the rule's clock at the rate asked, a pause keeps
/// it, a seek lands where asked, its end is reported once reached; a URL it can't read fails, one it was given plays.
fn with_no_engine_media_play_on_the_test_clock() {
    set_playback_engine_factory(None);
    let (rule, slot) = clocked_rule();
    let p = state_of(&slot);
    let clip = format!("{}/../kompoz-media/tests/media/clip.mp4", env!("CARGO_MANIFEST_DIR"));
    let ended = Rc::new(std::cell::Cell::new(0));
    let e = ended.clone();
    p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
    rule.main_clock().set_auto_advance(false);
    open(&p, &clip);
    rule.main_clock().advance_time_by(100);
    assert!(p.has_media() && p.error().is_none(), "{:?}", p.error());
    assert_eq!(p.duration(), 3.0);
    assert_eq!(p.aspect_ratio(), 320.0 / 240.0);
    assert!(
        p.tracks().iter().any(|t| t.r#type == TrackType::VIDEO && t.width == 320 && t.selected),
        "{:?}",
        p.tracks()
    );
    assert_eq!(p.tracks().iter().filter(|t| t.r#type == TrackType::AUDIO).count(), 2);
    assert!(p.is_playing(), "a media opened plays");
    let before = p.current_time();
    rule.main_clock().advance_time_by(1000);
    let moved = p.current_time() - before;
    assert!((0.85..=1.15).contains(&moved), "a second of the clock: {moved}");
    p.pause();
    rule.main_clock().advance_time_by(500);
    let paused = p.current_time();
    rule.main_clock().advance_time_by(500);
    assert_eq!(p.current_time(), paused, "paused");
    p.seek_to(500.0); // (of the slider's 1000: half way)
    rule.main_clock().advance_time_by(100);
    assert!((p.current_time() - 1.5).abs() < 0.05, "seeked: {}", p.current_time());
    p.set_playback_speed(2.0);
    p.play();
    rule.main_clock().advance_time_by(500);
    assert!((p.current_time() - 2.5).abs() < 0.15, "twice as fast: {}", p.current_time());
    rule.main_clock().advance_time_by(1000);
    assert!(!p.is_playing() && ended.get() == 1, "ended: {} {}", p.is_playing(), ended.get());
    // A dark picture of its shape (4:3, fitted in the 200 × 100 surface) is drawn.
    rule.main_clock().set_auto_advance(true);
    assert!(wait_until(&rule, || !rule.draw().drawn_images.is_empty()), "a picture is drawn");
    let canvas = rule.draw();
    assert_eq!(canvas.drawn_images[0].pixels()[..4], [16, 16, 16, 255]);
    let d = canvas.image_destinations[0];
    assert!((d.width() / d.height() - 4.0 / 3.0).abs() < 0.01 && d.height() == 100.0, "{d:?}");
    // What it can't read fails; a URL given to an engine installed plays.
    open(&p, "https://example.org/a.mp4");
    rule.wait_for_idle();
    assert!(p.error().is_some() && !p.has_media());
    drop(rule);
    let engine = kompoz_media_engine::clocked::ClockedEngine::new();
    engine
        .with_media("https://example.org/a.mp4", kompoz_media_engine::clocked::ClockedMedia::video(90_000, 1920, 1080));
    engine.install();
    let (rule, slot) = clocked_rule();
    let p = state_of(&slot);
    open(&p, "https://example.org/a.mp4");
    rule.wait_for_idle();
    assert!(p.has_media() && p.duration() == 90.0 && p.aspect_ratio() == 16.0 / 9.0, "{:?}", p.error());
    drop(rule);
    set_playback_engine_factory(None);
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("with_no_engine_media_play_on_the_test_clock", with_no_engine_media_play_on_the_test_clock),
        ("a_new_state_says_nothing_is_open", a_new_state_says_nothing_is_open),
        ("volume_loop_and_fullscreen", volume_loop_and_fullscreen),
        ("an_error_is_kept_until_cleared", an_error_is_kept_until_cleared),
        (
            "picture_in_picture_is_the_videos_own_else_the_activitys",
            picture_in_picture_is_the_videos_own_else_the_activitys,
        ),
        (
            "the_surface_draws_its_frames_scaled_with_the_overlay_over_them",
            the_surface_draws_its_frames_scaled_with_the_overlay_over_them,
        ),
        (
            "the_medias_cues_and_an_external_track_are_drawn_over_the_picture",
            the_medias_cues_and_an_external_track_are_drawn_over_the_picture,
        ),
        ("fullscreen_moves_the_video_into_a_dialog", fullscreen_moves_the_video_into_a_dialog),
        (
            "every_content_scale_places_the_picture_as_composes_does",
            every_content_scale_places_the_picture_as_composes_does,
        ),
        (
            "an_anamorphic_picture_is_shown_as_wide_as_its_pixels_say",
            an_anamorphic_picture_is_shown_as_wide_as_its_pixels_say,
        ),
        ("a_variant_of_another_shape_reaches_the_layout", a_variant_of_another_shape_reaches_the_layout),
        (
            "fullscreen_on_an_upright_phone_keeps_the_pictures_shape",
            fullscreen_on_an_upright_phone_keeps_the_pictures_shape,
        ),
        ("a_native_layer_is_placed_as_each_content_scale_says", a_native_layer_is_placed_as_each_content_scale_says),
        ("a_native_layer_follows_the_videos_size", a_native_layer_follows_the_videos_size),
        (
            "a_turned_videos_native_layer_has_the_turned_pictures_shape",
            a_turned_videos_native_layer_has_the_turned_pictures_shape,
        ),
        ("the_state_goes_with_its_composition", the_state_goes_with_its_composition),
        ("a_preview_shows_a_placeholder", a_preview_shows_a_placeholder),
        ("a_thumbnail_is_a_frame_fitted", a_thumbnail_is_a_frame_fitted),
        (
            "a_media_the_reader_doesnt_know_is_probed_by_a_silent_session",
            a_media_the_reader_doesnt_know_is_probed_by_a_silent_session,
        ),
        (
            "a_thumbnail_comes_from_the_engines_loader_where_it_has_one",
            a_thumbnail_comes_from_the_engines_loader_where_it_has_one,
        ),
        ("a_decoders_panic_gives_no_thumbnail", a_decoders_panic_gives_no_thumbnail),
        ("a_decoders_frame_is_drawn_as_one_decoded", a_decoders_frame_is_drawn_as_one_decoded),
        ("srt_files_are_read", srt_files_are_read),
        ("webvtt_files_are_read_with_their_cue_settings", webvtt_files_are_read_with_their_cue_settings),
        ("subtitle_tracks_are_values", subtitle_tracks_are_values),
    ];
    kompoz_test_runner::run(tests);
}
