//! JPEG written (Android's `Bitmap.compress(JPEG, quality, out)`, which is Skia's encoder over libjpeg-turbo): baseline,
//! YCbCr with Cb and Cr at half the width and height (4:2:0, Android's) or whole (4:4:4), the standard quantization
//! tables (ITU T.81 Annex K) scaled by the quality as libjpeg's `jpeg_set_quality` scales them, the standard Huffman
//! tables, libjpeg's accurate integer DCT (`JDCT_ISLOW`), color conversion and downsampling; a JFIF header, and an
//! EXIF block, an ICC profile and a gain map (Ultra HDR) if they are given. Pure Rust, no crate (none in KompozR's dependencies writes JPEG).
//!
//! Its memory: the output and a strip of 16 rows (an MCU's) at a time, whatever the picture's size.

use super::gainmap::{Gainmap, WrittenGainmap, is_gray, mpf_segment};
use super::icc::profile_segments;

/// How a JPEG's chroma (Cb and Cr) is sampled.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ChromaSubsampling {
    /// At half the width and height (4:2:0): Android's `Bitmap.compress` at every quality, libjpeg's default.
    #[default]
    Yuv420,
    /// At full resolution (4:4:4): sharper colored edges (red text, say), a bigger file.
    Yuv444,
}

/// How a JPEG is written ([`encode_jpeg_with`]): its quality (1-100, as Android's `Bitmap.compress`; past those
/// kept to them), its chroma's sampling, and an EXIF block to put in (`exif`: the TIFF structure, as
/// [`read_exif`](super::read_exif) reads it from another file — the camera's metadata copied into an edited photo;
/// [`exif_with_orientation`](super::exif_with_orientation) sets its orientation, to normal once the pixels are
/// upright), the ICC profile its pixels are in (none: sRGB), and the gain map that makes it an Ultra HDR photo.
#[derive(Clone, PartialEq, Debug)]
pub struct JpegOptions {
    pub quality: i32,
    pub subsampling: ChromaSubsampling,
    pub exif: Option<Vec<u8>>,
    pub icc_profile: Option<Vec<u8>>,
    pub gainmap: Option<Gainmap>,
}

impl JpegOptions {
    /// At `quality`, 4:2:0, no EXIF, profile or gain map (Android's `Bitmap.compress(JPEG, quality, out)`).
    pub const fn new(quality: i32) -> JpegOptions {
        let subsampling = ChromaSubsampling::Yuv420;
        JpegOptions { quality, subsampling, exif: None, icc_profile: None, gainmap: None }
    }

    /// The same with its chroma sampled so.
    pub fn with_subsampling(self, subsampling: ChromaSubsampling) -> JpegOptions {
        JpegOptions { subsampling, ..self }
    }

    /// The same with `exif` (the TIFF structure) put in.
    pub fn with_exif(self, exif: Option<Vec<u8>>) -> JpegOptions {
        JpegOptions { exif, ..self }
    }

    /// The same with `icc_profile` put in (as [`read_icc_profile`](super::read_icc_profile) reads it from another
    /// file): the colors [`encode_jpeg_with`]'s pixels are in, written as they are, and the ones
    /// [`ImageBitmap::encode_jpeg`](super::ImageBitmap::encode_jpeg) makes a bitmap's.
    pub fn with_icc_profile(self, icc_profile: Option<Vec<u8>>) -> JpegOptions {
        JpegOptions { icc_profile, ..self }
    }

    /// The same with `gainmap` put in after the picture: an Ultra HDR JPEG (Android's format 1.1: ISO 21496-1's
    /// metadata and Adobe's, found by the XMP container and by the multi-picture directory), which what knows nothing
    /// of it reads as the SDR picture alone. Its contents, of any size up to the picture's (or 4096 each way),
    /// stretched over the picture as it is written, are written at the same quality, as Android's; gray where they are.
    pub fn with_gainmap(self, gainmap: Option<Gainmap>) -> JpegOptions {
        JpegOptions { gainmap, ..self }
    }
}

/// [`JpegOptions::new`] as Kotlin writes it: `JpegOptions(quality)`.
#[allow(non_snake_case)]
pub const fn JpegOptions(quality: i32) -> JpegOptions {
    JpegOptions::new(quality)
}

/// The most an APP1 segment holds past its `Exif\0\0` header.
const MAX_EXIF: usize = 65535 - 2 - 6;

