//! (stage 19) FLV files: the script tag `onMetaData` most writers put first says how long the file lasts and its
//! picture's size; the first audio and video tags say their codecs; without the metadata the last tag's time (the end
//! of the file says where it starts) is how long it lasts.

use super::codec;
use super::input::Input;
use super::{MediaProbe, ProbeOutcome, ProbedAudioTrack, plain_video};

/// As Media3 names the container.
pub const MIME: &str = "video/x-flv";
/// How many tags are looked into for the first of each kind.
const TAGS: usize = 64;
/// The most of a tag read.
const MAX_TAG: u64 = 64 * 1024;

/// What `onMetaData` says.
#[derive(Default, Debug)]
struct Metadata {
    duration: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
    frame_rate: Option<f64>,
    video_data_rate: Option<f64>,
}

/// AMF0 values, as far as `onMetaData` needs them: a number's value, the end of anything else.
struct Amf<'a> {
    b: &'a [u8],
    at: usize,
    depth: u32,
}

impl Amf<'_> {
    fn u16(&mut self) -> Option<usize> {
        let v = u16::from_be_bytes(self.b.get(self.at..self.at + 2)?.try_into().ok()?);
        self.at += 2;
        Some(usize::from(v))
    }

    fn u32(&mut self) -> Option<usize> {
        let v = u32::from_be_bytes(self.b.get(self.at..self.at + 4)?.try_into().ok()?);
        self.at += 4;
        usize::try_from(v).ok()
    }

    fn string(&mut self) -> Option<&[u8]> {
        let n = self.u16()?;
        let s = self.b.get(self.at..self.at + n)?;
        self.at += n;
        Some(s)
    }

    /// A value; a number's given back.
    fn value(&mut self, meta: &mut Metadata, key: &[u8]) -> Option<Option<f64>> {
        // (arrays and objects nested no deeper than this: a damaged file's can't run the stack out)
        if self.depth > 8 {
            return None;
        }
        let kind = *self.b.get(self.at)?;
        self.at += 1;
        Some(match kind {
            0x00 => {
                let v = f64::from_be_bytes(self.b.get(self.at..self.at + 8)?.try_into().ok()?);
                self.at += 8;
                Some(v)
            }
            0x01 => {
                self.at += 1;
                None
            }
            0x02 => {
                self.string()?;
                None
            }
            0x03 | 0x08 => {
                if kind == 0x08 {
                    self.u32()?;
                }
                self.properties(meta, key == b"onMetaData" || self.depth == 0)?;
                None
            }
            0x05 | 0x06 | 0x0D => None,
            0x0A => {
                let n = self.u32()?.min(1 << 16);
                self.depth += 1;
                for _ in 0..n {
                    self.value(meta, b"")?;
                }
                self.depth -= 1;
                None
            }
            0x0B => {
                self.at += 10;
                None
            }
            0x0C => {
                let n = self.u32()?;
                self.at = self.at.checked_add(n)?;
                None
            }
            _ => return None,
        })
    }

    /// An object's properties to its end marker; those of `onMetaData` kept.
    fn properties(&mut self, meta: &mut Metadata, keep: bool) -> Option<()> {
        if self.depth > 8 {
            return None;
        }
        self.depth += 1;
        loop {
            let key = self.string()?.to_vec();
            if key.is_empty() && self.b.get(self.at) == Some(&0x09) {
                self.at += 1;
                break;
            }
            let v = self.value(meta, &key)?;
            if keep && let Some(v) = v.filter(|v| v.is_finite() && *v > 0.0) {
                match key.as_slice() {
                    b"duration" => meta.duration = Some(v),
                    b"width" => meta.width = Some(v),
                    b"height" => meta.height = Some(v),
                    b"framerate" => meta.frame_rate = Some(v),
                    b"videodatarate" => meta.video_data_rate = Some(v),
                    _ => {}
                }
            }
        }
        self.depth -= 1;
        Some(())
    }
}

/// `onMetaData`'s values in a script tag's body.
fn metadata(body: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let mut amf = Amf { b: body, at: 0, depth: 0 };
    // ("onMetaData", then its array)
    if amf.value(&mut meta, b"").is_some() && body.get(3..13) == Some(b"onMetaData") {
        let _ = amf.value(&mut meta, b"onMetaData");
    }
    meta
}

/// A tag's header at `at`: its kind, its body's size, its time (ms).
fn tag(input: &mut Input, at: u64) -> Option<(u8, u64, i64)> {
    let h = input.read(at, 11);
    let h = h.get(..11)?;
    let kind = h[0] & 0x1F;
    let size = u64::from(u32::from_be_bytes([0, h[1], h[2], h[3]]));
    let time = i64::from(u32::from_be_bytes([h[7], h[4], h[5], h[6]]));
    Some((kind, size, time))
}

