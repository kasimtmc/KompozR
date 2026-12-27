//! HLS's MPEG-2 transport stream segments remuxed into fragmented MP4, what Media Source Extensions take (Chrome's and
//! Firefox's take no transport streams; hls.js remuxes them the same way for Nucleus's web module): H.264 video, AAC
//! (ADTS) and MP3 audio, and timed ID3 (carried on as `emsg` boxes). Each segment is remuxed on its own — an
//! initialization segment and one fragment — its times moved so that it starts where the playlist places it (`start_us`),
//! its tracks kept in sync with each other. Packed audio segments (raw ADTS with an ID3 tag giving their time) the
//! same way.

use kompoz_media_engine::TrackType;
use kompoz_media_engine::mp4::{
    self, AAC_FREQUENCIES, Codec, Emsg, ID3_EMSG_SCHEME, Sample, TrackConfig, TrackRun, avc_config,
};
use std::collections::BTreeMap;

const PACKET: usize = 188;
const STREAM_H264: u8 = 0x1b;
const STREAM_H265: u8 = 0x24;
const STREAM_AAC: u8 = 0x0f;
const STREAM_MP3: [u8; 2] = [0x03, 0x04];
const STREAM_ID3: u8 = 0x15;
const CLOCK: u64 = 90_000;

/// One PES packet: its payload and its times (90 kHz).
struct Pes {
    pts: Option<u64>,
    dts: Option<u64>,
    data: Vec<u8>,
}

/// The elementary streams of a transport stream, by kind.
#[derive(Default)]
struct Demuxed {
    video: Vec<Pes>,
    audio: Vec<Pes>,
    audio_type: u8,
    id3: Vec<Pes>,
    unsupported: Option<&'static str>,
}

fn demux(ts: &[u8]) -> Result<Demuxed, String> {
    let start = ts.iter().position(|b| *b == 0x47).ok_or("TS: no sync byte")?;
    let mut pmt_pid: Option<u16> = None;
    let mut kinds: BTreeMap<u16, u8> = BTreeMap::new();
    let mut open: BTreeMap<u16, Pes> = BTreeMap::new();
    let mut out = Demuxed::default();
    let finish = |pid: u16, pes: Pes, kinds: &BTreeMap<u16, u8>, out: &mut Demuxed| match kinds.get(&pid) {
        Some(&STREAM_H264) => out.video.push(pes),
        Some(&t) if t == STREAM_AAC || STREAM_MP3.contains(&t) => {
            out.audio_type = t;
            out.audio.push(pes);
        }
        Some(&STREAM_ID3) => out.id3.push(pes),
        _ => {}
    };
    for packet in ts[start..].as_chunks::<PACKET>().0 {
        if packet[0] != 0x47 {
            return Err("TS: lost sync".into());
        }
        let pusi = packet[1] & 0x40 != 0;
        let pid = (u16::from(packet[1] & 0x1f) << 8) | u16::from(packet[2]);
        let adaptation = (packet[3] >> 4) & 3;
        let mut at = 4;
        if adaptation & 2 != 0 {
            at += 1 + packet[4] as usize;
        }
        if adaptation & 1 == 0 || at >= PACKET {
            continue;
        }
        let payload = &packet[at..];
        if pid == 0 {
            // PAT: the first program's PMT.
            let section = &payload[if pusi { 1 + payload[0] as usize } else { 0 }..];
            if section.len() >= 12 {
                pmt_pid = Some((u16::from(section[10] & 0x1f) << 8) | u16::from(section[11]));
            }
        } else if Some(pid) == pmt_pid {
            let section = &payload[if pusi { 1 + payload[0] as usize } else { 0 }..];
            if section.len() < 12 {
                continue;
            }
            let length = ((usize::from(section[1] & 0x0f) << 8) | usize::from(section[2])) + 3;
            let info = (usize::from(section[10] & 0x0f) << 8) | usize::from(section[11]);
            let mut i = 12 + info;
            let end = length.saturating_sub(4).min(section.len());
            while i + 5 <= end {
                let kind = section[i];
                let es_pid = (u16::from(section[i + 1] & 0x1f) << 8) | u16::from(section[i + 2]);
                let es_info = (usize::from(section[i + 3] & 0x0f) << 8) | usize::from(section[i + 4]);
                if kind == STREAM_H265 {
                    out.unsupported = Some("H.265 in a transport stream");
                }
                kinds.insert(es_pid, kind);
                i += 5 + es_info;
            }
        } else if kinds.contains_key(&pid) {
            if pusi {
                if let Some(done) = open.remove(&pid) {
                    finish(pid, done, &kinds, &mut out);
                }
                if payload.len() < 9 || payload[..3] != [0, 0, 1] {
                    continue;
                }
                let flags = payload[7];
                let header = 9 + payload[8] as usize;
                let pts = (flags & 0x80 != 0).then(|| timestamp(&payload[9..]));
                let dts = (flags & 0x40 != 0).then(|| timestamp(&payload[14..]));
                let data = payload.get(header..).unwrap_or(&[]).to_vec();
                open.insert(pid, Pes { pts, dts, data });
            } else if let Some(pes) = open.get_mut(&pid) {
                pes.data.extend_from_slice(payload);
            }
        }
    }
    for (pid, pes) in std::mem::take(&mut open) {
        finish(pid, pes, &kinds, &mut out);
    }
    Ok(out)
}

