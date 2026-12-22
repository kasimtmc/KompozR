//! HLS playlists (RFC 8216): a master playlist's variants and renditions, a media playlist's segments, and the URIs
//! a playlist references, rewritten for a stored copy (Nucleus's `HlsPlaylists`).

use kompoz_media_engine::TrackType;
use kompoz_media_engine::streaming::{
    ByteRange, Container, MediaPlaylistInfo, Presentation, Segment, SegmentKey, StreamTrack, attribute_list,
    resolve_url,
};

/// Codecs (RFC 6381's first part) that are pictures; the others in a variant's `CODECS` are sound or text.
const VIDEO_CODECS: [&str; 9] = ["avc1", "avc3", "hvc1", "hev1", "vp09", "vp08", "av01", "mp4v", "dvh1"];

fn is_video_codec(codec: &str) -> bool {
    let name = codec.trim().split('.').next().unwrap_or("");
    VIDEO_CODECS.contains(&name)
}

fn is_text_codec(codec: &str) -> bool {
    matches!(codec.trim().split('.').next().unwrap_or(""), "wvtt" | "stpp")
}

/// Whether `text` is an HLS playlist at all (its first line `#EXTM3U`).
pub fn is_playlist(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim_start().starts_with("#EXTM3U")
}

/// Whether `text` is a media playlist (it lists segments) rather than a master playlist.
pub fn is_media_playlist(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.trim();
        l.starts_with("#EXTINF") || l.starts_with("#EXT-X-TARGETDURATION")
    })
}

