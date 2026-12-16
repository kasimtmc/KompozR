//! PNG decoded to 8-bit straight RGBA in sRGB, as libpng's simplified API (png_image, PNG_FORMAT_RGBA,
//! PNG_IMAGE_FLAG_16BIT_sRGB) decodes it for the C++ Kompoz: the file's gamma (its gAMA chunk; an sRGB chunk, or
//! none, sRGB's) corrected to sRGB's where they differ, as libpng's tables do it; 16 bits rounded to 8. What the C++
//! one didn't read, by the PNG specification's order: a cICP chunk first, else an iCCP one's profile, else an sRGB
//! chunk, else gAMA and cHRM.

use super::codec::{RgbaImage, guarded, size_ok};
use super::colors::{Conversion, FileColors, ImageColors};
use super::icc;
use super::sample::Shrink;
use std::io::Cursor;

/// libpng's PNG_GAMMA_sRGB: the screen's gamma, 2.2 (times 100000).
const SCREEN_GAMMA: f64 = 220_000.0;
/// libpng's PNG_GAMMA_sRGB_INVERSE: sRGB's file gamma, 1/2.2 (times 100000).
const SRGB_FILE_GAMMA: u32 = 45_455;

/// A PNG file's pixels (any color type and bit depth, interlaced or not; an animated one's default image) as
/// straight RGBA, 8 bits a channel; none if they can't be read (or the image is beyond 32768 pixels each way or
/// 2^26 in all). In sRGB, what is outside it clipped.
pub fn decode_png(bytes: &[u8]) -> Option<RgbaImage> {
    let (mut image, colors) = decode(bytes)?;
    let (conversion, colors) = colors.map_or((Conversion::None, None), |c| c.conversion(256));
    conversion.convert(&mut image.rgba);
    if let Some(colors) = colors {
        colors.convert(&mut image.rgba);
    }
    Some(image)
}

/// The same with its 8 bits as the file has them, and what it says they are (none: sRGB).
pub(super) fn decode(bytes: &[u8]) -> Option<(RgbaImage, Option<FileColors>)> {
    decode_sampled(bytes, |_, _| 1)
}

/// The same 1/`sample` the size (asked of its width and height once they are known), as
/// [`scale_down`](super::scale_down) makes it from the whole image, to the bit; but the rows are scaled down as they
/// are decoded, the whole image never in memory (only a row of the file's, and the output; an interlaced one's
/// passes summed into the output's pixels as they come).
pub(super) fn decode_sampled(
    bytes: &[u8],
    sample: impl FnOnce(i32, i32) -> i32,
) -> Option<(RgbaImage, Option<FileColors>)> {
    guarded(|| {
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND);
        // (The size is checked below; beyond the default 64 MB is fine within it.)
        decoder.set_limits(png::Limits { bytes: usize::MAX });
        decoder.set_ignore_text_chunk(true);
        // (Its profile is read on its own, within a limit.)
        decoder.set_ignore_iccp_chunk(true);
        let header = decoder.read_header_info().ok()?;
        if !size_ok(header.width as u64, header.height as u64) {
            return None;
        }
        let mut reader = decoder.read_info().ok()?;
        let (w, h, interlaced) = {
            let info = reader.info();
            (info.width as usize, info.height as usize, info.interlaced)
        };
        let (color_type, depth) = reader.output_color_type();
        let channels = color_type.samples();
        let sixteen = depth == png::BitDepth::Sixteen;
        let (color, alpha): (u8, _) = match color_type {
            png::ColorType::Grayscale => (1, None),
            png::ColorType::GrayscaleAlpha => (1, Some(1)),
            png::ColorType::Rgb => (3, None),
            png::ColorType::Rgba => (3, Some(3)),
            // (Expanded: none comes indexed.)
            png::ColorType::Indexed => return None,
        };
        let info = reader.info();
        // (16 bits are converted here, before they are cut to 8; 8 bits later, scaled down first.)
        let (gamma, wide, left) = match file_colors(info, bytes, color) {
            Some(colors) if sixteen => {
                let (conversion, kept) = colors.conversion(1 << 16);
                (Gamma::none(), conversion, kept.map(FileColors::of_colors))
            }
            Some(colors) => (Gamma::none(), Conversion::None, Some(colors)),
            None => (Gamma::of(info), Conversion::None, chromaticities(info, color).map(FileColors::of_colors)),
        };
        let pixel = Pixel { channels, sixteen, color, alpha, gamma, wide };
        let sample = sample(w as i32, h as i32).max(1) as usize;
        let mut out = if interlaced { Shrink::scattered(w, h, sample)? } else { Shrink::new(w, h, sample)? };
        let mut rgba = vec![0u8; w * 4];
        if !interlaced {
            for _ in 0..h {
                let row = reader.next_row().ok().flatten()?;
                pixel.row(row.data(), &mut rgba[..])?;
                out.row(&rgba);
            }
        } else {
            // Adam7's passes in order (those of no pixels left out, as the decoder does): where each one's pixels go.
            const PASSES: [(usize, usize, usize, usize); 7] =
                [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];
            for (x0, y0, dx, dy) in PASSES {
                let (columns, lines) = (w.saturating_sub(x0).div_ceil(dx), h.saturating_sub(y0).div_ceil(dy));
                if columns == 0 || lines == 0 {
                    continue;
                }
                for line in 0..lines {
                    let row = reader.next_row().ok().flatten()?;
                    pixel.row(row.data(), &mut rgba[..columns * 4])?;
                    let y = y0 + line * dy;
                    for (i, p) in rgba[..columns * 4].as_chunks::<4>().0.iter().enumerate() {
                        out.pixel(x0 + i * dx, y, p);
                    }
                }
            }
        }
        Some((out.finish()?, left))
    })
}

