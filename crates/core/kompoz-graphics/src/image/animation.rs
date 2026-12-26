//! Animated pictures (GIF, WebP): their frames composed one at a time as they are needed (a canvas, what a frame covers
//! that comes back after it, and the frame given out are all that is in memory), with the durations browsers show them
//! for.

use super::codec::{RgbaImage, guarded, size_ok};
use super::colors::{Conversion, ImageColors};
use super::exif::{ExifOrientation, apply_exif_orientation};
use super::gif::Gif;
use super::icc::webp_colors;
use super::sample::{Shrink, resize_rgba, scale_down_rgba};
use super::webp::Picture;
use std::sync::Arc;
use std::time::Duration;

/// The most pixels an animated picture's canvas has (4096 x 4096, 64 MB of RGBA): a bigger one is its first frame.
const MAX_ANIMATED_PIXELS: u64 = 1 << 24;

/// What becomes of a frame's rectangle before the next one is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Disposal {
    /// It stays.
    #[default]
    Keep,
    /// Transparent.
    Clear,
    /// What was there before the frame.
    Restore,
}

/// A frame's place on the canvas (within it) and time.
#[derive(Clone, Copy, Debug)]
pub(super) struct FrameInfo {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) duration: Duration,
    pub(super) disposal: Disposal,
}

/// How long a frame that says `millis` is shown: 100 ms for 10 or less, as browsers do (files that say 0 were made for
/// viewers that took their time).
pub(super) fn shown_duration(millis: u32) -> Duration {
    Duration::from_millis(if millis <= 10 { 100 } else { millis as u64 })
}

// ---- WebP ---------------------------------------------------------------------------------------------------------

struct WebPFrame {
    info: FrameInfo,
    /// Blended over what is there by its alpha, rather than put in its place.
    blend: bool,
    /// Its chunks in the file (`ALPH`, `VP8 `, `VP8L`).
    start: usize,
    end: usize,
}

pub(super) struct WebP {
    width: u32,
    height: u32,
    repeat_count: i32,
    frames: Vec<WebPFrame>,
}

fn le24(b: &[u8], at: usize) -> Option<u32> {
    let b = b.get(at..at + 3)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], 0]))
}

/// The RIFF chunk at `at`: its kind, its content's start and end, where the next one is (none: cut short).
fn chunk(b: &[u8], at: usize) -> Option<(&[u8], usize, usize, usize)> {
    let kind = b.get(at..at + 4)?;
    let size = u32::from_le_bytes(b.get(at + 4..at + 8)?.try_into().ok()?) as usize;
    let (start, end) = (at + 8, (at + 8).checked_add(size)?);
    (end <= b.len()).then_some((kind, start, end, end + (size & 1)))
}

