//! Images (C++'s imageTexture, drawImage, drawImageMask, drawIntoBitmap, readBackBitmap, releaseBitmaps): a bitmap's
//! texture, made from its pixels premultiplied (so that what filtering mixes is weighed by how much of it there is,
//! as Skia samples: a transparent pixel's color doesn't bleed into its neighbors), 8 bits a channel or half floats
//! (F16), mipmapped where it is sampled so; kept while the bitmap holds what it held; drawn as an IMAGE primitive,
//! sampled as its FilterQuality says, or (an Alpha8 one as a mask) as a GLYPH primitive in a brush.
//!
//! Bitmaps are drawn into here too (a canvas over an ImageBitmap: kompoz-ui's BitmapRenderer, which
//! [`RendererBitmaps`] is): into a texture of their own, kept as the bitmap's where its config keeps 8 or 16 bits a
//! channel with alpha (its pixels read back from it when they are read), else read back into it: at once where the
//! device can wait for the GPU, else as soon as it has them (WebGPU maps buffers asynchronously).

use super::{Inputs, Renderer};
use crate::device::{ClearColor, Filter, Format, IRect, Sampler, Texture, TextureId, TextureUsage};
use crate::shaders::{GLYPH, IMAGE, Prim};
use kompoz_graphics::{BlendMode, Brush, Color, FilterQuality, ImageBitmap, ImageBitmapConfig, Rect, WeakImageBitmap};
use kompoz_ui::draw::{BitmapRenderer, Picture};
use kompoz_ui::graphics_context::CornerRadii;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// A bitmap's texture.
#[derive(Debug)]
pub(super) struct ImageTexture {
    pub(super) texture: Texture,
    /// The bitmap, held weakly: gone, so is its texture (at the frame's end).
    pub(super) token: WeakImageBitmap,
    pub(super) mipmapped: bool,
    /// What of the bitmap it holds (ImageBitmap::version).
    pub(super) version: u64,
    /// Drawn into here: the bitmap's pixels may be this texture's alone (read back when they are read).
    pub(super) kept: bool,
}

/// What was drawn into bitmaps while the renderer was busy drawing (a canvas over a bitmap gone in the middle of a
/// frame's drawing: see [`RendererBitmaps`]), in order, the bitmaps held weakly; each with the version taken for it
/// where it was asked for (see `draw_into_bitmap_as`), if any.
type Waiting = Rc<RefCell<Vec<(WeakImageBitmap, Picture, Option<u64>)>>>;

/// The bitmaps' textures, by their ids, and those replaced this frame.
#[derive(Debug, Default)]
pub(super) struct ImageState {
    pub(super) textures: HashMap<u64, ImageTexture>,
    /// Bitmaps' textures drawn again: gone after the frame (its draws read them).
    pub(super) retired: Vec<Texture>,
    /// Shared with the renderer's [`RendererBitmaps`]: drawn into their bitmaps before anything is drawn from a
    /// bitmap, read back from one or flushed.
    waiting: Waiting,
    /// The bitmaps (by id) drawn into whose pixels are being read back (asynchronously: WebGPU's), with what was
    /// drawn into them since, to draw once they are back (into `waiting`).
    reading: Rc<RefCell<HashMap<u64, Vec<(Picture, Option<u64>)>>>>,
}