/// A PES time (33 bits in 5 bytes).
fn timestamp(b: &[u8]) -> u64 {
    if b.len() < 5 {
        return 0;
    }
    (u64::from(b[0] & 0x0e) << 29)
        | (u64::from(b[1]) << 22)
        | (u64::from(b[2] & 0xfe) << 14)
        | (u64::from(b[3]) << 7)
        | (u64::from(b[4]) >> 1)
}

/// The NAL units of an Annex B byte stream, start codes removed.
fn nal_units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (n, &s) in starts.iter().enumerate() {
        let mut end = starts.get(n + 1).map_or(data.len(), |next| next - 3);
        while end > s && data[end - 1] == 0 {
            end -= 1;
        }
        if end > s {
            out.push(&data[s..end]);
        }
    }
    out
}

/// Exp-Golomb reading of an SPS (emulation prevention bytes removed first).
struct Bits {
    data: Vec<u8>,
    at: usize,
}

impl Bits {
    fn new(nal: &[u8]) -> Bits {
        let mut data = Vec::with_capacity(nal.len());
        let mut zeros = 0;
        for &b in nal {
            if zeros >= 2 && b == 3 {
                zeros = 0;
                continue;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            data.push(b);
        }
        Bits { data, at: 0 }
    }
    fn bit(&mut self) -> u32 {
        let b = self.data.get(self.at / 8).map_or(0, |b| (b >> (7 - self.at % 8)) & 1);
        self.at += 1;
        u32::from(b)
    }
    fn bits(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |acc, _| (acc << 1) | self.bit())
    }
    fn ue(&mut self) -> u32 {
        let mut zeros = 0;
        while self.bit() == 0 && zeros < 32 {
            zeros += 1;
        }
        ((1u64 << zeros) - 1 + u64::from(self.bits(zeros))) as u32
    }
    fn se(&mut self) -> i32 {
        let v = self.ue();
        if v % 2 == 1 { v.div_ceil(2) as i32 } else { -((v / 2) as i32) }
    }
}

