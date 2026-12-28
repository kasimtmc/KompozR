//! KompozR's Microsoft Smooth Streaming: Nucleus's media-smoothstreaming module. The client manifest
//! (`<name>.ism/Manifest`) read into kompoz-media-engine's description of an adaptive stream ([`SmoothFormat`], a
//! [`StreamingFormat`]): a track per quality level, its fragments listed by the `c` chunks. Smooth Streaming's
//! fragments are MP4 movie fragments without an initialization segment and without their decode time (it's in the
//! manifest): [`init_segment`] makes the one from the quality level's codec data, [`finish_fragment`] gives each
//! fragment its `tfdt` — what Media Source Extensions (the web, KompozR's own player) and HLS (macOS's AVFoundation,
//! through kompoz-media-engine's bridge) need, as dash.js's MSS plugin does for Nucleus's web module.
//!
//! Android plays Smooth Streaming with Media3's own module (the `:kompoz-media-smoothstreaming` Gradle module, as
//! Nucleus's media-smoothstreaming brings `media3-exoplayer-smoothstreaming`); Linux with GStreamer's mssdemux2.
//! Offline downloads store the manifest as it is and each fragment at the path its `Url` template names.

use kompoz_media_engine::TrackType;
use kompoz_media_engine::mp4::{self, BoxWriter, Codec, TrackConfig};
use kompoz_media_engine::streaming::{
    Container, MAX_SEGMENTS, Presentation, Segment, StorePlan, StoreResource, StreamTrack, StreamingFormat, path_of,
    resolve_url,
};
use roxmltree::Node;
use std::sync::Arc;

/// Smooth Streaming's manifest MIME type.
pub const SMOOTH_MIME_TYPE: &str = "application/vnd.ms-sstr+xml";

/// Smooth Streaming as a [`StreamingFormat`] (what kompoz-platform registers).
#[derive(Clone, Copy, Debug, Default)]
pub struct SmoothFormat;

// (stage 20) A KompozR library: Smooth Streaming registered with kompoz-media-engine as the program links it (once per
// process, before any platform starts), for every engine, the downloads and the web's player to read.
fn register() {
    kompoz_media_engine::streaming::register_streaming_format(format());
}

kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-media-smoothstreaming").on_register(register)
);

/// The format, to register.
pub fn format() -> Arc<dyn StreamingFormat> {
    Arc::new(SmoothFormat)
}

/// Whether `uri` names a Smooth Streaming manifest: `.ism` or `.isml`, optionally followed by `/Manifest` (any case,
/// `Manifest(…)` filters too: Media3's test, Nucleus's `SmoothStreamingPlayer.handles`).
pub fn is_smooth_uri(uri: &str) -> bool {
    let path = path_of(uri).to_ascii_lowercase();
    let stem = match path.rfind("/manifest") {
        Some(at) => {
            let rest = &path[at + "/manifest".len()..];
            if !(rest.is_empty() || (rest.starts_with('(') && rest.ends_with(')') && rest.len() > 2)) {
                return false;
            }
            &path[..at]
        }
        None => &path[..],
    };
    stem.ends_with(".ism") || stem.ends_with(".isml")
}

/// Hex digits' bytes (`CodecPrivateData`'s); none if anything else is in them (read byte by byte: the text may hold
/// any character).
fn hex(text: &str) -> Option<Vec<u8>> {
    let t = text.trim().as_bytes();
    if !t.len().is_multiple_of(2) {
        return None;
    }
    let digit = |c: u8| char::from(c).to_digit(16).map(|d| d as u8);
    t.chunks(2).map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?)).collect()
}

fn number<T: std::str::FromStr>(node: Node, name: &str) -> Option<T> {
    node.attribute(name).and_then(|v| v.trim().parse().ok())
}

/// `{bitrate}` / `{Bitrate}` and `{start time}` / `{start_time}` replaced in a stream's `Url` template.
pub fn expand_url(template: &str, bitrate: u64, start: u64) -> String {
    template
        .replace("{bitrate}", &bitrate.to_string())
        .replace("{Bitrate}", &bitrate.to_string())
        .replace("{start time}", &start.to_string())
        .replace("{start_time}", &start.to_string())
}