/// A float as a half float's bits, rounded to the nearest.
pub(super) fn to_half(v: f32) -> u16 {
    let f = v.to_bits();
    let sign = ((f >> 16) & 0x8000) as u16;
    let e = (f >> 23) & 0xff;
    if e == 0xff {
        return sign | 0x7c00 | if f & 0x7f_ffff != 0 { 0x200 } else { 0 };
    }
    let a = v.abs();
    if a >= 65520.0 {
        return sign | 0x7c00;
    }
    if a < 6.103_515_6e-5 {
        return sign | (a * 16_777_216.0).round() as u16; // subnormal: steps of 2^-24
    }
    // a = m 2^exp, m in [1, 2).
    let exp = ((a.to_bits() >> 23) & 0xff) as i32 - 127;
    // (m read from the bits, exact: `exp2` is a library function whose last bit isn't promised)
    let m = f32::from_bits((a.to_bits() & 0x7f_ffff) | (127 << 23));
    let mut mantissa = ((m - 1.0) * 1024.0).round() as u32;
    let mut he = (exp + 15) as u32;
    if mantissa == 1024 {
        mantissa = 0;
        he += 1;
    }
    sign | (he << 10) as u16 | mantissa as u16
}

/// A half float's bits as a float.
pub(super) fn from_half(h: u16) -> f32 {
    // (2^n built from its bits, exact: `exp2` is a library function whose last bit isn't promised — Miri varies it)
    let pow2 = |n: i32| f32::from_bits(((n + 127) as u32) << 23);
    let (e, m) = ((h >> 10) & 0x1f, (h & 0x3ff) as f32);
    let v = match e {
        0 => m * pow2(-24),
        31 if m != 0.0 => f32::NAN,
        31 => f32::INFINITY,
        _ => (m + 1024.0) * pow2(e as i32 - 25),
    };
    if h & 0x8000 != 0 { -v } else { v }
}

/// Half floats' bits (as a texture's texels are read back) as floats.
fn halves_to_floats(texels: &[u8]) -> Vec<f32> {
    texels.as_chunks::<2>().0.iter().map(|&b| from_half(u16::from_ne_bytes(b))).collect()
}

impl Renderer {
    /// Its texture: the one it has here while it holds what the bitmap does (and is mipmapped if that is asked for),
    /// else made from its pixels (read back first, where only this renderer had them): premultiplied, 8 bits a
    /// channel or (F16) half floats. What waits to be drawn into bitmaps is drawn first.
    pub(super) fn image_texture(&mut self, image: &ImageBitmap, mipmapped: bool) -> Option<TextureId> {
        self.draw_waiting_bitmaps();
        let version = image.version();
        // (A decoder's frame: converted here, its texture kept for this target — checked before what the texture
        // holds, which may be of the other target's format.)
        if let Some(frame) = image.video_frame() {
            return self.video_texture(image, frame, version);
        }
        if let Some(t) = self.images.textures.get(&image.id())
            && t.version == version
            && (t.mipmapped || !mipmapped)
        {
            return Some(t.texture.id());
        }
        // Drawn into here after what its CPU copy holds, a draw of the app's handed to the render thread still to
        // come (its version taken already: see `draw_into_bitmap_as`): this texture is the newest there is.
        let cpu_version = image.cpu_copy().0;
        if let Some(t) = self.images.textures.get(&image.id())
            && t.kept
            && t.version > cpu_version
            && (t.mipmapped || !mipmapped)
        {
            return Some(t.texture.id());
        }
        // (Read back here rather than through the bitmap, which would ask the renderer set for it: this one, busy.
        // One another renderer drew into — the app's, set for its bitmaps, as a window of its own draws it — through
        // the bitmap: that one isn't busy.)
        if !image.pixels_current() {
            if self.images.textures.get(&image.id()).is_some_and(|t| t.version > cpu_version) {
                self.read_back_bitmap(image);
            } else {
                image.pixels();
            }
        }
        // (The CPU copy as it is now, and the version it holds: the texture is that version's.)
        let (version, rgba, floats) = image.cpu_copy();
        let (w, h) = (image.width(), image.height());
        let f16 = image.config() == ImageBitmapConfig::F16;
        let usage = if mipmapped { TextureUsage::SAMPLED | TextureUsage::MIPMAPPED } else { TextureUsage::SAMPLED };
        let texture = self.device.create_texture(w, h, if f16 { Format::Rgba16f } else { Format::Rgba8 }, usage)?;
        let n = w as usize * h as usize * 4;
        if f16 {
            let straight = floats;
            let mut halves = vec![0u8; n * 2];
            for (i, px) in straight.as_chunks::<4>().0.iter().take(n / 4).enumerate() {
                for k in 0..4 {
                    let v = if k < 3 { px[k] * px[3] } else { px[3] };
                    halves[(i * 4 + k) * 2..(i * 4 + k) * 2 + 2].copy_from_slice(&to_half(v).to_ne_bytes());
                }
            }
            self.device.upload(texture.id(), IRect::new(0, 0, w, h), &halves, w as usize * 8);
        } else {
            let mut premultiplied = rgba[..n].to_vec();
            for px in premultiplied.as_chunks_mut::<4>().0 {
                let a = px[3] as u32;
                for c in &mut px[..3] {
                    *c = ((*c as u32 * a + 127) / 255) as u8;
                }
            }
            self.device.upload(texture.id(), IRect::new(0, 0, w, h), &premultiplied, w as usize * 4);
        }
        if mipmapped {
            self.device.generate_mipmaps(texture.id());
        }
        let id = texture.id();
        // (In place of one without mipmaps, or of what it held before.)
        let entry = ImageTexture { texture, token: image.downgrade(), mipmapped, version, kept: false };
        if let Some(before) = self.images.textures.insert(image.id(), entry) {
            self.images.retired.push(before.texture);
        }
        Some(id)
    }