/// How a row of the file's pixels (expanded: 8 or 16 bits, 1 to 4 channels) is made 8-bit RGBA, as libpng's
/// simplified API makes it.
struct Pixel {
    channels: usize,
    sixteen: bool,
    color: u8,
    alpha: Option<usize>,
    gamma: Gamma,
    wide: Conversion,
}

impl Pixel {
    /// `row`'s first `out.len() / 4` pixels into `out`; none if it is short of them.
    fn row(&self, row: &[u8], out: &mut [u8]) -> Option<()> {
        let bytes_per_sample = if self.sixteen { 2 } else { 1 };
        let size = self.channels * bytes_per_sample;
        let n = out.len() / 4;
        let row = row.get(..n * size)?;
        let (color, alpha) = (self.color, self.alpha);
        for (px, o) in row.chunks_exact(size).zip(out.as_chunks_mut::<4>().0) {
            let sample = |i: usize| -> (u8, Option<u16>) {
                if self.sixteen {
                    let (hi, lo) = (px[i * 2], px[i * 2 + 1]);
                    (scale_16(hi, lo), Some(u16::from_be_bytes([hi, lo])))
                } else {
                    (px[i], None)
                }
            };
            if !matches!(self.wide, Conversion::None) {
                let value = |c: usize| {
                    let i = if color == 1 { 0 } else { c * 2 };
                    u16::from_be_bytes([px[i], px[i + 1]]) as usize
                };
                o[..3].copy_from_slice(&self.wide.pixel([value(0), value(1), value(2)])?);
                o[3] = alpha.map_or(255, |a| sample(a).0);
                continue;
            }
            for (c, out) in o[..3].iter_mut().enumerate() {
                let (byte, wide) = sample(if color == 1 { 0 } else { c });
                *out = match wide {
                    Some(v) => self.gamma.correct_16(v, byte),
                    None => self.gamma.correct_8(byte),
                };
            }
            o[3] = match alpha {
                Some(a) => sample(a).0,
                None => 255,
            };
        }
        Some(())
    }
}

/// What a cICP chunk, or else an iCCP one, says the samples are (of `color` channels: 1 gray, 3 color).
fn file_colors(info: &png::Info, bytes: &[u8], color: u8) -> Option<FileColors> {
    let cicp = info.coding_independent_code_points.and_then(|c| {
        // (in 0.0001 cd/m²; 0: not known)
        let peak = info.content_light_level.map_or(0, |l| l.max_content_light_level) as f32 / 10000.0;
        let peak = if peak > 0.0 { peak.clamp(203.0, 10000.0) } else { icc::HDR_PEAK };
        // (PNG has RGB only: a matrix of 0)
        let colors = FileColors::of_h273(c.color_primaries, c.transfer_function, c.is_video_full_range_image, peak);
        colors.filter(|_| c.matrix_coefficients == 0)
    });
    match cicp {
        Some(colors) if color == 1 => Some(colors.of_gray()),
        Some(colors) => Some(colors),
        None => icc::png_colors(bytes, color),
    }
}

/// A cHRM chunk's primaries, where no sRGB chunk says otherwise (a gray picture has none).
fn chromaticities(info: &png::Info, color: u8) -> Option<ImageColors> {
    let c = info.chrm_chunk.filter(|_| info.srgb.is_none() && color == 3)?;
    ImageColors::of([c.red, c.green, c.blue, c.white].map(|(x, y)| (x.into_value(), y.into_value())))
}

/// libpng's png_do_scale_16_to_8: a 16-bit sample rounded to 8 bits (as v * 255 / 65535).
fn scale_16(hi: u8, lo: u8) -> u8 {
    let tmp = hi as i32;
    (tmp + (((lo as i32 - tmp + 128) * 65535) >> 24)) as u8
}

