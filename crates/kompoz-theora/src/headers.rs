//! The three header packets (the specification's chapter 6): identification, comment and setup.

use crate::bits::{BitReader, ilog};
use crate::huffman::HuffmanTable;
use crate::{Error, Result};

/// How the chroma planes are subsampled (the identification header's PF).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PixelFormat {
    /// Chroma at half the width and half the height (chroma sited in the middle of four luma samples).
    Yuv420,
    /// Chroma at half the width, full height (sited between two luma samples horizontally, with them vertically).
    Yuv422,
    /// Chroma at full resolution.
    Yuv444,
}

impl PixelFormat {
    /// log2 of the horizontal and vertical chroma subsampling: (1, 1) for 4:2:0.
    pub const fn chroma_shift(self) -> (u8, u8) {
        match self {
            PixelFormat::Yuv420 => (1, 1),
            PixelFormat::Yuv422 => (1, 0),
            PixelFormat::Yuv444 => (0, 0),
        }
    }
}

/// The identification header's colour space (the specification's 4.3). Both defined ones are Y'CbCr with BT.601's
/// matrix (Kr 0.299, Kb 0.114), limited range (Y' 16..235, Cb/Cr 16..240) and BT.709's transfer function.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorSpace {
    /// Not said (0, and the reserved values): decoders assume Rec. 470BG's matrix and range, as libtheora does.
    Unspecified,
    /// Rec. ITU-R BT.470 System M (NTSC): its primaries, Illuminant C white, display gamma 2.2.
    Rec470M,
    /// Rec. ITU-R BT.470 Systems B and G (PAL/SECAM): its primaries, D65 white, display gamma 2.67.
    Rec470BG,
}

impl ColorSpace {
    /// ITU-T H.273 code points `(colour_primaries, transfer_characteristics, matrix_coefficients)`, the form the
    /// video renderer's colour info is made from: BT.470M (4) / BT.470BG (5) primaries, BT.601's transfer (6,
    /// the same function as BT.709's the specification names), BT.601's matrix (6) — the matrix even when the
    /// colour space isn't said (Theora knows no other one), the primaries then unspecified (2).
    pub const fn h273(self) -> (u8, u8, u8) {
        match self {
            ColorSpace::Unspecified => (2, 2, 6),
            ColorSpace::Rec470M => (4, 6, 6),
            ColorSpace::Rec470BG => (5, 6, 6),
        }
    }
}

/// The identification header.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Info {
    /// The stream's specification version (3.2.x).
    pub version: (u8, u8, u8),
    /// The coded frame's size (a multiple of 16 each way).
    pub frame_width: u32,
    pub frame_height: u32,
    /// The picture region (what is shown) in the coded frame, its offset measured from the TOP-left corner (the
    /// bitstream measures it from the bottom; this is converted).
    pub picture_width: u32,
    pub picture_height: u32,
    pub picture_x: u32,
    pub picture_y: u32,
    /// Frames per second as a fraction.
    pub frame_rate: (u32, u32),
    /// The pixel aspect ratio as a fraction; (0, 0) when unknown (square then).
    pub pixel_aspect: (u32, u32),
    pub color_space: ColorSpace,
    /// The bit rate the encoder aimed at, bits per second (0: unknown).
    pub nominal_bitrate: u32,
    /// The encoder's quality hint, 0..63.
    pub quality: u8,
    /// How many low bits of a granule position count frames since the last key frame.
    pub keyframe_granule_shift: u8,
    pub pixel_format: PixelFormat,
}

impl Info {
    /// The number of the frame (from 0) a granule position (an Ogg page's) ends at, or `None` for -1 (no frame
    /// ends on that page). Streams before 3.2.1 count from 0, later ones from 1 (the frame's number + 1).
    pub fn granule_frame(&self, granule_position: i64) -> Option<i64> {
        if granule_position < 0 {
            return None;
        }
        let shift = self.keyframe_granule_shift as u32;
        let keyframe = granule_position >> shift;
        let since = granule_position & ((1i64 << shift) - 1);
        let count = keyframe + since;
        Some(if self.version >= (3, 2, 1) { count - 1 } else { count })
    }

    /// Whether a granule position is a key frame's (the frames-since-key-frame part is 0).
    pub fn granule_is_keyframe(&self, granule_position: i64) -> bool {
        granule_position >= 0 && granule_position & ((1i64 << self.keyframe_granule_shift) - 1) == 0
    }
}

/// The comment header: the encoder's vendor string and `NAME=value` comments (Vorbis comments).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Comments {
    pub vendor: String,
    pub comments: Vec<String>,
}

