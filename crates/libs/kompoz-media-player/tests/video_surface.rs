//! (stage 17 V6d) The video player's surface as the GPU draws it (the app core on the headless platform; lavapipe in
//! CI): a phone held upright (360 × 720), a 16:9 video whose frames are anamorphic (12 × 9 pixels, each 4:3 wide) —
//! in the page as wide as the screen and its own shape, fullscreen black above and below it and never stretched to
//! the screen's shape, and Crop filling the screen; the picture read back from the window's pixels. The frames come
//! from kompoz-media-engine's scripted test engine. Without a device the test is skipped, unless
//! `KOMPOZ_GPU_REQUIRED=1`. (stage 20) On the backend `KOMPOZ_GPU` names (`gles`: OpenGL ES 3, Mesa's llvmpipe with
//! `LIBGL_ALWAYS_SOFTWARE=1`), else the target's own; the video effects' colours checked on frames in memory (what
//! Android's players give where the renderer is OpenGL ES) and on decoders' frames alike.

#![allow(non_snake_case)]

use kompoz_coroutines::LaunchedEffect;
use kompoz_foundation::prelude::*;
use kompoz_gpu::device::{self, Surface};
use kompoz_graphics::*;
use kompoz_media_engine::set_playback_engine_factory;
use kompoz_media_engine::test_engine::TestEngine;
use kompoz_media_player::*;
use kompoz_platform::headless::HeadlessPlatform;
use kompoz_platform::{AppConfig, AppCore, GpuPriority};
use kompoz_runtime::*;
use kompoz_ui::Modifier;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

type Slot = Rc<RefCell<Option<Rc<dyn VideoPlayerState>>>>;