    /// The texture of a bitmap holding a frame of the page's (a `<video>`'s: [`ImageBitmap::show_video_frame`]), the
    /// frame copied into it on the GPU: into the one it had while that is of its size (a frame a video's tens a
    /// second: no texture made for each; the copy goes ahead of this frame's commands, after those of the frames
    /// before, which sampled what it held), else a new one. Kept as a bitmap drawn into is (its pixels read back
    /// from it when read). None where the device can't copy from the page, or the source has no frame yet (and it
    /// had none before): nothing is drawn of it then.
    pub(super) fn external_texture(
        &mut self,
        image: &ImageBitmap,
        source: u32,
        version: u64,
        hdr: bool,
    ) -> Option<TextureId> {
        let (w, h) = (image.width(), image.height());
        let format = if hdr { Format::Rgba16f } else { Format::Rgba8 };
        let reused = self.images.textures.get(&image.id()).filter(|t| {
            t.kept && !t.mipmapped && t.texture.width() == w && t.texture.height() == h && t.texture.format() == format
        });
        // (Copied already — sampled with mipmaps asked for, which a frame of the page's goes without.)
        if let Some(t) = reused
            && t.version == version
        {
            return Some(t.texture.id());
        }
        let reused = reused.map(|t| t.texture.id());
        let fresh = match reused {
            Some(_) => None,
            None => {
                Some(self.device.create_texture(w, h, format, TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET)?)
            }
        };
        let id = reused.or(fresh.as_ref().map(Texture::id))?;
        if !self.device.copy_external_image(source, id) {
            // (No frame to give now — a seek under way —: the one it had, if any, tried again at the next draw.)
            return reused;
        }
        match fresh {
            Some(texture) => {
                let entry = ImageTexture { texture, token: image.downgrade(), mipmapped: false, version, kept: true };
                if let Some(before) = self.images.textures.insert(image.id(), entry) {
                    self.images.retired.push(before.texture);
                }
            }
            None => {
                if let Some(t) = self.images.textures.get_mut(&image.id()) {
                    t.version = version;
                }
            }
        }
        Some(id)
    }

    /// What waits to be drawn into bitmaps (see [`RendererBitmaps`]), drawn into them now, in order (those still
    /// about).
    pub(super) fn draw_waiting_bitmaps(&mut self) {
        loop {
            let waiting = std::mem::take(&mut *self.images.waiting.borrow_mut());
            if waiting.is_empty() {
                return;
            }
            for (bitmap, draws, version) in waiting {
                if let Some(bitmap) = bitmap.upgrade() {
                    self.draw_into_bitmap_as(&bitmap, &draws, version);
                }
            }
        }
    }