/// A master playlist (`text`, read from `url`) as a presentation: a track per variant (`EXT-X-STREAM-INF`: video,
/// its media playlist to read), per audio rendition with a playlist of its own and per subtitle rendition
/// (`EXT-X-MEDIA`). A media playlist given instead is one variant, its segments read at once. Tracks numbered.
pub fn parse_master(text: &str, url: &str) -> Result<Presentation, String> {
    if !is_playlist(text) {
        return Err("HLS: not a playlist (no #EXTM3U)".into());
    }
    let mut presentation = Presentation { url: url.to_string(), ..Presentation::default() };
    if is_media_playlist(text) {
        let mut track = StreamTrack::new("v:0", TrackType::VIDEO);
        track.muxed_audio = true;
        let info = parse_media(text, url, &mut track)?;
        track.container = track.segments.first().map_or(Container::Ts, |s| Container::of_url(&s.url, Container::Ts));
        track.mime_type = Some(mime_of(track.container, TrackType::VIDEO).into());
        finish_live(&mut presentation, info, &track);
        presentation.tracks.push(track);
        return Ok(presentation);
    }
    let mut renditions = Vec::new();
    let mut variants = Vec::new();
    let mut pending: Option<StreamTrack> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let a = attribute_list(rest);
            let mut t = StreamTrack::new("", TrackType::VIDEO);
            t.bitrate = a.get("BANDWIDTH").and_then(|b| b.parse().ok()).unwrap_or(0);
            if let Some((w, h)) = a.get("RESOLUTION").and_then(|r| r.split_once(['x', 'X'])) {
                t.width = w.trim().parse().unwrap_or(0);
                t.height = h.trim().parse().unwrap_or(0);
            }
            t.frame_rate = a.get("FRAME-RATE").and_then(|f| f.parse().ok());
            t.codecs = a.get("CODECS").cloned();
            t.audio_group = a.get("AUDIO").cloned();
            if let Some(average) = a.get("AVERAGE-BANDWIDTH") {
                t.attributes.insert("AVERAGE-BANDWIDTH".into(), average.clone());
            }
            t.text_group = a.get("SUBTITLES").cloned();
            let codecs: Vec<&str> = t.codecs.as_deref().map(|c| c.split(',').collect()).unwrap_or_default();
            let has_video = codecs.iter().any(|c| is_video_codec(c)) || t.width > 0;
            let has_audio = codecs.is_empty() || codecs.iter().any(|c| !is_video_codec(c) && !is_text_codec(c));
            if !has_video && !codecs.is_empty() {
                // An audio-only variant (a radio's bitrates): a rendition of sound.
                t.r#type = Some(TrackType::AUDIO);
            }
            // Its sound is in its own segments unless an audio group plays beside it.
            t.muxed_audio = has_audio && t.audio_group.is_none();
            pending = Some(t);
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
            let a = attribute_list(rest);
            let kind = match a.get("TYPE").map(String::as_str) {
                Some("AUDIO") => TrackType::AUDIO,
                Some("SUBTITLES") => TrackType::TEXT,
                // (closed captions are carried by the video; VIDEO renditions are camera angles: not offered)
                _ => continue,
            };
            // A rendition without a playlist is the variant's own sound: nothing to load apart.
            let Some(uri) = a.get("URI") else { continue };
            let mut t = StreamTrack::new("", kind);
            t.label = a.get("NAME").cloned();
            t.language = a.get("LANGUAGE").cloned();
            t.default = a.get("DEFAULT").is_some_and(|d| d == "YES");
            t.group = a.get("GROUP-ID").cloned();
            t.playlist_url = Some(resolve_url(url, uri));
            if kind == TrackType::TEXT {
                t.container = Container::WebVtt;
                t.mime_type = Some("text/vtt".into());
                t.codecs = Some("wvtt".into());
            }
            if let Some(channels) = a.get("CHANNELS") {
                t.attributes.insert("CHANNELS".into(), channels.clone());
            }
            if a.get("FORCED").is_some_and(|f| f == "YES") {
                t.attributes.insert("FORCED".into(), "YES".into());
            }
            renditions.push(t);
        } else if line.starts_with('#') {
            continue;
        } else if let Some(mut t) = pending.take() {
            t.playlist_url = Some(resolve_url(url, line));
            t.container = Container::of_url(line, Container::Mp4);
            variants.push(t);
        }
    }
    if variants.is_empty() {
        return Err("HLS: a master playlist without variants".into());
    }
    // Variants listing the same playlist (one per audio group) are one picture: kept once.
    let mut seen = Vec::new();
    variants.retain(|v| {
        let key = (v.playlist_url.clone(), v.bitrate);
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
    // The audio codec of a group's renditions is the one its variants name beside their picture's.
    for r in renditions.iter_mut().filter(|r| r.kind() == TrackType::AUDIO) {
        let codec = variants
            .iter()
            .filter(|v| v.audio_group.is_some() && v.audio_group == r.group)
            .filter_map(|v| v.codecs.as_deref())
            .flat_map(|c| c.split(','))
            .find(|c| !is_video_codec(c) && !is_text_codec(c));
        r.codecs = codec.map(|c| c.trim().to_string());
    }
    // A variant's codecs are its picture's (and its own sound's when muxed): a rendition's are named apart.
    for v in variants.iter_mut() {
        if let Some(codecs) = &v.codecs {
            let keep: Vec<&str> = codecs
                .split(',')
                .map(str::trim)
                .filter(|c| !is_text_codec(c) && (v.muxed_audio || is_video_codec(c) || v.kind() == TrackType::AUDIO))
                .collect();
            v.codecs = Some(keep.join(","));
        }
    }
    presentation.tracks.extend(variants);
    presentation.tracks.extend(renditions);
    for t in presentation.tracks.iter_mut() {
        if t.mime_type.is_none() {
            t.mime_type = Some(mime_of(t.container, t.kind()).into());
        }
    }
    presentation.number_tracks();
    Ok(presentation)
}

/// The MIME type of segments in `container` for a track of `kind`.
pub fn mime_of(container: Container, kind: TrackType) -> &'static str {
    match (container, kind) {
        (Container::Ts, _) => "video/mp2t",
        (Container::WebVtt, _) => "text/vtt",
        (Container::PackedAudio, _) => "audio/aac",
        (Container::WebM, TrackType::AUDIO) => "audio/webm",
        (Container::WebM, _) => "video/webm",
        (_, TrackType::AUDIO) => "audio/mp4",
        (_, TrackType::TEXT) => "application/mp4",
        _ => "video/mp4",
    }
}

