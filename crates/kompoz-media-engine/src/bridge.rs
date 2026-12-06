//! (stage 17 V6a) The bridge: a DASH or Smooth Streaming presentation served as HLS on loopback, for an engine that
//! plays HLS but neither of them (macOS's AVFoundation). Read by kompoz-media-engine's formats (kompoz-media-dash,
//! -smoothstreaming), it is written as an HLS master playlist — a variant per video representation (its size,
//! bitrate and codecs), an audio rendition per audio track, a WebVTT subtitle rendition per text track — and a media
//! playlist per track listing its segments; the segments themselves fetched from the stream's server with its
//! headers as the engine asks for them, made playable on the way (Smooth Streaming's: an initialization segment made
//! from the manifest, each fragment given its decode time). A live presentation's manifest is read again as often
//! as it says when its playlists are asked for, which then list what it lists (without an end).
//!
//! Served by [`crate::loopback`]'s `bridge` route: `/bridge/<id>/master.m3u8`, `/bridge/<id>/<track>.m3u8`,
//! `/bridge/<id>/<track>/init.mp4`, `/bridge/<id>/<track>/<number>.m4s` (`.vtt`); a bridged stream is
//! [`bridge_url`]'s and lives until [`close_bridge`], on a loopback port of its own.

use crate::http::fetch;
use crate::loopback::{LoopbackRequest, LoopbackResponse, loopback_url, register_loopback_route};
use crate::streaming::{
    Container, Presentation, StreamTrack, StreamingFormat, apply_segment_index, streaming_format_for,
};
use crate::types::{TimedMetadata, TrackType};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

struct Bridged {
    uri: String,
    headers: Vec<(String, String)>,
    format: Arc<dyn StreamingFormat>,
    /// The presentation as last read, and when.
    presentation: Option<(Presentation, Instant)>,
}

fn bridges() -> &'static Mutex<BTreeMap<u64, Bridged>> {
    static BRIDGES: OnceLock<Mutex<BTreeMap<u64, Bridged>>> = OnceLock::new();
    BRIDGES.get_or_init(|| {
        register_loopback_route("bridge", Arc::new(serve));
        Mutex::new(BTreeMap::new())
    })
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// Whether `uri` is a stream the bridge serves (DASH, Smooth Streaming: a registered format other than HLS).
pub fn bridges_uri(uri: &str) -> bool {
    streaming_format_for(uri).is_some_and(|f| f.name() != "HLS")
}

/// The loopback URL of `uri` (a DASH or Smooth Streaming manifest) served as HLS, its requests sent with `headers`;
/// its id (for [`close_bridge`], [`bridge_events`]) and URL.
pub fn bridge_url(uri: &str, headers: &BTreeMap<String, String>) -> Result<(u64, String), String> {
    let format = streaming_format_for(uri).ok_or_else(|| format!("{uri}: no streaming format plays it"))?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    bridges().lock().unwrap_or_else(|e| e.into_inner()).insert(
        id,
        Bridged {
            uri: uri.to_string(),
            headers: headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            format,
            presentation: None,
        },
    );
    Ok((id, loopback_url("bridge", &format!("{id}/master.m3u8"))?))
}

/// Forgets the bridged stream `id` (its session released).
pub fn close_bridge(id: u64) {
    bridges().lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    // (its server too: each bridged stream has its own)
    crate::loopback::close_loopback("bridge", &id.to_string());
}

/// The bridged stream's manifest events (a DASH `EventStream`'s), once its manifest was read: what the engine
/// delivers as playback crosses them (HLS has no place for them).
pub fn bridge_events(id: u64) -> Vec<TimedMetadata> {
    bridges()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&id)
        .and_then(|b| b.presentation.as_ref().map(|p| p.0.events.clone()))
        .unwrap_or_default()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// The presentation of `id`, read (again when live and due): its segment indexes read too.
