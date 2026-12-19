//! KompozR's MPEG-DASH: Nucleus's media-dash module. An MPD read into kompoz-media-engine's description of an
//! adaptive stream ([`DashFormat`], a [`StreamingFormat`]), which the platforms that don't play DASH themselves play
//! from:
//!
//! - the web: KompozR's own player over Media Source Extensions (kompoz-platform's; no browser plays an `.mpd`) —
//!   what dash.js does for Nucleus's web module;
//! - Linux: GStreamer plays DASH (dashdemux2) but doesn't tell its variants nor the MPD's events: they're read from
//!   here, as Nucleus's Linux engine reads them;
//! - macOS: AVFoundation plays no DASH; kompoz-media-engine's bridge serves it as HLS on loopback;
//! - offline downloads: every representation's segments stored, the MPD written again naming them (a `SegmentList`
//!   with its timeline, the events kept).
//!
//! Android plays DASH with Media3's own DASH module (the `:kompoz-media-dash` Gradle module, as Nucleus's media-dash
//! brings `media3-exoplayer-dash`). kompoz-platform registers the format as it sets its engine.

pub mod mpd;

use kompoz_media_engine::TrackType;
use kompoz_media_engine::streaming::{
    Container, Presentation, StorePlan, StoreResource, StreamTrack, StreamingFormat, path_of,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;

pub use mpd::{expand_template, parse_date_time, parse_duration, parse_mpd};

/// DASH's MIME type.
pub const DASH_MIME_TYPE: &str = "application/dash+xml";

/// MPEG-DASH as a [`StreamingFormat`] (what kompoz-platform registers).
#[derive(Clone, Copy, Debug, Default)]
pub struct DashFormat;

// (stage 20) A KompozR library: MPEG-DASH registered with kompoz-media-engine as the program links it (once per
// process, before any platform starts), for every engine, the downloads and the web's player to read.
fn register() {
    kompoz_media_engine::streaming::register_streaming_format(format());
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-media-dash").on_register(register));

/// The format, to register.
pub fn format() -> Arc<dyn StreamingFormat> {
    Arc::new(DashFormat)
}

/// Whether `uri` names an MPD (by its path's extension, as Nucleus's `DashJsPlayer.handles`).
pub fn is_dash_uri(uri: &str) -> bool {
    path_of(uri).to_ascii_lowercase().ends_with(".mpd")
}

impl StreamingFormat for DashFormat {
    fn name(&self) -> &'static str {
        "DASH"
    }

    fn handles(&self, uri: &str) -> bool {
        is_dash_uri(uri)
    }

    fn mime_type(&self) -> &'static str {
        DASH_MIME_TYPE
    }

    fn parse(&self, text: &str, url: &str, now_ms: i64) -> Result<Presentation, String> {
        parse_mpd(text, url, now_ms)
    }

    fn store_plan(
        &self,
        text: &str,
        url: &str,
        name: &mut dyn FnMut(&str, bool) -> String,
    ) -> Result<StorePlan, String> {
        let presentation = parse_mpd(text, url, 0)?;
        if presentation.live {
            return Err("DASH: a live stream can't be stored".into());
        }
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        let mut resources = Vec::new();
        let mut local = |u: &str, resources: &mut Vec<StoreResource>| -> String {
            names
                .entry(u.to_string())
                .or_insert_with(|| {
                    let n = name(u, false);
                    resources.push(StoreResource { url: u.to_string(), name: n.clone(), manifest: false });
                    n
                })
                .clone()
        };
        let mut localized = presentation.clone();
        for track in localized.tracks.iter_mut() {
            if let Some(init) = track.init.as_mut() {
                init.url = local(&init.url, &mut resources);
            }
            if let Some(index) = track.index.as_mut() {
                index.url = local(&index.url, &mut resources);
            }
            for s in track.segments.iter_mut() {
                s.url = local(&s.url, &mut resources);
                if let Some(init) = s.init.as_mut() {
                    init.url = local(&init.url, &mut resources);
                }
            }
        }
        Ok(StorePlan { resources, text: write_mpd(&localized) })
    }

    /// The MPD with the other video representations taken out (by their ids).
    fn keep_variant(&self, text: &str, url: &str, keep: &StreamTrack) -> Option<String> {
        let presentation = parse_mpd(text, url, 0).ok()?;
        let kept = keep.attributes.get("RepresentationID")?;
        let mut out = text.to_string();
        for other in presentation.tracks_of(TrackType::VIDEO) {
            let Some(id) = other.attributes.get("RepresentationID").filter(|id| *id != kept) else { continue };
            out = remove_element(&out, "Representation", "id", id)?;
        }
        Some(out)
    }

    fn stored_manifest_name(&self) -> &'static str {
        "manifest.mpd"
    }
}