fn finish_live(presentation: &mut Presentation, info: MediaPlaylistInfo, track: &StreamTrack) {
    presentation.live = !info.ended;
    if info.ended {
        presentation.duration_us = Some(track.end_us());
    } else {
        presentation.refresh_us = Some(info.target_duration_us.max(1_000_000));
        presentation.live_delay_us = Some(3 * info.target_duration_us.max(1_000_000));
    }
}

/// Reads a media playlist (`text`, read from `url`) into `track`'s segments. A live playlist read again keeps the
/// times of the segments it already had (by their media sequence numbers), so that a moving window stays on one
/// timeline.
pub fn parse_media(text: &str, url: &str, track: &mut StreamTrack) -> Result<MediaPlaylistInfo, String> {
    if !is_playlist(text) {
        return Err("HLS: not a playlist (no #EXTM3U)".into());
    }
    let mut info = MediaPlaylistInfo::default();
    let mut sequence = 0u64;
    let mut duration_us = 0i64;
    let mut range: Option<ByteRange> = None;
    let mut last_range_end: Option<(String, u64)> = None;
    let mut discontinuity = false;
    let mut key: Option<SegmentKey> = None;
    let mut init: Option<Segment> = None;
    let mut segments: Vec<Segment> = Vec::new();
    let mut gap = false;
    // (each listed segment's start from the playlist's first, and its index: gaps count though not kept)
    let mut rel = 0i64;
    let mut index = 0u64;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(v) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            info.target_duration_us = v.trim().parse::<f64>().map_or(0, |s| (s * 1e6) as i64);
        } else if let Some(v) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            sequence = v.trim().parse().unwrap_or(0);
        } else if line == "#EXT-X-ENDLIST" {
            info.ended = true;
        } else if let Some(v) = line.strip_prefix("#EXT-X-PLAYLIST-TYPE:") {
            // A VOD playlist never changes, even without its end tag.
            if v.trim() == "VOD" {
                info.ended = true;
            }
        } else if line == "#EXT-X-DISCONTINUITY" {
            discontinuity = true;
        } else if line == "#EXT-X-GAP" {
            gap = true;
        } else if let Some(v) = line.strip_prefix("#EXTINF:") {
            let seconds = v.split(',').next().unwrap_or("").trim();
            duration_us = seconds.parse::<f64>().map_or(0, |s| (s * 1e6).round() as i64);
        } else if let Some(v) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            range = Some(parse_range(v.trim(), None));
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            let a = attribute_list(rest);
            if let Some(uri) = a.get("URI") {
                let mut s = Segment::new(resolve_url(url, uri), 0, 0, 0);
                s.range = a.get("BYTERANGE").map(|r| parse_range(r, Some(0)));
                s.key = key.clone();
                init = Some(s);
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
            let a = attribute_list(rest);
            key = match a.get("METHOD").map(String::as_str) {
                None | Some("NONE") => None,
                Some(method) => Some(SegmentKey {
                    method: method.to_string(),
                    url: a.get("URI").map(|u| resolve_url(url, u)).unwrap_or_default(),
                    iv: a.get("IV").and_then(|iv| parse_iv(iv)),
                }),
            };
        } else if line.starts_with('#') {
            continue;
        } else {
            let segment_url = resolve_url(url, line);
            // (The playlist's numbers and times are its word: as far as they go, not past it.)
            let number = sequence.saturating_add(index);
            index += 1;
            let mut s = Segment::new(segment_url.clone(), rel, duration_us, number);
            rel = rel.saturating_add(duration_us);
            if let Some(mut r) = range.take() {
                // A range without its offset follows the previous range of the same file.
                if r.offset == u64::MAX {
                    r.offset = match &last_range_end {
                        Some((u, end)) if *u == segment_url => *end,
                        _ => 0,
                    };
                }
                last_range_end = Some((segment_url.clone(), r.offset.saturating_add(r.length)));
                s.range = Some(r);
            }
            s.discontinuity = std::mem::take(&mut discontinuity);
            s.key = key.clone();
            // (a gap, `EXT-X-GAP`, is listed for its time but has nothing to load: kept out)
            if !std::mem::take(&mut gap) {
                segments.push(s);
            }
            duration_us = 0;
        }
    }
    // The times: from where the same numbered segment started on the last reading, or on from the last one known.
    let base = segments.first().map_or(0, |first| {
        let previous = &track.segments;
        let start = if let Some(same) = previous.iter().find(|p| p.number == first.number) {
            same.start_us
        } else if let Some(last) = previous.last().filter(|l| l.number < first.number) {
            let missing = i64::try_from(first.number - last.number - 1).unwrap_or(i64::MAX);
            last.end_us().saturating_add(missing.saturating_mul(info.target_duration_us))
        } else {
            first.start_us
        };
        start.saturating_sub(first.start_us)
    });
    for s in segments.iter_mut() {
        s.start_us = s.start_us.saturating_add(base);
    }
    if init.is_some() {
        track.init = init;
    }
    if let Some(first) = segments.first() {
        track.container = Container::of_url(&first.url, track.container);
        if track.kind() != TrackType::TEXT {
            track.mime_type = Some(mime_of(track.container, track.kind()).into());
        }
    }
    track.segments = segments;
    track.playlist_url = None;
    Ok(info)
}

