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
//!
//! A bitmap bigger than a tile ([`Renderer::max_tile_size`]: the device's biggest texture, at most a layer's 4096 px,
//! so that a layer cut to what shows of it always fits one) is kept in tiles, each a texture of its own: drawn into
//! tile by tile — the drawing replayed in each in the bitmap's own pixels (the same numbers as for one texture of all
//! of it), the tile's target holding them from its corner on (primitives.slang's `origin`, path.slang's offset) —
//! and drawn from by tiles, each part of it from the tile holding it. A bitmap's drawing works each pixel out from
//! where it is (not from what the rasterizer interpolates across a target of its size) and fetches an image's texels
//! where they are in the source, so what a tile holds is what one texture of all of it holds there, bit for bit.
//! Tiles overlap by a border of 16 px past their cores, so that what samples around a core's pixels (bilinear and
//! cubic filtering, a mipmap level of up to 16 texels, an effect's reach that far) finds there what one big texture
//! has; the cores, on a grid of 256 (or 16) px, cut the bitmap into its parts. A shader, a mask or a mesh sampling
//! such a bitmap gets it scaled down to a tile. Pixels go up and come back in bands of rows, a few MB each, written
//! into the bitmap's new pixels as they come: no copy of all of them is made on the way.

use super::{Inputs, MAX_LAYER, Renderer};
use crate::device::{ClearColor, Filter, Format, IRect, Sampler, Texture, TextureId, TextureUsage};
use crate::shaders::{GLYPH, IMAGE, Prim};
use kompoz_graphics::{
    BlendMode, Brush, Color, FilterQuality, ImageBitmap, ImageBitmapConfig, ImageColors, Rect, WeakImageBitmap,
    colorspace::ColorSpaces,
};
use kompoz_ui::draw::{BitmapRenderer, Picture};
use kompoz_ui::graphics_context::CornerRadii;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// Px: how far a tile reaches past its core each way (see the module's notes).
const TILE_BORDER: i32 = 16;
/// The most bytes a band of rows goes up or comes back in.
const BAND_BYTES: usize = 16 << 20;

/// A tile of a bitmap kept in tiles: `area` (the bitmap's pixels its texture holds) around `core` (the pixels it
/// stands for).
#[derive(Debug)]
pub(super) struct ImageTile {
    pub(super) area: IRect,
    pub(super) core: IRect,
    pub(super) texture: Texture,
}

/// A bitmap kept in tiles (bigger than one), as [`ImageTexture`] keeps one in a texture: laid out for tiles of
/// `limit` px.
#[derive(Debug)]
pub(super) struct TiledTexture {
    pub(super) tiles: Vec<ImageTile>,
    pub(super) token: WeakImageBitmap,
    pub(super) mipmapped: bool,
    pub(super) version: u64,
    pub(super) kept: bool,
    pub(super) limit: i32,
    /// As [`ImageTexture::colors`].
    pub(super) colors: Option<ImageColors>,
}

/// A tile's texture, the bitmap's pixels it holds and those it stands for.
#[derive(Clone, Copy, Debug)]
pub(super) struct TilePart {
    pub(super) texture: TextureId,
    pub(super) area: IRect,
    pub(super) core: IRect,
}

impl TiledTexture {
    fn parts(&self) -> Vec<TilePart> {
        self.tiles.iter().map(|t| TilePart { texture: t.texture.id(), area: t.area, core: t.core }).collect()
    }
}

/// The tiles of a `width` x `height` bitmap for tiles of at most `limit` px each way: one, the whole of it, if it
/// fits; else cores on a grid of 256 px (16 for small tiles), each in an area reaching TILE_BORDER past it (within
/// the bitmap), row by row. (Areas start on multiples of 16: mipmap levels up to 16 texels hold what one big
/// texture's do.)
pub(super) fn tile_grid(width: i32, height: i32, limit: i32) -> Vec<(IRect, IRect)> {
    let spans = |n: i32| -> Vec<(i32, i32, i32, i32)> {
        if n <= limit {
            return vec![(0, n, 0, n)];
        }
        let room = limit - 2 * TILE_BORDER;
        let step = if room >= 256 { room / 256 * 256 } else { (room / 16 * 16).max(16) };
        let mut out = Vec::new();
        let mut c = 0;
        while c < n {
            let e = (c + step).min(n);
            out.push((c, e, (c - TILE_BORDER).max(0), (e + TILE_BORDER).min(n)));
            c = e;
        }
        out
    };
    let (xs, ys) = (spans(width), spans(height));
    let mut grid = Vec::with_capacity(xs.len() * ys.len());
    for &(cy0, cy1, ay0, ay1) in &ys {
        for &(cx0, cx1, ax0, ax1) in &xs {
            grid.push((IRect::new(ax0, ay0, ax1 - ax0, ay1 - ay0), IRect::new(cx0, cy0, cx1 - cx0, cy1 - cy0)));
        }
    }
    grid
}

