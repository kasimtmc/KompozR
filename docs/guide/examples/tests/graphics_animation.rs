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
    kompoz_file!("kt/graphics_animation/gauge.kt");
    kompoz_file!("kt/graphics_animation/expand.kt");
    kompoz_file!("kt/graphics_animation/framed.kt");
    kompoz_file!("kt/graphics_animation/photo.kt");
    kompoz_file!("kt/graphics_animation/viewed.kt");
}

#[path = "../rs/graphics_animation/expand.rs"]
mod expand;
#[path = "../rs/graphics_animation/framed.rs"]
mod framed;
#[path = "../rs/graphics_animation/gauge.rs"]
mod gauge;
#[path = "../rs/graphics_animation/photo.rs"]
mod photo;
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
    let camera = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../crates/kompoz-graphics/tests/data/rotated.jpg");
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
    viewed_rust
);
