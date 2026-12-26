//! The graphics-and-animation part: a Canvas drawing a gauge, a card animating its color and padding and showing
//! content with AnimatedVisibility; each in Kotlin's syntax and in Rust, composed headless, drawn, its clock
//! stepped.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::platform::PlatformCallbacks;
use std::cell::RefCell;
use std::rc::Rc;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kr/graphics_animation/gauge.kr");
    kompoz_file!("kr/graphics_animation/expand.kr");
    kompoz_file!("kr/graphics_animation/framed.kr");
    kompoz_file!("kr/graphics_animation/cropped.kr");
    kompoz_file!("kr/graphics_animation/photo.kr");
    kompoz_file!("kr/graphics_animation/viewed.kr");
    kompoz_file!("kr/graphics_animation/sticker.kr");
    kompoz_file!("kr/graphics_animation/resolution.kr");
}

#[path = "../rs/graphics_animation/cropped.rs"]
mod cropped;
#[path = "../rs/graphics_animation/expand.rs"]
mod expand;
#[path = "../rs/graphics_animation/framed.rs"]
mod framed;
#[path = "../rs/graphics_animation/gauge.rs"]
mod gauge;
#[path = "../rs/graphics_animation/photo.rs"]
mod photo;
#[path = "../rs/graphics_animation/resolution.rs"]
mod resolution;
#[path = "../rs/graphics_animation/sticker.rs"]
mod sticker;
#[path = "../rs/graphics_animation/viewed.rs"]
mod viewed;

fn gauge_draws(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let canvas = rule.draw();
    // (the track and the arc: a quarter of the way round, from the top)
    let arc = canvas.arcs.first().expect("the arc");
    assert_eq!((arc.start, arc.sweep), (-90.0, 90.0));
    assert_eq!(arc.color, Color(0xFF6750A4_i64));
    assert!(arc.stroke_width > 0.0);
}

fn gauge_kotlin() {
    gauge_draws(kompozable_lambda!(|| kotlin::Gauge(0.25)));
}
fn gauge_rust() {
    gauge_draws(kompozable_lambda!(|| gauge::Gauge(0.25)));
}

fn expands(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Shown when open").assert_does_not_exist();
    let closed = rule.on_node_with_tag("card").get_unclipped_bounds_in_root();
    rule.main_clock().set_auto_advance(false);
    rule.on_node_with_text("Details").perform_click();
    // (part way: the color between the two)
    rule.main_clock().advance_time_by(150);
    let between = rule.draw().rect_colors[0];
    assert!(between != Color(0xFFE7E0EC_i64) && between != Color(0xFFD0BCFF_i64), "{between:?}");
    rule.main_clock().set_auto_advance(true);
    rule.wait_for_idle();
    rule.on_node_with_text("Shown when open").assert_exists();
    assert_eq!(rule.draw().rect_colors[0], Color(0xFFD0BCFF_i64));
    let open = rule.on_node_with_tag("card").get_unclipped_bounds_in_root();
    assert!(open.height() > closed.height() && open.width() > closed.width());
}

fn expand_kotlin() {
    expands(kotlin::ExpandingCard);
}
fn expand_rust() {
    expands(expand::ExpandingCard);
}

/// A camera's photo (stored 16 x 8, its EXIF orientation 6) framed: upright, 4 px of frame round it, a JPEG with
/// the camera's EXIF marked upright. (Headless: no renderer draws into the bitmap; its size, the file and its
/// metadata are what is checked.)
fn frames(framed: impl Fn(Vec<u8>) -> Option<Vec<u8>>) {
    let camera = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../crates/core/kompoz-graphics/tests/data/rotated.jpg");
    let jpeg = framed(std::fs::read(camera).unwrap()).expect("a JPEG");
    let back = decode_image(&jpeg, ImageRequestSize::original()).expect("it decodes");
    assert_eq!((back.width(), back.height()), (8 + 8, 16 + 8));
    assert_eq!(exif_orientation(&jpeg, ExifOrientationPolicy::RespectAll), ExifOrientation::NORMAL);
    assert!(read_exif(&jpeg).is_some());
}

fn framed_kotlin() {
    frames(|photo| kotlin::framed(photo, 4));
}
fn framed_rust() {
    frames(|photo| framed::framed(&photo, 4));
}