/// Straight RGBA pixels (`width` x `height`, the top row first) as a JPEG file's bytes at `quality` (1-100), as
/// Android's `Bitmap.compress(JPEG, quality, out)` writes them: 4:2:0, no EXIF; a pixel's alpha taken as Android's
/// premultiplied bitmaps have it (over black: JPEG has no alpha). None for a size of 0 or past 65535 either way,
/// or too few pixels.
pub fn encode_jpeg(width: i32, height: i32, rgba: &[u8], quality: i32) -> Option<Vec<u8>> {
    encode_jpeg_with(width, height, rgba, &JpegOptions::new(quality))
}

/// The same written as `options` say (none also for an EXIF block past the 64 KB a JPEG segment holds, an ICC profile
/// of nothing or past 255 of them, a gain map whose numbers or size no reader would take).
pub fn encode_jpeg_with(width: i32, height: i32, rgba: &[u8], options: &JpegOptions) -> Option<Vec<u8>> {
    if width <= 0 || height <= 0 || width > 65535 || height > 65535 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    if rgba.len() < w * h * 4 || options.exif.as_ref().is_some_and(|e| e.len() > MAX_EXIF) {
        return None;
    }
    let map = match &options.gainmap {
        Some(map) => Some(WrittenGainmap::of(map, (width, height), options.quality)?),
        None => None,
    };
    let mut segments = Vec::new();
    segments.extend(map.as_ref().map(|m| (0xE1, m.xmp.clone())));
    if let Some(profile) = &options.icc_profile {
        segments.extend(profile_segments(profile)?.into_iter().map(|s| (0xE2, s)));
    }
    if let Some(m) = &map {
        segments.extend([(0xE2, m.iso.clone()), (0xE2, mpf_segment(0, (0, 0)))]);
    }
    let mut e = Encoder::new(options, false);
    // (About 1-3 bits a pixel at ordinary qualities.)
    e.out.reserve(w * h / 3 + 1024 + map.as_ref().map_or(0, |m| m.jpeg.len()));
    let directory_end = e.picture(w, h, rgba, options.exif.as_deref(), &segments);
    if let Some(m) = map {
        // The directory's numbers, now that the picture's length is known; its places count from 4 bytes into it.
        let first = e.out.len();
        let directory = directory_end - mpf_segment(0, (0, 0)).len();
        let second = (u32::try_from(first - directory - 4).ok()?, u32::try_from(m.jpeg.len()).ok()?);
        let numbers = mpf_segment(u32::try_from(first).ok()?, second);
        e.out[directory..directory_end].copy_from_slice(&numbers);
        e.out.extend_from_slice(&m.jpeg);
    }
    Some(e.out)
}

/// A gain map's contents as a JPEG with these segments: one component where they are gray, else 4:4:4 (gains, not
/// colors the eye sees less of). None for a size [`encode_jpeg_with`] refuses.
pub(super) fn encode_gains(
    width: i32,
    height: i32,
    rgba: &[u8],
    quality: i32,
    segments: Vec<(u8, Vec<u8>)>,
) -> Option<Vec<u8>> {
    let (w, h) = (u16::try_from(width).ok()? as usize, u16::try_from(height).ok()? as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    let options = JpegOptions::new(quality).with_subsampling(ChromaSubsampling::Yuv444);
    let mut e = Encoder::new(&options, is_gray(rgba));
    e.picture(w, h, rgba, None, &segments);
    Some(e.out)
}

/// The same written to `path`.
pub fn save_jpeg(
    path: impl AsRef<std::path::Path>,
    width: i32,
    height: i32,
    rgba: &[u8],
    options: &JpegOptions,
) -> std::io::Result<()> {
    let bytes = encode_jpeg_with(width, height, rgba, options)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no pixels to write, or too many"))?;
    std::fs::write(path, bytes)
}

// ---- Tables --------------------------------------------------------------------------------------------------------

/// The k-th coefficient in zigzag order: its index in the block, row by row.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];

/// Annex K's luminance quantization table (K.1), row by row.
const LUMINANCE_QUANT: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51,
    87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101,
    72, 92, 95, 98, 112, 100, 103, 99,
];

/// Annex K's chrominance quantization table (K.2), row by row.
const CHROMINANCE_QUANT: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99,
];