impl WebP {
    /// An animated file's frames found (the first only, if `first_only`); none for another.
    fn parse(b: &[u8], first_only: bool) -> Option<WebP> {
        if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WEBP" {
            return None;
        }
        let (kind, start, end, mut at) = chunk(b, 12)?;
        if kind != b"VP8X" || end - start < 10 || b[start] & 2 == 0 {
            return None;
        }
        let (width, height) = (le24(b, start + 4)? + 1, le24(b, start + 7)? + 1);
        if !size_ok(width as u64, height as u64) {
            return None;
        }
        let mut webp = WebP { width, height, repeat_count: -1, frames: Vec::new() };
        while let Some((kind, start, end, next)) = chunk(b, at) {
            at = next;
            if kind == b"ANIM" && end - start >= 6 {
                // How many times it is played, 0 forever.
                webp.repeat_count = u16::from_le_bytes([b[start + 4], b[start + 5]]) as i32 - 1;
            } else if kind == b"ANMF" && end - start >= 16 {
                let (x, y) = (le24(b, start)? * 2, le24(b, start + 3)? * 2);
                let (w, h) = (le24(b, start + 6)? + 1, le24(b, start + 9)? + 1);
                if x + w > width || y + h > height {
                    break; // (broken)
                }
                let (millis, flags) = (le24(b, start + 12)?, b[start + 15]);
                let disposal = if flags & 1 != 0 { Disposal::Clear } else { Disposal::Keep };
                let info = FrameInfo { x, y, width: w, height: h, duration: shown_duration(millis), disposal };
                webp.frames.push(WebPFrame { info, blend: flags & 2 == 0, start: start + 16, end });
                if first_only {
                    break;
                }
            }
        }
        (!webp.frames.is_empty()).then_some(webp)
    }

    /// Frame `i`'s picture in the file: its chunks, as big as its header says.
    fn picture<'b>(&self, b: &'b [u8], i: usize) -> Option<Picture<'b>> {
        let frame = self.frames.get(i)?;
        let data = b.get(frame.start..frame.end)?;
        Picture::frame(data, frame.info.width as usize, frame.info.height as usize)
    }

    /// Frame `i` drawn onto `canvas` (the whole picture's, straight RGBA) a row at a time as it is decoded, blended
    /// or put in place; false where it can't be decoded (the rows before that drawn).
    fn draw(&self, b: &[u8], i: usize, canvas: &mut [u8]) -> bool {
        let Some(picture) = self.picture(b, i) else { return false };
        let frame = &self.frames[i];
        let width = frame.info.width as usize * 4;
        let canvas_width = self.width as usize;
        picture
            .decode_rows(&mut |y, row| {
                let at = ((frame.info.y as usize + y) * canvas_width + frame.info.x as usize) * 4;
                put_row(&mut canvas[at..at + width], &row[..width], frame.blend);
            })
            .is_some()
    }

    /// The first frame's rows over transparent (the canvas as it is after it, without the canvas): each canvas row,
    /// from the top, into `row`; false where it can't be decoded.
    fn first_frame_rows(&self, b: &[u8], row: &mut dyn FnMut(&[u8])) -> bool {
        let Some(picture) = self.picture(b, 0) else { return false };
        let frame = &self.frames[0];
        let (x, y, w) = (frame.info.x as usize, frame.info.y as usize, frame.info.width as usize);
        let mut line = vec![0u8; self.width as usize * 4];
        for _ in 0..y {
            row(&line);
        }
        let drawn = picture
            .decode_rows(&mut |_, pixels| {
                line[x * 4..(x + w) * 4].fill(0);
                put_row(&mut line[x * 4..(x + w) * 4], &pixels[..w * 4], frame.blend);
                row(&line);
            })
            .is_some();
        line.fill(0);
        for _ in y + frame.info.height as usize..self.height as usize {
            row(&line);
        }
        drawn
    }
}

/// A frame's row onto what is under it: blended over it by its alpha, or in its place.
fn put_row(under: &mut [u8], row: &[u8], blend_it: bool) {
    if blend_it {
        for (d, s) in under.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0) {
            *d = blend(*s, *d);
        }
    } else {
        under.copy_from_slice(row);
    }
}
/// `s` over `d`, both straight.
fn blend(s: [u8; 4], d: [u8; 4]) -> [u8; 4] {
    match s[3] {
        255 => s,
        0 => d,
        alpha => {
            // (Alphas times 255: exact.)
            let (sa, da) = (alpha as u32 * 255, d[3] as u32 * (255 - alpha as u32));
            let a = sa + da;
            let color = |c: usize| ((s[c] as u32 * sa + d[c] as u32 * da + a / 2) / a) as u8;
            [color(0), color(1), color(2), ((a + 127) / 255) as u8]
        }
    }
}

// ---- Either -------------------------------------------------------------------------------------------------------

enum Source {
    Gif(Gif),
    WebP(WebP),
}

impl Source {
    fn parse(b: &[u8], first_only: bool) -> Option<Source> {
        Gif::parse(b, first_only).map(Source::Gif).or_else(|| WebP::parse(b, first_only).map(Source::WebP))
    }

    fn size(&self) -> (u32, u32) {
        match self {
            Source::Gif(g) => (g.width, g.height),
            Source::WebP(w) => (w.width, w.height),
        }
    }

    fn repeat_count(&self) -> i32 {
        match self {
            Source::Gif(g) => g.repeat_count,
            Source::WebP(w) => w.repeat_count,
        }
    }

    fn frame_count(&self) -> usize {
        match self {
            Source::Gif(g) => g.frame_count(),
            Source::WebP(w) => w.frames.len(),
        }
    }

    fn frame(&self, i: usize) -> Option<FrameInfo> {
        match self {
            Source::Gif(g) => g.frame(i),
            Source::WebP(w) => w.frames.get(i).map(|f| f.info),
        }
    }

    fn draw(&self, b: &[u8], i: usize, canvas: &mut [u8]) -> bool {
        match self {
            Source::Gif(g) => g.draw(b, i, canvas),
            Source::WebP(w) => w.draw(b, i, canvas),
        }
    }

