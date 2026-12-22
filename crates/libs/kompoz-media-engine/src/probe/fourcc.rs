//! (stage 19) What Microsoft's containers (AVI, ASF) say of their tracks alike: a picture's `BITMAPINFOHEADER` and
//! its codec's FourCC, a sound's `WAVEFORMATEX` and its format tag, as Android names their codecs.

/// A little-endian u16 at `at` (none past the end, however far: `at` is often a file's number).
pub(super) fn u16_le(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

/// A little-endian u32 at `at`.
pub(super) fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// A little-endian u64 at `at`.
pub(super) fn u64_le(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// A picture as a `BITMAPINFOHEADER` describes it: its size (rows bottom up or top down alike) and its codec's FourCC.
pub(super) fn bitmap_info(b: &[u8]) -> Option<(i32, i32, [u8; 4])> {
    let width = u32_le(b, 4)? as i32;
    let height = u32_le(b, 8)? as i32;
    let fourcc = b.get(16..20)?.try_into().ok()?;
    Some((width.checked_abs()?, height.checked_abs()?, fourcc))
}

/// A sound as a `WAVEFORMATEX` describes it: its format tag (`WAVE_FORMAT_EXTENSIBLE`'s sub-format's), channels and
/// samples a second.
pub(super) fn wave_format(b: &[u8]) -> Option<(u16, u16, u32)> {
    let mut tag = u16_le(b, 0)?;
    // (WAVE_FORMAT_EXTENSIBLE: the sub-format GUID's first two bytes are the format's tag)
    if tag == 0xFFFE
        && let Some(sub) = u16_le(b, 24)
    {
        tag = sub;
    }
    Some((tag, u16_le(b, 2)?, u32_le(b, 4)?))
}

/// The MIME type of a picture's codec by its FourCC (case aside), where it is one Android names.
pub(super) fn video_mime(fourcc: [u8; 4]) -> Option<&'static str> {
    let code = fourcc.map(|b| b.to_ascii_uppercase());
    Some(match &code {
        b"H264" | b"X264" | b"AVC1" | b"DAVC" | b"VSSH" | b"AVC3" => "video/avc",
        b"HEVC" | b"H265" | b"HVC1" | b"HEV1" | b"X265" => "video/hevc",
        b"XVID" | b"DIVX" | b"DX50" | b"FMP4" | b"MP4V" | b"3IV2" | b"M4S2" | b"MP4S" => "video/mp4v-es",
        b"H263" | b"S263" | b"U263" => "video/3gpp",
        b"MJPG" | b"AVRN" | b"LJPG" | b"JPGL" | b"MJPA" => "video/mjpeg",
        b"MPG1" => "video/mpeg",
        b"MPG2" | b"MPEG" | b"HDV1" | b"HDV2" | b"HDV3" => "video/mpeg2",
        b"VP80" => "video/x-vnd.on2.vp8",
        b"VP90" => "video/x-vnd.on2.vp9",
        b"AV01" => "video/av01",
        b"WMV1" | b"WMV2" | b"WMV3" | b"WMVA" => "video/x-ms-wmv",
        b"WVC1" => "video/wvc1",
        b"DIV3" | b"MP43" | b"DIV4" | b"MP42" | b"MPG4" => "video/x-msmpeg4",
        _ => return None,
    })
}

/// The MIME type of a sound's codec by its `WAVEFORMATEX` format tag, where it is one Android names.
pub(super) fn audio_mime(tag: u16) -> Option<&'static str> {
    Some(match tag {
        0x0001 | 0x0003 => "audio/raw",
        0x0006 => "audio/g711-alaw",
        0x0007 => "audio/g711-mlaw",
        0x0050 => "audio/mpeg-L2",
        0x0055 => "audio/mpeg",
        0x00FF | 0x1600 | 0x1610 | 0x706D | 0x4143 => "audio/mp4a-latm",
        0x0160..=0x0163 => "audio/x-ms-wma",
        0x2000 => "audio/ac3",
        0x2001 => "audio/vnd.dts",
        0x6771 | 0x674F | 0x6750 | 0x6751 => "audio/vorbis",
        0x704F..=0x7051 => "audio/opus",
        0xF1AC => "audio/flac",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codecs_are_named_by_their_codes() {
        assert_eq!(video_mime(*b"xvid"), Some("video/mp4v-es"));
        assert_eq!(video_mime(*b"H264"), Some("video/avc"));
        assert_eq!(video_mime(*b"????"), None);
        assert_eq!(audio_mime(0x55), Some("audio/mpeg"));
        assert_eq!(audio_mime(0x1234), None);
        // (a bottom-up picture's height is negative where it is top-down)
        let mut info = [0u8; 40];
        info[4..8].copy_from_slice(&64u32.to_le_bytes());
        info[8..12].copy_from_slice(&(-48i32).to_le_bytes());
        info[16..20].copy_from_slice(b"FMP4");
        assert_eq!(bitmap_info(&info), Some((64, 48, *b"FMP4")));
        let mut extensible = [0u8; 40];
        extensible[..2].copy_from_slice(&0xFFFEu16.to_le_bytes());
        extensible[2..4].copy_from_slice(&2u16.to_le_bytes());
        extensible[4..8].copy_from_slice(&48_000u32.to_le_bytes());
        extensible[24..26].copy_from_slice(&1u16.to_le_bytes());
        assert_eq!(wave_format(&extensible), Some((1, 2, 48_000)));
        assert_eq!(wave_format(&[1, 0]), None);
    }
}