    /// `texture` into the target as it is, texel for pixel (written, not blended; drawn into a bitmap over what it
    /// held).
    fn copy_in(&mut self, texture: TextureId) {
        let (w, h) = (texture.width() as f32, texture.height() as f32);
        let p = Prim {
            bounds: [0.0, 0.0, w, h],
            shape: [0.0, 0.0, w, h], // (an image's texels go across its shape)
            uv: [0.0, 0.0, 1.0, 1.0],
            params: [1.0, 0.0, 0.0, 0.0],
            ..Prim::default()
        };
        let sampler = Sampler { filter: Filter::Nearest, ..Sampler::default() }; // (texel for pixel, on any GPU)
        self.add(IMAGE, &p, Inputs { opaque: true, ..Inputs::texture(texture, sampler) });
    }
}

/// Sampled as `quality` says: the nearest texel, bilinearly, bilinearly from the mipmap level nearest the size it is
/// drawn at (Skia's Medium), or a Mitchell cubic of the sixteen nearest (Skia's High, in the shader: each texel at its
/// center).
pub(super) fn draw_image(
    r: &mut Renderer,
    image: &ImageBitmap,
    src: Rect,
    dst: Rect,
    alpha: f32,
    quality: FilterQuality,
) {
    let Some(texture) = r.image_texture(image, quality == FilterQuality::Medium) else { return };
    if alpha <= 0.0 {
        return;
    }
    let s = r.scale;
    let (x, y) = (dst.left * s - r.ox, dst.top * s - r.oy);
    let bounds = [x, y, x + dst.width() * s, y + dst.height() * s];
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    let cubic = quality == FilterQuality::High;
    let p = Prim {
        bounds,
        shape: bounds,
        uv: [src.left / iw, src.top / ih, src.right / iw, src.bottom / ih],
        params: [alpha, if cubic { 1.0 } else { 0.0 }, 0.5 / iw, 0.5 / ih],
        ..Prim::default()
    };
    r.add(IMAGE, &p, Inputs::texture(texture, sampler_for(quality)));
}

/// The sampler for a FilterQuality: nearest for None and High (the cubic is the shader's, each texel at its
/// center), else bilinear; from the mipmaps at Medium.
fn sampler_for(quality: FilterQuality) -> Sampler {
    let cubic = quality == FilterQuality::High;
    let filter = if quality == FilterQuality::None || cubic { Filter::Nearest } else { Filter::Linear };
    Sampler { filter, mipmaps: quality == FilterQuality::Medium, ..Sampler::default() }
}

/// An Alpha8 bitmap as a mask (as Android draws one): the brush, covering each pixel as much as the bitmap's alpha
/// there says, sampled as draw_image samples (a glyph's quad, its texture the bitmap's).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_image_mask(
    r: &mut Renderer,
    image: &ImageBitmap,
    src: Rect,
    dst: Rect,
    brush: &Brush,
    brush_area: Rect,
    alpha: f32,
    quality: FilterQuality,
) {
    let Some(texture) = r.image_texture(image, quality == FilterQuality::Medium) else { return };
    if alpha <= 0.0 {
        return;
    }
    let s = r.scale;
    let (x, y) = (dst.left * s - r.ox, dst.top * s - r.oy);
    let mut p = r.painted(brush, brush_area, alpha, 1.0);
    p.bounds = [x, y, x + dst.width() * s, y + dst.height() * s];
    p.shape = p.bounds;
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    p.uv = [src.left / iw, src.top / ih, src.right / iw, src.bottom / ih];
    p.params = [0.0, if quality == FilterQuality::High { 1.0 } else { 0.0 }, 0.5 / iw, 0.5 / ih];
    r.add(GLYPH, &p, Inputs::texture(texture, sampler_for(quality)));
}