/// The picture size an SPS gives (its cropping applied).
fn sps_size(sps: &[u8]) -> (u16, u16) {
    let mut b = Bits::new(&sps[1..]);
    let profile = b.bits(8);
    b.bits(16);
    b.ue();
    let mut chroma = 1;
    if [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135].contains(&profile) {
        chroma = b.ue();
        if chroma == 3 {
            b.bit();
        }
        b.ue();
        b.ue();
        b.bit();
        if b.bit() == 1 {
            for i in 0..if chroma == 3 { 12 } else { 8 } {
                if b.bit() == 1 {
                    let size = if i < 6 { 16 } else { 64 };
                    let (mut last, mut next) = (8i32, 8i32);
                    for _ in 0..size {
                        if next != 0 {
                            next = (last + b.se() + 256) % 256;
                        }
                        if next != 0 {
                            last = next;
                        }
                    }
                }
            }
        }
    }
    b.ue();
    let poc = b.ue();
    if poc == 0 {
        b.ue();
    } else if poc == 1 {
        b.bit();
        b.se();
        b.se();
        for _ in 0..b.ue() {
            b.se();
        }
    }
    b.ue();
    b.bit();
    let width_mbs = b.ue() + 1;
    let height_units = b.ue() + 1;
    let frame_mbs_only = b.bit();
    if frame_mbs_only == 0 {
        b.bit();
    }
    b.bit();
    let (mut crop_l, mut crop_r, mut crop_t, mut crop_b) = (0, 0, 0, 0);
    if b.bit() == 1 {
        crop_l = b.ue();
        crop_r = b.ue();
        crop_t = b.ue();
        crop_b = b.ue();
    }
    let (sub_w, sub_h) = match chroma {
        0 | 3 => (1, 1),
        2 => (2, 1),
        _ => (2, 2),
    };
    let height_mul = 2 - frame_mbs_only;
    let w = width_mbs * 16 - sub_w * (crop_l + crop_r);
    let h = height_units * 16 * height_mul - sub_h * height_mul * (crop_t + crop_b);
    (w.min(u32::from(u16::MAX)) as u16, h.min(u32::from(u16::MAX)) as u16)
}

/// An ADTS frame's header: (object type, frequency index, channels, header length, frame length).
fn adts(b: &[u8]) -> Option<(u8, u8, u8, usize, usize)> {
    if b.len() < 7 || b[0] != 0xff || b[1] & 0xf0 != 0xf0 {
        return None;
    }
    let protection_absent = b[1] & 1;
    let object = ((b[2] >> 6) & 3) + 1;
    let frequency = (b[2] >> 2) & 0x0f;
    let channels = ((b[2] & 1) << 2) | (b[3] >> 6);
    let length = (usize::from(b[3] & 3) << 11) | (usize::from(b[4]) << 3) | usize::from(b[5] >> 5);
    let header = if protection_absent == 1 { 7 } else { 9 };
    (length >= header).then_some((object, frequency, channels, header, length))
}

/// An MPEG audio frame's header: (sample rate, samples per frame, channels, frame length).
fn mpeg_audio(b: &[u8]) -> Option<(u32, u32, u16, usize)> {
    if b.len() < 4 || b[0] != 0xff || b[1] & 0xe0 != 0xe0 {
        return None;
    }
    let version = (b[1] >> 3) & 3; // 3: MPEG-1, 2: MPEG-2, 0: MPEG-2.5
    let layer = (b[1] >> 1) & 3; // 1: III, 2: II, 3: I
    let bitrate_index = (b[2] >> 4) as usize;
    let rate_index = ((b[2] >> 2) & 3) as usize;
    let padding = u32::from((b[2] >> 1) & 1);
    let channels = if b[3] >> 6 == 3 { 1 } else { 2 };
    if version == 1 || layer == 0 || bitrate_index == 0 || bitrate_index == 15 || rate_index == 3 {
        return None;
    }
    let rates = match version {
        3 => [44100, 48000, 32000],
        2 => [22050, 24000, 16000],
        _ => [11025, 12000, 8000],
    };
    let rate = rates[rate_index];
    const V1_L3: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const V1_L2: [u32; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384];
    const V1_L1: [u32; 15] = [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448];
    const V2_L1: [u32; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256];
    const V2_L23: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let kbps = match (version == 3, layer) {
        (true, 1) => V1_L3[bitrate_index],
        (true, 2) => V1_L2[bitrate_index],
        (true, _) => V1_L1[bitrate_index],
        (false, 3) => V2_L1[bitrate_index],
        (false, _) => V2_L23[bitrate_index],
    } * 1000;
    let (samples, length) = match layer {
        3 => (384, ((12 * kbps / rate + padding) * 4) as usize),
        2 => (1152, (144 * kbps / rate + padding) as usize),
        _ => {
            let s = if version == 3 { 1152 } else { 576 };
            (s, (s / 8 * kbps / rate + padding) as usize)
        }
    };
    (length > 4).then_some((rate, samples, channels, length))
}