/// An ICC profile of Display P3 (its colorants, sRGB's curve), as a phone's photos carry.
fn display_p3_profile() -> Vec<u8> {
    let fixed = |v: f64| ((v * 65536.0).round() as i32).to_be_bytes();
    let colorants = [[0.51512, 0.2412, -0.00105], [0.29198, 0.69225, 0.04189], [0.1571, 0.06657, 0.78407]];
    let curve = [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045];
    let mut tags: Vec<(&[u8], Vec<u8>)> = Vec::new();
    for (name, c) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().zip(colorants) {
        tags.push((name, b"XYZ \0\0\0\0".iter().copied().chain(c.into_iter().flat_map(fixed)).collect()));
    }
    for name in [b"rTRC", b"gTRC", b"bTRC"] {
        tags.push((name, b"para\0\0\0\0\0\x03\0\0".iter().copied().chain(curve.into_iter().flat_map(fixed)).collect()));
    }
    let mut p = vec![0u8; 128];
    p[16..24].copy_from_slice(b"RGB XYZ ");
    p[36..40].copy_from_slice(b"acsp");
    p.extend((tags.len() as u32).to_be_bytes());
    let mut at = 132 + tags.len() * 12;
    for (name, data) in &tags {
        p.extend(*name);
        p.extend((at as u32).to_be_bytes());
        p.extend((data.len() as u32).to_be_bytes());
        at += data.len();
    }
    tags.iter().for_each(|(_, data)| p.extend(data));
    p
}

/// A quarter of an Ultra HDR photo in Display P3, its gain map half its size: still one, the map a quarter too, and
/// written in Display P3 with the photo's profile (it was written sRGB, without one: the phone checks of stage 18).
fn crops(cropped: impl Fn(Vec<u8>) -> Option<Vec<u8>>) {
    let picture = |w: i32, h: i32| ImageBitmap::from_pixels(w, h, vec![200; (w * h * 4) as usize]).unwrap();
    let profile = display_p3_profile();
    let options =
        JpegOptions::new(90).with_icc_profile(Some(profile.clone())).with_gainmap(Some(Gainmap::new(picture(32, 16))));
    let jpeg = cropped(picture(64, 32).encode_jpeg(&options).unwrap()).expect("a JPEG");
    let back = decode_image(&jpeg, ImageRequestSize::original().with_allow_hdr(true)).expect("it decodes");
    let map = back.gainmap().expect("its gain map");
    let contents = &map.gainmap_contents;
    assert_eq!((back.width(), back.height(), contents.width(), contents.height()), (32, 16, 16, 8));
    assert_eq!((map.ratio_max, map.display_ratio_for_full_hdr), ([2.0; 3], 2.0));
    assert!(read_icc_profile(&jpeg) == Some(profile), "the photo's profile written");
    let space = back.color_space();
    assert!(kompoz::graphics::colorspace::same_space(space, &kompoz::graphics::colorspace::ColorSpaces::DisplayP3));
}

fn cropped_kotlin() {
    crops(|photo| kotlin::cropped(photo, 8.0, 8.0, 32.0, 16.0));
}
fn cropped_rust() {
    crops(|photo| cropped::cropped(&photo, 8.0, 8.0, 32.0, 16.0));
}

/// What the platform's image loader is asked for: the model, scaled down as it is decoded, in HDR.
#[derive(Default)]
struct Loads(RefCell<Vec<(String, bool, bool)>>);

impl PlatformCallbacks for Loads {
    fn load_image_async(
        &self,
        model: &str,
        size: kompoz::ui::platform::ImageRequestSize,
        done: Box<dyn FnOnce(Option<ImageBitmap>) + Send>,
    ) {
        self.0.borrow_mut().push((model.to_string(), size.jpeg_dct_scaling, size.allow_hdr));
        done(ImageBitmap::from_pixels(200, 200, vec![255; 200 * 200 * 4]));
    }
}

/// A photo (shown once the platform is there) is asked for as its request says.
fn photo_loads(shown: MutableState<bool>, dct_scaling: bool, hdr: bool, content: impl Content + 'static) {
    kompoz::coil::clear_image_cache();
    let rule = KompozTestRule::new(content);
    let loads = Rc::new(Loads::default());
    rule.host().set_callbacks(loads.clone());
    shown.set(true);
    rule.wait_for_idle();
    assert_eq!(*loads.0.borrow(), [("photo.jpg".to_string(), dct_scaling, hdr)]);
    // (the viewer's window in a wide gamut, a gallery's not)
    assert_eq!(rule.host().wide_color_gamut(), hdr);
}