/// A client manifest (`text`, read from `url`) as a presentation; tracks numbered.
pub fn parse_manifest(text: &str, url: &str) -> Result<Presentation, String> {
    let doc =
        roxmltree::Document::parse(text).map_err(|e| format!("Smooth Streaming: the manifest can't be read ({e})"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "SmoothStreamingMedia" {
        return Err("Smooth Streaming: not a client manifest".into());
    }
    if root.children().any(|n| n.tag_name().name() == "Protection") {
        return Err("Smooth Streaming: the stream is encrypted (PlayReady isn't played)".into());
    }
    let timescale: u64 = number(root, "TimeScale").unwrap_or(10_000_000).max(1);
    let live = root.attribute("IsLive").is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let duration: u64 = number(root, "Duration").unwrap_or(0);
    let mut presentation = Presentation {
        url: url.to_string(),
        live,
        duration_us: (!live && duration > 0).then(|| (duration as u128 * 1_000_000 / timescale as u128) as i64),
        window_us: number::<u64>(root, "DVRWindowLength")
            .filter(|w| *w > 0)
            .map(|w| (w as u128 * 1_000_000 / timescale as u128) as i64),
        ..Presentation::default()
    };
    let mut longest = 0i64;
    for stream in root.children().filter(|n| n.tag_name().name() == "StreamIndex") {
        let kind = match stream.attribute("Type").map(str::to_ascii_lowercase).as_deref() {
            Some("video") => TrackType::VIDEO,
            Some("audio") => TrackType::AUDIO,
            // (text streams carry TTML samples in fragments: not played)
            _ => continue,
        };
        let scale: u64 = number(stream, "TimeScale").unwrap_or(timescale).max(1);
        let template = stream.attribute("Url").ok_or("Smooth Streaming: a stream without Url")?;
        // The chunks' times: `t` when given, else on from the last one; `r` repeats (version 2.2).
        let mut chunks: Vec<(u64, u64)> = Vec::new();
        let mut next = 0u64;
        for c in stream.children().filter(|n| n.tag_name().name() == "c") {
            let t: u64 = number(c, "t").unwrap_or(next);
            let d: u64 = number(c, "d").unwrap_or(0);
            // (as many as `MAX_SEGMENTS` all told)
            let r: u64 = number(c, "r").unwrap_or(1).clamp(1, (MAX_SEGMENTS - chunks.len()) as u64);
            for i in 0..r {
                chunks.push((t.saturating_add(i.saturating_mul(d)), d));
            }
            next = t.saturating_add(r.saturating_mul(d));
            if chunks.len() == MAX_SEGMENTS {
                break;
            }
        }
        // A last chunk without duration (live): until the next one comes, its length is the one before's.
        if let Some(last) = chunks.len().checked_sub(1)
            && chunks[last].1 == 0
        {
            let guess = if last > 0 { chunks[last - 1].1 } else { 2 * scale };
            chunks[last].1 = guess;
        }
        let to_us = |t: u64| i64::try_from(t as u128 * 1_000_000 / scale as u128).unwrap_or(i64::MAX);
        let max_width: i32 = number(stream, "MaxWidth").or_else(|| number(stream, "DisplayWidth")).unwrap_or(0);
        let max_height: i32 = number(stream, "MaxHeight").or_else(|| number(stream, "DisplayHeight")).unwrap_or(0);
        for level in stream.children().filter(|n| n.tag_name().name() == "QualityLevel") {
            let bitrate: u64 = number(level, "Bitrate").unwrap_or(0);
            let mut t = StreamTrack::new("", kind);
            t.bitrate = bitrate;
            t.language = stream.attribute("Language").map(str::to_string);
            t.label = stream.attribute("Name").map(str::to_string);
            t.width = number(level, "MaxWidth").unwrap_or(max_width);
            t.height = number(level, "MaxHeight").unwrap_or(max_height);
            t.timescale = scale;
            t.container = Container::Mp4;
            for name in [
                "FourCC",
                "CodecPrivateData",
                "SamplingRate",
                "Channels",
                "BitsPerSample",
                "NALUnitLengthField",
                "AudioTag",
                "PacketSize",
            ] {
                if let Some(v) = level.attribute(name) {
                    t.attributes.insert(name.into(), v.to_string());
                }
            }
            let fourcc = level.attribute("FourCC").unwrap_or("").to_ascii_uppercase();
            let config = level.attribute("CodecPrivateData").and_then(hex).unwrap_or_default();
            t.codecs = codec_string(&fourcc, &config, &t);
            t.mime_type = Some(if kind == TrackType::AUDIO { "audio/mp4" } else { "video/mp4" }.into());
            t.segments = chunks
                .iter()
                .enumerate()
                .map(|(n, &(time, d))| {
                    let mut s = Segment::new(
                        resolve_url(url, &expand_url(template, bitrate, time)),
                        to_us(time),
                        to_us(time.saturating_add(d)) - to_us(time),
                        n as u64,
                    );
                    s.time = Some(time);
                    s
                })
                .collect();
            longest = longest.max(chunks.last().map_or(0, |c| to_us(c.1)));
            presentation.tracks.push(t);
        }
    }
    if presentation.tracks.is_empty() {
        return Err("Smooth Streaming: no video or audio stream".into());
    }
    if live {
        presentation.refresh_us = Some(longest.max(1_000_000));
        presentation.live_delay_us = Some(3 * longest.max(1_000_000));
    }
    presentation.tracks.sort_by_key(|t| (t.kind() != TrackType::VIDEO) as u8);
    if let Some(first_audio) = presentation.tracks.iter_mut().find(|t| t.kind() == TrackType::AUDIO) {
        first_audio.default = true;
    }
    presentation.number_tracks();
    Ok(presentation)
}

/// The NAL units of Annex B data (start codes removed).
fn annex_b(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i..i + 3] == [0, 0, 1] {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    for (n, &s) in starts.iter().enumerate() {
        let mut end = starts.get(n + 1).map_or(data.len(), |e| e - 3);
        while end > s && data[end - 1] == 0 {
            end -= 1;
        }
        if end > s {
            out.push(&data[s..end]);
        }
    }
    out
}

/// RFC 6381's codec string of a quality level.
fn codec_string(fourcc: &str, config: &[u8], t: &StreamTrack) -> Option<String> {
    match fourcc {
        "H264" | "AVC1" | "DAVC" => {
            let nals = annex_b(config);
            let sps = nals.iter().find(|n| n.first().is_some_and(|b| b & 0x1f == 7))?;
            Some(mp4::avc_codec_string(sps))
        }
        "AACL" | "AACH" | "AACP" | "MP4A" => {
            let object = config.first().map_or(if fourcc == "AACH" { 5 } else { 2 }, |b| b >> 3);
            Some(format!("mp4a.40.{object}"))
        }
        "EC-3" => Some("ec-3".into()),
        "AC-3" => Some("ac-3".into()),
        _ => {
            let _ = t;
            None
        }
    }
}

/// The initialization segment of a quality level: its codec data as a one-track `moov` (track 1, the track's
/// timescale), what its fragments are played after.
pub fn init_segment(track: &StreamTrack) -> Result<Vec<u8>, String> {
    let get = |n: &str| track.attributes.get(n).map(String::as_str);
    let fourcc = get("FourCC").unwrap_or("").to_ascii_uppercase();
    let config = get("CodecPrivateData").and_then(hex).unwrap_or_default();
    let codec = match fourcc.as_str() {
        "H264" | "AVC1" | "DAVC" => {
            let nals = annex_b(&config);
            let sps = nals
                .iter()
                .find(|n| n.first().is_some_and(|b| b & 0x1f == 7))
                .ok_or("Smooth Streaming: no SPS in the codec data")?;
            let pps: Vec<&[u8]> = nals.iter().filter(|n| n.first().is_some_and(|b| b & 0x1f == 8)).copied().collect();
            Codec::Avc { config: mp4::avc_config(sps, &pps) }
        }
        "AACL" | "AACH" | "AACP" | "MP4A" => {
            let config = if config.is_empty() {
                let rate: u32 = get("SamplingRate").and_then(|r| r.parse().ok()).unwrap_or(48000);
                let index = mp4::AAC_FREQUENCIES.iter().position(|f| *f == rate).unwrap_or(3) as u8;
                let channels: u8 = get("Channels").and_then(|c| c.parse().ok()).unwrap_or(2);
                mp4::aac_config(if fourcc == "AACH" { 5 } else { 2 }, index, channels)
            } else {
                config
            };
            Codec::Aac { config }
        }
        "EC-3" => Codec::Eac3 { config },
        "AC-3" => Codec::Ac3 { config },
        other => return Err(format!("Smooth Streaming: {other} quality levels can't be played here")),
    };
    let kind = track.kind();
    Ok(mp4::init_segment(&[TrackConfig {
        id: 1,
        kind,
        timescale: track.timescale.min(u64::from(u32::MAX)) as u32,
        width: track.width.clamp(0, i32::from(u16::MAX)) as u16,
        height: track.height.clamp(0, i32::from(u16::MAX)) as u16,
        channels: get("Channels").and_then(|c| c.parse().ok()).unwrap_or(2),
        sample_rate: get("SamplingRate").and_then(|r| r.parse().ok()).unwrap_or(48000),
        codec,
        language: track.language.as_deref().map(iso639_2).unwrap_or("und").to_string(),
        rotation_degrees: 0,
        colour: None,
        edit_media_time: None,
    }]))
}

/// A two-letter language as ISO 639-2/T, for the languages streams use most (others: `und`).
fn iso639_2(lang: &str) -> &'static str {
    match lang.split(['-', '_']).next().unwrap_or("") {
        "en" | "eng" => "eng",
        "fr" | "fra" | "fre" => "fra",
        "de" | "deu" | "ger" => "deu",
        "es" | "spa" => "spa",
        "it" | "ita" => "ita",
        "tr" | "tur" => "tur",
        "ja" | "jpn" => "jpn",
        "pt" | "por" => "por",
        "ru" | "rus" => "rus",
        "zh" | "zho" | "chi" => "zho",
        "ar" | "ara" => "ara",
        _ => "und",
    }
}

/// A Smooth Streaming fragment (`moof` + `mdat`) as a CMAF one: its track fragment's track made 1 (the
/// initialization segment's), its decode time (`time`, the manifest's chunk start in the track's timescale) given as a
/// `tfdt`, its `uuid` boxes (Smooth's own `tfxd`/`tfrf`) left out, and its data offsets moved by what that changed.
pub fn finish_fragment(fragment: &[u8], time: u64) -> Result<Vec<u8>, String> {
    let top = mp4::boxes(fragment);
    let moof = top.iter().find(|b| &b.kind == b"moof").ok_or("Smooth Streaming: a fragment without moof")?;
    if top.iter().any(|b| &b.kind == b"uuid" && b.body.starts_with(&PIFF_ENCRYPTION)) {
        return Err("Smooth Streaming: the fragment is encrypted".into());
    }
    let mut w = BoxWriter::new();
    let new_moof = w.begin(b"moof");
    // Where each trun's data offset sits in the new moof, to fix once its size is known.
    let mut fixes: Vec<usize> = Vec::new();
    let mut base_fixes: Vec<usize> = Vec::new();
    for child in mp4::boxes(moof.body) {
        if &child.kind != b"traf" {
            if &child.kind != b"uuid" {
                w.bytes(&fragment[moof.offset + moof.header + child.offset..][..child.size()]);
            }
            continue;
        }
        let traf = w.begin(b"traf");
        for b in mp4::boxes(child.body) {
            let raw = &child.body[b.offset..b.offset + b.size()];
            match &b.kind {
                b"tfhd" => {
                    let start = w.out.len();
                    w.bytes(raw);
                    // track id after the full box header
                    w.out[start + b.header + 4..start + b.header + 8].copy_from_slice(&1u32.to_be_bytes());
                    let flags = u32::from_be_bytes([0, b.body[1], b.body[2], b.body[3]]);
                    if flags & 1 != 0 {
                        base_fixes.push(start + b.header + 8);
                    }
                    if !child.body.windows(4).any(|k| k == b"tfdt") {
                        let tfdt = w.begin_full(b"tfdt", 1, 0);
                        w.u64(time);
                        w.end(tfdt);
                    }
                }
                b"trun" => {
                    let start = w.out.len();
                    w.bytes(raw);
                    let flags = u32::from_be_bytes([0, b.body[1], b.body[2], b.body[3]]);
                    if flags & 1 != 0 {
                        fixes.push(start + b.header + 8);
                    }
                }
                b"uuid" => {}
                _ => w.bytes(raw),
            }
        }
        w.end(traf);
    }
    w.end(new_moof);
    let delta = w.out.len() as i64 - moof.size() as i64;
    for at in fixes {
        let old = i32::from_be_bytes(w.out[at..at + 4].try_into().map_err(|_| "a short trun")?);
        w.out[at..at + 4].copy_from_slice(&((old as i64 + delta) as i32).to_be_bytes());
    }
    for at in base_fixes {
        let old = u64::from_be_bytes(w.out[at..at + 8].try_into().map_err(|_| "a short tfhd")?);
        // (a base data offset counts from the fragment's start: what precedes the moof is kept as it is)
        w.out[at..at + 8].copy_from_slice(&((old as i64 + delta) as u64).to_be_bytes());
    }
    // What came before the moof (nothing, usually) and after it, as it was.
    let mut out = fragment[..moof.offset].to_vec();
    out.extend_from_slice(&w.out);
    out.extend_from_slice(&fragment[moof.offset + moof.size()..]);
    Ok(out)
}

/// PIFF's sample encryption box's uuid (`A2394F52-5A9B-4F14-A244-6C427C648DF4`).
const PIFF_ENCRYPTION: [u8; 16] =
    [0xa2, 0x39, 0x4f, 0x52, 0x5a, 0x9b, 0x4f, 0x14, 0xa2, 0x44, 0x6c, 0x42, 0x7c, 0x64, 0x8d, 0xf4];

impl StreamingFormat for SmoothFormat {
    fn name(&self) -> &'static str {
        "Smooth Streaming"
    }

    fn handles(&self, uri: &str) -> bool {
        is_smooth_uri(uri)
    }

    fn mime_type(&self) -> &'static str {
        SMOOTH_MIME_TYPE
    }

    fn parse(&self, text: &str, url: &str, _now_ms: i64) -> Result<Presentation, String> {
        parse_manifest(text, url)
    }

    fn init_segment(&self, track: &StreamTrack) -> Option<Vec<u8>> {
        init_segment(track).ok()
    }

    fn finish_segment(
        &self,
        _track: &StreamTrack,
        segment: &Segment,
        bytes: Vec<u8>,
        _key: Option<&[u8]>,
    ) -> Result<Vec<u8>, String> {
        finish_fragment(&bytes, segment.time.unwrap_or(0))
    }

    fn store_plan(
        &self,
        text: &str,
        url: &str,
        name: &mut dyn FnMut(&str, bool) -> String,
    ) -> Result<StorePlan, String> {
        let presentation = parse_manifest(text, url)?;
        if presentation.live {
            return Err("Smooth Streaming: a live stream can't be stored".into());
        }
        let _ = name;
        // Stored at the paths the Url templates name, relative to the manifest (kept in a `stream.ism` folder: what
        // tells a stored copy's URL as Smooth Streaming's): the manifest stays as it is.
        let dir = resolve_url(url, ".");
        let dir = if dir.ends_with('/') { dir } else { format!("{dir}/") };
        let mut resources = Vec::new();
        for track in &presentation.tracks {
            for s in &track.segments {
                let relative =
                    s.url.strip_prefix(&dir).ok_or("Smooth Streaming: a fragment outside the manifest's folder")?;
                if relative.split('/').any(|p| p == "..") {
                    return Err("Smooth Streaming: a fragment outside the manifest's folder".into());
                }
                resources.push(StoreResource {
                    url: s.url.clone(),
                    name: format!("stream.ism/{}", decode_path(relative)),
                    manifest: false,
                });
            }
        }
        Ok(StorePlan { resources, text: text.to_string() })
    }

    /// The manifest with the video stream's other quality levels taken out (by their bitrates).
    fn keep_variant(&self, text: &str, url: &str, keep: &StreamTrack) -> Option<String> {
        let presentation = parse_manifest(text, url).ok()?;
        let mut out = text.to_string();
        let mut removed = 0;
        for other in presentation.tracks_of(TrackType::VIDEO).filter(|t| t.bitrate != keep.bitrate) {
            out = remove_quality_level(&out, &other.bitrate.to_string())?;
            removed += 1;
        }
        if removed > 0 {
            // (the video stream's count of quality levels: its one)
            if let Some(at) = out.find("Type=\"video\"").and_then(|v| out[..v].rfind("<StreamIndex")) {
                let end = at + out[at..].find('>')?;
                let tag = out[at..end].to_string();
                if let Some(q) = tag.find("QualityLevels=\"") {
                    let value_start = q + "QualityLevels=\"".len();
                    let value_end = value_start + tag[value_start..].find('"')?;
                    let fixed = format!("{}1{}", &tag[..value_start], &tag[value_end..]);
                    out.replace_range(at..end, &fixed);
                }
            }
        }
        Some(out)
    }

    fn stored_manifest_name(&self) -> &'static str {
        "stream.ism/Manifest"
    }
}

