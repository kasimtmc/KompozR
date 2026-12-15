//! Images from http(s) on the web (C++'s): fetched by the browser (its HTTP cache is the disk cache) and decoded by
//! it (`createImageBitmap`: off the page's thread, every format the browser has, AVIF and the like), scaled down
//! for the size asked for on an OffscreenCanvas, their pixels handed back to the app. The app's own images (its
//! assets, files dropped on it, bytes) are decoded by KompozR's decoders, as everywhere: what [`image_loader`] does with
//! a path; those it has none for (AVIF, Safari's HEIC) by the browser. From a URL too KompozR decodes an Ultra HDR JPEG
//! where HDR is allowed and the display shows it (its gain map isn't in the browser's pixels), and a GIF or an animated
//! WebP where animation is (the browser gives its first frame).
//!
//! [`image_loader`]: crate::image_loader

use super::sys;
use crate::image_loader::{UrlLoadDone, set_later_decoder, set_url_loader};
use kompoz_graphics::{ImageBitmap, decode_exact_size};
use kompoz_ui::platform::ImageRequestSize;
use std::cell::RefCell;

kompoz_runtime::tls::thread_local! {
    /// The loads under way: the page's number of each, what was asked for and what gets the image.
    static LOADS: RefCell<Vec<(u32, ImageRequestSize, UrlLoadDone)>> = const { RefCell::new(Vec::new()) };
}

/// The image loader's URLs through the browser from now on.
pub(super) fn start() {
    set_url_loader(Some(load));
    set_later_decoder(Some(decode));
}

/// What the page does with EXIF orientations, as it takes it.
fn exif(size: ImageRequestSize) -> u32 {
    match size.exif_orientation {
        kompoz_graphics::ExifOrientationPolicy::Ignore => 0,
        kompoz_graphics::ExifOrientationPolicy::RespectPerformant => 1,
        kompoz_graphics::ExifOrientationPolicy::RespectAll => 2,
    }
}

/// A file's bytes decoded by the browser for `size`, `done` called as [`load`]'s is.
fn decode(bytes: &[u8], size: ImageRequestSize, done: UrlLoadDone) {
    let max = (size.max_width.max(0) as u32, size.max_height.max(0) as u32);
    let id = sys::image_decode(bytes, size.width.max(0) as u32, size.height.max(0) as u32, size.fill, exif(size), max);
    LOADS.with(|l| l.borrow_mut().push((id, size, done)));
}

/// `url` loaded by the browser for `size`; `done` called with it at a turn of the loop after it is ([`finish`]).
fn load(url: &str, size: ImageRequestSize, done: UrlLoadDone) {
    let hdr = if size.allow_hdr && sys::dynamic_range_high() { 4 } else { 0 };
    let animated = if size.allow_animation { 8 } else { 0 };
    let max = (size.max_width.max(0) as u32, size.max_height.max(0) as u32);
    let exif = exif(size) | hdr | animated;
    let id = sys::image_load(url, size.width.max(0) as u32, size.height.max(0) as u32, size.fill, exif, max);
    LOADS.with(|l| l.borrow_mut().push((id, size, done)));
}

/// The loads the browser has finished handed their images (none for one that failed); the others wait.
pub(super) fn finish() {
    let mut broken = Vec::new();
    let finished: Vec<(UrlLoadDone, Option<ImageBitmap>)> = LOADS.with(|l| {
        let mut loads = l.borrow_mut();
        let mut finished = Vec::new();
        let mut i = 0;
        while i < loads.len() {
            match sys::image_result(loads[i].0) {
                None => i += 1,
                Some(result) => {
                    let (_, size, done) = loads.remove(i);
                    let image = match result {
                        Some((0, 0, _, bytes)) => match crate::image_loader::decode(&bytes, size) {
                            None => {
                                broken.push((bytes, size, done));
                                continue;
                            }
                            image => image,
                        },
                        // (exactly the size asked for, where it is, from the picture's own)
                        Some((w, h, (full_w, full_h), pixels)) => ImageBitmap::from_pixels(w as i32, h as i32, pixels)
                            .map(|image| decode_exact_size(image, (full_w as i32, full_h as i32), size.decode_size())),
                        None => None,
                    };
                    finished.push((done, image));
                }
            }
        }
        finished
    });
    // (What KompozR can't make out, the browser may.)
    for (bytes, size, done) in broken {
        decode(&bytes, size, done);
    }
    // (Called after the loads' list is let go of: what `done` does may load again.)
    for (done, image) in finished {
        done(image);
    }
}