fn presentation(id: u64) -> Result<(Presentation, Arc<dyn StreamingFormat>, Vec<(String, String)>), String> {
    let (uri, headers, format, cached) = {
        let all = bridges().lock().unwrap_or_else(|e| e.into_inner());
        let b = all.get(&id).ok_or("no such bridged stream")?;
        (b.uri.clone(), b.headers.clone(), b.format.clone(), b.presentation.clone())
    };
    if let Some((p, read)) = &cached {
        let due = p.live && read.elapsed().as_micros() as i64 >= p.refresh_us.unwrap_or(2_000_000);
        if !due {
            return Ok((p.clone(), format, headers));
        }
    }
    let (body, answered) = fetch(&uri, &headers, None)?;
    let mut p = format.parse(&String::from_utf8_lossy(&body), &answered, now_ms())?;
    for t in p.tracks.iter_mut() {
        if let Some(index) = t.index.clone() {
            let range = index.range.map(|r| (r.offset, Some(r.offset + r.length.max(1) - 1)));
            let (bytes, _) = fetch(&index.url, &headers, range)?;
            let offset = t.attributes.get("indexOffsetUs").and_then(|o| o.parse().ok()).unwrap_or(0);
            apply_segment_index(t, &bytes, offset)?;
        }
    }
    if let Some(b) = bridges().lock().unwrap_or_else(|e| e.into_inner()).get_mut(&id) {
        b.presentation = Some((p.clone(), Instant::now()));
    }
    Ok((p, format, headers))
}

/// A track id as a path segment (`v:0` → `v-0`), and back.
fn track_path(id: &str) -> String {
    id.replace(':', "-")
}

fn track_of_path(p: &Presentation, path: &str) -> Option<StreamTrack> {
    p.tracks.iter().find(|t| track_path(&t.id) == path).cloned()
}

fn quoted(s: &str) -> String {
    s.replace('"', "'")
}

/// The master playlist of `p`.
pub fn master_playlist(p: &Presentation) -> String {
    let mut out = String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n");
    let audio: Vec<&StreamTrack> = p.tracks_of(TrackType::AUDIO).collect();
    let text: Vec<&StreamTrack> = p.tracks_of(TrackType::TEXT).filter(|t| t.container == Container::WebVtt).collect();
    let default_audio = audio.iter().position(|a| a.default).unwrap_or(0);
    for (i, a) in audio.iter().enumerate() {
        let name = a.label.clone().or_else(|| a.language.clone()).unwrap_or_else(|| format!("Audio {}", i + 1));
        let _ = write!(out, "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"{}\"", quoted(&format!("{name} {i}")));
        if let Some(l) = &a.language {
            let _ = write!(out, ",LANGUAGE=\"{}\"", quoted(l));
        }
        let yes = if i == default_audio { "YES" } else { "NO" };
        let _ = writeln!(out, ",DEFAULT={yes},AUTOSELECT=YES,URI=\"{}.m3u8\"", track_path(&a.id));
    }
    for (i, t) in text.iter().enumerate() {
        let name = t.label.clone().or_else(|| t.language.clone()).unwrap_or_else(|| format!("Subtitles {}", i + 1));
        let _ = write!(out, "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"s\",NAME=\"{}\"", quoted(&format!("{name} {i}")));
        if let Some(l) = &t.language {
            let _ = write!(out, ",LANGUAGE=\"{}\"", quoted(l));
        }
        let _ = writeln!(out, ",DEFAULT=NO,AUTOSELECT=NO,URI=\"{}.m3u8\"", track_path(&t.id));
    }
    let audio_codec = audio.get(default_audio).and_then(|a| a.codecs.clone());
    let audio_rate = audio.get(default_audio).map_or(0, |a| a.bitrate);
    let video: Vec<&StreamTrack> = p.tracks_of(TrackType::VIDEO).collect();
    if video.is_empty() {
        // An audio-only presentation: its renditions are the variants.
        for a in &audio {
            let _ = write!(out, "#EXT-X-STREAM-INF:BANDWIDTH={}", a.bitrate.max(1));
            if let Some(c) = &a.codecs {
                let _ = write!(out, ",CODECS=\"{}\"", quoted(c));
            }
            let _ = writeln!(out, "\n{}.m3u8", track_path(&a.id));
        }
        return out;
    }
    for v in video {
        let _ = write!(out, "#EXT-X-STREAM-INF:BANDWIDTH={}", (v.bitrate + audio_rate).max(1));
        // (HLS's resolution is the shown one: an anamorphic DASH variant's pixels' shape applied)
        let (width, height) = v.display_size();
        if width > 0 && height > 0 {
            let _ = write!(out, ",RESOLUTION={width}x{height}");
        }
        if let Some(f) = v.frame_rate {
            let _ = write!(out, ",FRAME-RATE={f:.3}");
        }
        let codecs: Vec<String> = v.codecs.iter().chain(audio_codec.iter()).cloned().collect();
        if !codecs.is_empty() {
            let _ = write!(out, ",CODECS=\"{}\"", quoted(&codecs.join(",")));
        }
        if !audio.is_empty() {
            out.push_str(",AUDIO=\"a\"");
        }
        if !text.is_empty() {
            out.push_str(",SUBTITLES=\"s\"");
        }
        let _ = writeln!(out, "\n{}.m3u8", track_path(&v.id));
    }
    out
}

