//! (stage 19) AVI files (RIFF `AVI `, OpenDML's `AVIX` parts after it): the header list (`hdrl`) says it all — the
//! main header (`avih`: frames, size), each stream's header (`strh`: its kind, its clock, its length) and format
//! (`strf`: a `BITMAPINFOHEADER` or a `WAVEFORMATEX`), its name (`strn`), OpenDML's count of all the frames
//! (`odml`/`dmlh`). Nothing of the movie itself is read.

use super::fourcc::{audio_mime, bitmap_info, u32_le, video_mime, wave_format};
use super::input::Input;
use super::{MediaProbe, ProbeOutcome, ProbedAudioTrack, plain_video, text};

/// As Media3 names the container.
pub const MIME: &str = "video/x-msvideo";
/// The most of the header list read (its index of OpenDML's parts, `JUNK` to pad it, and the streams' headers fit).
const MAX_HEADER: u64 = 1 << 20;

/// A stream's header and format.
#[derive(Default)]
struct Stream {
    kind: [u8; 4],
    handler: [u8; 4],
    scale: u32,
    rate: u32,
    length: u32,
    format: Vec<u8>,
    name: Option<String>,
}

impl Stream {
    /// How long it lasts, in ms, where its header says.
    fn duration_ms(&self) -> Option<i64> {
        (self.rate > 0 && self.scale > 0 && self.length > 0)
            .then(|| {
                // (u128: three u32s multiplied)
                (u128::from(self.length) * u128::from(self.scale) * 1000 + u128::from(self.rate) / 2)
                    / u128::from(self.rate)
            })
            .and_then(|ms| i64::try_from(ms).ok())
    }
}

/// The chunks of a RIFF list's body: their ids and bodies (each padded to an even length).
fn chunks(body: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let id: [u8; 4] = body.get(at..at + 4)?.try_into().ok()?;
        let size = u32_le(body, at + 4)? as usize;
        let start = at + 8;
        let end = start.checked_add(size)?.min(body.len());
        at = end + (size & 1);
        Some((id, &body[start..end]))
    })
}

/// Looks into an AVI file (its first 12 bytes said RIFF … `AVI `).
pub fn read(input: &mut Input) -> ProbeOutcome {
    // The header list: the first chunk after the RIFF header, as every writer puts it.
    let head = input.read(12, 12);
    if head.get(..4) != Some(b"LIST") || head.get(8..12) != Some(b"hdrl") {
        return ProbeOutcome::Unreadable;
    }
    let Some(size) = u32_le(&head, 4) else { return ProbeOutcome::Unreadable };
    let list = input.read(24, (u64::from(size).saturating_sub(4)).min(MAX_HEADER));
    let (mut micros_per_frame, mut total_frames, mut size) = (0u32, 0u32, (0, 0));
    let mut streams = Vec::new();
    for (id, body) in chunks(&list) {
        match &id {
            b"avih" => {
                micros_per_frame = u32_le(body, 0).unwrap_or(0);
                total_frames = u32_le(body, 16).unwrap_or(0);
                size = (u32_le(body, 32).unwrap_or(0) as i32, u32_le(body, 36).unwrap_or(0) as i32);
            }
            b"LIST" if body.get(..4) == Some(b"strl") => {
                let mut s = Stream::default();
                for (id, body) in chunks(&body[4..]) {
                    match &id {
                        b"strh" if body.len() >= 36 => {
                            s.kind = body[..4].try_into().unwrap_or_default();
                            s.handler = body[4..8].try_into().unwrap_or_default();
                            s.scale = u32_le(body, 20).unwrap_or(0);
                            s.rate = u32_le(body, 24).unwrap_or(0);
                            s.length = u32_le(body, 32).unwrap_or(0);
                        }
                        b"strf" => s.format = body.to_vec(),
                        b"strn" => s.name = text(body),
                        _ => {}
                    }
                }
                streams.push(s);
            }
            // (OpenDML: the frames of every part, where the main header counts the first part's)
            b"LIST" if body.get(..4) == Some(b"odml") => {
                for (id, body) in chunks(&body[4..]) {
                    if &id == b"dmlh"
                        && let Some(all) = u32_le(body, 0).filter(|n| *n > total_frames)
                    {
                        total_frames = all;
                    }
                }
            }
            _ => {}
        }
    }
    let video = streams.iter().find(|s| &s.kind == b"vids");
    let audio: Vec<&Stream> = streams.iter().filter(|s| &s.kind == b"auds").collect();
    if video.is_none() && audio.is_empty() {
        return ProbeOutcome::Unknown;
    }
    let by_frames = (micros_per_frame > 0 && total_frames > 0)
        .then(|| (u64::from(total_frames) * u64::from(micros_per_frame) + 500) / 1000)
        .and_then(|ms| i64::try_from(ms).ok());
    // (a picture's length is the file's; without one, the longest sound's)
    let duration_ms = match video {
        Some(v) => v.duration_ms().max(by_frames),
        None => audio.iter().filter_map(|a| a.duration_ms()).max(),
    };
    let video = video.map(|v| {
        let (width, height, fourcc) = bitmap_info(&v.format).unwrap_or((size.0, size.1, v.handler));
        let mime = video_mime(fourcc).or_else(|| video_mime(v.handler));
        let frame_rate = (v.scale > 0 && v.rate > 0).then_some(v.rate as f32 / v.scale as f32);
        let frame_rate = frame_rate.or_else(|| (micros_per_frame > 0).then_some(1e6 / micros_per_frame as f32));
        plain_video(input, mime, width, height, frame_rate)
    });
    let audio_tracks = audio
        .iter()
        .map(|a| {
            let format = wave_format(&a.format);
            ProbedAudioTrack {
                mime_type: format.and_then(|f| audio_mime(f.0)).map(Into::into),
                channels: format.map(|f| i32::from(f.1)).filter(|c| *c > 0),
                sample_rate: format.and_then(|f| i32::try_from(f.2).ok()).filter(|r| *r > 0),
                language: None,
                label: a.name.clone(),
                is_default: false,
            }
        })
        .collect();
    ProbeOutcome::Known(MediaProbe {
        duration_ms: duration_ms.filter(|ms| *ms > 0),
        mime_type: Some(MIME.into()),
        video,
        audio_tracks,
        subtitle_tracks: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (Found by fuzzing, `media_probe`) A stream header's largest length and scale: its duration without an
    /// overflow, or none where it is past an i64's milliseconds.
    #[test]
    fn the_largest_stream_headers_have_a_duration() {
        let s = |rate| Stream { scale: u32::MAX, rate, length: u32::MAX, ..Stream::default() };
        assert_eq!(s(u32::MAX).duration_ms(), Some(u32::MAX as i64 * 1000));
        assert_eq!(s(1).duration_ms(), None);
        assert_eq!(Stream { scale: 1, rate: 25, length: 50, ..Stream::default() }.duration_ms(), Some(2000));
    }
}