/// `n[@o]` (`o` missing: [`u64::MAX`], the end of the previous range of the same file).
fn parse_range(text: &str, default_offset: Option<u64>) -> ByteRange {
    let (length, offset) = match text.split_once('@') {
        Some((l, o)) => (l.trim().parse().unwrap_or(0), o.trim().parse().unwrap_or(0)),
        None => (text.trim().parse().unwrap_or(0), default_offset.unwrap_or(u64::MAX)),
    };
    ByteRange { offset, length }
}

fn parse_iv(text: &str) -> Option<[u8; 16]> {
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"))?;
    let hex = format!("{hex:0>32}");
    let mut iv = [0u8; 16];
    for (i, b) in iv.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(iv)
}

/// Updates a presentation's live state from a media playlist just read: ended (it has its end now), or how often to
/// read it again.
pub fn apply_media_info(presentation: &mut Presentation, info: MediaPlaylistInfo) {
    presentation.apply_media_info(info);
}

/// A URI a playlist references (Nucleus's `HlsPlaylists.Reference`); `is_playlist` for a variant or a rendition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub uri: String,
    pub is_playlist: bool,
}

// Tags whose URI attribute names another playlist, and those naming a resource to store.
const PLAYLIST_TAGS: [&str; 2] = ["#EXT-X-MEDIA:", "#EXT-X-I-FRAME-STREAM-INF:"];
const RESOURCE_TAGS: [&str; 3] = ["#EXT-X-MAP:", "#EXT-X-KEY:", "#EXT-X-SESSION-KEY:"];

/// The `URI="…"` of a tag line: its value's position.
fn uri_attribute(line: &str) -> Option<(usize, usize)> {
    let at = line.find("URI=\"")? + 5;
    let end = line[at..].find('"')? + at;
    Some((at, end))
}

/// Keys a platform resolves itself (FairPlay's `skd:`) and inline data aren't fetched.
fn is_storable(uri: &str) -> bool {
    !uri.starts_with("skd:") && !uri.starts_with("data:")
}

/// The URIs `text` references, in order (Nucleus's `HlsPlaylists.references`): variants and renditions, init
/// segments, keys, segments.
pub fn references(text: &str) -> Vec<Reference> {
    let mut out = Vec::new();
    let mut variant_next = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXT-X-STREAM-INF") {
            variant_next = true;
        } else if line.starts_with('#') {
            if let Some((a, b)) = uri_attribute(line) {
                let uri = &line[a..b];
                if is_storable(uri) {
                    if PLAYLIST_TAGS.iter().any(|t| line.starts_with(t)) {
                        out.push(Reference { uri: uri.to_string(), is_playlist: true });
                    } else if RESOURCE_TAGS.iter().any(|t| line.starts_with(t)) {
                        out.push(Reference { uri: uri.to_string(), is_playlist: false });
                    }
                }
            }
        } else {
            let is_playlist = variant_next || kompoz_media_engine::streaming::extension_of(line) == ".m3u8";
            out.push(Reference { uri: line.to_string(), is_playlist });
            variant_next = false;
        }
    }
    out
}