impl Renderer {
    /// A bitmap drawn into (a canvas over an ImageBitmap): `draws` over what it holds, a unit a pixel, into a new
    /// texture of its own; kept here where the bitmap keeps 8 or 16 bits a channel with alpha (Argb8888, Gpu, F16:
    /// the bitmap told its pixels are the renderer's, read back when they are read) and Alpha8 (its alpha alone,
    /// black, as it reads back and is sampled), else read back into it (flushing what is recorded: at once where the
    /// device can wait for the GPU, else once it has them), kept as its config keeps it. [`flush`](Renderer::flush)
    /// submits the drawing.
    pub fn draw_into_bitmap(&mut self, bitmap: &ImageBitmap, draws: &Picture) {
        self.draw_into_bitmap_as(bitmap, draws, None);
    }

    /// The same for a draw whose version was taken where it was asked for (`ImageBitmap::drawn_on_renderer`, as the
    /// app's thread hands it to the render thread, so that its pixels read meanwhile are read back after it): this
    /// draw's pixels are that version's, none taken here. None: a new one taken here, as `draw_into_bitmap`.
    pub fn draw_into_bitmap_as(&mut self, bitmap: &ImageBitmap, draws: &Picture, version: Option<u64>) {
        // (Its pixels being read back still, a draw before this one's: this one drawn over them once they are.)
        if let Some(after) = self.images.reading.borrow_mut().get_mut(&bitmap.id()) {
            after.push((draws.clone(), version));
            return;
        }
        let (w, h) = (bitmap.width(), bitmap.height());
        let config = bitmap.config();
        let f16 = config == ImageBitmapConfig::F16;
        let alpha8 = config == ImageBitmapConfig::Alpha8;
        let kept = bitmap.has_alpha()
            && matches!(
                config,
                ImageBitmapConfig::Argb8888
                    | ImageBitmapConfig::Gpu
                    | ImageBitmapConfig::F16
                    | ImageBitmapConfig::Alpha8
            );
        let Some(before) = self.image_texture(bitmap, false) else { return };
        let format = if f16 { Format::Rgba16f } else { Format::Rgba8 };
        let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
        let Some(fresh) = self.device.create_texture(w, h, format, usage) else { return };
        let s0 = self.scale;
        self.scale = 1.0; // (a unit a pixel)
        self.begin_target(fresh.id(), Some(ClearColor::TRANSPARENT));
        self.copy_in(before);
        draws.replay(self);
        if alpha8 {
            // Its alpha alone (black, as an Alpha8 one reads back and is sampled).
            super::push_blend_mode(self, BlendMode::SrcIn);
            let all = Rect::new(0.0, 0.0, w as f32, h as f32);
            super::prims::fill_round_rect(self, all, CornerRadii::Zero, Color::Black);
            super::pop_blend_mode(self);
        }
        self.end_target();
        self.scale = s0;
        if kept {
            let version = version.unwrap_or_else(|| bitmap.drawn_on_renderer());
            let entry =
                ImageTexture { texture: fresh, token: bitmap.downgrade(), mipmapped: false, version, kept: true };
            if let Some(before) = self.images.textures.insert(bitmap.id(), entry) {
                self.images.retired.push(before.texture);
            }
            return;
        }
        self.flush();
        // Read back (at once where the device can wait for the GPU; on WebGPU once its buffer is mapped, the bitmap
        // holding what it held until then, and what is drawn into it meanwhile waiting for it, in order, so that it
        // is drawn over what this drew).
        let id = bitmap.id();
        self.images.reading.borrow_mut().insert(id, Vec::new());
        let (target, reading, waiting) = (bitmap.clone(), self.images.reading.clone(), self.images.waiting.clone());
        let done = move |pixels: Vec<u8>| {
            match (version, f16) {
                (Some(v), true) => target.store_floats_version(&halves_to_floats(&pixels), v),
                (Some(v), false) => target.store_version(&pixels, v),
                (None, true) => target.store_floats(&halves_to_floats(&pixels), true),
                (None, false) => target.store(&pixels, true),
            }
            let after = reading.borrow_mut().remove(&id).unwrap_or_default();
            waiting.borrow_mut().extend(after.into_iter().map(|(draws, version)| (target.downgrade(), draws, version)));
        };
        self.device.read_pixels_async(fresh.id(), IRect::new(0, 0, w, h), Box::new(done));
        self.images.retired.push(fresh);
    }