/// The media playlist of `track` (of `p`): its initialization segment and segments by the bridge's names.
pub fn media_playlist(p: &Presentation, track: &StreamTrack, has_init: bool) -> String {
    let path = track_path(&track.id);
    let target = track.segments.iter().map(|s| s.duration_us).max().unwrap_or(1_000_000);
    let first = track.segments.first().map_or(0, |s| s.number);
    let mut out = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:{first}\n#EXT-X-INDEPENDENT-SEGMENTS\n",
        (target as f64 / 1e6).ceil().max(1.0) as i64
    );
    if !p.live {
        out.push_str("#EXT-X-PLAYLIST-TYPE:VOD\n");
    }
    let vtt = track.container == Container::WebVtt;
    if has_init && !vtt {
        let _ = writeln!(out, "#EXT-X-MAP:URI=\"{path}/init.mp4\"");
    }
    let mut init = track.init.as_ref().map(|i| (i.url.clone(), i.range));
    for s in &track.segments {
        let own = s.init.as_ref().map(|i| (i.url.clone(), i.range));
        if own.is_some() && own != init {
            init = own;
            let _ = writeln!(out, "#EXT-X-DISCONTINUITY\n#EXT-X-MAP:URI=\"{path}/init-{}.mp4\"", s.number);
        } else if s.discontinuity {
            out.push_str("#EXT-X-DISCONTINUITY\n");
        }
        let _ = writeln!(
            out,
            "#EXTINF:{:.6},\n{path}/{}.{}",
            s.duration_us as f64 / 1e6,
            s.number,
            if vtt { "vtt" } else { "m4s" }
        );
    }
    if !p.live {
        out.push_str("#EXT-X-ENDLIST\n");
    }
    out
}

fn serve(r: &LoopbackRequest) -> LoopbackResponse {
    match answer(r) {
        Ok(response) => response,
        Err((status, why)) => LoopbackResponse::status(status, &why),
    }
}