/// Annex K's Huffman tables (K.3-K.6): how many codes of each length (1-16 bits), and their symbols.
pub(super) const DC_LUMINANCE_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
pub(super) const DC_CHROMINANCE_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
pub(super) const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
pub(super) const AC_LUMINANCE_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
pub(super) const AC_LUMINANCE_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14,
    0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09,
    0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a,
    0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65,
    0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88,
    0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9,
    0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
    0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea,
    0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];
pub(super) const AC_CHROMINANCE_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
pub(super) const AC_CHROMINANCE_VALUES: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32,
    0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16,
    0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39,
    0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64,
    0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86,
    0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8,
    0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9,
    0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// A base table scaled for `quality` as libjpeg's `jpeg_quality_scaling` and `jpeg_add_quant_table` do (with
/// `force_baseline`: each entry 1 to 255), row by row.
fn scaled_table(base: &[u16; 64], quality: i32) -> [u16; 64] {
    let quality = quality.clamp(1, 100) as i64;
    let scale = if quality < 50 { 5000 / quality } else { 200 - quality * 2 };
    base.map(|q| ((q as i64 * scale + 50) / 100).clamp(1, 255) as u16)
}

/// A Huffman table's code and its length for each symbol (Annex C).
struct HuffmanCodes {
    code: [u16; 256],
    size: [u8; 256],
}

impl HuffmanCodes {
    fn new(bits: &[u8; 16], values: &[u8]) -> HuffmanCodes {
        let mut t = HuffmanCodes { code: [0; 256], size: [0; 256] };
        let mut code = 0u16;
        let mut k = 0;
        for (length, &count) in bits.iter().enumerate() {
            for _ in 0..count {
                t.code[values[k] as usize] = code;
                t.size[values[k] as usize] = length as u8 + 1;
                code += 1;
                k += 1;
            }
            code <<= 1;
        }
        t
    }
}

// ---- Writing -------------------------------------------------------------------------------------------------------

/// A component's tables: its quantization table's divisors (libjpeg's for the integer DCT: the entry times 8, as
/// the DCT's output is 8 times the coefficient), in zigzag order, and its Huffman codes.
struct Component {
    divisors: [i32; 64],
    dc: HuffmanCodes,
    ac: HuffmanCodes,
    last_dc: i32,
}

struct Encoder {
    out: Vec<u8>,
    subsampling: ChromaSubsampling,
    /// Luminance alone (one component, 4:4:4's blocks).
    gray: bool,
    luminance_table: [u16; 64],
    chrominance_table: [u16; 64],
    components: [Component; 3],
    /// Bits not yet written out, the first in the high ones, and how many.
    bits: u64,
    count: u32,
}

impl Encoder {
    fn new(options: &JpegOptions, gray: bool) -> Encoder {
        let luminance_table = scaled_table(&LUMINANCE_QUANT, options.quality);
        let chrominance_table = scaled_table(&CHROMINANCE_QUANT, options.quality);
        let divisors = |t: &[u16; 64]| std::array::from_fn(|k| t[ZIGZAG[k]] as i32 * 8);
        let component = |table: &[u16; 64], luminance: bool| Component {
            divisors: divisors(table),
            dc: if luminance {
                HuffmanCodes::new(&DC_LUMINANCE_BITS, &DC_VALUES)
            } else {
                HuffmanCodes::new(&DC_CHROMINANCE_BITS, &DC_VALUES)
            },
            ac: if luminance {
                HuffmanCodes::new(&AC_LUMINANCE_BITS, &AC_LUMINANCE_VALUES)
            } else {
                HuffmanCodes::new(&AC_CHROMINANCE_BITS, &AC_CHROMINANCE_VALUES)
            },
            last_dc: 0,
        };
        Encoder {
            out: Vec::new(),
            subsampling: options.subsampling,
            gray,
            luminance_table,
            chrominance_table,
            components: [
                component(&luminance_table, true),
                component(&chrominance_table, false),
                component(&chrominance_table, false),
            ],
            bits: 0,
            count: 0,
        }
    }

    fn marker(&mut self, marker: u8, payload: &[u8]) {
        self.out.extend_from_slice(&[0xFF, marker]);
        self.out.extend_from_slice(&(payload.len() as u16 + 2).to_be_bytes());
        self.out.extend_from_slice(payload);
    }