    /// The pixels of a bitmap only this renderer has, read back into it (flushing what is recorded); what waits to be
    /// drawn into bitmaps drawn first. At once where the device can wait for the GPU; on WebGPU once its buffer is
    /// mapped (the bitmap's pixels read meanwhile are those it held before). Its CPU copy then holds the version this
    /// renderer drew (the bitmap's own, unless a draw of it is still on its way to a render thread, or it was drawn
    /// into again meanwhile: a later read has that).
    pub fn read_back_bitmap(&mut self, bitmap: &ImageBitmap) {
        self.draw_waiting_bitmaps();
        let Some(t) = self.images.textures.get(&bitmap.id()) else { return };
        let version = t.version;
        if version <= bitmap.cpu_copy().0 {
            return; // (its CPU copy holds as much)
        }
        let texture = t.texture.id();
        self.flush();
        let target = bitmap.clone();
        let done = move |pixels: Vec<u8>| {
            if texture.format() == Format::Rgba16f {
                target.store_floats_version(&halves_to_floats(&pixels), version);
            } else {
                target.store_version(&pixels, version);
            }
        };
        self.device.read_pixels_async(texture, IRect::new(0, 0, bitmap.width(), bitmap.height()), Box::new(done));
    }

    /// Every bitmap's pixels that only this renderer has, read back into them (before it goes).
    pub fn release_bitmaps(&mut self) {
        self.draw_waiting_bitmaps();
        let kept: Vec<ImageBitmap> = self
            .images
            .textures
            .values()
            .filter(|t| t.kept)
            .filter_map(|t| t.token.upgrade())
            .filter(|b| !b.pixels_current())
            .collect();
        for b in &kept {
            self.read_back_bitmap(b);
        }
    }
}

/// What draws into bitmaps on the GPU (kompoz-ui's [`BitmapRenderer`], set with
/// [`set_bitmap_renderer`](kompoz_ui::draw::set_bitmap_renderer); the C++ Kompoz app's AppBitmaps): the renderer's
/// [`draw_into_bitmap`](Renderer::draw_into_bitmap) in a frame of its own between frames, or in the frame going on
/// (see [`set_in_frame`](RendererBitmaps::set_in_frame)); pixels read back, and released, the same way.
///
/// While the renderer is drawing (borrowed: a canvas over a bitmap went in the middle of a frame's drawing, which
/// holds it) what is drawn into a bitmap waits in it, and is drawn into the bitmap before anything is drawn from a
/// bitmap or read back, at the latest as the frame is flushed: in the order it was drawn, before what is drawn after
/// it. Pixels read meanwhile (from what draws the frame) are those the bitmap held before.
pub struct RendererBitmaps {
    renderer: Weak<RefCell<Renderer>>,
    waiting: Waiting,
    in_frame: Cell<bool>,
}

impl RendererBitmaps {
    /// Drawing into bitmaps with `renderer`.
    pub fn new(renderer: &Rc<RefCell<Renderer>>) -> Rc<RendererBitmaps> {
        let waiting = renderer.borrow().images.waiting.clone();
        Rc::new(RendererBitmaps { renderer: Rc::downgrade(renderer), waiting, in_frame: Cell::new(false) })
    }

    /// Whether the platform is in a frame (between the device's begin_frame and end_frame): what is drawn into
    /// bitmaps then is drawn in that frame, not in one of its own.
    pub fn set_in_frame(&self, on: bool) {
        self.in_frame.set(on);
    }