/// `text` without the video `QualityLevel` of `bitrate` (self-closed, or up to its closing tag).
fn remove_quality_level(text: &str, bitrate: &str) -> Option<String> {
    let video = text.find("Type=\"video\"")?;
    let stream_end = video + text[video..].find("</StreamIndex>")?;
    let mut from = video;
    while let Some(rel) = text[from..stream_end].find("<QualityLevel") {
        let start = from + rel;
        let tag_end = start + text[start..].find('>')?;
        let tag = &text[start..=tag_end];
        if tag.contains(&format!("Bitrate=\"{bitrate}\"")) {
            let end = if tag.ends_with("/>") {
                tag_end + 1
            } else {
                tag_end + text[tag_end..].find("</QualityLevel>")? + "</QualityLevel>".len()
            };
            return Some(format!("{}{}", &text[..start], &text[end..]));
        }
        from = tag_end;
    }
    None
}

/// A URL path's `%XX` escapes decoded (a stored fragment's file name: `Fragments(video=0)`, not `%3D`).
fn decode_path(path: &str) -> String {
    let b = path.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&path[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/streams");

    #[test]
    fn manifests_are_told_by_their_path() {
        for yes in [
            "http://h/a.ism/Manifest",
            "http://h/a.isml/manifest",
            "http://h/a.ism",
            "http://h/a.ism/Manifest(format=m3u8-aapl)",
            "http://h/A.ISM/MANIFEST?x=1",
        ] {
            assert!(is_smooth_uri(yes), "{yes}");
        }
        for no in ["http://h/a.m3u8", "http://h/a.ism/other", "http://h/manifest.mpd"] {
            assert!(!is_smooth_uri(no), "{no}");
        }
    }

    /// (Found by fuzzing, `manifests`) Codec data that isn't all hex digits is none, whatever characters it holds: a
    /// character of several bytes used to be cut through (a panic), a `+` read as a sign.
    #[test]
    fn codec_data_is_hex_digits_alone() {
        assert_eq!(hex(" 0A1b "), Some(vec![0x0a, 0x1b]));
        assert_eq!(hex(""), Some(vec![]));
        for no in ["\u{feff}0", "0\u{feff}", "é0", "+f", "0x", "abc"] {
            assert_eq!(hex(no), None, "{no:?}");
        }
    }

    // Nucleus's smooth.ism fixture.
    #[test]
    fn nucleus_fixture_reads() {
        let text = std::fs::read_to_string(format!("{FIXTURES}/nucleus/smooth.ism.Manifest")).unwrap();
        let p = parse_manifest(&text, "http://h/f/smooth.ism/Manifest").unwrap();
        assert_eq!(p.duration_us, Some(6_000_000));
        let ids: Vec<&str> = p.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["v:0", "a:0"]);
        let v = &p.tracks[0];
        assert_eq!((v.width, v.height, v.bitrate, v.timescale), (320, 240, 600_000, 30000));
        assert_eq!(v.codecs.as_deref(), Some("avc1.42c014"));
        assert_eq!(v.segments[1].url, "http://h/f/smooth.ism/QualityLevels(600000)/Fragments(video=60000)");
        assert_eq!(
            (v.segments[1].start_us, v.segments[1].duration_us, v.segments[1].time),
            (2_000_000, 2_000_000, Some(60000))
        );
        let a = &p.tracks[1];
        assert_eq!((a.language.as_deref(), a.codecs.as_deref(), a.default), (Some("en"), Some("mp4a.40.2"), true));
        let init = init_segment(v).unwrap();
        assert_eq!(mp4::init_tracks(&init), [(1, 30000, *b"vide")]);
        assert_eq!(mp4::init_tracks(&init_segment(a).unwrap()), [(1, 48000, *b"soun")]);
        let mut namer = |_: &str, _: bool| unreachable!();
        let plan = SmoothFormat.store_plan(&text, "http://h/f/smooth.ism/Manifest", &mut namer).unwrap();
        assert_eq!(plan.resources.len(), 6);
        assert_eq!(plan.resources[0].name, "stream.ism/QualityLevels(600000)/Fragments(video=0)");
        assert_eq!(plan.text, text);
    }

    #[test]
    fn a_fragment_gets_its_decode_time() {
        // A Smooth fragment: moof(mfhd, traf(tfhd track 2, trun with a data offset, uuid tfxd)) + mdat.
        let mut w = BoxWriter::new();
        let moof = w.begin(b"moof");
        let mfhd = w.begin_full(b"mfhd", 0, 0);
        w.u32(1);
        w.end(mfhd);
        let traf = w.begin(b"traf");
        let tfhd = w.begin_full(b"tfhd", 0, 0);
        w.u32(2);
        w.end(tfhd);
        let trun = w.begin_full(b"trun", 0, 0x0001 | 0x0200);
        w.u32(1);
        let offset_at = w.out.len();
        w.u32(0);
        w.u32(3);
        w.end(trun);
        let uuid = w.begin(b"uuid");
        w.zeros(16 + 4 + 16);
        w.end(uuid);
        w.end(traf);
        w.end(moof);
        let mdat = w.begin(b"mdat");
        let data_at = w.out.len();
        w.bytes(&[7, 8, 9]);
        w.end(mdat);
        let mut fragment = w.out;
        fragment[offset_at..offset_at + 4].copy_from_slice(&(data_at as u32).to_be_bytes());

        let out = finish_fragment(&fragment, 120_000).unwrap();
        assert_eq!(mp4::decode_times(&out), [(1, 120_000)]);
        let moof = mp4::find(&out, b"moof").unwrap();
        let trun = mp4::find(mp4::find(moof.body, b"traf").unwrap().body, b"trun").unwrap();
        let offset = u32::from_be_bytes(trun.body[8..12].try_into().unwrap()) as usize;
        assert_eq!(&out[offset..offset + 3], &[7, 8, 9]);
        assert!(mp4::find(mp4::find(moof.body, b"traf").unwrap().body, b"uuid").is_none());
    }

    #[test]
    fn live_manifests_and_repeats() {
        let text = r#"<SmoothStreamingMedia MajorVersion="2" MinorVersion="2" TimeScale="10000000" Duration="0" IsLive="TRUE" DVRWindowLength="600000000">
          <StreamIndex Type="audio" Url="QualityLevels({bitrate})/Fragments(audio={start time})" TimeScale="10000000">
            <QualityLevel Bitrate="64000" FourCC="AACL" SamplingRate="44100" Channels="2" CodecPrivateData=""/>
            <c t="100000000" d="20000000" r="3"/><c/>
          </StreamIndex></SmoothStreamingMedia>"#;
        let p = parse_manifest(text, "http://h/live.isml/Manifest").unwrap();
        assert!(p.live);
        assert_eq!(p.window_us, Some(60_000_000));
        let a = &p.tracks[0];
        let starts: Vec<i64> = a.segments.iter().map(|s| s.start_us).collect();
        assert_eq!(starts, [10_000_000, 12_000_000, 14_000_000, 16_000_000]);
        assert_eq!(a.segments[3].duration_us, 2_000_000);
        assert_eq!(p.refresh_us, Some(2_000_000));
        // (no codec data: made from the rate and channels)
        assert_eq!(mp4::init_tracks(&init_segment(a).unwrap()), [(1, 10_000_000, *b"soun")]);
        let mut namer = |_: &str, _: bool| String::new();
        assert!(SmoothFormat.store_plan(text, "http://h/live.isml/Manifest", &mut namer).is_err());
    }

    // (found by fuzzing: `r="10239999"` asked for gigabytes of segments, the largest times overflowed)
    #[test]
    fn repeats_stop_at_the_most_segments() {
        let text = r#"<SmoothStreamingMedia MajorVersion="2" MinorVersion="2" TimeScale="1">
          <StreamIndex Type="audio" Url="Fragments({start time})">
            <QualityLevel Bitrate="1" FourCC="AACL"/>
            <c t="18446744073709551615" d="18446744073709551615" r="18446744073709551615"/><c d="1" r="9"/>
          </StreamIndex></SmoothStreamingMedia>"#;
        let p = parse_manifest(text, "http://h/Manifest").unwrap();
        let segments = &p.tracks[0].segments;
        assert_eq!(segments.len(), MAX_SEGMENTS);
        assert_eq!(segments[1].time, Some(u64::MAX));
        assert_eq!(segments[1].start_us, i64::MAX);
    }

    // ffmpeg's Smooth Streaming of the test clip: a real fragment rebuilt, its samples where its trun says.
    #[test]
    fn ffmpeg_fragments_are_rebuilt() {
        let text = std::fs::read_to_string(format!("{FIXTURES}/smooth.ism/Manifest")).unwrap();
        let p = parse_manifest(&text, "http://h/s/smooth.ism/Manifest").unwrap();
        let v = &p.tracks[0];
        assert_eq!(v.segments[0].url, "http://h/s/smooth.ism/QualityLevels(250000)/Fragments(video=213333)");
        let raw =
            std::fs::read(format!("{FIXTURES}/smooth.ism/QualityLevels(250000)/Fragments(video=10213333)")).unwrap();
        let out = SmoothFormat.finish_segment(v, &v.segments[1], raw.clone(), None).unwrap();
        assert_eq!(mp4::decode_times(&out), [(1, 10_213_333)]);
        // The first sample's bytes where the new trun points, as they were where the old one did.
        let offset = |data: &[u8]| {
            let moof = mp4::find(data, b"moof").unwrap();
            let trun = mp4::find(mp4::find(moof.body, b"traf").unwrap().body, b"trun").unwrap();
            moof.offset + u32::from_be_bytes(trun.body[8..12].try_into().unwrap()) as usize
        };
        assert_eq!(&out[offset(&out)..offset(&out) + 16], &raw[offset(&raw)..offset(&raw) + 16]);
        assert!(init_segment(&p.tracks[1]).is_ok());
    }

    #[test]
    fn a_manifest_keeps_one_quality_level() {
        let text = r#"<SmoothStreamingMedia MajorVersion="2" MinorVersion="0" Duration="20000000">
          <StreamIndex Type="video" QualityLevels="2" Chunks="1" Url="QualityLevels({bitrate})/Fragments(video={start time})">
            <QualityLevel Index="0" Bitrate="100" FourCC="H264" MaxWidth="160" MaxHeight="120" CodecPrivateData="00000001674200"/>
            <QualityLevel Index="1" Bitrate="900" FourCC="H264" MaxWidth="320" MaxHeight="240" CodecPrivateData="00000001674200"/>
            <c t="0" d="20000000"/></StreamIndex>
          <StreamIndex Type="audio" QualityLevels="1" Chunks="1" Url="QualityLevels({bitrate})/Fragments(audio={start time})">
            <QualityLevel Index="0" Bitrate="64000" FourCC="AACL" SamplingRate="48000" Channels="2" CodecPrivateData="1190"/>
            <c t="0" d="20000000"/></StreamIndex></SmoothStreamingMedia>"#;
        let url = "http://h/a.ism/Manifest";
        let p = parse_manifest(text, url).unwrap();
        let kept = SmoothFormat.keep_variant(text, url, &p.tracks[1]).unwrap();
        assert!(kept.contains("QualityLevels=\"1\"") && !kept.contains("Bitrate=\"100\""), "{kept}");
        let q = parse_manifest(&kept, url).unwrap();
        assert_eq!(q.tracks.iter().map(|t| t.bitrate).collect::<Vec<_>>(), [900, 64000]);
    }
}