/// One video access unit.
struct Picture {
    dts: u64,
    pts: u64,
    key: bool,
    data: Vec<u8>,
}

/// A transport stream segment remuxed into an initialization segment followed by one fragment (and its timed ID3 as
/// `emsg` boxes ahead of it), its earliest time placed at `start_us`.
pub fn remux(ts: &[u8], start_us: i64) -> Result<Vec<u8>, String> {
    let d = demux(ts)?;
    if let Some(what) = d.unsupported
        && d.video.is_empty()
    {
        return Err(format!("TS: {what} can't be played here"));
    }
    // Video access units, their parameter sets kept for the codec data.
    let mut sps: Option<Vec<u8>> = None;
    let mut pps: Vec<Vec<u8>> = Vec::new();
    let mut pictures: Vec<Picture> = Vec::new();
    for pes in &d.video {
        let mut data = Vec::new();
        let mut key = false;
        for nal in nal_units(&pes.data) {
            match nal[0] & 0x1f {
                7 => {
                    sps.get_or_insert_with(|| nal.to_vec());
                }
                8 => {
                    if !pps.iter().any(|p| p == nal) {
                        pps.push(nal.to_vec());
                    }
                }
                9 => continue,
                5 => key = true,
                _ => {}
            }
            data.extend_from_slice(&(nal.len() as u32).to_be_bytes());
            data.extend_from_slice(nal);
        }
        let Some(pts) = pes.pts else { continue };
        if data.is_empty() {
            continue;
        }
        pictures.push(Picture { dts: pes.dts.unwrap_or(pts), pts, key, data });
    }
    // Audio frames, each with its time.
    let mut frames: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut audio: Option<(Codec, u32, u16)> = None; // codec, rate, channels
    for pes in &d.audio {
        let Some(mut time) = pes.pts else { continue };
        let mut at = 0;
        while at < pes.data.len() {
            let rest = &pes.data[at..];
            if d.audio_type == STREAM_AAC {
                let Some((object, frequency, channels, header, length)) = adts(rest) else {
                    at += 1;
                    continue;
                };
                let Some(&rate) = AAC_FREQUENCIES.get(frequency as usize) else {
                    at += 1;
                    continue;
                };
                audio.get_or_insert((
                    Codec::Aac { config: mp4::aac_config(object, frequency, channels) },
                    rate,
                    u16::from(channels),
                ));
                frames.push((time, rest[header..length.min(rest.len())].to_vec()));
                time += 1024 * CLOCK / u64::from(rate);
                at += length;
            } else {
                let Some((rate, samples, channels, length)) = mpeg_audio(rest) else {
                    at += 1;
                    continue;
                };
                audio.get_or_insert((Codec::Mp3, rate, channels));
                frames.push((time, rest[..length.min(rest.len())].to_vec()));
                time += u64::from(samples) * CLOCK / u64::from(rate);
                at += length;
            }
        }
    }
    if pictures.is_empty() && frames.is_empty() {
        return Err(match d.unsupported {
            Some(what) => format!("TS: {what} can't be played here"),
            None => "TS: no H.264, AAC or MP3 in the segment".into(),
        });
    }
    // The segment's origin: its earliest decode time (the video's, else the audio's), placed at start_us.
    let origin = pictures.iter().map(|p| p.dts).chain(frames.iter().map(|f| f.0)).min().unwrap_or(0);
    let start = (start_us.max(0) as u64) * CLOCK / 1_000_000;
    let shift = |t: u64| start + t.saturating_sub(origin);
    let mut tracks = Vec::new();
    let mut runs = Vec::new();
    if let Some(sps) = &sps
        && !pictures.is_empty()
    {
        let (width, height) = sps_size(sps);
        let pps: Vec<&[u8]> = pps.iter().map(Vec::as_slice).collect();
        tracks.push(TrackConfig {
            id: 1,
            kind: TrackType::VIDEO,
            timescale: CLOCK as u32,
            width,
            height,
            channels: 0,
            sample_rate: 0,
            codec: Codec::Avc { config: avc_config(sps, &pps) },
            language: "und".into(),
            rotation_degrees: 0,
            colour: None,
            edit_media_time: None,
        });
        let mut samples = Vec::new();
        for (i, p) in pictures.iter().enumerate() {
            let next = pictures.get(i + 1).map_or_else(
                || p.dts + pictures.get(i.wrapping_sub(1)).map_or(3000, |q| p.dts.saturating_sub(q.dts).max(1)),
                |n| n.dts,
            );
            samples.push(Sample {
                duration: next.saturating_sub(p.dts) as u32,
                key: p.key,
                composition_offset: p.pts as i64 as i32 - p.dts as i64 as i32,
                data: p.data.clone(),
            });
        }
        runs.push(TrackRun { track_id: 1, base_decode_time: shift(pictures[0].dts), samples });
    }
    if let Some((codec, rate, channels)) = audio
        && !frames.is_empty()
    {
        let id = tracks.len() as u32 + 1;
        let per_frame = |i: usize| match frames.get(i + 1) {
            Some(n) => n.0.saturating_sub(frames[i].0),
            None => frames.get(i.wrapping_sub(1)).map_or(1920, |p| frames[i].0.saturating_sub(p.0)),
        };
        let samples = (0..frames.len())
            .map(|i| Sample {
                duration: (per_frame(i) * u64::from(rate) / CLOCK) as u32,
                key: true,
                composition_offset: 0,
                data: frames[i].1.clone(),
            })
            .collect();
        tracks.push(TrackConfig {
            id,
            kind: TrackType::AUDIO,
            timescale: rate,
            width: 0,
            height: 0,
            channels,
            sample_rate: rate,
            codec,
            language: "und".into(),
            rotation_degrees: 0,
            colour: None,
            edit_media_time: None,
        });
        runs.push(TrackRun { track_id: id, base_decode_time: shift(frames[0].0) * u64::from(rate) / CLOCK, samples });
    }
    let mut out = mp4::init_segment(&tracks);
    for pes in &d.id3 {
        if let Some(pts) = pes.pts {
            out.extend(mp4::emsg(&id3_event(shift(pts), CLOCK as u32, &pes.data)));
        }
    }
    out.extend(mp4::fragment(1, &runs));
    Ok(out)
}

