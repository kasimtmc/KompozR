//! Codecs' MIME types as Android and Media3 name them (`Format.sampleMimeType`: `video/avc`, `audio/mp4a-latm`,
//! `audio/vnd.dts`, …), from what each platform's engine says of a track: an RFC 6381 codec string or an MP4 sample
//! entry's FourCC (adaptive manifests, AVFoundation's format descriptions), GStreamer's caps, Media Foundation's
//! subtypes. What [`MediaTrack::sample_mime_type`](crate::MediaTrack::sample_mime_type) holds on every platform.

use crate::sound::DTS_EXPRESS;
use crate::types::TrackType;

/// The MIME type of one RFC 6381 codec (`avc1.64001f`, `mp4a.40.2`, `ec-3`), MP4 sample entry FourCC (`hvc1`,
/// `dtsc`, `Opus`) or Core Audio format id (`aac `, `.mp3`); none for one this doesn't know.
pub fn of_codec(codec: &str) -> Option<&'static str> {
    let codec = codec.trim();
    if codec == ".mp3" {
        return Some("audio/mpeg");
    }
    let (entry, rest) = codec.split_once('.').unwrap_or((codec, ""));
    Some(match entry {
        "avc1" | "avc2" | "avc3" | "avc4" => "video/avc",
        "hvc1" | "hev1" => "video/hevc",
        "dvh1" | "dvhe" | "dva1" | "dvav" | "dav1" => "video/dolby-vision",
        "av01" => "video/av01",
        "vp09" | "vp9" => "video/x-vnd.on2.vp9",
        "vp08" | "vp8" => "video/x-vnd.on2.vp8",
        "vvc1" | "vvi1" => "video/vvc",
        "apv1" => "video/apv",
        "mp4v" => match rest {
            "20" | "" => "video/mp4v-es",
            "60" | "61" | "62" | "63" | "64" | "65" => "video/mpeg2",
            "6a" | "6A" => "video/mpeg",
            "6c" | "6C" => "video/mjpeg",
            _ => "video/mp4v-es",
        },
        "s263" | "h263" | "H263" => "video/3gpp",
        "jpeg" | "mjpa" | "mjpb" | "MJPG" => "video/mjpeg",
        "apch" | "apcn" | "apcs" | "apco" | "ap4h" | "ap4x" => "video/prores",
        // (mp4a's object type, in hexadecimal: 40 AAC, 69/6b MPEG audio, a5 AC-3, a6 E-AC-3, a9…ac DTS, ad Opus)
        "mp4a" => match rest.split('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
            "69" | "6b" => "audio/mpeg",
            "a5" => "audio/ac3",
            "a6" => "audio/eac3",
            "a9" => "audio/vnd.dts",
            "aa" | "ab" => "audio/vnd.dts.hd",
            "ac" => DTS_EXPRESS,
            "ad" => "audio/opus",
            "dd" => "audio/vorbis",
            _ => "audio/mp4a-latm",
        },
        // (Core Audio's AAC, HE-AAC, LD, ELD…)
        "aac" | "aach" | "aacl" | "aace" | "aacf" | "aacg" | "aacp" | "aacs" => "audio/mp4a-latm",
        "ac-3" | "ac3" => "audio/ac3",
        "ec-3" | "ec3" | "eac3" => "audio/eac3",
        "ac-4" | "ac4" => "audio/ac4",
        "dtsc" => "audio/vnd.dts",
        "dtsh" | "dtsl" => "audio/vnd.dts.hd",
        "dtse" => DTS_EXPRESS,
        "dtsx" => "audio/vnd.dts.uhd",
        "mlpa" => "audio/true-hd",
        "Opus" | "opus" => "audio/opus",
        "fLaC" | "flac" => "audio/flac",
        "alac" => "audio/alac",
        "vorbis" => "audio/vorbis",
        "mp3" => "audio/mpeg",
        "samr" => "audio/3gpp",
        "sawb" => "audio/amr-wb",
        "ulaw" => "audio/g711-mlaw",
        "alaw" => "audio/g711-alaw",
        "mha1" | "mhm1" => "audio/mpeg-h",
        "lpcm" | "sowt" | "twos" | "raw" | "in24" | "in32" | "fl32" | "fl64" | "ipcm" | "fpcm" => "audio/raw",
        "wvtt" => "text/vtt",
        "stpp" | "dfxp" => "application/ttml+xml",
        "tx3g" | "text" => "text/3gpp-tt",
        "c608" => "application/cea-608",
        "c708" => "application/cea-708",
        _ => return None,
    })
}