/// `text` with every referenced URI replaced by `replace`'s answer (Nucleus's `HlsPlaylists.rewrite`).
pub fn rewrite(text: &str, mut replace: impl FnMut(&str) -> String) -> String {
    text.lines()
        .map(|raw| {
            let line = raw.trim();
            if line.is_empty() {
                raw.to_string()
            } else if line.starts_with('#') {
                let mut out = raw.to_string();
                let mut from = 0;
                while let Some(rel) = out[from..].find("URI=\"") {
                    let at = from + rel + 5;
                    let Some(end) = out[at..].find('"').map(|e| at + e) else { break };
                    let new = replace(&out[at..end]);
                    out.replace_range(at..end, &new);
                    from = at + new.len() + 1;
                }
                out
            } else {
                replace(line)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACKS: &str = r#"#EXTM3U
#EXT-X-VERSION:7
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="English",LANGUAGE="en",DEFAULT=YES,AUTOSELECT=YES,URI="trk-a-en.m3u8"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="Francais",LANGUAGE="fr",DEFAULT=NO,AUTOSELECT=YES,URI="trk-a-fr.m3u8"
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="subs",NAME="English",LANGUAGE="en",DEFAULT=NO,AUTOSELECT=YES,FORCED=NO,URI="trk-sub-en.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=600000,RESOLUTION=320x240,FRAME-RATE=30.000,CODECS="avc1.42c014,mp4a.40.2",AUDIO="aud",SUBTITLES="subs"
trk-v240.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=1500000,RESOLUTION=640x480,FRAME-RATE=30.000,CODECS="avc1.42c01e,mp4a.40.2",AUDIO="aud",SUBTITLES="subs"
trk-v480.m3u8
"#;

    const VOD: &str = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n\
        #EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MAP:URI=\"hls-init.mp4\"\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXTINF:2.000,\n\
        hls-0.m4s\n#EXTINF:2.000,\nhls-1.m4s\n#EXTINF:2.000,\nhls-2.m4s\n#EXT-X-ENDLIST\n";

    /// (Found by fuzzing, `manifests`) A playlist's largest numbers — its media sequence, its segments' durations and
    /// byte ranges — read again as a live playlist is: its segments' numbers and times as far as they go, no
    /// overflow.
    #[test]
    fn the_largest_numbers_read() {
        let text = "#EXTM3U\n#EXT-X-TARGETDURATION:1e300\n#EXT-X-MEDIA-SEQUENCE:18446744073709551615\n\
            #EXTINF:1e300,\n#EXT-X-BYTERANGE:18446744073709551615@18446744073709551615\na.ts\n\
            #EXTINF:1e300,\n#EXT-X-BYTERANGE:5\na.ts\n#EXTINF:-1e300,\nb.ts\n";
        let mut track = StreamTrack::default();
        parse_media(text, "http://h/p.m3u8", &mut track).unwrap();
        assert_eq!(track.segments.len(), 3);
        assert_eq!(track.segments[1].number, u64::MAX);
        assert_eq!(track.segments[1].range.map(|r| r.offset), Some(u64::MAX));
        // (a moving window: the first segment a later one, after one missing)
        let later = "#EXTM3U\n#EXT-X-TARGETDURATION:1e300\n#EXT-X-MEDIA-SEQUENCE:5\n#EXTINF:1e300,\nc.ts\n";
        track.segments.clear();
        parse_media("#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:3\n#EXTINF:1e300,\nz.ts\n", "http://h/p.m3u8", &mut track).unwrap();
        parse_media(later, "http://h/p.m3u8", &mut track).unwrap();
        assert_eq!(track.segments[0].start_us, i64::MAX);
    }

    // Nucleus's fixtures: hls-tracks.m3u8 (two variants, two audio languages, English subtitles).
    #[test]
    fn a_master_playlist_lists_variants_audio_and_subtitles() {
        let p = parse_master(TRACKS, "http://h/f/hls-tracks.m3u8").unwrap();
        let ids: Vec<&str> = p.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["v:0", "v:1", "a:0", "a:1", "t:0"]);
        let v = &p.tracks[1];
        assert_eq!((v.width, v.height, v.bitrate), (640, 480, 1_500_000));
        assert_eq!(v.codecs.as_deref(), Some("avc1.42c01e"));
        assert_eq!(v.playlist_url.as_deref(), Some("http://h/f/trk-v480.m3u8"));
        assert!(!v.muxed_audio);
        assert_eq!(v.frame_rate, Some(30.0));
        let en = &p.tracks[2];
        assert_eq!((en.label.as_deref(), en.language.as_deref(), en.default), (Some("English"), Some("en"), true));
        assert_eq!(en.codecs.as_deref(), Some("mp4a.40.2"));
        assert_eq!(en.mime_type.as_deref(), Some("audio/mp4"));
        assert!(!p.tracks[3].default);
        let sub = &p.tracks[4];
        assert_eq!((sub.kind(), sub.container), (TrackType::TEXT, Container::WebVtt));
        assert_eq!(sub.playlist_url.as_deref(), Some("http://h/f/trk-sub-en.m3u8"));
    }

    // hls.m3u8: one muxed variant.
    #[test]
    fn a_muxed_variant_carries_its_sound() {
        let text = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000000,RESOLUTION=320x240,CODECS=\"avc1.42c014,mp4a.40.2\"\n\
            hls-media-vod.m3u8\n";
        let p = parse_master(text, "http://h/hls.m3u8").unwrap();
        assert_eq!(p.tracks.len(), 1);
        assert!(p.tracks[0].muxed_audio);
        assert_eq!(p.tracks[0].codecs.as_deref(), Some("avc1.42c014,mp4a.40.2"));
    }

    #[test]
    fn a_media_playlist_lists_its_segments() {
        let mut t = StreamTrack::new("v:0", TrackType::VIDEO);
        let info = parse_media(VOD, "http://h/f/hls-media-vod.m3u8", &mut t).unwrap();
        assert!(info.ended);
        assert_eq!(info.target_duration_us, 2_000_000);
        assert_eq!(t.init.as_ref().unwrap().url, "http://h/f/hls-init.mp4");
        assert_eq!(t.segments.len(), 3);
        assert_eq!(t.segments[2].url, "http://h/f/hls-2.m4s");
        assert_eq!(
            (t.segments[2].start_us, t.segments[2].duration_us, t.segments[2].number),
            (4_000_000, 2_000_000, 2)
        );
        assert_eq!(t.container, Container::Mp4);
        // Given directly, a media playlist is the one variant.
        let p = parse_master(VOD, "http://h/f/hls-media-vod.m3u8").unwrap();
        assert_eq!((p.live, p.duration_us, p.tracks[0].segments.len()), (false, Some(6_000_000), 3));
    }

    // hls-media-live.m3u8 read twice as its window moves: the same segments keep their times.
    #[test]
    fn a_live_window_keeps_its_timeline() {
        let first =
            "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXTINF:2.0,\na.ts\n#EXTINF:2.0,\nb.ts\n";
        let second =
            "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:1\n#EXTINF:2.0,\nb.ts\n#EXTINF:2.0,\nc.ts\n";
        let later = "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:5\n#EXTINF:2.0,\nf.ts\n";
        let mut t = StreamTrack::new("v:0", TrackType::VIDEO);
        let info = parse_media(first, "http://h/live.m3u8", &mut t).unwrap();
        assert!(!info.ended);
        parse_media(second, "http://h/live.m3u8", &mut t).unwrap();
        assert_eq!((t.segments[0].number, t.segments[0].start_us), (1, 2_000_000));
        assert_eq!(t.segments[1].start_us, 4_000_000);
        assert_eq!(t.container, Container::Ts);
        parse_media(later, "http://h/live.m3u8", &mut t).unwrap();
        // two segments (3, 4) missed: target durations
        assert_eq!(t.segments[0].start_us, 10_000_000);
        let p = parse_master(first, "http://h/live.m3u8").unwrap();
        assert!(p.live);
        assert_eq!(p.refresh_us, Some(2_000_000));
    }

    #[test]
    fn byte_ranges_keys_and_discontinuities() {
        let text = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXT-X-MAP:URI=\"main.mp4\",BYTERANGE=\"700@0\"\n\
            #EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\",IV=0x0000000000000000000000000000000A\n\
            #EXTINF:4,\n#EXT-X-BYTERANGE:1000@700\nmain.mp4\n#EXT-X-DISCONTINUITY\n#EXTINF:4,\n\
            #EXT-X-BYTERANGE:500\nmain.mp4\n#EXT-X-KEY:METHOD=NONE\n#EXTINF:4,\nplain.ts\n#EXT-X-ENDLIST\n";
        let mut t = StreamTrack::new("v:0", TrackType::VIDEO);
        parse_media(text, "http://h/x/p.m3u8", &mut t).unwrap();
        assert_eq!(t.init.as_ref().unwrap().range, Some(ByteRange { offset: 0, length: 700 }));
        assert_eq!(t.segments[0].range, Some(ByteRange { offset: 700, length: 1000 }));
        assert_eq!(t.segments[1].range, Some(ByteRange { offset: 1700, length: 500 }));
        assert!(t.segments[1].discontinuity && !t.segments[0].discontinuity);
        let key = t.segments[0].key.as_ref().unwrap();
        assert_eq!((key.method.as_str(), key.url.as_str()), ("AES-128", "http://h/x/key.bin"));
        assert_eq!(key.iv.unwrap()[15], 10);
        assert!(t.segments[2].key.is_none());
    }

    // Nucleus's OfflineDownloaderTest.readsAndRewritesPlaylists.
    #[test]
    fn reads_and_rewrites_playlists() {
        let master = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"en\",URI=\"audio/en.m3u8\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=1\nvideo/720\n#EXT-X-I-FRAME-STREAM-INF:URI=\"iframes.m3u8\"";
        assert_eq!(
            references(master),
            [
                Reference { uri: "audio/en.m3u8".into(), is_playlist: true },
                Reference { uri: "video/720".into(), is_playlist: true },
                Reference { uri: "iframes.m3u8".into(), is_playlist: true },
            ]
        );
        let media = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://key\"\n#EXTINF:2.0,\nseg0.m4s";
        assert_eq!(
            references(media),
            [
                Reference { uri: "init.mp4".into(), is_playlist: false },
                Reference { uri: "seg0.m4s".into(), is_playlist: false },
            ]
        );
        let rewritten = rewrite(media, |u| format!("local-{u}"));
        assert!(rewritten.contains("URI=\"local-init.mp4\"") && rewritten.contains("\nlocal-seg0.m4s"), "{rewritten}");
    }

    // The master playlist made for the test clip: two variants, two languages, Turkish subtitles.
    #[test]
    fn the_clip_master_reads() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/streams");
        let text = std::fs::read_to_string(format!("{dir}/hls-master.m3u8")).unwrap();
        let p = parse_master(&text, "http://h/s/hls-master.m3u8").unwrap();
        let tracks: Vec<(&str, Option<&str>)> = p.tracks.iter().map(|t| (t.id.as_str(), t.label.as_deref())).collect();
        assert_eq!(
            tracks,
            [
                ("v:0", None),
                ("v:1", None),
                ("a:0", Some("English")),
                ("a:1", Some("Français")),
                ("t:0", Some("Türkçe"))
            ]
        );
        let mut v = p.tracks[1].clone();
        let media = std::fs::read_to_string(format!("{dir}/v240.m3u8")).unwrap();
        assert!(parse_media(&media, "http://h/s/v240.m3u8", &mut v).unwrap().ended);
        assert_eq!((v.segments.len(), v.end_us()), (3, 3_000_000));
    }
}