/// The gamma correction libpng makes from the file's gamma to sRGB's: none, or its tables.
struct Gamma {
    /// 8 bits to 8 (png_build_8bit_table).
    table_8: Option<[u8; 256]>,
    /// 16 bits, cut to 16 - `shift`, to 8 (png_build_16to8_table).
    table_16: Option<(u32, Vec<u8>)>,
}

impl Gamma {
    fn none() -> Gamma {
        Gamma { table_8: None, table_16: None }
    }

    fn of(info: &png::Info) -> Gamma {
        // The file's gamma (libpng 1.6.59's png_resolve_file_gamma, PNGv3's precedence): sRGB's where an sRGB chunk
        // says so, else its gAMA chunk's, else sRGB's (as PNG_IMAGE_FLAG_16BIT_sRGB has it for 16 bits too).
        let file_gamma = match info.gama_chunk.map(|g| g.into_scaled()) {
            _ if info.srgb.is_some() => SRGB_FILE_GAMMA,
            Some(g) if (1..=i32::MAX as u32).contains(&g) => g,
            _ => SRGB_FILE_GAMMA,
        } as f64;
        // png_gamma_threshold: corrected unless file times screen gamma is within 5% of 1 (or past what libpng's
        // fixed point holds).
        let product = (SCREEN_GAMMA * file_gamma / 1e5 + 0.5).floor();
        if product <= i32::MAX as f64 && !significant(product) {
            return Gamma::none();
        }
        // png_reciprocal2: the exponent from the file's encoding to the screen's (0 where it overflows).
        let correction = fixed(1e15 / SCREEN_GAMMA / file_gamma);
        let mut table_8 = [0u8; 256];
        for (i, t) in table_8.iter_mut().enumerate() {
            *t = if i > 0 && i < 255 && significant(correction) {
                (255.0 * (i as f64 / 255.0).powf(correction * 1e-5) + 0.5).floor() as u8
            } else {
                i as u8
            };
        }
        // png_build_16to8_table: for each 8-bit output, the largest input (cut to 16 - shift bits, the shift from
        // the significant bits, at least 5: 11 bits kept) that comes out nearest it.
        let significant = match &info.sbit {
            Some(bits) if !bits.is_empty() => {
                let rgb = matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba);
                let colors = if rgb { &bits[..bits.len().min(3)] } else { &bits[..1] };
                colors.iter().copied().max().unwrap_or(0) as u32
            }
            _ => 0,
        };
        let mut shift = if significant > 0 && significant < 16 { 16 - significant } else { 0 };
        shift = shift.clamp(16 - 11, 8);
        let max = (1u32 << (16 - shift)) - 1;
        let mut table_16 = vec![255u8; 1 << (16 - shift)];
        let mut last = 0u32;
        // (png_reciprocal of the correction: the exponent back from the screen's encoding to the file's.)
        let back = if correction != 0.0 { fixed(1e10 / correction) } else { 0.0 };
        for i in 0..255u32 {
            let out = i * 257;
            let bound = gamma_16bit_correct(out + 128, back);
            let bound = (bound * max + 32768) / 65535 + 1;
            while last < bound && (last as usize) < table_16.len() {
                table_16[last as usize] = i as u8;
                last += 1;
            }
        }
        Gamma { table_8: Some(table_8), table_16: Some((shift, table_16)) }
    }

    fn correct_8(&self, v: u8) -> u8 {
        self.table_8.map_or(v, |t| t[v as usize])
    }

    /// A 16-bit sample corrected to 8 bits; `scaled` it uncorrected.
    fn correct_16(&self, v: u16, scaled: u8) -> u8 {
        match &self.table_16 {
            Some((shift, table)) => table[(v >> shift) as usize],
            None => scaled,
        }
    }
}

/// libpng's fixed point (times 100000) of a value: rounded, 0 past an i32.
fn fixed(v: f64) -> f64 {
    let r = (v + 0.5).floor();
    if (i32::MIN as f64..=i32::MAX as f64).contains(&r) { r } else { 0.0 }
}

/// libpng's png_gamma_significant: further than 5% (PNG_GAMMA_THRESHOLD_FIXED) from 1.
fn significant(gamma: f64) -> bool {
    !(95_000.0..=105_000.0).contains(&gamma)
}

/// libpng's png_gamma_16bit_correct: a 16-bit value through the exponent `gamma` (times 100000).
fn gamma_16bit_correct(value: u32, gamma: f64) -> u32 {
    if value > 0 && value < 65535 {
        (65535.0 * (value as f64 / 65535.0).powf(gamma * 1e-5) + 0.5).floor() as u32
    } else {
        value
    }
}