/// Of a list of RFC 6381 codecs (`"avc1.64001f,mp4a.40.2"`: a muxed variant's), the MIME type of the first of
/// `kind`.
pub fn of_codecs(codecs: &str, kind: TrackType) -> Option<&'static str> {
    codecs.split(',').filter_map(of_codec).find(|mime| track_kind(mime) == Some(kind))
}

/// The kind of track a codec's MIME type is (`video/…`, `audio/…`; subtitles' `text/…` and `application/…` ones).
pub fn track_kind(mime: &str) -> Option<TrackType> {
    if mime.starts_with("video/") {
        Some(TrackType::VIDEO)
    } else if mime.starts_with("audio/") {
        Some(TrackType::AUDIO)
    } else if mime.starts_with("text/") || mime.starts_with("application/") {
        Some(TrackType::TEXT)
    } else {
        None
    }
}

/// The MIME type of a stream GStreamer describes by its caps (`gst_caps_to_string`'s text: `audio/mpeg,
/// mpegversion=(int)4, …`); none for raw or unknown ones.
pub fn of_gstreamer_caps(caps: &str) -> Option<&'static str> {
    let mut parts = caps.split(',').map(str::trim);
    let name = parts.next()?.split(';').next()?.trim();
    let fields: Vec<(&str, &str)> = parts
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            // (`(int)4`, `(string)avc`: the value without its type)
            let v = v.trim();
            let v = v.strip_prefix('(').and_then(|v| v.split_once(')')).map_or(v, |(_, v)| v);
            Some((k.trim(), v.trim().trim_matches('"')))
        })
        .collect();
    let field = |key: &str| fields.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    Some(match name {
        "video/x-h264" => "video/avc",
        "video/x-h265" => "video/hevc",
        "video/x-h266" => "video/vvc",
        "video/x-av1" => "video/av01",
        "video/x-vp9" => "video/x-vnd.on2.vp9",
        "video/x-vp8" => "video/x-vnd.on2.vp8",
        "video/x-theora" => "video/theora",
        "video/x-prores" => "video/prores",
        "video/x-h263" => "video/3gpp",
        "image/jpeg" | "video/x-jpeg" => "video/mjpeg",
        "video/x-dirac" => "video/dirac",
        "video/mpeg" => match (field("mpegversion"), field("systemstream")) {
            (_, Some("true")) => return None,
            (Some("4"), _) => "video/mp4v-es",
            (Some("2"), _) => "video/mpeg2",
            _ => "video/mpeg",
        },
        "audio/mpeg" => match (field("mpegversion"), field("layer")) {
            (Some("2" | "4"), _) => "audio/mp4a-latm",
            (_, Some("1")) => "audio/mpeg-L1",
            (_, Some("2")) => "audio/mpeg-L2",
            _ => "audio/mpeg",
        },
        "audio/x-ac3" | "audio/ac3" => "audio/ac3",
        "audio/x-eac3" => "audio/eac3",
        "audio/x-ac4" => "audio/ac4",
        "audio/x-dts" => "audio/vnd.dts",
        "audio/x-true-hd" => "audio/true-hd",
        "audio/x-opus" => "audio/opus",
        "audio/x-vorbis" => "audio/vorbis",
        "audio/x-flac" => "audio/flac",
        "audio/x-alac" => "audio/alac",
        "audio/AMR" => "audio/3gpp",
        "audio/AMR-WB" => "audio/amr-wb",
        "audio/x-mulaw" => "audio/g711-mlaw",
        "audio/x-alaw" => "audio/g711-alaw",
        "audio/x-raw" => "audio/raw",
        "application/x-subtitle" | "application/x-subtitle-srt" => "application/x-subrip",
        "text/x-raw" => match field("format") {
            Some("pango-markup") => "application/x-subrip",
            _ => "text/plain",
        },
        "application/x-ssa" | "application/x-ass" => "text/x-ssa",
        "application/x-subtitle-vtt" | "text/vtt" => "text/vtt",
        "application/ttml+xml" => "application/ttml+xml",
        "subpicture/x-dvd" => "application/vobsub",
        "subpicture/x-pgs" => "application/pgs",
        "subpicture/x-dvb" => "application/dvbsubs",
        "closedcaption/x-cea-608" => "application/cea-608",
        "closedcaption/x-cea-708" => "application/cea-708",
        _ => return None,
    })
}