    /// The whole JPEG; where `segments` end in it.
    fn picture(&mut self, w: usize, h: usize, rgba: &[u8], exif: Option<&[u8]>, segments: &[(u8, Vec<u8>)]) -> usize {
        let segments_end = self.headers(w as u16, h as u16, exif, segments);
        self.scan(w, h, rgba);
        self.out.extend_from_slice(&[0xFF, 0xD9]);
        segments_end
    }

    /// SOI, the EXIF block (first: where readers look for it, as Android's ExifInterface writes it), JFIF, `segments`
    /// (their markers and contents), the quantization tables, the frame, the Huffman tables and the scan's header;
    /// where `segments` end.
    fn headers(&mut self, width: u16, height: u16, exif: Option<&[u8]>, segments: &[(u8, Vec<u8>)]) -> usize {
        self.out.extend_from_slice(&[0xFF, 0xD8]);
        if let Some(exif) = exif {
            let mut app1 = b"Exif\0\0".to_vec();
            app1.extend_from_slice(exif);
            self.marker(0xE1, &app1);
        }
        // JFIF 1.01, no units, a 1:1 aspect, no thumbnail (libjpeg's).
        self.marker(0xE0, &[b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0]);
        for (marker, content) in segments {
            self.marker(*marker, content);
        }
        let segments_end = self.out.len();
        // (Gray: the luminance's tables alone.)
        let kinds = if self.gray { 1 } else { 2 };
        let mut dqt = Vec::with_capacity(130);
        for (id, table) in [(0u8, self.luminance_table), (1, self.chrominance_table)].into_iter().take(kinds) {
            dqt.push(id);
            dqt.extend(ZIGZAG.iter().map(|&i| table[i] as u8));
        }
        self.marker(0xDB, &dqt);
        let luma_sampling = match self.subsampling {
            ChromaSubsampling::Yuv420 => 0x22,
            ChromaSubsampling::Yuv444 => 0x11,
        };
        let mut sof = vec![8];
        sof.extend_from_slice(&height.to_be_bytes());
        sof.extend_from_slice(&width.to_be_bytes());
        let components: &[u8] =
            if self.gray { &[1, 1, 0x11, 0] } else { &[3, 1, luma_sampling, 0, 2, 0x11, 1, 3, 0x11, 1] };
        sof.extend_from_slice(components);
        self.marker(0xC0, &sof);
        let mut dht = Vec::new();
        for (class_id, bits, values) in [
            (0x00u8, &DC_LUMINANCE_BITS, &DC_VALUES[..]),
            (0x10, &AC_LUMINANCE_BITS, &AC_LUMINANCE_VALUES[..]),
            (0x01, &DC_CHROMINANCE_BITS, &DC_VALUES[..]),
            (0x11, &AC_CHROMINANCE_BITS, &AC_CHROMINANCE_VALUES[..]),
        ]
        .into_iter()
        .take(kinds * 2)
        {
            dht.push(class_id);
            dht.extend_from_slice(bits);
            dht.extend_from_slice(values);
        }
        self.marker(0xC4, &dht);
        let scan: &[u8] = if self.gray { &[1, 1, 0x00, 0, 63, 0] } else { &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0] };
        self.marker(0xDA, scan);
        segments_end
    }

    /// The scan: MCU row by MCU row (16 rows of pixels at 4:2:0, 8 at 4:4:4), each made YCbCr in a strip of its own.
    fn scan(&mut self, w: usize, h: usize, rgba: &[u8]) {
        let half = self.subsampling == ChromaSubsampling::Yuv420;
        let mcu = if half { 16 } else { 8 };
        // The strip's width: the picture's padded to whole MCUs, the last column repeated (libjpeg's
        // expand_right_edge), as are the last rows past the bottom.
        let sw = w.div_ceil(mcu) * mcu;
        let mut y = vec![0u8; sw * mcu];
        let mut cb = vec![0u8; sw * mcu];
        let mut cr = vec![0u8; sw * mcu];
        let (cw, ch) = if half { (sw / 2, mcu / 2) } else { (sw, mcu) };
        let mut cb_small = vec![0u8; cw * ch];
        let mut cr_small = vec![0u8; cw * ch];
        let mut block = [0i32; 64];
        for top in (0..h).step_by(mcu) {
            for row in 0..mcu {
                let source = (top + row).min(h - 1);
                let line = &rgba[source * w * 4..(source + 1) * w * 4];
                for x in 0..sw {
                    let p = &line[x.min(w - 1) * 4..x.min(w - 1) * 4 + 4];
                    let (yy, b, r) = ycc(p);
                    y[row * sw + x] = yy;
                    cb[row * sw + x] = b;
                    cr[row * sw + x] = r;
                }
            }
            if half {
                downsample(&cb, sw, &mut cb_small, cw, ch);
                downsample(&cr, sw, &mut cr_small, cw, ch);
            }
            let (cb_plane, cr_plane) = if half { (&cb_small, &cr_small) } else { (&cb, &cr) };
            for left in (0..sw).step_by(mcu) {
                let luma_blocks: &[(usize, usize)] = if half { &[(0, 0), (8, 0), (0, 8), (8, 8)] } else { &[(0, 0)] };
                for &(bx, by) in luma_blocks {
                    load(&y, sw, left + bx, by, &mut block);
                    self.block(0, &mut block);
                }
                if self.gray {
                    continue;
                }
                let cx = if half { left / 2 } else { left };
                load(cb_plane, cw, cx, 0, &mut block);
                self.block(1, &mut block);
                load(cr_plane, cw, cx, 0, &mut block);
                self.block(2, &mut block);
            }
        }
        // (The last byte's bits past the data are ones.)
        if !self.count.is_multiple_of(8) {
            let pad = 8 - self.count % 8;
            self.put((1 << pad) - 1, pad);
        }
    }

    /// A block of samples (centered on 0) through the DCT, quantized and written.
    fn block(&mut self, component: usize, block: &mut [i32; 64]) {
        forward_dct(block);
        let c = &self.components[component];
        let mut coefficients = [0i32; 64];
        for (k, out) in coefficients.iter_mut().enumerate() {
            // (Rounded to the nearest, halves away from zero, as libjpeg's quantize.)
            let (v, q) = (block[ZIGZAG[k]], c.divisors[k]);
            *out = if v < 0 { -((-v + (q >> 1)) / q) } else { (v + (q >> 1)) / q };
        }
        let diff = coefficients[0] - c.last_dc;
        self.components[component].last_dc = coefficients[0];
        let size = magnitude(diff);
        let (code, length) =
            (self.components[component].dc.code[size as usize], self.components[component].dc.size[size as usize]);
        self.put(code as u32, length as u32);
        if size > 0 {
            self.put(value_bits(diff, size), size);
        }
        let mut run = 0;
        for &v in &coefficients[1..] {
            if v == 0 {
                run += 1;
                continue;
            }
            while run > 15 {
                self.symbol(component, 0xF0); // (sixteen zeros)
                run -= 16;
            }
            let size = magnitude(v);
            self.symbol(component, (run << 4) as u8 | size as u8);
            self.put(value_bits(v, size), size);
            run = 0;
        }
        if run > 0 {
            self.symbol(component, 0x00); // (the rest zeros)
        }
    }

    fn symbol(&mut self, component: usize, symbol: u8) {
        let ac = &self.components[component].ac;
        let (code, length) = (ac.code[symbol as usize] as u32, ac.size[symbol as usize] as u32);
        self.put(code, length);
    }

    /// `length` bits of `bits` written, each 0xFF byte followed by a 0 (stuffed, as in entropy-coded data).
    fn put(&mut self, bits: u32, length: u32) {
        self.bits = (self.bits << length) | (bits as u64 & ((1 << length) - 1));
        self.count += length;
        while self.count >= 8 {
            self.count -= 8;
            let byte = (self.bits >> self.count) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
        }
        self.bits &= (1 << self.count) - 1;
    }
}