    fn canvas(&self) -> Vec<u8> {
        let (w, h) = self.size();
        vec![0; w as usize * h as usize * 4]
    }
}

/// A GIF's first frame over transparent, 1/`sample` the size (asked of its canvas's width and height), as the frame
/// drawn on a transparent canvas (as its frames are) then [`scale_down`](super::scale_down) make it, to the bit; but
/// its rows scaled down as they are decoded, the canvas never in memory. None for another file, or a broken one.
pub(super) fn gif_first_frame_sampled(b: &[u8], sample: &mut dyn FnMut(i32, i32) -> i32) -> Option<RgbaImage> {
    let gif = Gif::parse(b, true)?;
    let sample = sample(gif.width as i32, gif.height as i32).max(1) as usize;
    guarded(|| gif.first_frame_sampled(b, sample))
}

/// An animated WebP's first frame over transparent, 1/`sample` the size (asked of its canvas's width and height), as
/// the frame drawn on a transparent canvas (as its frames are) then [`scale_down`](super::scale_down) make it, to the
/// bit; but its rows scaled down as they are decoded, the canvas never in memory. None for another file, or a broken
/// one.
pub(super) fn webp_first_frame_sampled(b: &[u8], sample: &mut dyn FnMut(i32, i32) -> i32) -> Option<RgbaImage> {
    let webp = WebP::parse(b, true)?;
    let (w, h) = (webp.width as usize, webp.height as usize);
    let mut out = Shrink::new(w, h, sample(w as i32, h as i32).max(1) as usize)?;
    guarded(|| webp.first_frame_rows(b, &mut |row| out.row(row)).then_some(()))?;
    out.finish()
}

struct Animation {
    bytes: Arc<[u8]>,
    source: Source,
    sample: i32,
    orientation: ExifOrientation,
    conversion: Conversion,
    colors: Option<ImageColors>,
}

/// An animated picture: its file (a GIF's or a WebP's), from which its frames are made as they are needed
/// ([`frames`](ImageAnimation::frames)), at the size and the way up its bitmap was decoded at. What a bitmap decoded from
/// one has where [`ImageRequestSize::allow_animation`](super::ImageRequestSize) says so
/// ([`ImageBitmap::animation`](super::ImageBitmap::animation)). Clones are the same one. (Its frames resampled to
/// the size its bitmap was resampled to, where a request wanted an exact size.)
#[derive(Clone)]
pub struct ImageAnimation(Arc<Animation>, Option<(i32, i32)>);

impl std::fmt::Debug for ImageAnimation {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "ImageAnimation({} frames, repeated {})", self.frame_count(), self.repeat_count())
    }
}

impl ImageAnimation {
    /// The animation in a file's bytes, its frames 1/`sample` its size, turned as `orientation` says; none for a file of
    /// one frame, or with more pixels than are animated.
    pub(super) fn of(b: &[u8], sample: i32, orientation: ExifOrientation) -> Option<ImageAnimation> {
        let source = Source::parse(b, false)?;
        let (w, h) = source.size();
        if source.frame_count() < 2 || w as u64 * h as u64 > MAX_ANIMATED_PIXELS {
            return None;
        }
        let colors = if matches!(source, Source::WebP(_)) { webp_colors(b) } else { None };
        let (conversion, colors) = colors.map_or((Conversion::None, None), |c| c.conversion(256));
        let bytes = b.into();
        Some(ImageAnimation(Arc::new(Animation { bytes, source, sample, orientation, conversion, colors }), None))
    }

    /// The same, its frames resampled to `width` x `height` (as [`resize_exact`](super::resize_exact) makes its
    /// bitmap).
    pub(super) fn resized(&self, width: i32, height: i32) -> ImageAnimation {
        ImageAnimation(self.0.clone(), Some((width, height)))
    }

    /// How many frames its file has (2 or more; fewer are shown where the rest turn out broken).
    pub fn frame_count(&self) -> usize {
        self.0.source.frame_count()
    }

    /// How many times its file says it is played again after the first (Android's `repeatCount`): -1, forever.
    pub fn repeat_count(&self) -> i32 {
        self.0.source.repeat_count()
    }

    /// How long frame `index` is shown: what its file says, 100 ms where that is 10 or less, as browsers do.
    pub fn frame_duration(&self, index: usize) -> Duration {
        self.0.source.frame(index).map_or(Duration::ZERO, |f| f.duration)
    }