/// `text` without the first element `<name …>` whose attribute `attribute` is `value` (self-closed, or up to its
/// closing tag); none when there is none.
pub fn remove_element(text: &str, name: &str, attribute: &str, value: &str) -> Option<String> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(rel) = text[from..].find(&open) {
        let start = from + rel;
        let after = text[start + open.len()..].chars().next()?;
        let tag_end = start + text[start..].find('>')?;
        let tag = &text[start..=tag_end];
        let wanted = [
            format!(" {attribute}=\"{value}\""),
            format!("\t{attribute}=\"{value}\""),
            format!("\n{attribute}=\"{value}\""),
        ];
        if (after.is_whitespace() || after == '>' || after == '/') && wanted.iter().any(|w| tag.contains(w.as_str())) {
            let end = if tag.ends_with("/>") {
                tag_end + 1
            } else {
                let close = format!("</{name}>");
                tag_end + text[tag_end..].find(&close)? + close.len()
            };
            return Some(format!("{}{}", &text[..start], &text[end..]));
        }
        from = start + open.len();
    }
    None
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn range_attr(name: &str, r: Option<kompoz_media_engine::streaming::ByteRange>) -> String {
    r.map(|r| format!(" {name}=\"{}-{}\"", r.offset, r.offset + r.length.max(1) - 1)).unwrap_or_default()
}