fn id3_event(time: u64, timescale: u32, tag: &[u8]) -> Emsg {
    Emsg {
        scheme_id_uri: ID3_EMSG_SCHEME.into(),
        value: String::new(),
        timescale,
        presentation_time: time,
        relative: false,
        duration: 0,
        id: 0,
        message: tag.to_vec(),
    }
}

/// A packed audio segment (ADTS or MP3 frames after an ID3 tag whose `PRIV` frame
/// `com.apple.streaming.transportStreamTimestamp` gives the first frame's time) remuxed as [`remux`] does.
pub fn remux_packed_audio(data: &[u8], start_us: i64) -> Result<Vec<u8>, String> {
    // The ID3 tag ahead (its time isn't needed: the playlist places the segment) and the frames after it.
    let mut at = 0;
    while data.len() >= at + 10 && &data[at..at + 3] == b"ID3" {
        let size = data[at + 6..at + 10].iter().fold(0usize, |acc, b| (acc << 7) | usize::from(b & 0x7f));
        at += 10 + size;
    }
    // Wrapped as one PES of a transport stream's audio, the demuxing above reads it the same way.
    let aac = adts(&data[at.min(data.len())..]).is_some();
    let mut frames = Vec::new();
    let mut time = 0u64;
    let mut config = None;
    let mut i = at;
    while i < data.len() {
        let rest = &data[i..];
        if aac {
            let Some((object, frequency, channels, header, length)) = adts(rest) else { break };
            let rate = *AAC_FREQUENCIES.get(frequency as usize).ok_or("packed audio: a bad AAC frequency")?;
            config.get_or_insert((
                Codec::Aac { config: mp4::aac_config(object, frequency, channels) },
                rate,
                u16::from(channels),
            ));
            frames.push(Sample {
                duration: 1024,
                key: true,
                composition_offset: 0,
                data: rest[header..length.min(rest.len())].to_vec(),
            });
            time += 1024;
            i += length;
        } else {
            let Some((rate, samples, channels, length)) = mpeg_audio(rest) else { break };
            config.get_or_insert((Codec::Mp3, rate, channels));
            frames.push(Sample {
                duration: samples,
                key: true,
                composition_offset: 0,
                data: rest[..length.min(rest.len())].to_vec(),
            });
            time += u64::from(samples);
            i += length;
        }
    }
    let _ = time;
    let (codec, rate, channels) = config.ok_or("packed audio: no AAC or MP3 frames")?;
    let track = TrackConfig {
        id: 1,
        kind: TrackType::AUDIO,
        timescale: rate,
        width: 0,
        height: 0,
        channels,
        sample_rate: rate,
        codec,
        language: "und".into(),
        rotation_degrees: 0,
        colour: None,
        edit_media_time: None,
    };
    let mut out = mp4::init_segment(std::slice::from_ref(&track));
    let base = start_us.max(0) as u64 * u64::from(rate) / 1_000_000;
    out.extend(mp4::fragment(1, &[TrackRun { track_id: 1, base_decode_time: base, samples: frames }]));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A transport stream of `pes` packets (pid, stream type, payload with its PES header), with a PAT and a PMT.
    fn stream(streams: &[(u16, u8)], pes: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        // (a short payload is stuffed by an adaptation field ahead of it, as muxers do)
        let packet = |pid: u16, pusi: bool, payload: &[u8]| {
            let mut p = vec![0x47, (if pusi { 0x40 } else { 0 }) | (pid >> 8) as u8, pid as u8];
            let room = PACKET - 4;
            if payload.len() < room {
                let stuffing = room - payload.len();
                p.push(0x30);
                p.push((stuffing - 1) as u8);
                if stuffing > 1 {
                    p.push(0);
                    p.resize(p.len() + stuffing - 2, 0xff);
                }
            } else {
                p.push(0x10);
            }
            p.extend_from_slice(payload);
            p
        };
        // (pointer, table 0, length, stream id, version, sections, program 1 at PMT pid 0x100, CRC)
        let pat = [0, 0x00, 0xb0, 13, 0, 1, 0xc1, 0, 0, 0, 1, 0xe1, 0x00, 0, 0, 0, 0];
        out.extend(packet(0, true, &pat));
        let mut pmt = vec![0, 0x02, 0xb0, 0, 0, 1, 0xc1, 0, 0, 0xe1, 0x00, 0xf0, 0];
        for (pid, kind) in streams {
            pmt.extend_from_slice(&[*kind, 0xe0 | (pid >> 8) as u8, *pid as u8, 0xf0, 0]);
        }
        // (the length counts what follows it, the CRC included)
        pmt[3] = (pmt.len() - 4 + 4) as u8;
        pmt.extend_from_slice(&[0, 0, 0, 0]);
        out.extend(packet(0x100, true, &pmt));
        for (pid, data) in pes {
            for (i, chunk) in data.chunks(PACKET - 4).enumerate() {
                out.extend(packet(*pid, i == 0, chunk));
            }
        }
        out
    }

    fn pes_header(pts: u64) -> Vec<u8> {
        let t = |marker: u8, v: u64| {
            [
                marker | (((v >> 30) & 7) << 1) as u8 | 1,
                (v >> 22) as u8,
                (((v >> 15) & 0x7f) << 1) as u8 | 1,
                (v >> 7) as u8,
                ((v & 0x7f) << 1) as u8 | 1,
            ]
        };
        let mut h = vec![0, 0, 1, 0xc0, 0, 0, 0x80, 0x80, 5];
        h.extend_from_slice(&t(0x20, pts));
        h
    }

    fn adts_frame(payload: &[u8]) -> Vec<u8> {
        let length = payload.len() + 7;
        // AAC LC, 48 kHz (3), stereo
        let mut f = vec![
            0xff,
            0xf1,
            (1 << 6) | (3 << 2),
            (2 << 6) | ((length >> 11) as u8 & 3),
            (length >> 3) as u8,
            ((length & 7) << 5) as u8 | 0x1f,
            0xfc,
        ];
        f.extend_from_slice(payload);
        f
    }

    #[test]
    fn timestamps_and_adts_read() {
        assert_eq!(timestamp(&pes_header(900_000)[9..]), 900_000);
        let (object, frequency, channels, header, length) = adts(&adts_frame(&[1, 2, 3])).unwrap();
        assert_eq!((object, frequency, channels, header, length), (2, 3, 2, 7, 10));
    }

    #[test]
    fn an_sps_gives_its_size() {
        // 1280x720 baseline SPS (as x264 writes it).
        let sps = [
            0x67, 0x42, 0xc0, 0x1f, 0xd9, 0x00, 0x50, 0x05, 0xbb, 0x01, 0x6a, 0x02, 0x02, 0x02, 0x80, 0x00, 0x00, 0x03,
            0x00, 0x80, 0x00, 0x00, 0x1e, 0x07, 0x8c, 0x19, 0x24,
        ];
        assert_eq!(sps_size(&sps), (1280, 720));
    }

    #[test]
    fn audio_in_a_transport_stream_is_remuxed() {
        let mut pes = pes_header(900_000);
        pes.extend(adts_frame(&[9; 20]));
        pes.extend(adts_frame(&[8; 20]));
        let ts = stream(&[(0x101, STREAM_AAC)], &[(0x101, pes)]);
        let out = remux(&ts, 2_000_000).unwrap();
        let tracks = mp4::init_tracks(&out);
        assert_eq!(tracks, [(1, 48000, *b"soun")]);
        // placed at 2 s: 96000 at 48 kHz
        assert_eq!(mp4::decode_times(&out), [(1, 96_000)]);
        assert!(remux(&[0x47; 10], 0).is_err() || remux(&stream(&[], &[]), 0).is_err());
    }

    #[test]
    fn packed_audio_is_remuxed() {
        let mut data = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
        data.extend(adts_frame(&[1; 10]));
        let out = remux_packed_audio(&data, 1_000_000).unwrap();
        assert_eq!(mp4::decode_times(&out), [(1, 48_000)]);
    }

    // The fixture's transport stream segments (ffmpeg's: H.264 + AAC): remuxed with both tracks, the video's size
    // from its SPS, placed where the playlist says.
    #[test]
    fn ffmpeg_segments_are_remuxed() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/streams");
        let ts = std::fs::read(format!("{dir}/ts-1.ts")).unwrap();
        let out = remux(&ts, 1_000_000).unwrap();
        assert_eq!(mp4::init_tracks(&out), [(1, 90_000, *b"vide"), (2, 48_000, *b"soun")]);
        let times = mp4::decode_times(&out);
        assert_eq!(times[0], (1, 90_000));
        assert!((times[1].1 as i64 - 48_000).abs() < 2_000, "{times:?}");
        let moov = mp4::find(&out, b"moov").unwrap();
        let tkhd = mp4::find(mp4::find(moov.body, b"trak").unwrap().body, b"tkhd").unwrap();
        let wh = &tkhd.body[tkhd.body.len() - 8..];
        assert_eq!((u16::from_be_bytes([wh[0], wh[1]]), u16::from_be_bytes([wh[4], wh[5]])), (320, 240));
    }
}