/// Looks into an FLV file (its first bytes `FLV`).
pub fn read(input: &mut Input) -> ProbeOutcome {
    let head = input.read(0, 9);
    let Some(offset) = head.get(5..9).map(|b| u64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))) else {
        return ProbeOutcome::Unreadable;
    };
    let mut meta = Metadata::default();
    let (mut audio, mut video): (Option<Vec<u8>>, Option<Vec<u8>>) = (None, None);
    let mut first_time = None;
    let mut at = offset + 4;
    for _ in 0..TAGS {
        let Some((kind, size, time)) = tag(input, at) else { break };
        let body = at + 11;
        match kind {
            8 | 9 => {
                first_time = first_time.or(Some(time));
                let slot = if kind == 8 { &mut audio } else { &mut video };
                // (an AVC's first tag is its decoder's configuration: the one kept)
                if slot.is_none() {
                    *slot = Some(input.read(body, size.min(MAX_TAG)));
                }
            }
            18 => meta = metadata(&input.read(body, size.min(MAX_TAG))),
            _ => {}
        }
        if audio.is_some() && video.is_some() && meta.duration.is_some() {
            break;
        }
        at = body + size + 4;
        if at >= input.len() {
            break;
        }
    }
    let flags = head.get(4).copied().unwrap_or(0);
    if audio.is_none() && video.is_none() && flags & 5 == 0 {
        return ProbeOutcome::Unknown;
    }
    // Without the metadata's: the last tag's time (the size of the tag before it ends the file).
    let duration_ms = meta.duration.map(|s| (s * 1000.0).round() as i64).or_else(|| {
        let len = input.len();
        let last = input.read(len.checked_sub(4)?, 4);
        let size = u64::from(u32::from_be_bytes(last.try_into().ok()?));
        let (_, _, time) = tag(input, len.checked_sub(4 + size)?)?;
        Some(time - first_time.unwrap_or(0))
    });
    let video = video.map(|v| {
        let (mime, config) = video_codec(&v);
        let size = config.size.map(|(w, h)| (w as i32, h as i32));
        let width = meta.width.map(|w| w as i32).or(size.map(|s| s.0)).unwrap_or(0);
        let height = meta.height.map(|h| h as i32).or(size.map(|s| s.1)).unwrap_or(0);
        let rate = meta.frame_rate.map(|r| r as f32).or(config.frame_rate);
        let mut probed = plain_video(input, mime, width, height, rate);
        probed.bitrate = meta.video_data_rate.map(|kbps| (kbps * 1000.0).round() as i64);
        probed.codecs = config.codecs;
        probed.bit_depth = config.bit_depth;
        probed
    });
    let audio_tracks = audio.map(|a| audio_track(&a)).into_iter().collect();
    ProbeOutcome::Known(MediaProbe {
        duration_ms: duration_ms.filter(|ms| *ms > 0),
        mime_type: Some(MIME.into()),
        video,
        audio_tracks,
        subtitle_tracks: Vec::new(),
    })
}

/// A video tag's codec (the enhanced FLV's FourCC too), and what an AVC or HEVC configuration says.
fn video_codec(tag: &[u8]) -> (Option<&'static str>, codec::VideoConfig) {
    let Some(&first) = tag.first() else { return (None, codec::VideoConfig::default()) };
    if first & 0x80 != 0 {
        // (enhanced FLV: a packet type, then the FourCC, then for a sequence start the record)
        let fourcc = tag.get(1..5).unwrap_or_default();
        let record = tag.get(5..).unwrap_or_default();
        return match fourcc {
            b"avc1" => (Some("video/avc"), codec::avc("avc1", record)),
            b"hvc1" => (Some("video/hevc"), codec::hevc("hvc1", record)),
            b"av01" => (Some("video/av01"), codec::av1(record)),
            b"vp09" => (Some("video/x-vnd.on2.vp9"), codec::VideoConfig::default()),
            _ => (None, codec::VideoConfig::default()),
        };
    }
    let record = tag.get(5..).unwrap_or_default();
    match first & 0x0F {
        2 => (Some("video/x-flv"), codec::VideoConfig::default()),
        4 | 5 => (Some("video/x-vnd.on2.vp6"), codec::VideoConfig::default()),
        7 if tag.get(1) == Some(&0) => (Some("video/avc"), codec::avc("avc1", record)),
        7 => (Some("video/avc"), codec::VideoConfig::default()),
        12 if tag.get(1) == Some(&0) => (Some("video/hevc"), codec::hevc("hvc1", record)),
        12 => (Some("video/hevc"), codec::VideoConfig::default()),
        _ => (None, codec::VideoConfig::default()),
    }
}

/// An audio tag's sound: its codec, its rate and channels as its first byte says (AAC's own configuration's).
fn audio_track(tag: &[u8]) -> ProbedAudioTrack {
    let Some(&first) = tag.first() else { return ProbedAudioTrack::default() };
    let format = first >> 4;
    let mime = match format {
        0 | 3 => Some("audio/raw"),
        2 | 14 => Some("audio/mpeg"),
        7 => Some("audio/g711-alaw"),
        8 => Some("audio/g711-mlaw"),
        10 => Some("audio/mp4a-latm"),
        _ => None,
    };
    let mut rate = [5_512, 11_025, 22_050, 44_100][usize::from(first >> 2 & 3)];
    let mut channels = if first & 1 == 1 { 2 } else { 1 };
    if format == 14 {
        rate = 8_000;
    }
    // (AAC's configuration, after its packet type 0, says what it really is)
    if format == 10 && tag.get(1) == Some(&0) {
        let (shape_channels, shape_rate) = codec::aac(tag.get(2..).unwrap_or_default());
        rate = shape_rate.unwrap_or(rate);
        channels = shape_channels.unwrap_or(channels);
    }
    ProbedAudioTrack {
        mime_type: mime.map(Into::into),
        channels: Some(channels),
        sample_rate: Some(rate),
        ..ProbedAudioTrack::default()
    }
}