    /// `then` with the renderer, in a frame of its own unless one is going on (and flushed then if `flush`); false if
    /// the renderer is busy (true if it is gone: nothing is drawn by it any more).
    fn with_renderer(&self, flush: bool, then: impl FnOnce(&mut Renderer)) -> bool {
        let Some(renderer) = self.renderer.upgrade() else { return true };
        let Ok(mut r) = renderer.try_borrow_mut() else { return false };
        let own = !self.in_frame.get();
        if own {
            r.device_mut().begin_frame();
        }
        then(&mut r);
        if own {
            if flush {
                r.flush();
            }
            r.device_mut().end_frame(false);
        }
        true
    }
}

impl BitmapRenderer for RendererBitmaps {
    fn draw(&self, bitmap: &ImageBitmap, draws: &Picture) {
        let drawn = self.with_renderer(true, |r| {
            r.draw_waiting_bitmaps();
            r.draw_into_bitmap(bitmap, draws);
        });
        if !drawn {
            self.waiting.borrow_mut().push((bitmap.downgrade(), draws.clone(), None));
        }
    }

    fn read_back(&self, bitmap: &ImageBitmap) {
        self.with_renderer(false, |r| r.read_back_bitmap(bitmap));
    }

    fn release(&self) {
        self.with_renderer(false, |r| r.release_bitmaps());
    }
}

impl RendererBitmaps {
    /// [`BitmapRenderer::draw`] for a draw whose version was taken where it was asked for (the app's thread, handing
    /// it to the render thread: see [`Renderer::draw_into_bitmap_as`]).
    pub fn draw_version(&self, bitmap: &ImageBitmap, draws: &Picture, version: u64) {
        let drawn = self.with_renderer(true, |r| {
            r.draw_waiting_bitmaps();
            r.draw_into_bitmap_as(bitmap, draws, Some(version));
        });
        if !drawn {
            // (Busy — not between the render thread's jobs —: drawn before what is drawn from it, with its version.)
            self.waiting.borrow_mut().push((bitmap.downgrade(), draws.clone(), Some(version)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_round_to_the_nearest() {
        assert_eq!(to_half(0.0), 0);
        assert_eq!(to_half(1.0), 0x3c00);
        assert_eq!(to_half(-2.0), 0xc000);
        assert_eq!(to_half(0.5), 0x3800);
        assert_eq!(to_half(65504.0), 0x7bff);
        assert_eq!(to_half(1e6), 0x7c00);
        assert_eq!(to_half(f32::NEG_INFINITY), 0xfc00);
        assert_eq!(to_half(f32::NAN) & 0x7e00, 0x7e00);
        assert_eq!(to_half(1.0 + 1.0 / 2048.0 + 1e-6), 0x3c01); // (past half a step: up)
        assert_eq!(to_half(5.960_464_5e-8), 1); // the least subnormal
        assert_eq!(to_half(0.333_333_34), 0x3555);
    }

    #[test]
    fn half_floats_come_back_as_they_went() {
        for v in [0.0f32, 1.0, -2.0, 0.5, 65504.0, 5.960_464_5e-8, 0.333_251_95, -6.103_515_6e-5] {
            assert_eq!(from_half(to_half(v)), v);
        }
        assert_eq!(from_half(0x7c00), f32::INFINITY);
        assert_eq!(from_half(0xfc00), f32::NEG_INFINITY);
        assert!(from_half(0x7e00).is_nan());
        assert_eq!(from_half(0x8000).to_bits(), (-0.0f32).to_bits()); // (the sign of zero kept)
        let bytes: Vec<u8> = [0x3c00u16, 0x3800].iter().flat_map(|h| h.to_ne_bytes()).collect();
        assert_eq!(halves_to_floats(&bytes), vec![1.0, 0.5]);
    }
}