/// A coefficient's size category: how many bits its magnitude takes.
fn magnitude(v: i32) -> u32 {
    32 - v.unsigned_abs().leading_zeros()
}

/// A coefficient's `size` bits as written: itself, or (negative) its ones' complement.
fn value_bits(v: i32, size: u32) -> u32 {
    let v = if v < 0 { v - 1 } else { v };
    v as u32 & ((1 << size) - 1)
}

/// A pixel's Y, Cb and Cr as libjpeg's `rgb_ycc_convert` makes them (16-bit fixed point), its color premultiplied
/// first (over black: JPEG has no alpha, and Android's bitmaps are premultiplied).
fn ycc(p: &[u8]) -> (u8, u8, u8) {
    let a = p[3] as i32;
    let pre = |c: u8| if a == 255 { c as i32 } else { (c as i32 * a + 127) / 255 };
    let (r, g, b) = (pre(p[0]), pre(p[1]), pre(p[2]));
    const fn fix(x: f64) -> i32 {
        (x * 65536.0 + 0.5) as i32
    }
    const HALF: i32 = 1 << 15;
    const OFFSET: i32 = 128 << 16;
    let y = (fix(0.29900) * r + fix(0.58700) * g + fix(0.11400) * b + HALF) >> 16;
    let cb = (-fix(0.16874) * r - fix(0.33126) * g + fix(0.5) * b + OFFSET + HALF - 1) >> 16;
    let cr = (fix(0.5) * r - fix(0.41869) * g - fix(0.08131) * b + OFFSET + HALF - 1) >> 16;
    (y as u8, cb as u8, cr as u8)
}