impl Comments {
    /// The value of the first comment named `name` (case-insensitive, as Vorbis comments' names are).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.comments.iter().find_map(|comment| {
            let (key, value) = comment.split_once('=')?;
            key.eq_ignore_ascii_case(name).then_some(value)
        })
    }
}

/// The quantization parameters of the setup header (6.4.2), and from them the dequantization matrices.
pub(crate) struct Setup {
    pub(crate) loop_filter_limits: [u8; 64],
    /// `[qti][pli][qi]`: the 64 dequantization factors, in zig-zag order.
    pub(crate) dequant: Vec<[[[u16; 64]; 64]; 3]>,
    pub(crate) huffman: Vec<HuffmanTable>,
}

fn common_header(packet: &[u8], kind: u8) -> Result<BitReader<'_>> {
    if packet.len() < 7 || &packet[1..7] != b"theora" {
        return Err(Error::NotTheora);
    }
    if packet[0] != kind {
        return Err(Error::BadHeader(match kind {
            0x80 => "the first header isn't the identification header",
            0x81 => "the second header isn't the comment header",
            _ => "the third header isn't the setup header",
        }));
    }
    Ok(BitReader::new(&packet[7..]))
}

pub(crate) fn parse_info(packet: &[u8]) -> Result<Info> {
    let mut b = common_header(packet, 0x80)?;
    let version = (b.read(8) as u8, b.read(8) as u8, b.read(8) as u8);
    if version.0 != 3 || version.1 != 2 {
        return Err(Error::UnsupportedVersion(version.0, version.1, version.2));
    }
    let fmbw = b.read(16);
    let fmbh = b.read(16);
    let picture_width = b.read(24);
    let picture_height = b.read(24);
    let picture_x = b.read(8);
    let picture_y_bottom = b.read(8);
    let frame_rate = (b.read(32), b.read(32));
    let pixel_aspect = (b.read(24), b.read(24));
    let color_space = match b.read(8) {
        1 => ColorSpace::Rec470M,
        2 => ColorSpace::Rec470BG,
        _ => ColorSpace::Unspecified,
    };
    let nominal_bitrate = b.read(24);
    let quality = b.read(6) as u8;
    let keyframe_granule_shift = b.read(5) as u8;
    let pixel_format = match b.read(2) {
        0 => PixelFormat::Yuv420,
        2 => PixelFormat::Yuv422,
        3 => PixelFormat::Yuv444,
        _ => return Err(Error::BadHeader("the pixel format is the reserved one")),
    };
    let reserved = b.read(3);
    if b.past_end() {
        return Err(Error::BadHeader("the identification header is too short"));
    }
    if reserved != 0 {
        return Err(Error::BadHeader("the identification header's reserved bits are set"));
    }
    let (frame_width, frame_height) = (fmbw * 16, fmbh * 16);
    if fmbw == 0 || fmbh == 0 {
        return Err(Error::BadHeader("the frame is empty"));
    }
    if picture_width == 0
        || picture_height == 0
        || picture_x + picture_width > frame_width
        || picture_y_bottom + picture_height > frame_height
    {
        return Err(Error::BadHeader("the picture region isn't inside the frame"));
    }
    if frame_rate.0 == 0 || frame_rate.1 == 0 {
        return Err(Error::BadHeader("the frame rate is zero"));
    }
    Ok(Info {
        version,
        frame_width,
        frame_height,
        picture_width,
        picture_height,
        picture_x,
        picture_y: frame_height - picture_y_bottom - picture_height,
        frame_rate,
        pixel_aspect: if pixel_aspect.0 == 0 || pixel_aspect.1 == 0 { (0, 0) } else { pixel_aspect },
        color_space,
        nominal_bitrate,
        quality,
        keyframe_granule_shift,
        pixel_format,
    })
}

/// The comment header (an end of packet inside it isn't fatal, as the specification allows: what was read is kept).
pub(crate) fn parse_comments(packet: &[u8]) -> Result<Comments> {
    common_header(packet, 0x81)?;
    let mut rest = &packet[7..];
    let take_string = |rest: &mut &[u8]| -> Option<String> {
        let length = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let bytes = rest.get(4..4usize.checked_add(length)?)?;
        *rest = &rest[4 + length..];
        Some(String::from_utf8_lossy(bytes).into_owned())
    };
    let mut comments = Comments::default();
    let Some(vendor) = take_string(&mut rest) else { return Ok(comments) };
    comments.vendor = vendor;
    let Some(count) = rest.get(..4).map(|b| u32::from_le_bytes(b.try_into().unwrap())) else { return Ok(comments) };
    rest = &rest[4..];
    for _ in 0..count {
        let Some(comment) = take_string(&mut rest) else { break };
        comments.comments.push(comment);
    }
    Ok(comments)
}

