//! (stage 19) ASF files (`.wmv`, `.wma`, `.asf`): the header object's file properties say how long the file plays
//! (less its preroll), each stream's properties its kind and format (a `BITMAPINFOHEADER` after the encoded picture's
//! size, a `WAVEFORMATEX`), the header extension's extended stream properties a picture's time per frame.

use super::fourcc::{audio_mime, bitmap_info, u16_le, u32_le, u64_le, video_mime, wave_format};
use super::input::Input;
use super::{MediaProbe, ProbeOutcome, ProbedAudioTrack, plain_video};

/// The container's MIME type.
pub const MIME: &str = "video/x-ms-asf";
/// The header object's GUID: what an ASF file starts with.
pub const HEADER: [u8; 16] = guid(0x75B2_2630, 0x668E, 0x11CF, [0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C]);
const FILE_PROPERTIES: [u8; 16] = guid(0x8CAB_DCA1, 0xA947, 0x11CF, [0x8E, 0xE4, 0x00, 0xC0, 0x0C, 0x20, 0x53, 0x65]);
const STREAM_PROPERTIES: [u8; 16] = guid(0xB7DC_0791, 0xA9B7, 0x11CF, [0x8E, 0xE6, 0x00, 0xC0, 0x0C, 0x20, 0x53, 0x65]);
const HEADER_EXTENSION: [u8; 16] = guid(0x5FBF_03B5, 0xA92E, 0x11CF, [0x8E, 0xE3, 0x00, 0xC0, 0x0C, 0x20, 0x53, 0x65]);
const EXTENDED_STREAM_PROPERTIES: [u8; 16] =
    guid(0x14E6_A5CB, 0xC672, 0x4332, [0x83, 0x99, 0xA9, 0x69, 0x52, 0x06, 0x5B, 0x5A]);
const AUDIO: [u8; 16] = guid(0xF869_9E40, 0x5B4D, 0x11CF, [0xA8, 0xFD, 0x00, 0x80, 0x5F, 0x5C, 0x44, 0x2B]);
const VIDEO: [u8; 16] = guid(0xBC19_EFC0, 0x5B4D, 0x11CF, [0xA8, 0xFD, 0x00, 0x80, 0x5F, 0x5C, 0x44, 0x2B]);
/// The most of the header object read.
const MAX_HEADER: u64 = 1 << 20;

/// A GUID as the file stores it (its first three fields little-endian).
const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> [u8; 16] {
    let (a, b, c) = (a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes());
    [a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]
}

/// What the header's objects say.
#[derive(Default)]
struct Found {
    duration_ms: Option<i64>,
    /// The picture's stream number, size and codec.
    video: Option<(u16, i32, i32, Option<&'static str>)>,
    audio_tracks: Vec<ProbedAudioTrack>,
    /// Each stream's average time per frame (100 ns), by its number.
    frame_times: Vec<(u16, u64)>,
}

/// The objects one after another in `data` (the header's, its extension's), what they say put in `found`.
fn objects(data: &[u8], found: &mut Found, depth: u32) {
    let mut at = 0usize;
    // (An object's size is the file's word: the next one's place may be past the end, as far as a usize goes.)
    while let (Some(id), Some(size)) = (data.get(at..at.saturating_add(16)), u64_le(data, at.saturating_add(16))) {
        let Some(end) = usize::try_from(size).ok().and_then(|s| at.checked_add(s)).filter(|e| *e > at + 24) else {
            break;
        };
        let body = &data[at + 24..end.min(data.len())];
        if id == FILE_PROPERTIES {
            // (in 100 ns units; the preroll in ms, not played)
            let preroll = u64_le(body, 56).and_then(|p| i64::try_from(p).ok()).unwrap_or(0);
            let play = u64_le(body, 40).and_then(|p| i64::try_from(p / 10_000).ok());
            found.duration_ms = play.map(|p| p - preroll.min(p));
        } else if id == STREAM_PROPERTIES {
            let kind = body.get(..16).unwrap_or_default();
            let number = u16_le(body, 48).unwrap_or(0) & 0x7F;
            let specific_length = u32_le(body, 40).unwrap_or(0) as usize;
            let specific = body.get(54..54usize.saturating_add(specific_length)).unwrap_or_default();
            if kind == VIDEO && found.video.is_none() {
                // (the encoded picture's width and height, a flag, the format's size, then its BITMAPINFOHEADER)
                let encoded = (u32_le(specific, 0).unwrap_or(0) as i32, u32_le(specific, 4).unwrap_or(0) as i32);
                let format = specific.get(11..).unwrap_or_default();
                let (w, h, fourcc) = bitmap_info(format).unwrap_or((encoded.0, encoded.1, [0; 4]));
                found.video = Some((number, w, h, video_mime(fourcc)));
            } else if kind == AUDIO {
                let format = wave_format(specific);
                found.audio_tracks.push(ProbedAudioTrack {
                    mime_type: format.and_then(|f| audio_mime(f.0)).map(Into::into),
                    channels: format.map(|f| i32::from(f.1)).filter(|c| *c > 0),
                    sample_rate: format.and_then(|f| i32::try_from(f.2).ok()).filter(|r| *r > 0),
                    ..ProbedAudioTrack::default()
                });
            }
        } else if id == HEADER_EXTENSION && depth == 0 {
            // (two reserved fields, the extension's size, then its objects)
            objects(body.get(22..).unwrap_or_default(), found, depth + 1);
        } else if id == EXTENDED_STREAM_PROPERTIES
            && let (Some(number), Some(time)) = (u16_le(body, 48), u64_le(body, 52))
        {
            found.frame_times.push((number & 0x7F, time));
        }
        at = end;
    }
}

/// Looks into an ASF file (its first 16 bytes the header object's GUID).
pub fn read(input: &mut Input) -> ProbeOutcome {
    let head = input.read(0, 30);
    let Some(size) = u64_le(&head, 16) else { return ProbeOutcome::Unreadable };
    let header = input.read(30, size.saturating_sub(30).min(MAX_HEADER));
    let mut found = Found::default();
    objects(&header, &mut found, 0);
    if found.video.is_none() && found.audio_tracks.is_empty() {
        return ProbeOutcome::Unknown;
    }
    let video = found.video.map(|(number, w, h, mime)| {
        let time = found.frame_times.iter().find(|t| t.0 == number).map(|t| t.1).filter(|t| *t > 0);
        plain_video(input, mime, w, h, time.map(|t| (1e7 / t as f64) as f32))
    });
    ProbeOutcome::Known(MediaProbe {
        duration_ms: found.duration_ms.filter(|ms| *ms > 0),
        mime_type: Some(MIME.into()),
        video,
        audio_tracks: found.audio_tracks,
        subtitle_tracks: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (Found by fuzzing, `media_probe`) An object whose size takes the next one's place to the end of what a usize
    /// holds: the objects end there, no overflow.
    #[test]
    fn an_object_as_long_as_a_usize_goes_ends_the_objects() {
        for size in [u64::MAX, u64::MAX - 5, usize::MAX as u64 - 20] {
            let mut data = FILE_PROPERTIES.to_vec();
            data.extend_from_slice(&size.to_le_bytes());
            data.extend_from_slice(&[0; 80]);
            let mut found = Found::default();
            objects(&data, &mut found, 0);
            assert_eq!(found.duration_ms, Some(0));
        }
    }
}