const GREEN: [u8; 4] = [0, 200, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// The app: white, the surface as wide as the window and as high as the video's shape says, showing `a.mp4`.
#[kompozable]
fn Player(slot: Slot, scale: ContentScale) {
    let state = remember_video_player_state();
    *slot.borrow_mut() = Some(state.clone());
    let opened = state.clone();
    LaunchedEffect((), async move { opened.open_uri("a.mp4") });
    Box(
        modifier = Modifier.fill_max_size().background(Color::White),
        content = move || {
            VideoPlayerSurface(
                state.clone(),
                modifier = Modifier.fill_max_width().aspect_ratio(state.aspect_ratio()),
                content_scale = scale.clone(),
            );
        },
    );
}

/// A core of the app in a 360 × 720 window (1 px a dp), started.
fn started(slot: &Slot, scale: ContentScale) -> AppCore<HeadlessPlatform> {
    let config = AppConfig {
        title: "KompozR video surface test".into(),
        id: None,
        width: Dp(360.0),
        height: Dp(720.0),
        image_disk_cache_bytes: 0,
        args: vec!["test".into()],
        single_instance: false,
        gpu_priority: GpuPriority::Auto,
        gpu_backend: Default::default(),
        gpu_fallback: Default::default(),
    };
    let (slot, scale) = (slot.clone(), scale.clone());
    let content = kompozable_lambda!(move || Player(slot.clone(), scale.clone()));
    let mut core = AppCore::new(HeadlessPlatform::new(), config, Rc::new(content));
    assert!(core.start(), "the core starts");
    core
}

/// Frames until `done` says what the window shows is what was wanted (its pixels, as the last frame drew them).
fn drawn_until(core: &mut AppCore<HeadlessPlatform>, what: &str, done: impl Fn(&Picture) -> bool) -> Picture {
    let mut last = None;
    for _ in 0..400 {
        core.frame(None);
        if let Some((width, height, rgba)) = core.read_frame(0, 0, 10_000, 10_000) {
            let picture = Picture { width, height, rgba };
            if done(&picture) {
                return picture;
            }
            last = Some(picture);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let last = last.expect("a frame drawn");
    panic!("{what}: never drawn; the last frame's column at x = 180: {}", last.column(180));
}

struct Picture {
    width: i32,
    height: i32,
    rgba: Vec<u8>,
}

impl Picture {
    fn at(&self, x: i32, y: i32) -> [u8; 4] {
        let i = (y * self.width + x) as usize * 4;
        self.rgba[i..i + 4].try_into().unwrap()
    }

    fn is(&self, x: i32, y: i32, colour: [u8; 4]) -> bool {
        let p = self.at(x, y);
        (0..4).all(|c| (p[c] as i32 - colour[c] as i32).abs() <= 8)
    }

    /// Where the colour changes down a column (y: the colour from there), for messages.
    fn column(&self, x: i32) -> String {
        let mut out = String::new();
        let mut previous = None;
        for y in 0..self.height {
            let p = self.at(x, y);
            if previous != Some(p) {
                out.push_str(&format!("{y}: {p:?} "));
                previous = Some(p);
            }
        }
        out
    }
}

/// The video's frame shown, the core's window then drawn until `done`.
fn show(core: &mut AppCore<HeadlessPlatform>, engine: &TestEngine, slot: &Slot) {
    for _ in 0..200 {
        core.frame(None);
        if slot.borrow().is_some() && !engine.sessions().is_empty() {
            break;
        }
    }
    let session = engine.last();
    session.ready(10_000, 16, 9);
    for _ in 0..20 {
        core.frame(None);
    }
    // (an anamorphic frame: 12 × 9 pixels each 4:3 wide, shown 16 × 9)
    session.publish_frame_of_pixels(12, 9, GREEN, 4.0 / 3.0);
}

fn an_upright_phones_fullscreen_keeps_the_pictures_shape() {
    let engine = TestEngine::with_video();
    engine.install();
    let slot: Slot = Rc::default();
    let mut core = started(&slot, ContentScale::Fit);
    show(&mut core, &engine, &slot);
    // In the page: 360 × 202.5 at the top, the page white under it; as wide as the window (stored 4:3, it would be
    // 270 wide with white beside it).
    let page = drawn_until(&mut core, "the picture in the page", |p| {
        p.is(180, 100, GREEN) && p.is(3, 100, GREEN) && p.is(356, 100, GREEN) && p.is(180, 230, WHITE)
    });
    assert_eq!((page.width, page.height), (360, 720));
    // Fullscreen (a paused video: the frame it showed, no new one): black above and below the 16:9 picture
    // (y 259 to 461), as wide as the screen.
    slot.borrow().clone().unwrap().set_is_fullscreen(true);
    let black = [0, 0, 0, 255];
    let full = drawn_until(&mut core, "the picture fullscreen", |p| {
        p.is(180, 360, GREEN)
            && p.is(3, 360, GREEN)
            && p.is(356, 360, GREEN)
            && p.is(180, 263, GREEN)
            && p.is(180, 457, GREEN)
            && p.is(180, 254, black)
            && p.is(180, 466, black)
            && p.is(180, 5, black)
            && p.is(180, 714, black)
    });
    println!("  fullscreen, Fit: {}", full.column(180));
    drop(core);
    set_playback_engine_factory(None);
}

fn crop_fills_an_upright_phones_screen() {
    let engine = TestEngine::with_video();
    engine.install();
    let slot: Slot = Rc::default();
    let mut core = started(&slot, ContentScale::Crop);
    show(&mut core, &engine, &slot);
    slot.borrow().clone().unwrap().set_is_fullscreen(true);
    // (the picture's height the screen's: 1280 × 720, its sides cut)
    drawn_until(&mut core, "the picture fullscreen, cropped", |p| {
        [(3, 3), (356, 3), (180, 360), (3, 716), (356, 716)].iter().all(|&(x, y)| p.is(x, y, GREEN))
    });
    drop(core);
    set_playback_engine_factory(None);
}

/// (stage 19) The app of [`a_new_surface_shows_a_paused_videos_frame`]: the player kept, its surface shown only while
/// `shown` (the page's surface leaving for picture-in-picture's and coming back).
#[kompozable]
fn PlayerWhile(slot: Slot, shown: MutableState<bool>) {
    let state = remember_video_player_state();
    *slot.borrow_mut() = Some(state.clone());
    let opened = state.clone();
    LaunchedEffect((), async move { opened.open_uri("a.mp4") });
    Box(
        modifier = Modifier.fill_max_size().background(Color::White),
        content = move || {
            if shown.get() {
                VideoPlayerSurface(state.clone(), modifier = Modifier.fill_max_width().aspect_ratio(16.0 / 9.0));
            }
        },
    );
}

/// (stage 19, a phone's finding) A decoder's frame shown, the video paused (no frame after it), the surface gone and
/// made again — the page's after picture-in-picture —: the new surface shows the frame, not black until it plays.
fn a_new_surface_shows_a_paused_videos_frame() {
    use kompoz_video::{PlaneLayout, VideoColor, VideoPixelFormat};
    let engine = TestEngine::with_video();
    engine.install();
    let slot: Slot = Rc::default();
    let shown = mutable_state_of(true);
    let config = AppConfig {
        title: "KompozR video surface test".into(),
        id: None,
        width: Dp(360.0),
        height: Dp(720.0),
        image_disk_cache_bytes: 0,
        args: vec!["test".into()],
        single_instance: false,
        gpu_priority: GpuPriority::Auto,
        gpu_backend: Default::default(),
        gpu_fallback: Default::default(),
    };
    let content = {
        let (slot, shown) = (slot.clone(), shown.clone());
        kompozable_lambda!(move || PlayerWhile(slot.clone(), shown.clone()))
    };
    let mut core = AppCore::new(HeadlessPlatform::new(), config, Rc::new(content));
    assert!(core.start(), "the core starts");
    for _ in 0..200 {
        core.frame(None);
        if slot.borrow().is_some() && !engine.sessions().is_empty() {
            break;
        }
    }
    let session = engine.last();
    session.ready(10_000, 16, 9);
    for _ in 0..20 {
        core.frame(None);
    }
    // (the decoder's frame: 16 × 9 green pixels, the renderer converting them as it draws)
    session.publish_video_frame(kompoz_video::GpuVideoFrame::from_planes(
        16,
        9,
        VideoPixelFormat::Rgba8,
        VideoColor::BT709,
        GREEN.repeat(16 * 9),
        vec![PlaneLayout { offset: 0, stride: 16 * 4 }],
    ));
    // (green as the renderer converts it: the transfer's rounding aside)
    let green = |p: &Picture| {
        let c = p.at(180, 100);
        c[1] > 120 && c[0] < 60 && c[2] < 60
    };
    drawn_until(&mut core, "the frame in the page", green);
    shown.set(false);
    drawn_until(&mut core, "the surface gone", |p| p.is(180, 100, WHITE));
    shown.set(true);
    drawn_until(&mut core, "the frame in the surface made again", green);
    drop(core);
    set_playback_engine_factory(None);
}

/// (stage 20, a phone's finding: black and white not shown with OpenGL ES) Every colour effect — HSL, colour
/// matrices (grey, inverted, RGB scales, contrast, brightness), a LUT, several at once, and with a geometry effect —
/// draws the same picture whether the frames come in memory (Android's players' where the renderer is OpenGL ES: no
/// hardware buffer imported) or as decoders' frames (where Vulkan imports them): the colour the effects' own model
/// gives, set while the video is paused (the frame showing drawn again), on the next frame in memory and on a
/// decoder's frame; none set, the frame as it is again.
fn video_effects_colour_frames_in_memory_as_decoders_frames() {
    use kompoz_media_effect::*;
    use kompoz_video::{Lut3d, PlaneLayout, VideoColor, VideoPixelFormat};
    let engine = TestEngine::with_video();
    engine.install();
    let slot: Slot = Rc::default();
    let mut core = started(&slot, ContentScale::Fit);
    show(&mut core, &engine, &slot);
    drawn_until(&mut core, "the frame in memory", |p| p.is(180, 100, GREEN));
    let state = slot.borrow().clone().unwrap();
    let session = engine.last();
    let warm = Arc::new(Lut3d::from_fn(17, |c| [c[0] * 0.5 + 0.4, c[1] * 0.8, c[2] * 0.3 + 0.5]));
    let cases: Vec<(&str, Vec<Effect>)> = vec![
        ("HSL saturation -100", vec![HslAdjustment::Builder().adjust_saturation(-100.0).build().into()]),
        ("HSL hue +120", vec![HslAdjustment::Builder().adjust_hue(120.0).build().into()]),
        ("HSL lightness +40", vec![HslAdjustment::Builder().adjust_lightness(40.0).build().into()]),
        ("grey filter", vec![RgbFilter::create_grayscale_filter().into()]),
        ("inverted filter", vec![RgbFilter::create_inverted_filter().into()]),
        ("RGB adjustment", vec![RgbAdjustment::Builder().set_red_scale(2.0).set_green_scale(0.5).build().into()]),
        ("contrast", vec![Contrast(0.6).into()]),
        ("brightness", vec![Brightness(0.3).into()]),
        ("LUT", vec![SingleColorLut::from_lut(warm).into()]),
        (
            "brightness, saturation -100 and contrast",
            vec![
                Brightness(-0.2).into(),
                HslAdjustment::Builder().adjust_saturation(-100.0).build().into(),
                Contrast(0.3).into(),
            ],
        ),
        (
            "turned a quarter, saturation -100",
            vec![
                ScaleAndRotateTransformation::Builder().set_rotation_degrees(90.0).build().into(),
                HslAdjustment::Builder().adjust_saturation(-100.0).build().into(),
            ],
        ),
    ];
    let green = GREEN.map(|v| v as f32 / 255.0);
    for (name, effects) in cases {
        let turned = effects.iter().any(|e| matches!(e, Effect::ScaleAndRotate(_)));
        let want = effects.iter().filter_map(Effect::color).fold([green[0], green[1], green[2]], |c, s| s.apply(c));
        let want = want.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let want = [want[0], want[1], want[2], 255];
        let looks = move |p: &Picture| {
            // (turned a quarter: 9:16 in the 16:9 surface, the page white beside it)
            p.is(180, 100, want) && (!turned || p.is(20, 100, WHITE))
        };
        state.set_video_effects(effects);
        drawn_until(&mut core, &format!("{name} ({want:?}): the frame showing, paused"), looks);
        session.publish_frame_of_pixels(12, 9, GREEN, 4.0 / 3.0);
        drawn_until(&mut core, &format!("{name} ({want:?}): a frame in memory"), looks);
        session.publish_video_frame(kompoz_video::GpuVideoFrame::from_planes(
            16,
            9,
            VideoPixelFormat::Rgba8,
            VideoColor::BT709,
            GREEN.repeat(16 * 9),
            vec![PlaneLayout { offset: 0, stride: 16 * 4 }],
        ));
        drawn_until(&mut core, &format!("{name} ({want:?}): a decoder's frame"), looks);
        session.publish_frame_of_pixels(12, 9, GREEN, 4.0 / 3.0);
        drawn_until(&mut core, &format!("{name} ({want:?}): a frame in memory after it"), looks);
        state.set_video_effects(Vec::new());
        drawn_until(&mut core, &format!("{name}: none set again, paused"), |p| p.is(180, 100, GREEN));
    }
    drop(core);
    set_playback_engine_factory(None);
}

fn main() {
    kompoz_runtime::set_ui_thread();
    let required = std::env::var_os("KOMPOZ_GPU_REQUIRED").is_some_and(|v| v == "1");
    let backend =
        std::env::var("KOMPOZ_GPU").ok().and_then(|n| device::Backend::from_name(&n)).unwrap_or(device::NATIVE_BACKEND);
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if backend == device::Backend::Gles {
        kompoz_gpu_gles::install();
    }
    match device::create(backend, Surface::default()) {
        Ok(d) => println!("device: {}", d.device_name()),
        Err(why) => {
            println!("skipped: {why}");
            std::process::exit(if required { 1 } else { 0 });
        }
    }
    let tests: &[(&str, fn())] = &[
        (
            "an_upright_phones_fullscreen_keeps_the_pictures_shape",
            an_upright_phones_fullscreen_keeps_the_pictures_shape,
        ),
        ("crop_fills_an_upright_phones_screen", crop_fills_an_upright_phones_screen),
        ("a_new_surface_shows_a_paused_videos_frame", a_new_surface_shows_a_paused_videos_frame),
        (
            "video_effects_colour_frames_in_memory_as_decoders_frames",
            video_effects_colour_frames_in_memory_as_decoders_frames,
        ),
    ];
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = Vec::new();
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        if std::panic::catch_unwind(test).is_ok() {
            println!("ok     {name}");
        } else {
            println!("FAILED {name}");
            failed.push(*name);
        }
    }
    if !failed.is_empty() {
        println!("{} failed", failed.len());
        std::process::exit(1);
    }
}