pub(crate) fn parse_setup(packet: &[u8]) -> Result<Setup> {
    let mut b = common_header(packet, 0x82)?;
    // 6.4.1: the loop filter limits.
    let nbits = b.read(3);
    let mut loop_filter_limits = [0u8; 64];
    for limit in &mut loop_filter_limits {
        *limit = b.read(nbits) as u8;
    }
    // 6.4.2: the quantization parameters.
    let nbits = b.read(4) + 1;
    let mut ac_scale = [0u16; 64];
    for scale in &mut ac_scale {
        *scale = b.read(nbits) as u16;
    }
    let nbits = b.read(4) + 1;
    let mut dc_scale = [0u16; 64];
    for scale in &mut dc_scale {
        *scale = b.read(nbits) as u16;
    }
    let nbms = b.read(9) + 1;
    if nbms > 384 {
        return Err(Error::BadHeader("more than 384 base matrices"));
    }
    let mut base_matrices = vec![[0u8; 64]; nbms as usize];
    for matrix in &mut base_matrices {
        for value in matrix.iter_mut() {
            *value = b.read(8) as u8;
        }
    }
    if b.past_end() {
        return Err(Error::BadHeader("the setup header ends in its quantization parameters"));
    }
    // [qti][pli]: the ranges' sizes and the base matrices at their ends.
    let mut ranges: [[(Vec<u32>, Vec<u32>); 3]; 2] = Default::default();
    for qti in 0..2 {
        for pli in 0..3 {
            let new = if qti > 0 || pli > 0 { b.read_bit() } else { true };
            if !new {
                let repeat_previous_type = if qti > 0 { b.read_bit() } else { false };
                let (qtj, plj) =
                    if repeat_previous_type { (qti - 1, pli) } else { ((3 * qti + pli - 1) / 3, (pli + 2) % 3) };
                ranges[qti][pli] = ranges[qtj][plj].clone();
                continue;
            }
            let mut sizes = Vec::new();
            let mut matrices = Vec::new();
            let bmi_bits = ilog(nbms - 1);
            let mut qi = 0;
            loop {
                let bmi = b.read(bmi_bits);
                if bmi >= nbms {
                    return Err(Error::BadHeader("a quantization range's base matrix doesn't exist"));
                }
                matrices.push(bmi);
                if qi >= 63 {
                    break;
                }
                let size = b.read(ilog(62 - qi)) + 1;
                sizes.push(size);
                qi += size;
            }
            if qi > 63 {
                return Err(Error::BadHeader("the quantization ranges pass qi 63"));
            }
            ranges[qti][pli] = (sizes, matrices);
        }
    }
    if b.past_end() {
        return Err(Error::BadHeader("the setup header ends in its quantization ranges"));
    }
    // 6.4.4: the Huffman tables.
    let mut huffman = Vec::with_capacity(80);
    for _ in 0..80 {
        huffman.push(HuffmanTable::read(&mut b)?);
    }

    // 6.4.3: every quantization matrix, zig-zag ordered.
    let mut dequant = vec![[[[0u16; 64]; 64]; 3]; 2];
    for qti in 0..2 {
        for pli in 0..3 {
            let (sizes, matrices) = &ranges[qti][pli];
            for qi in 0..64u32 {
                // The range qi is in (either one where it is on a boundary).
                let mut qri = 0;
                let mut start = 0;
                while qri + 1 < sizes.len() && qi > start + sizes[qri] {
                    start += sizes[qri];
                    qri += 1;
                }
                let size = sizes[qri];
                let end = start + size;
                let (bm0, bm1) = (&base_matrices[matrices[qri] as usize], &base_matrices[matrices[qri + 1] as usize]);
                for zi in 0..64 {
                    let ci = ZIG_ZAG[zi] as usize;
                    let bm = (2 * (end - qi) * bm0[ci] as u32 + 2 * (qi - start) * bm1[ci] as u32 + size) / (2 * size);
                    let qmin = match (qti, ci) {
                        (0, 0) => 16,
                        (0, _) => 8,
                        (_, 0) => 32,
                        _ => 16,
                    };
                    let scale = if ci == 0 { dc_scale[qi as usize] } else { ac_scale[qi as usize] } as u32;
                    dequant[qti][pli][qi as usize][zi] = ((scale * bm / 100) * 4).clamp(qmin, 4096) as u16;
                }
            }
        }
    }
    Ok(Setup { loop_filter_limits, dequant, huffman })
}

/// The zig-zag order: the natural (row-major, row 0 the lowest frequencies) index of each coded coefficient.
pub(crate) const ZIG_ZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];