/// A static MPD of `p` as it is (its URLs as they are, relative to where it's stored): one period, an adaptation set
/// per kind and language (video variants together), each representation's segments a `SegmentList` with their
/// timeline in µs, a `SegmentBase` one kept with its index, the events kept.
pub fn write_mpd(p: &Presentation) -> String {
    let mut out = String::new();
    let seconds = p.duration_us.unwrap_or_else(|| p.range_us().map_or(0, |r| r.1)) as f64 / 1e6;
    let _ = writeln!(out, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(
        out,
        "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\" \
         profiles=\"urn:mpeg:dash:profile:isoff-on-demand:2011,urn:mpeg:dash:profile:isoff-live:2011\" \
         mediaPresentationDuration=\"PT{seconds:.3}S\" minBufferTime=\"PT2S\">"
    );
    let _ = writeln!(out, "  <Period id=\"0\" start=\"PT0S\">");
    let mut streams: BTreeMap<(String, String), Vec<&kompoz_media_engine::TimedMetadata>> = BTreeMap::new();
    for e in &p.events {
        streams.entry((e.scheme_id_uri.clone(), e.value.clone())).or_default().push(e);
    }
    for ((scheme, value), events) in &streams {
        let _ = writeln!(
            out,
            "    <EventStream schemeIdUri=\"{}\" value=\"{}\" timescale=\"1000\">",
            escape(scheme),
            escape(value)
        );
        for e in events {
            let _ = writeln!(
                out,
                "      <Event presentationTime=\"{}\" duration=\"{}\" id=\"{}\">{}</Event>",
                e.presentation_time_ms,
                e.duration_ms,
                escape(&e.id),
                escape(&e.data)
            );
        }
        let _ = writeln!(out, "    </EventStream>");
    }
    // Adaptation sets: video variants together; audio and text by language.
    let mut sets: Vec<(TrackType, Option<String>, Vec<&StreamTrack>)> = Vec::new();
    for t in &p.tracks {
        let lang = if t.kind() == TrackType::VIDEO { None } else { t.language.clone() };
        match sets.iter_mut().find(|s| s.0 == t.kind() && s.1 == lang) {
            Some(set) => set.2.push(t),
            None => sets.push((t.kind(), lang, vec![t])),
        }
    }
    for (n, (kind, lang, tracks)) in sets.iter().enumerate() {
        let content = match kind {
            TrackType::VIDEO => "video",
            TrackType::AUDIO => "audio",
            TrackType::TEXT => "text",
        };
        let mime = tracks[0].mime_type.clone().unwrap_or_else(|| match (kind, tracks[0].container) {
            (_, Container::WebVtt) => "text/vtt".into(),
            (TrackType::AUDIO, _) => "audio/mp4".into(),
            _ => "video/mp4".into(),
        });
        let lang_attr = lang.as_ref().map(|l| format!(" lang=\"{}\"", escape(l))).unwrap_or_default();
        let _ = writeln!(
            out,
            "    <AdaptationSet id=\"{n}\" contentType=\"{content}\" mimeType=\"{}\"{lang_attr}>",
            escape(&mime)
        );
        if tracks.iter().any(|t| t.default) {
            let _ = writeln!(out, "      <Role schemeIdUri=\"urn:mpeg:dash:role:2011\" value=\"main\"/>");
        }
        if let Some(label) = tracks.iter().find_map(|t| t.label.as_ref()) {
            let _ = writeln!(out, "      <Label>{}</Label>", escape(label));
        }
        for t in tracks {
            let mut attrs = format!(" id=\"{}\" bandwidth=\"{}\"", escape(&t.id.replace(':', "-")), t.bitrate.max(1));
            if t.width > 0 && t.height > 0 {
                let _ = write!(attrs, " width=\"{}\" height=\"{}\"", t.width, t.height);
            }
            if let Some(sar) = t.attributes.get("sar") {
                let _ = write!(attrs, " sar=\"{}\"", escape(sar));
            }
            if let Some(c) = &t.codecs {
                let _ = write!(attrs, " codecs=\"{}\"", escape(c));
            }
            if let Some(f) = t.frame_rate {
                let _ = write!(attrs, " frameRate=\"{f}\"");
            }
            if let Some(r) = t.attributes.get("audioSamplingRate") {
                let _ = write!(attrs, " audioSamplingRate=\"{}\"", escape(r));
            }
            let _ = writeln!(out, "      <Representation{attrs}>");
            if let (Some(index), Some(range)) = (&t.index, t.index.as_ref().and_then(|i| i.range)) {
                let _ = writeln!(out, "        <BaseURL>{}</BaseURL>", escape(&index.url));
                let _ = writeln!(out, "        <SegmentBase{}>", range_attr("indexRange", Some(range)));
                if let Some(init) = &t.init {
                    let _ = writeln!(out, "          <Initialization{}/>", range_attr("range", init.range));
                }
                let _ = writeln!(out, "        </SegmentBase>");
            } else if t.init.is_none() && t.segments.len() == 1 && t.segments[0].range.is_none() {
                let _ = writeln!(out, "        <BaseURL>{}</BaseURL>", escape(&t.segments[0].url));
            } else {
                let _ = writeln!(out, "        <SegmentList timescale=\"1000000\">");
                if let Some(init) = &t.init {
                    let _ = writeln!(
                        out,
                        "          <Initialization sourceURL=\"{}\"{}/>",
                        escape(&init.url),
                        range_attr("range", init.range)
                    );
                }
                let _ = writeln!(out, "          <SegmentTimeline>");
                for s in &t.segments {
                    let _ =
                        writeln!(out, "            <S t=\"{}\" d=\"{}\"/>", s.start_us.max(0), s.duration_us.max(1));
                }
                let _ = writeln!(out, "          </SegmentTimeline>");
                for s in &t.segments {
                    let _ = writeln!(
                        out,
                        "          <SegmentURL media=\"{}\"{}/>",
                        escape(&s.url),
                        range_attr("mediaRange", s.range)
                    );
                }
                let _ = writeln!(out, "        </SegmentList>");
            }
            let _ = writeln!(out, "      </Representation>");
        }
        let _ = writeln!(out, "    </AdaptationSet>");
    }
    let _ = writeln!(out, "  </Period>");
    let _ = writeln!(out, "</MPD>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/streams");

    // A stored MPD names the stored files and reads back as the same presentation.
    #[test]
    fn a_stream_is_stored_under_local_names() {
        let text = std::fs::read_to_string(format!("{FIXTURES}/nucleus/dash-events.mpd")).unwrap();
        let mut n = 0;
        let mut namer = |u: &str, _| {
            n += 1;
            format!("r{n}{}", kompoz_media_engine::streaming::extension_of(u))
        };
        let plan = DashFormat.store_plan(&text, "http://h/f/dash-events.mpd", &mut namer).unwrap();
        // 2 representations: an init and 3 segments each
        assert_eq!(plan.resources.len(), 8);
        assert_eq!(plan.resources[0].url, "http://h/f/trk-v240-init.mp4");
        assert_eq!(plan.resources[0].name, "r1.mp4");
        let stored = parse_mpd(&plan.text, "http://127.0.0.1:1/id/manifest.mpd", 0).unwrap();
        let original = parse_mpd(&text, "http://h/f/dash-events.mpd", 0).unwrap();
        assert_eq!(stored.tracks.len(), original.tracks.len());
        assert_eq!(stored.events, original.events);
        assert_eq!(stored.duration_us, original.duration_us);
        let (a, b) = (&stored.tracks[0], &original.tracks[0]);
        assert_eq!(a.init.as_ref().unwrap().url, "http://127.0.0.1:1/id/r1.mp4");
        let times = |t: &StreamTrack| t.segments.iter().map(|s| (s.start_us, s.duration_us)).collect::<Vec<_>>();
        assert_eq!(times(a), times(b));
        assert_eq!((a.width, a.codecs.clone()), (b.width, b.codecs.clone()));
        // A live MPD isn't stored.
        let live = "<MPD type=\"dynamic\" availabilityStartTime=\"1970-01-01T00:00:00Z\"><Period><AdaptationSet mimeType=\"audio/mp4\">\
            <SegmentTemplate media=\"a$Number$.m4s\" duration=\"2\"/><Representation id=\"a\" bandwidth=\"1\"/></AdaptationSet></Period></MPD>";
        assert!(DashFormat.store_plan(live, "http://h/l.mpd", &mut namer).is_err());
    }

    // The fixtures made from the test clip: the MPD's tracks, and a SegmentBase file's index read into segments.
    #[test]
    fn clip_fixtures_read() {
        let text = std::fs::read_to_string(format!("{FIXTURES}/dash.mpd")).unwrap();
        let p = parse_mpd(&text, "http://h/s/dash.mpd", 0).unwrap();
        let ids: Vec<(&str, i32)> = p.tracks.iter().map(|t| (t.id.as_str(), t.height)).collect();
        assert_eq!(ids, [("v:0", 120), ("v:1", 240), ("a:0", 0), ("a:1", 0), ("t:0", 0)]);
        let en = &p.tracks[2];
        assert_eq!(en.segments.len(), 4);
        assert_eq!(en.segments[3].url, "http://h/s/a-en-3.m4s");
        assert_eq!(en.label.as_deref(), Some("English"));
        assert_eq!(p.events.len(), 3);
        let sidx = std::fs::read_to_string(format!("{FIXTURES}/dash-sidx.mpd")).unwrap();
        let mut p = parse_mpd(&sidx, "http://h/s/dash-sidx.mpd", 0).unwrap();
        let file = std::fs::read(format!("{FIXTURES}/dash-sidx.mp4")).unwrap();
        let track = &mut p.tracks[0];
        let range = track.index.as_ref().unwrap().range.unwrap();
        let index = &file[range.offset as usize..(range.offset + range.length) as usize];
        kompoz_media_engine::streaming::apply_segment_index(track, index, 0).unwrap();
        assert_eq!(track.segments.len(), 3);
        let first = track.segments[0].range.unwrap();
        assert_eq!(first.offset, range.offset + range.length);
        // each range a moof
        assert_eq!(&file[first.offset as usize + 4..first.offset as usize + 8], b"moof");
        let last = track.segments[2].range.unwrap();
        // (what follows the last fragment is ffmpeg's random access index, not media)
        let end = (last.offset + last.length) as usize;
        assert!(end == file.len() || &file[end + 4..end + 8] == b"mfra", "{end} of {}", file.len());
        assert!((track.end_us() - 3_000_000).abs() < 100_000, "{}", track.end_us());
    }

    #[test]
    fn an_mpd_keeps_one_variant() {
        let text = std::fs::read_to_string(format!("{FIXTURES}/dash.mpd")).unwrap();
        let url = "http://h/s/dash.mpd";
        let p = parse_mpd(&text, url, 0).unwrap();
        let kept = DashFormat.keep_variant(&text, url, &p.tracks[1]).unwrap();
        let q = parse_mpd(&kept, url, 0).unwrap();
        let video: Vec<i32> = q.tracks_of(TrackType::VIDEO).map(|t| t.height).collect();
        assert_eq!(video, [240]);
        assert_eq!(q.tracks.len(), p.tracks.len() - 1);
    }
}