    /// What it holds in memory: its file's size.
    pub fn byte_count(&self) -> usize {
        self.0.bytes.len()
    }

    /// Its frames from the first, each made as it is asked for.
    pub fn frames(&self) -> ImageAnimationFrames {
        let count = self.frame_count();
        ImageAnimationFrames { animation: self.clone(), canvas: Vec::new(), saved: Vec::new(), next: 0, count }
    }

    /// For what shows its frames: the colors their pixels are in, where not sRGB.
    #[doc(hidden)]
    pub fn colors(&self) -> Option<ImageColors> {
        self.0.colors
    }
}

/// An animated picture's frames in turn ([`ImageAnimation::frames`]), composed on a canvas of its own: to be used on a
/// worker thread, a big picture's frame taking a while.
pub struct ImageAnimationFrames {
    animation: ImageAnimation,
    /// The last frame made (nothing before the first).
    canvas: Vec<u8>,
    /// What was under it, where it goes back after it.
    saved: Vec<u8>,
    next: usize,
    /// The frames that can be shown: up to the first broken one, once it was met.
    count: usize,
}

impl ImageAnimationFrames {
    /// The next frame's pixels (straight RGBA, all of the picture), none after the last, or where the rest can't be read.
    pub fn next_frame(&mut self) -> Option<RgbaImage> {
        if !self.skip_frame() {
            return None;
        }
        let a = &self.animation.0;
        let (width, height) = a.source.size();
        let (width, height, rgba) = match a.sample {
            ..=1 => (width as usize, height as usize, self.canvas.clone()),
            sample => scale_down_rgba(width as usize, height as usize, &self.canvas, sample as usize)?,
        };
        let mut image = RgbaImage { width: width as i32, height: height as i32, rgba };
        a.conversion.convert(&mut image.rgba);
        let image = apply_exif_orientation(image, a.orientation);
        match self.animation.1 {
            Some((w, h)) if (w, h) != (image.width, image.height) => {
                let rgba =
                    resize_rgba(image.width as usize, image.height as usize, &image.rgba, w as usize, h as usize)?;
                Some(RgbaImage { width: w, height: h, rgba })
            }
            _ => Some(image),
        }
    }

    /// Past the next frame, without its pixels given out; false where there is none.
    pub fn skip_frame(&mut self) -> bool {
        let i = self.next;
        if i >= self.count {
            return false;
        }
        let animation = self.animation.clone();
        let a = &animation.0;
        let drawn = guarded(|| {
            let frame = a.source.frame(i)?;
            if i == 0 {
                if self.canvas.is_empty() {
                    self.canvas = a.source.canvas();
                } else {
                    self.canvas.fill(0);
                }
            } else {
                self.dispose(a.source.frame(i - 1)?);
            }
            self.saved.clear();
            if frame.disposal == Disposal::Restore {
                rows(&frame, a.source.size().0).for_each(|row| self.saved.extend_from_slice(&self.canvas[row]));
            }
            a.source.draw(&a.bytes, i, &mut self.canvas).then_some(())
        });
        if drawn.is_none() {
            self.count = i;
            return false;
        }
        self.next += 1;
        true
    }

    /// Which frame the last one given is (from 0; 0 before the first too).
    pub fn index(&self) -> usize {
        self.next.saturating_sub(1)
    }

    /// Back to the first frame; false if there aren't two that can be shown.
    pub fn restart(&mut self) -> bool {
        self.next = 0;
        self.count > 1
    }

    /// The frame before the next one's rectangle as it says.
    fn dispose(&mut self, frame: FrameInfo) {
        let rows = rows(&frame, self.animation.0.source.size().0);
        match frame.disposal {
            Disposal::Keep => {}
            Disposal::Clear => rows.for_each(|row| self.canvas[row].fill(0)),
            Disposal::Restore => {
                let width = (frame.width as usize * 4).max(1);
                rows.zip(self.saved.chunks_exact(width)).for_each(|(row, saved)| {
                    self.canvas[row].copy_from_slice(saved);
                });
            }
        }
    }
}

/// Where a frame's rows are in a canvas `canvas_width` wide.
fn rows(frame: &FrameInfo, canvas_width: u32) -> impl Iterator<Item = std::ops::Range<usize>> + use<> {
    let FrameInfo { x, y, width, height, .. } = *frame;
    (y as usize..(y + height) as usize).map(move |row| {
        let start = (row * canvas_width as usize + x as usize) * 4;
        start..start + width as usize * 4
    })
}