/// How what was read back is kept: as the version it was drawn as, or as a new version.
#[derive(Clone, Copy)]
enum Kept {
    Version(u64),
    Drawn,
}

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
    /// The colors its texels are in, where not sRGB (a decoded picture's, uploaded as they are).
    pub(super) colors: Option<ImageColors>,
}

/// What was drawn into bitmaps while the renderer was busy drawing (a canvas over a bitmap gone in the middle of a
/// frame's drawing: see [`RendererBitmaps`]), in order, the bitmaps held weakly; each with the version taken for it
/// where it was asked for (see `draw_into_bitmap_as`), if any.
type Waiting = Rc<RefCell<Vec<(WeakImageBitmap, Picture, Option<u64>)>>>;

/// The bitmaps' textures, by their ids, and those replaced this frame.
#[derive(Debug, Default)]
pub(super) struct ImageState {
    pub(super) textures: HashMap<u64, ImageTexture>,
    /// Bitmaps bigger than a tile, by their ids, kept in tiles.
    pub(super) tiled: HashMap<u64, TiledTexture>,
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
        if self.is_tiled(image.width(), image.height()) {
            return self.scaled_down_texture(image, mipmapped);
        }
        if let Some(t) = self.images.textures.get(&image.id())
            && t.version == version
            && t.colors == image.colors()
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
        let (version, rgba, floats, colors) = image.cpu_copy();
        let (w, h) = (image.width(), image.height());
        let f16 = image.config() == ImageBitmapConfig::F16;
        let usage = if mipmapped { TextureUsage::SAMPLED | TextureUsage::MIPMAPPED } else { TextureUsage::SAMPLED };
        let texture = self.device.create_texture(w, h, if f16 { Format::Rgba16f } else { Format::Rgba8 }, usage)?;
        self.upload_part(texture.id(), image, &rgba, &floats, IRect::new(0, 0, w, h));
        if mipmapped {
            self.device.generate_mipmaps(texture.id());
        }
        let id = texture.id();
        // (In place of one without mipmaps, or of what it held before.)
        let entry = ImageTexture { texture, token: image.downgrade(), mipmapped, version, kept: false, colors };
        if let Some(before) = self.images.textures.insert(image.id(), entry) {
            self.images.retired.push(before.texture);
        }
        Some(id)
    }

    /// `p`, which draws `image`'s texels, made to turn them into sRGB where its texture holds them in colors of their
    /// own (FLAG_COLORS): what is outside sRGB kept on a target of half floats (an HDR window's frame, an F16 bitmap),
    /// clipped on one of 8 bits.
    fn in_image_colors(&mut self, image: &ImageBitmap, p: &mut Prim) {
        let Some(colors) = self.image_colors(image) else { return };
        let wide = self.pass_index().is_some_and(|p| self.passes[p].target.format() == Format::Rgba16f);
        let mut rows = colors.to_srgb.map(|[r, g, b]| [r, g, b, 0.0]);
        rows[0][3] = if wide { 1.0 } else { 0.0 };
        p.color[0] = self.color_row(&rows) as f32;
        p.extra[3] = ((p.extra[3] + 0.5) as i32 | crate::shaders::FLAG_COLORS) as f32;
    }

    /// `p`, which draws `image`'s texels, made to brighten them by its gain map (FLAG_GAINMAP) by as much as the HDR
    /// display they are drawn for shows now: the map's texture. None (nothing changed) without a map, or anywhere else:
    /// an SDR window, a bitmap.
    fn with_gainmap(&mut self, image: &ImageBitmap, p: &mut Prim) -> Option<TextureId> {
        if !self.in_hdr_frame() {
            return None;
        }
        let map = image.gainmap()?;
        let headroom = self.video.target.headroom;
        let weight = map.weight(headroom);
        if weight <= 0.0 {
            return None;
        }
        let texture = self.image_texture(&map.gainmap_contents, true)?;
        // (The picture's primaries to sRGB's by way of those the gains are for.)
        let own = self.image_colors(image);
        let [to, from] = map.color_matrices(own);
        let row = |r: [f32; 3], w: f32| [r[0], r[1], r[2], w];
        let alpha8 = map.gainmap_contents.config() == ImageBitmapConfig::Alpha8;
        let rows = [
            row(from[0], 0.0),
            row(from[1], 0.0),
            row(from[2], 0.0),
            row(to[0], 0.0),
            row(to[1], 0.0),
            row(to[2], 0.0),
            row(map.ratio_min.map(f32::log2), headroom),
            row(map.ratio_max.map(f32::log2), weight),
            row(map.gamma.map(f32::recip), if alpha8 { 1.0 } else { 0.0 }),
            row(map.epsilon_sdr, 0.0),
            row(map.epsilon_hdr, 0.0),
        ];
        p.color[0] = self.color_row(&rows) as f32;
        p.extra[3] = ((p.extra[3] + 0.5) as i32 | crate::shaders::FLAG_GAINMAP) as f32;
        Some(texture)
    }

    /// The colors `image`'s texture (or tiles) is in, where not sRGB.
    fn image_colors(&self, image: &ImageBitmap) -> Option<ImageColors> {
        let id = image.id();
        if self.is_tiled(image.width(), image.height()) {
            self.images.tiled.get(&id).and_then(|t| t.colors)
        } else {
            self.images.textures.get(&id).and_then(|t| t.colors)
        }
    }

    /// The most px a bitmap's texture is each way: the device's biggest texture, at most a layer's 4096 px (a layer
    /// cut to what shows of it then always fits one). A bitmap bigger than it is drawn into, kept and drawn in tiles.
    pub fn max_tile_size(&self) -> i32 {
        self.max_tile
    }

    /// For tests: tiles of at most `size` px each way (64 at least, no more than [`max_tile_size`]'s own bound),
    /// to draw in tiles what one texture holds and compare. What only this renderer has of its bitmaps is read back
    /// into them first, and their textures go (made anew, laid out for the new tiles, when next drawn).
    ///
    /// [`max_tile_size`]: Renderer::max_tile_size
    #[doc(hidden)]
    pub fn set_max_tile_size(&mut self, size: i32) {
        self.release_bitmaps();
        for (_, t) in self.images.textures.drain() {
            self.images.retired.push(t.texture);
        }
        for (_, t) in self.images.tiled.drain() {
            self.images.retired.extend(t.tiles.into_iter().map(|t| t.texture));
        }
        self.max_tile = size.clamp(64, self.device.max_texture_dimension().clamp(64, MAX_LAYER));
    }

    /// Whether a `width` x `height` bitmap is kept and drawn in tiles.
    pub(super) fn is_tiled(&self, width: i32, height: i32) -> bool {
        width > self.max_tile || height > self.max_tile
    }

    /// The bitmap's pixels in `part` (premultiplied: 8 bits a channel, or F16's half floats) into `texture` (as big
    /// as the part) from its CPU copy (`rgba`, `floats`), in bands of rows (a big bitmap's: no premultiplied copy of
    /// all of it).
    fn upload_part(&mut self, texture: TextureId, image: &ImageBitmap, rgba: &[u8], floats: &[f32], part: IRect) {
        let f16 = image.config() == ImageBitmapConfig::F16;
        let width = image.width() as usize;
        let row_bytes = part.width as usize * if f16 { 8 } else { 4 };
        let rows = (BAND_BYTES / row_bytes.max(1)).max(1) as i32;
        let premultiplied = |c: u8, a: u32| ((c as u32 * a + 127) / 255) as u8;
        let mut band: Vec<u8> = Vec::new();
        let mut y = 0;
        while y < part.height {
            let n = rows.min(part.height - y);
            band.clear();
            band.reserve(row_bytes * n as usize);
            for row in 0..n {
                let at = ((part.y + y + row) as usize * width + part.x as usize) * 4;
                let end = at + part.width as usize * 4;
                if f16 {
                    for px in floats.get(at..end).unwrap_or_default().as_chunks::<4>().0 {
                        for k in 0..4 {
                            let v = if k < 3 { px[k] * px[3] } else { px[3] };
                            band.extend_from_slice(&to_half(v).to_ne_bytes());
                        }
                    }
                } else {
                    for px in rgba.get(at..end).unwrap_or_default().as_chunks::<4>().0 {
                        let a = px[3] as u32;
                        band.extend_from_slice(&[
                            premultiplied(px[0], a),
                            premultiplied(px[1], a),
                            premultiplied(px[2], a),
                            px[3],
                        ]);
                    }
                }
            }
            if band.len() == row_bytes * n as usize {
                self.device.upload(texture, IRect::new(0, y, part.width, n), &band, row_bytes);
            }
            y += n;
        }
    }

    /// A bitmap bigger than a tile in its tiles (see [`tile_grid`]): those it has here while they hold what the
    /// bitmap does (mipmapped if that is asked for), or those drawn into here after what its CPU copy holds; else
    /// made from its pixels (read back first, where only this renderer had them), as [`image_texture`] makes one.
    /// What waits to be drawn into bitmaps is drawn first.
    ///
    /// [`image_texture`]: Renderer::image_texture
    pub(super) fn tile_textures(&mut self, image: &ImageBitmap, mipmapped: bool) -> Option<Vec<TilePart>> {
        self.draw_waiting_bitmaps();
        let (version, limit) = (image.version(), self.max_tile);
        let cpu_version = image.cpu_copy().0;
        if let Some(t) = self.images.tiled.get(&image.id())
            && t.limit == limit
            && (t.mipmapped || !mipmapped)
            && t.colors == image.colors()
            && (t.version == version || (t.kept && t.version > cpu_version))
        {
            return Some(t.parts());
        }
        if !image.pixels_current() {
            if self.images.tiled.get(&image.id()).is_some_and(|t| t.kept && t.version > cpu_version) {
                self.read_back_bitmap(image);
            } else {
                image.pixels();
            }
        }
        let (version, rgba, floats, colors) = image.cpu_copy();
        let f16 = image.config() == ImageBitmapConfig::F16;
        let format = if f16 { Format::Rgba16f } else { Format::Rgba8 };
        let usage = if mipmapped { TextureUsage::SAMPLED | TextureUsage::MIPMAPPED } else { TextureUsage::SAMPLED };
        let mut tiles = Vec::new();
        for (area, core) in tile_grid(image.width(), image.height(), limit) {
            let texture = self.device.create_texture(area.width, area.height, format, usage)?;
            self.upload_part(texture.id(), image, &rgba, &floats, area);
            if mipmapped {
                self.device.generate_mipmaps(texture.id());
            }
            tiles.push(ImageTile { area, core, texture });
        }
        let entry = TiledTexture { tiles, token: image.downgrade(), mipmapped, version, kept: false, limit, colors };
        let parts = entry.parts();
        if let Some(before) = self.images.tiled.insert(image.id(), entry) {
            self.images.retired.extend(before.tiles.into_iter().map(|t| t.texture));
        }
        Some(parts)
    }

    /// A bitmap bigger than a tile scaled down to fit one, for what samples it as one texture (an image shader, a
    /// mask, a mesh): drawn from its tiles (bilinearly, from their mipmaps where it shrinks to less than half) into a
    /// texture of its own, kept while the bitmap holds what it did. One level only (it is scaled down already): it
    /// does for a mipmapped one too.
    fn scaled_down_texture(&mut self, image: &ImageBitmap, mipmapped: bool) -> Option<TextureId> {
        let _ = mipmapped;
        let (w, h) = (image.width(), image.height());
        let k = self.max_tile as f32 / w.max(h) as f32;
        let quality = if k < 0.5 { FilterQuality::Medium } else { FilterQuality::Low };
        let parts = self.tile_textures(image, quality == FilterQuality::Medium)?;
        let version = self.images.tiled.get(&image.id()).map_or(image.version(), |t| t.version);
        if let Some(t) = self.images.textures.get(&image.id())
            && t.version == version
        {
            return Some(t.texture.id());
        }
        let side = |n: i32| ((n as f32 * k).round() as i32).clamp(1, self.max_tile);
        let (dw, dh) = (side(w), side(h));
        let format = if image.config() == ImageBitmapConfig::F16 { Format::Rgba16f } else { Format::Rgba8 };
        let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
        let texture = self.device.create_texture(dw, dh, format, usage)?;
        let s0 = self.scale;
        self.scale = 1.0;
        self.begin_target(texture.id(), Some(ClearColor::TRANSPARENT));
        let all = Rect::new(0.0, 0.0, w as f32, h as f32);
        let to = [0.0, 0.0, dw as f32, dh as f32];
        for Piece { texture: tile, quad, uv, half, .. } in tile_pieces(&parts, all, to) {
            let p = Prim { bounds: quad, shape: to, uv, params: [1.0, 0.0, half[0], half[1]], ..Prim::default() };
            self.add(IMAGE, &p, Inputs { opaque: true, ..Inputs::texture(tile, sampler_for(quality)) });
        }
        self.end_target();
        self.scale = s0;
        let id = texture.id();
        let entry =
            ImageTexture { texture, token: image.downgrade(), mipmapped: true, version, kept: false, colors: None };
        if let Some(before) = self.images.textures.insert(image.id(), entry) {
            self.images.retired.push(before.texture);
        }
        Some(id)
    }

    /// `parts` of a bitmap's textures (each one's core) read back into its pixels in bands of rows (flushing what is
    /// recorded), each band written into its new pixels as it comes: once all of them are back (at once where the
    /// device can wait for the GPU, else as each band's buffer is mapped) they are its CPU copy, kept as `how` says
    /// (not if one didn't come: the device went away), and `then` runs.
    fn read_back_parts(&mut self, bitmap: &ImageBitmap, parts: &[TilePart], how: Kept, then: Box<dyn FnOnce()>) {
        struct Reading {
            writer: Option<kompoz_graphics::PixelWriter>,
            left: usize,
            failed: bool,
            then: Option<Box<dyn FnOnce()>>,
        }
        let f16 = parts.first().is_some_and(|p| p.texture.format() == Format::Rgba16f);
        let texel = if f16 { 8 } else { 4 };
        let mut bands = Vec::new();
        for p in parts {
            let (x, y) = (p.core.x - p.area.x, p.core.y - p.area.y);
            let rows = (BAND_BYTES / (p.core.width as usize * texel).max(1)).max(1) as i32;
            let mut row = 0;
            while row < p.core.height {
                let n = rows.min(p.core.height - row);
                bands.push((p.texture, IRect::new(x, y + row, p.core.width, n), p.core.x, p.core.y + row));
                row += n;
            }
        }
        let finish = move |r: &mut Reading| {
            let (writer, then) = (r.writer.take(), r.then.take());
            if let Some(writer) = writer
                && !r.failed
            {
                match how {
                    Kept::Version(v) => writer.finish_version(v),
                    Kept::Drawn => writer.finish(true),
                }
            }
            if let Some(then) = then {
                then();
            }
        };
        let reading = Rc::new(RefCell::new(Reading {
            writer: Some(bitmap.pixel_writer()),
            left: bands.len(),
            failed: false,
            then: Some(then),
        }));
        if bands.is_empty() {
            finish(&mut reading.borrow_mut());
            return;
        }
        self.flush();
        for (texture, region, x, y) in bands {
            let reading = reading.clone();
            let done = move |pixels: Vec<u8>| {
                let mut r = reading.borrow_mut();
                let n = region.width as usize * region.height as usize * texel;
                match (pixels.get(..n), r.writer.as_mut()) {
                    (Some(band), Some(writer)) if f16 => {
                        writer.put_floats(x, y, region.width, region.height, &halves_to_floats(band))
                    }
                    (Some(band), Some(writer)) => writer.put(x, y, region.width, region.height, band),
                    (None, _) => r.failed = true,
                    _ => {}
                }
                r.left -= 1;
                if r.left == 0 {
                    finish(&mut r);
                }
            };
            self.device.read_pixels_async(texture, region, Box::new(done));
        }
    }

    /// What this renderer drew into `bitmap` and keeps (its tiles, or its texture), and the version that is.
    fn kept_parts(&self, bitmap: &ImageBitmap) -> Option<(u64, Vec<TilePart>)> {
        if let Some(t) = self.images.tiled.get(&bitmap.id()).filter(|t| t.kept) {
            return Some((t.version, t.parts()));
        }
        let t = self.images.textures.get(&bitmap.id())?;
        let all = IRect::new(0, 0, bitmap.width(), bitmap.height());
        // (Not a big one's texture scaled down.)
        (t.texture.width() == all.width && t.texture.height() == all.height)
            .then(|| (t.version, vec![TilePart { texture: t.texture.id(), area: all, core: all }]))
    }

    /// `picture` (px, from 0, 0) drawn into a new `width` x `height` bitmap (in tiles where it is bigger than one),
    /// read back into it and handed to `done` (at once where the device can wait for the GPU, else once it is
    /// back): none if it couldn't be made, or read. Its textures go once read. Flushes what is recorded.
    pub fn render_picture(
        &mut self,
        width: i32,
        height: i32,
        picture: &Picture,
        done: Box<dyn FnOnce(Option<ImageBitmap>)>,
    ) {
        let space = &ColorSpaces::Srgb;
        let Some(bitmap) = ImageBitmap::try_new(width, height, ImageBitmapConfig::Argb8888, true, space) else {
            return done(None);
        };
        self.draw_into_bitmap(&bitmap, picture);
        let Some((version, parts)) = self.kept_parts(&bitmap) else { return done(None) };
        let id = bitmap.id();
        let mut textures: Vec<Texture> = self.images.textures.remove(&id).map(|t| t.texture).into_iter().collect();
        if let Some(t) = self.images.tiled.remove(&id) {
            textures.extend(t.tiles.into_iter().map(|t| t.texture));
        }
        let read = bitmap.clone();
        let then = move || done(read.pixels_current().then_some(read));
        self.read_back_parts(&bitmap, &parts, Kept::Version(version), Box::new(then));
        // (gone after the frame: the copies read them)
        self.images.retired.extend(textures);
    }

    /// A bitmap's textures, drawn into here, kept as its pixels (`version` of them): its tiles, or its one texture.
    fn keep_textures(&mut self, bitmap: &ImageBitmap, mut tiles: Vec<ImageTile>, version: u64, tiled: bool) {
        let id = bitmap.id();
        // (What it had before goes: its tiles, its texture — a big one's scaled down —, or the one it had.)
        let gone_texture = self.images.textures.remove(&id).map(|t| t.texture);
        let gone_tiles = self.images.tiled.remove(&id).map(|t| t.tiles).unwrap_or_default();
        self.images.retired.extend(gone_texture);
        self.images.retired.extend(gone_tiles.into_iter().map(|t| t.texture));
        let token = bitmap.downgrade();
        if tiled {
            let limit = self.max_tile;
            self.images
                .tiled
                .insert(id, TiledTexture { tiles, token, mipmapped: false, version, kept: true, limit, colors: None });
        } else if let Some(tile) = tiles.pop() {
            let entry =
                ImageTexture { texture: tile.texture, token, mipmapped: false, version, kept: true, colors: None };
            self.images.textures.insert(id, entry);
        }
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
                let entry = ImageTexture {
                    texture,
                    token: image.downgrade(),
                    mipmapped: false,
                    version,
                    kept: true,
                    colors: None,
                };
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
    /// held), at `area` (where the target is in the bitmap's pixels: a tile's).
    fn copy_in(&mut self, texture: TextureId, area: IRect) {
        let (x0, y0) = (area.x as f32, area.y as f32);
        let (x1, y1) = (x0 + texture.width() as f32, y0 + texture.height() as f32);
        let p = Prim {
            bounds: [x0, y0, x1, y1],
            shape: [x0, y0, x1, y1], // (an image's texels go across its shape)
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
    let s = r.scale;
    let (x, y) = (dst.left * s - r.ox, dst.top * s - r.oy);
    let bounds = [x, y, x + dst.width() * s, y + dst.height() * s];
    let cubic = if quality == FilterQuality::High { 1.0 } else { 0.0 };
    let pieces = image_pieces(r, image, src, bounds, quality == FilterQuality::Medium);
    if alpha <= 0.0 {
        return;
    }
    let in_texels = r.in_exact_target();
    let mut drawn = Prim::default();
    let gainmap = r.with_gainmap(image, &mut drawn);
    if gainmap.is_none() {
        r.in_image_colors(image, &mut drawn);
    }
    for piece in pieces {
        let mut p = Prim { bounds: piece.quad, shape: bounds, uv: piece.uv, ..drawn };
        if in_texels {
            texels_of(&mut p, &piece, src, quality);
            p.params[0] = alpha;
            r.add(IMAGE, &p, Inputs::texture(piece.texture, Sampler { filter: Filter::Nearest, ..Sampler::default() }));
        } else {
            p.params = [alpha, cubic, piece.half[0], piece.half[1]];
            let mut inputs = Inputs::texture(piece.texture, sampler_for(quality));
            if gainmap.is_some() {
                // The map stretched over all of the image: where this texture's coordinates are in it.
                let (iw, ih) = (image.width() as f32, image.height() as f32);
                let size = [0.5 / piece.half[0], 0.5 / piece.half[1]];
                p.gradient = [size[0] / iw, size[1] / ih, piece.corner[0] / iw, piece.corner[1] / ih];
                (inputs.texture1, inputs.sampler1) = (gainmap, sampler_for(FilterQuality::Medium));
            }
            r.add(IMAGE, &p, inputs);
        }
    }
}

/// A part of an image drawn from one texture: the texture, its quad, the draw's texture coordinates in that texture
/// (and half a texel of it), and where the texture starts in the image (a tile's corner; 0 for one texture of all of
/// it).
pub(super) struct Piece {
    texture: TextureId,
    quad: [f32; 4],
    uv: [f32; 4],
    half: [f32; 2],
    corner: [f32; 2],
}

/// The parts `src` of `image` is drawn into `dst` (the target's px) from: one, from its texture; or, bigger than a
/// tile, each from its tile (see [`tile_pieces`]). None if there is no texture for it.
fn image_pieces(r: &mut Renderer, image: &ImageBitmap, src: Rect, dst: [f32; 4], mipmapped: bool) -> Vec<Piece> {
    if r.is_tiled(image.width(), image.height()) {
        let Some(parts) = r.tile_textures(image, mipmapped) else { return Vec::new() };
        return tile_pieces(&parts, src, dst);
    }
    let Some(texture) = r.image_texture(image, mipmapped) else { return Vec::new() };
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    let uv = [src.left / iw, src.top / ih, src.right / iw, src.bottom / ih];
    vec![Piece { texture, quad: dst, uv, half: [0.5 / iw, 0.5 / ih], corner: [0.0, 0.0] }]
}

/// A piece's instance made to fetch its texels where it is placed in the source's own texels (FLAG_IN_TEXELS: a
/// bitmap's drawing, the same from a tile as from one texture of all of it): uv `src` in the image's texels, the
/// quality and where the texture starts in params.yzw (params.x left for the caller).
fn texels_of(p: &mut Prim, piece: &Piece, src: Rect, quality: FilterQuality) {
    let q = match quality {
        FilterQuality::Low => 0.0,
        FilterQuality::High => 1.0,
        FilterQuality::None => 2.0,
        FilterQuality::Medium => 3.0,
    };
    p.uv = [src.left, src.top, src.right, src.bottom];
    p.params = [p.params[0], q, piece.corner[0], piece.corner[1]];
    p.extra[3] = ((p.extra[3] + 0.5) as i32 | crate::shaders::FLAG_IN_TEXELS) as f32;
}

/// What of `src` (a bitmap's pixels, kept in tiles: `parts`) each tile draws of `dst` (the whole draw's quad, in the
/// target's px): the tile's texture, its quad (the part of `dst` its core's pixels go to: neighbors meet where their
/// cores do, the same numbers on both sides, so that each pixel is drawn once), and the whole draw's texture
/// coordinates in its texture's (with its half texel): each pixel samples the tile as one texture of all of it would
/// be sampled there, the quad's shape still `dst` (where a turned one's edges are anti-aliased).
fn tile_pieces(parts: &[TilePart], src: Rect, dst: [f32; 4]) -> Vec<Piece> {
    let (sw, sh) = (src.width(), src.height());
    if sw <= 0.0 || sh <= 0.0 {
        return Vec::new();
    }
    // (The draw's own edges exactly where it has them.)
    let at_x = |v: f32| {
        if v <= src.left {
            dst[0]
        } else if v >= src.right {
            dst[2]
        } else {
            dst[0] + (v - src.left) / sw * (dst[2] - dst[0])
        }
    };
    let at_y = |v: f32| {
        if v <= src.top {
            dst[1]
        } else if v >= src.bottom {
            dst[3]
        } else {
            dst[1] + (v - src.top) / sh * (dst[3] - dst[1])
        }
    };
    let mut pieces = Vec::new();
    for p in parts {
        let (cx0, cy0) = (p.core.x as f32, p.core.y as f32);
        let (cx1, cy1) = ((p.core.x + p.core.width) as f32, (p.core.y + p.core.height) as f32);
        let (l, t, rr, b) = (src.left.max(cx0), src.top.max(cy0), src.right.min(cx1), src.bottom.min(cy1));
        if l >= rr || t >= b {
            continue;
        }
        let (ax, ay, aw, ah) = (p.area.x as f32, p.area.y as f32, p.area.width as f32, p.area.height as f32);
        let uv = [(src.left - ax) / aw, (src.top - ay) / ah, (src.right - ax) / aw, (src.bottom - ay) / ah];
        let half = [0.5 / aw, 0.5 / ah];
        pieces.push(Piece {
            texture: p.texture,
            quad: [at_x(l), at_y(t), at_x(rr), at_y(b)],
            uv,
            half,
            corner: [ax, ay],
        });
    }
    pieces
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
    let cubic = if quality == FilterQuality::High { 1.0 } else { 0.0 };
    let s = r.scale;
    let (x, y) = (dst.left * s - r.ox, dst.top * s - r.oy);
    let bounds = [x, y, x + dst.width() * s, y + dst.height() * s];
    // (Each part from its texture — a tile's, bigger than one —, in the same paint.)
    let pieces = image_pieces(r, image, src, bounds, quality == FilterQuality::Medium);
    if alpha <= 0.0 || pieces.is_empty() {
        return;
    }
    let painted = r.painted(brush, brush_area, alpha, 1.0);
    let in_texels = r.in_exact_target();
    for piece in pieces {
        let mut p = Prim { bounds: piece.quad, shape: bounds, uv: piece.uv, ..painted };
        if in_texels {
            p.params[0] = 0.0;
            texels_of(&mut p, &piece, src, quality);
            r.add(GLYPH, &p, Inputs::texture(piece.texture, Sampler { filter: Filter::Nearest, ..Sampler::default() }));
        } else {
            p.params = [0.0, cubic, piece.half[0], piece.half[1]];
            r.add(GLYPH, &p, Inputs::texture(piece.texture, sampler_for(quality)));
        }
    }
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
        let id = bitmap.id();
        let tiled = self.is_tiled(w, h);
        // What it holds: its texture or tiles; or, made as it was and nothing drawn into it since (by any renderer:
        // its version its CPU copy's, or one past it for this draw handed over), what a target is cleared to (no
        // upload of a big one's blank pixels).
        let (cpu_version, now) = (bitmap.cpu_copy().0, bitmap.version());
        let untouched = match version {
            Some(v) => v == cpu_version + 1,
            None => now == cpu_version,
        };
        let blank = untouched
            && bitmap.is_blank()
            && !self.images.textures.contains_key(&id)
            && !self.images.tiled.contains_key(&id);
        let clear =
            if blank && !bitmap.has_alpha() { ClearColor::new(0.0, 0.0, 0.0, 1.0) } else { ClearColor::TRANSPARENT };
        // (A picture in colors of its own: in sRGB, as what is drawn over it. Drawn into already: it itself.)
        let held = bitmap.plain();
        let before: Vec<TextureId> = if blank {
            Vec::new()
        } else if tiled {
            let Some(parts) = self.tile_textures(&held, false) else { return };
            parts.iter().map(|p| p.texture).collect()
        } else {
            let Some(texture) = self.image_texture(&held, false) else { return };
            vec![texture]
        };
        let grid =
            if tiled { tile_grid(w, h, self.max_tile) } else { vec![(IRect::new(0, 0, w, h), IRect::new(0, 0, w, h))] };
        let format = if f16 { Format::Rgba16f } else { Format::Rgba8 };
        let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
        let s0 = self.scale;
        self.scale = 1.0; // (a unit a pixel)
        let mut tiles = Vec::with_capacity(grid.len());
        for (i, &(area, core)) in grid.iter().enumerate() {
            let Some(fresh) = self.device.create_texture(area.width, area.height, format, usage) else {
                self.scale = s0;
                return;
            };
            self.begin_target(fresh.id(), Some(clear));
            // A tile: the drawing worked out in the bitmap's pixels as for one texture of all of it — the same
            // numbers —, the tile's texture holding those from its corner on (primitives.slang's origin), each pixel's
            // place worked out from the pixel itself: the same pixels in any tile as in one texture, bit for bit.
            if let Some(pass) = self.passes.last_mut() {
                pass.origin = [area.x, area.y];
                pass.exact = true;
            }
            if let Some(&held) = before.get(i) {
                self.copy_in(held, area);
            }
            draws.replay(self);
            if alpha8 {
                // Its alpha alone (black, as an Alpha8 one reads back and is sampled).
                super::push_blend_mode(self, BlendMode::SrcIn);
                let all = Rect::new(0.0, 0.0, w as f32, h as f32);
                super::prims::fill_round_rect(self, all, CornerRadii::Zero, Color::Black);
                super::pop_blend_mode(self);
            }
            self.end_target();
            tiles.push(ImageTile { area, core, texture: fresh });
        }
        self.scale = s0;
        if kept {
            let version = version.unwrap_or_else(|| bitmap.drawn_on_renderer());
            self.keep_textures(bitmap, tiles, version, tiled);
            return;
        }
        // Read back (at once where the device can wait for the GPU; on WebGPU once its buffers are mapped, the bitmap
        // holding what it held until then, and what is drawn into it meanwhile waiting for it, in order, so that it
        // is drawn over what this drew).
        self.images.reading.borrow_mut().insert(id, Vec::new());
        let (target, reading, waiting) = (bitmap.clone(), self.images.reading.clone(), self.images.waiting.clone());
        let then = move || {
            let after = reading.borrow_mut().remove(&id).unwrap_or_default();
            waiting.borrow_mut().extend(after.into_iter().map(|(draws, version)| (target.downgrade(), draws, version)));
        };
        let parts: Vec<TilePart> =
            tiles.iter().map(|t| TilePart { texture: t.texture.id(), area: t.area, core: t.core }).collect();
        self.read_back_parts(bitmap, &parts, version.map_or(Kept::Drawn, Kept::Version), Box::new(then));
        self.images.retired.extend(tiles.into_iter().map(|t| t.texture));
    }

    /// The pixels of a bitmap only this renderer has (its texture, or its tiles), read back into it (flushing what is
    /// recorded); what waits to be drawn into bitmaps drawn first. At once where the device can wait for the GPU; on
    /// WebGPU once its buffers are mapped (the bitmap's pixels read meanwhile are those it held before). Its CPU copy
    /// then holds the version this renderer drew (the bitmap's own, unless a draw of it is still on its way to a
    /// render thread, or it was drawn into again meanwhile: a later read has that).
    pub fn read_back_bitmap(&mut self, bitmap: &ImageBitmap) {
        self.draw_waiting_bitmaps();
        let Some((version, parts)) = self.kept_parts(bitmap) else { return };
        if version <= bitmap.cpu_copy().0 {
            return; // (its CPU copy holds as much)
        }
        self.read_back_parts(bitmap, &parts, Kept::Version(version), Box::new(|| {}));
    }

    /// Every bitmap's pixels that only this renderer has, read back into them (before it goes).
    pub fn release_bitmaps(&mut self) {
        self.draw_waiting_bitmaps();
        let one = self.images.textures.values().filter(|t| t.kept).map(|t| &t.token);
        let tiled = self.images.tiled.values().filter(|t| t.kept).map(|t| &t.token);
        let kept: Vec<ImageBitmap> =
            one.chain(tiled).filter_map(|t| t.upgrade()).filter(|b| !b.pixels_current()).collect();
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