fn photo_kotlin() {
    let shown = mutable_state_of(false);
    let s = shown.clone();
    photo_loads(
        shown,
        true,
        false,
        kompozable_lambda!(move || {
            if s.get() {
                kotlin::GalleryPhoto("photo.jpg".to_string(), modifier = Modifier.size(200.dp()));
            }
        }),
    );
}
fn photo_rust() {
    let shown = mutable_state_of(false);
    let s = shown.clone();
    photo_loads(
        shown,
        true,
        false,
        kompozable_lambda!(move || {
            if s.get() {
                photo::GalleryPhoto("photo.jpg".to_string(), modifier = Modifier.size(200.dp()));
            }
        }),
    );
}

fn viewed_kotlin() {
    let shown = mutable_state_of(false);
    let s = shown.clone();
    photo_loads(
        shown,
        false,
        true,
        kompozable_lambda!(move || {
            if s.get() {
                kotlin::ViewedPhoto("photo.jpg".to_string(), modifier = Modifier.size(200.dp()));
            }
        }),
    );
}
fn viewed_rust() {
    let shown = mutable_state_of(false);
    let s = shown.clone();
    photo_loads(
        shown,
        false,
        true,
        kompozable_lambda!(move || {
            if s.get() {
                viewed::ViewedPhoto("photo.jpg".to_string(), modifier = Modifier.size(200.dp()));
            }
        }),
    );
}

/// A file's two frames, red and blue, decoded as the request says.
struct Stickers;

impl PlatformCallbacks for Stickers {
    fn load_image_async(
        &self,
        _: &str,
        size: kompoz::ui::platform::ImageRequestSize,
        done: std::boxed::Box<dyn FnOnce(Option<ImageBitmap>) + Send>,
    ) {
        let file = include_bytes!("../../../../crates/core/kompoz-graphics/tests/data/animated.webp");
        done(decode_image(file, size.decode_size()));
    }
}

/// Played twice and told of once, or, still, its first frame alone.
fn sticker_plays(shown: MutableState<Option<bool>>, played: Rc<std::cell::Cell<i32>>, content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.host().set_callbacks(Rc::new(Stickers));
    for (still, told) in [(true, 0), (false, 1)] {
        shown.set(Some(still));
        rule.wait_for_idle();
        let mut first = 0;
        let mut last = Vec::new();
        for _ in 0..200 {
            let drawn = rule.draw().drawn_images.last().map(|i| i.pixels()[..4].to_vec()).unwrap_or_default();
            first += i32::from(drawn == [255, 0, 0, 255] && last != drawn);
            last = drawn;
            rule.advance_time_by(16);
            rule.wait_for_idle();
        }
        assert_eq!((played.get(), first), (told, 1 + told), "still: {still}");
    }
}

fn sticker_kotlin() {
    let (shown, played) = (mutable_state_of(None), Rc::new(std::cell::Cell::new(0)));
    let (s, p) = (shown.clone(), played.clone());
    sticker_plays(
        shown,
        played,
        kompozable_lambda!(move || {
            if let Some(still) = s.get() {
                let p = p.clone();
                kotlin::Sticker("wave.webp".to_string(), still, on_played = move || p.set(p.get() + 1));
            }
        }),
    );
}
fn sticker_rust() {
    let (shown, played) = (mutable_state_of(None), Rc::new(std::cell::Cell::new(0)));
    let (s, p) = (shown.clone(), played.clone());
    sticker_plays(
        shown,
        played,
        kompozable_lambda!(move || {
            if let Some(still) = s.get() {
                let p = p.clone();
                sticker::Sticker("wave.webp".to_string(), still, Rc::new(move || p.set(p.get() + 1)));
            }
        }),
    );
}

/// A camera's photo (stored 16 x 8, its EXIF orientation 6) is 8 x 16 as shown; what isn't an image, or no file, has
/// none.
fn resolutions(resolution: impl Fn(String) -> Option<String>) {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../crates/core/kompoz-graphics/tests/data");
    assert_eq!(resolution(format!("{data}/rotated.jpg")).as_deref(), Some("8 × 16"));
    assert_eq!(resolution(format!("{data}/heif/plain.heic")).as_deref(), Some("800 × 600"));
    assert_eq!(resolution(format!("{data}/jpeg/make.sh")), None);
    assert_eq!(resolution(format!("{data}/no such file.png")), None);
}

fn resolution_kotlin() {
    resolutions(kotlin::resolution);
}
fn resolution_rust() {
    resolutions(|path| resolution::resolution(&path));
}

guide_examples::checks!(
    gauge_kotlin,
    gauge_rust,
    expand_kotlin,
    expand_rust,
    framed_kotlin,
    framed_rust,
    photo_kotlin,
    photo_rust,
    viewed_kotlin,
    viewed_rust,
    sticker_kotlin,
    sticker_rust,
    cropped_kotlin,
    cropped_rust,
    resolution_kotlin,
    resolution_rust
);