fn answer(r: &LoopbackRequest) -> Result<LoopbackResponse, (u16, String)> {
    let (id, rest) = r.path.split_once('/').ok_or((404, "no such path".to_string()))?;
    let id: u64 = id.parse().map_err(|_| (404, "no such stream".to_string()))?;
    let (p, format, headers) = presentation(id).map_err(|e| (502, e))?;
    if rest == "master.m3u8" {
        return Ok(LoopbackResponse::bytes("application/vnd.apple.mpegurl", master_playlist(&p).into_bytes()));
    }
    if let Some(track) = rest.strip_suffix(".m3u8").and_then(|t| track_of_path(&p, t)) {
        let has_init = track.init.is_some() || format.init_segment(&track).is_some();
        return Ok(LoopbackResponse::bytes(
            "application/vnd.apple.mpegurl",
            media_playlist(&p, &track, has_init).into_bytes(),
        ));
    }
    let (track_part, file) = rest.split_once('/').ok_or((404, "no such path".to_string()))?;
    let track = track_of_path(&p, track_part).ok_or((404, "no such track".to_string()))?;
    let get = |url: &str, range: Option<crate::streaming::ByteRange>| {
        fetch(url, &headers, range.map(|r| (r.offset, Some(r.offset + r.length.max(1) - 1))))
            .map(|(b, _)| b)
            .map_err(|e| (502, e))
    };
    if file == "init.mp4" {
        let bytes = match &track.init {
            Some(i) => get(&i.url, i.range)?,
            None => format.init_segment(&track).ok_or((404, "no initialization segment".to_string()))?,
        };
        return Ok(LoopbackResponse::bytes("video/mp4", bytes));
    }
    if let Some(n) = file.strip_prefix("init-").and_then(|f| f.strip_suffix(".mp4")) {
        let n: u64 = n.parse().map_err(|_| (404, "no such segment".to_string()))?;
        let init = track
            .segments
            .iter()
            .find(|s| s.number == n)
            .and_then(|s| s.init.clone())
            .ok_or((404, "no such initialization segment".to_string()))?;
        return Ok(LoopbackResponse::bytes("video/mp4", get(&init.url, init.range)?));
    }
    let (n, extension) = file.rsplit_once('.').ok_or((404, "no such segment".to_string()))?;
    let n: u64 = n.parse().map_err(|_| (404, "no such segment".to_string()))?;
    let segment = track.segments.iter().find(|s| s.number == n).cloned().ok_or((404, "no such segment".to_string()))?;
    let bytes = get(&segment.url, segment.range)?;
    if extension == "vtt" {
        // (WebVTT in HLS beside fragmented MP4: its cues on the media's own clock)
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let mapped = match text.find('\n') {
            Some(at) if !text.contains("X-TIMESTAMP-MAP") => {
                format!("{}\nX-TIMESTAMP-MAP=MPEGTS:0,LOCAL:00:00:00.000{}", &text[..at], &text[at..])
            }
            _ => text,
        };
        return Ok(LoopbackResponse::bytes("text/vtt", mapped.into_bytes()));
    }
    let finished = format.finish_segment(&track, &segment, bytes, None).map_err(|e| (502, e))?;
    Ok(LoopbackResponse::bytes("video/mp4", finished))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::streaming::Segment;

    fn presentation() -> Presentation {
        let mut v = StreamTrack::new("v:0", TrackType::VIDEO);
        (v.width, v.height, v.bitrate, v.codecs) = (320, 240, 400_000, Some("avc1.42c00d".into()));
        v.init = Some(Segment::new("http://h/v-init.mp4", 0, 0, 0));
        v.segments =
            (0..2).map(|n| Segment::new(format!("http://h/v-{n}.m4s"), n * 1_000_000, 1_000_000, n as u64)).collect();
        let mut a = StreamTrack::new("a:0", TrackType::AUDIO);
        (a.language, a.codecs, a.default, a.bitrate) = (Some("en".into()), Some("mp4a.40.2".into()), true, 64_000);
        let mut t = StreamTrack::new("t:0", TrackType::TEXT);
        (t.language, t.container) = (Some("tr".into()), Container::WebVtt);
        t.segments = vec![Segment::new("http://h/s.vtt", 0, 3_000_000, 0)];
        Presentation { tracks: vec![v, a, t], duration_us: Some(2_000_000), ..Presentation::default() }
    }

    #[test]
    fn a_presentation_is_written_as_hls() {
        let p = presentation();
        let master = master_playlist(&p);
        assert!(master.contains("#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"en 0\",LANGUAGE=\"en\",DEFAULT=YES,AUTOSELECT=YES,URI=\"a-0.m3u8\""), "{master}");
        assert!(master.contains("TYPE=SUBTITLES,GROUP-ID=\"s\""), "{master}");
        assert!(master.contains("#EXT-X-STREAM-INF:BANDWIDTH=464000,RESOLUTION=320x240,CODECS=\"avc1.42c00d,mp4a.40.2\",AUDIO=\"a\",SUBTITLES=\"s\"\nv-0.m3u8"), "{master}");
        let media = media_playlist(&p, &p.tracks[0], true);
        assert!(media.contains("#EXT-X-MAP:URI=\"v-0/init.mp4\""));
        assert!(media.contains("#EXTINF:1.000000,\nv-0/1.m4s"));
        assert!(media.ends_with("#EXT-X-ENDLIST\n"));
        let text = media_playlist(&p, &p.tracks[2], false);
        assert!(text.contains("t-0/0.vtt") && !text.contains("EXT-X-MAP"));
        // the parsed bridge reads back as HLS
        let back = crate::streaming::attribute_list("BANDWIDTH=1,CODECS=\"a,b\"");
        assert_eq!(back["CODECS"], "a,b");
    }
}