/// A full-resolution plane (`sw` wide) at half the width and height, each sample the mean of four with libjpeg's
/// alternating bias (1, 2, 1, …: `h2v2_downsample`).
fn downsample(full: &[u8], sw: usize, out: &mut [u8], cw: usize, ch: usize) {
    for oy in 0..ch {
        let (r0, r1) = (&full[oy * 2 * sw..], &full[(oy * 2 + 1) * sw..]);
        let mut bias = 1;
        for ox in 0..cw {
            let sum = r0[ox * 2] as u32 + r0[ox * 2 + 1] as u32 + r1[ox * 2] as u32 + r1[ox * 2 + 1] as u32;
            out[oy * cw + ox] = ((sum + bias) >> 2) as u8;
            bias ^= 3;
        }
    }
}

/// The 8 x 8 samples at (x, y) of a plane `stride` wide, centered on 0.
fn load(plane: &[u8], stride: usize, x: usize, y: usize, block: &mut [i32; 64]) {
    for r in 0..8 {
        let row = &plane[(y + r) * stride + x..(y + r) * stride + x + 8];
        for c in 0..8 {
            block[r * 8 + c] = row[c] as i32 - 128;
        }
    }
}

/// libjpeg's accurate integer forward DCT (`jpeg_fdct_islow`, Loeffler, Ligtenberg and Moschytz's): the
/// coefficients 8 times as big, in place, row by row.
fn forward_dct(data: &mut [i32; 64]) {
    const CONST_BITS: i32 = 13;
    const PASS1_BITS: i32 = 2;
    const FIX_0_298631336: i32 = 2446;
    const FIX_0_390180644: i32 = 3196;
    const FIX_0_541196100: i32 = 4433;
    const FIX_0_765366865: i32 = 6270;
    const FIX_0_899976223: i32 = 7373;
    const FIX_1_175875602: i32 = 9633;
    const FIX_1_501321110: i32 = 12299;
    const FIX_1_847759065: i32 = 15137;
    const FIX_1_961570560: i32 = 16069;
    const FIX_2_053119869: i32 = 16819;
    const FIX_2_562915447: i32 = 20995;
    const FIX_3_072711026: i32 = 25172;
    let descale = |x: i32, n: i32| (x + (1 << (n - 1))) >> n;
    // One pass over 8 values `step` apart from `at`: the even part, then the odd.
    let pass = |d: &mut [i32; 64], at: usize, step: usize, first: bool| {
        let v = |i: usize| d[at + i * step];
        let (tmp0, tmp7) = (v(0) + v(7), v(0) - v(7));
        let (tmp1, tmp6) = (v(1) + v(6), v(1) - v(6));
        let (tmp2, tmp5) = (v(2) + v(5), v(2) - v(5));
        let (tmp3, tmp4) = (v(3) + v(4), v(3) - v(4));
        let (tmp10, tmp13) = (tmp0 + tmp3, tmp0 - tmp3);
        let (tmp11, tmp12) = (tmp1 + tmp2, tmp1 - tmp2);
        let (shift, even) = if first { (CONST_BITS - PASS1_BITS, 0) } else { (CONST_BITS + PASS1_BITS, PASS1_BITS) };
        let mut out = [0i32; 8];
        if first {
            out[0] = (tmp10 + tmp11) << PASS1_BITS;
            out[4] = (tmp10 - tmp11) << PASS1_BITS;
        } else {
            out[0] = descale(tmp10 + tmp11, even);
            out[4] = descale(tmp10 - tmp11, even);
        }
        let z1 = (tmp12 + tmp13) * FIX_0_541196100;
        out[2] = descale(z1 + tmp13 * FIX_0_765366865, shift);
        out[6] = descale(z1 - tmp12 * FIX_1_847759065, shift);
        let (z1, z2, z3, z4) = (tmp4 + tmp7, tmp5 + tmp6, tmp4 + tmp6, tmp5 + tmp7);
        let z5 = (z3 + z4) * FIX_1_175875602;
        let (tmp4, tmp5, tmp6, tmp7) =
            (tmp4 * FIX_0_298631336, tmp5 * FIX_2_053119869, tmp6 * FIX_3_072711026, tmp7 * FIX_1_501321110);
        let (z1, z2) = (-z1 * FIX_0_899976223, -z2 * FIX_2_562915447);
        let (z3, z4) = (-z3 * FIX_1_961570560 + z5, -z4 * FIX_0_390180644 + z5);
        out[7] = descale(tmp4 + z1 + z3, shift);
        out[5] = descale(tmp5 + z2 + z4, shift);
        out[3] = descale(tmp6 + z2 + z3, shift);
        out[1] = descale(tmp7 + z1 + z4, shift);
        for (i, o) in out.into_iter().enumerate() {
            d[at + i * step] = o;
        }
    };
    for row in 0..8 {
        pass(data, row * 8, 1, true);
    }
    for column in 0..8 {
        pass(data, column, 8, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_tables_are_whole() {
        let count = |bits: &[u8; 16]| bits.iter().map(|&b| b as usize).sum::<usize>();
        assert_eq!(count(&DC_LUMINANCE_BITS), DC_VALUES.len());
        assert_eq!(count(&DC_CHROMINANCE_BITS), DC_VALUES.len());
        assert_eq!(count(&AC_LUMINANCE_BITS), AC_LUMINANCE_VALUES.len());
        assert_eq!(count(&AC_CHROMINANCE_BITS), AC_CHROMINANCE_VALUES.len());
        let mut seen = [false; 64];
        ZIGZAG.iter().for_each(|&i| seen[i] = true);
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    fn quality_scales_the_tables_as_libjpeg_does() {
        assert_eq!(scaled_table(&LUMINANCE_QUANT, 50), LUMINANCE_QUANT);
        assert_eq!(scaled_table(&LUMINANCE_QUANT, 100), [1; 64]);
        // (75: scale 50, (16 * 50 + 50) / 100 = 8; 10: scale 500, 99 * 5 = 495 kept to 255.)
        assert_eq!(scaled_table(&LUMINANCE_QUANT, 75)[0], 8);
        assert_eq!(scaled_table(&CHROMINANCE_QUANT, 10)[63], 255);
        assert_eq!(scaled_table(&LUMINANCE_QUANT, 0), scaled_table(&LUMINANCE_QUANT, 1));
    }

    #[test]
    fn a_flat_block_is_its_mean_alone() {
        let mut block = [20i32; 64];
        forward_dct(&mut block);
        // (8 times the coefficient, which is 8 times the mean for a DC.)
        assert_eq!(block[0], 20 * 64);
        assert!(block[1..].iter().all(|&v| v == 0));
    }

    #[test]
    fn colors_convert_as_libjpeg_converts_them() {
        assert_eq!(ycc(&[0, 0, 0, 255]), (0, 128, 128));
        assert_eq!(ycc(&[255, 255, 255, 255]), (255, 128, 128));
        assert_eq!(ycc(&[255, 0, 0, 255]), (76, 85, 255));
        // (premultiplied: transparent is black)
        assert_eq!(ycc(&[255, 255, 255, 0]), (0, 128, 128));
    }

    #[test]
    fn magnitudes_and_their_bits() {
        assert_eq!((magnitude(0), magnitude(1), magnitude(-1), magnitude(255), magnitude(-1024)), (0, 1, 1, 8, 11));
        assert_eq!(value_bits(-1, 1), 0);
        assert_eq!(value_bits(-3, 2), 0);
        assert_eq!(value_bits(3, 2), 3);
    }
}