/// The MIME type of a Media Foundation subtype (`MF_MT_SUBTYPE`), given as its GUID's fields: the base subtypes
/// (`{XXXXXXXX-0000-0010-8000-00AA00389B71}`) by their first field, a FourCC or a WAVE format tag; the others (Dolby's,
/// DTS's) whole.
pub fn of_media_foundation(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Option<&'static str> {
    const BASE: (u16, u16, [u8; 8]) = (0x0000, 0x0010, [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71]);
    if (data2, data3, data4) == BASE {
        let fourcc = data1.to_le_bytes();
        return Some(match data1 {
            // WAVE format tags
            0x0001 | 0x0003 => "audio/raw",
            0x0006 => "audio/g711-alaw",
            0x0007 => "audio/g711-mlaw",
            0x0008 | 0x2001 => "audio/vnd.dts",
            0x0050 => "audio/mpeg-L2",
            0x0055 => "audio/mpeg",
            0x0092 | 0x2000 => "audio/ac3",
            0x1610 | 0x1600 | 0x1602 | 0x00ff => "audio/mp4a-latm",
            0x704f => "audio/opus",
            0xf1ac => "audio/flac",
            0x6c61 => "audio/alac",
            0x7361 => "audio/3gpp",
            0x7362 => "audio/amr-wb",
            0xac40 => "audio/ac4",
            _ => match &fourcc {
                b"H264" | b"h264" | b"AVC1" | b"avc1" => "video/avc",
                b"HEVC" | b"H265" | b"hvc1" | b"hev1" => "video/hevc",
                b"AV01" | b"av01" => "video/av01",
                b"VP90" | b"vp09" => "video/x-vnd.on2.vp9",
                b"VP80" | b"vp08" => "video/x-vnd.on2.vp8",
                b"MP4V" | b"M4S2" | b"MP4S" | b"mp4v" => "video/mp4v-es",
                b"MPG1" => "video/mpeg",
                b"MPG2" | b"mpg2" => "video/mpeg2",
                b"MJPG" => "video/mjpeg",
                b"H263" => "video/3gpp",
                b"apch" | b"apcn" | b"apcs" | b"apco" | b"ap4h" | b"ap4x" => "video/prores",
                _ => return None,
            },
        });
    }
    Some(match (data1, data2, data3) {
        // MFAudioFormat_Dolby_AC3 (MEDIASUBTYPE_DOLBY_AC3), _Dolby_DDPlus, _Dolby_AC4…
        (0xe06d_802c, 0xdb46, 0x11cf) => "audio/ac3",
        (0xa7fb_87af, 0x2d02, 0x42fb) => "audio/eac3",
        (0x36b7_927c, 0x3d87, 0x4a2a) => "audio/ac4",
        // MFAudioFormat_DTS_RAW, _DTS_HD, _DTS_XLL, _DTS_LBR, _DTS_UHD, _DTS_UHDY
        (0xe06d_8033, 0xdb46, 0x11cf) => "audio/vnd.dts",
        (0xa2e5_8eb7, 0x0fa9, 0x48bb) | (0x45b3_7c1b, 0x8c70, 0x4e59) => "audio/vnd.dts.hd",
        (0xc2fe_6f0a, 0x4e3c, 0x4df1) => DTS_EXPRESS,
        (0x8702_0117, 0xace3, 0x42de) | (0x9b9c_ca00, 0x91b9, 0x4ccc) => "audio/vnd.dts.uhd",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codecs_name_android_mime_types() {
        assert_eq!(of_codec("avc1.64001f"), Some("video/avc"));
        assert_eq!(of_codec("hvc1.2.4.L153.b0"), Some("video/hevc"));
        assert_eq!(of_codec("hev1"), Some("video/hevc"));
        assert_eq!(of_codec("av01.0.08M.10"), Some("video/av01"));
        assert_eq!(of_codec("vp09.02.10.10"), Some("video/x-vnd.on2.vp9"));
        assert_eq!(of_codec("dvh1.08.06"), Some("video/dolby-vision"));
        assert_eq!(of_codec("mp4a.40.2"), Some("audio/mp4a-latm"));
        assert_eq!(of_codec("mp4a.6B"), Some("audio/mpeg"));
        assert_eq!(of_codec("mp4a.a5"), Some("audio/ac3"));
        assert_eq!(of_codec("mp4a.A9"), Some("audio/vnd.dts"));
        assert_eq!(of_codec("ac-3"), Some("audio/ac3"));
        assert_eq!(of_codec("ec-3"), Some("audio/eac3"));
        assert_eq!(of_codec("dtsc"), Some("audio/vnd.dts"));
        assert_eq!(of_codec("dtsh"), Some("audio/vnd.dts.hd"));
        assert_eq!(of_codec("dtse"), Some(DTS_EXPRESS));
        assert_eq!(of_codec("Opus"), Some("audio/opus"));
        assert_eq!(of_codec("fLaC"), Some("audio/flac"));
        assert_eq!(of_codec("wvtt"), Some("text/vtt"));
        assert_eq!(of_codec("stpp.ttml.im1t"), Some("application/ttml+xml"));
        assert_eq!(of_codec("zzzz"), None);
        // (Core Audio's format ids, as AVFoundation's format descriptions give them)
        assert_eq!(of_codec("aac "), Some("audio/mp4a-latm"));
        assert_eq!(of_codec(".mp3"), Some("audio/mpeg"));
        assert_eq!(of_codec("lpcm"), Some("audio/raw"));
    }

    #[test]
    fn a_muxed_variants_codecs_give_each_kind() {
        let codecs = "avc1.640028, mp4a.40.2";
        assert_eq!(of_codecs(codecs, TrackType::VIDEO), Some("video/avc"));
        assert_eq!(of_codecs(codecs, TrackType::AUDIO), Some("audio/mp4a-latm"));
        assert_eq!(of_codecs(codecs, TrackType::TEXT), None);
        assert_eq!(of_codecs("ec-3", TrackType::AUDIO), Some("audio/eac3"));
    }

    #[test]
    fn gstreamer_caps_name_android_mime_types() {
        let caps = |c| of_gstreamer_caps(c);
        assert_eq!(caps("video/x-h264, stream-format=(string)avc, alignment=(string)au"), Some("video/avc"));
        assert_eq!(caps("video/x-h265, stream-format=(string)hvc1"), Some("video/hevc"));
        assert_eq!(caps("video/x-av1, stream-format=(string)obu-stream"), Some("video/av01"));
        assert_eq!(caps("video/x-vp9"), Some("video/x-vnd.on2.vp9"));
        assert_eq!(caps("video/mpeg, mpegversion=(int)2, systemstream=(boolean)false"), Some("video/mpeg2"));
        assert_eq!(caps("video/mpeg, mpegversion=(int)2, systemstream=(boolean)true"), None);
        assert_eq!(caps("audio/mpeg, mpegversion=(int)4, stream-format=(string)raw"), Some("audio/mp4a-latm"));
        assert_eq!(caps("audio/mpeg, mpegversion=(int)1, layer=(int)3"), Some("audio/mpeg"));
        assert_eq!(caps("audio/mpeg, mpegversion=(int)1, layer=(int)2"), Some("audio/mpeg-L2"));
        assert_eq!(caps("audio/x-ac3, framed=(boolean)true"), Some("audio/ac3"));
        assert_eq!(caps("audio/x-eac3"), Some("audio/eac3"));
        assert_eq!(caps("audio/x-dts, framed=(boolean)true"), Some("audio/vnd.dts"));
        assert_eq!(caps("audio/x-opus, channel-mapping-family=(int)0"), Some("audio/opus"));
        assert_eq!(caps("text/x-raw, format=(string)pango-markup"), Some("application/x-subrip"));
        assert_eq!(caps("application/x-ssa"), Some("text/x-ssa"));
        assert_eq!(caps("video/x-raw, format=(string)NV12"), None);
    }

    #[test]
    fn media_foundation_subtypes_name_android_mime_types() {
        const BASE: (u16, u16, [u8; 8]) = (0x0000, 0x0010, [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71]);
        let base = |data1: u32| of_media_foundation(data1, BASE.0, BASE.1, BASE.2);
        let fourcc = |f: &[u8; 4]| base(u32::from_le_bytes(*f));
        assert_eq!(fourcc(b"H264"), Some("video/avc"));
        assert_eq!(fourcc(b"HEVC"), Some("video/hevc"));
        assert_eq!(fourcc(b"AV01"), Some("video/av01"));
        assert_eq!(fourcc(b"VP90"), Some("video/x-vnd.on2.vp9"));
        assert_eq!(base(0x1610), Some("audio/mp4a-latm"));
        assert_eq!(base(0x0055), Some("audio/mpeg"));
        assert_eq!(base(0x0008), Some("audio/vnd.dts"));
        assert_eq!(base(0xf1ac), Some("audio/flac"));
        let dolby = [0xb4, 0xd1, 0x00, 0x80, 0x5f, 0x6c, 0xbb, 0xea];
        assert_eq!(of_media_foundation(0xe06d_802c, 0xdb46, 0x11cf, dolby), Some("audio/ac3"));
        assert_eq!(of_media_foundation(0xa7fb_87af, 0x2d02, 0x42fb, [0; 8]), Some("audio/eac3"));
        assert_eq!(of_media_foundation(0x1234_5678, 0, 0, [0; 8]), None);
    }
}
