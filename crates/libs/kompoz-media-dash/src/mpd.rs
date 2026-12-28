//! MPEG-DASH's Media Presentation Description (ISO/IEC 23009-1) read into an adaptive stream's description: its
//! periods' adaptation sets and representations, their segments however the MPD lists them (`SegmentTemplate` by
//! `$Number$` or `$Time$`, with or without a `SegmentTimeline`; `SegmentList`; `SegmentBase` and its `sidx`; a lone
//! `BaseURL`), what a live (`dynamic`) MPD makes available at a time, and its `EventStream` events.

use kompoz_media_engine::TimedMetadata;
use kompoz_media_engine::TrackType;
use kompoz_media_engine::streaming::{
    ByteRange, Container, MAX_SEGMENTS, Presentation, Segment, StreamTrack, resolve_url,
};
use roxmltree::Node;
use std::collections::BTreeMap;

const MICROS: f64 = 1_000_000.0;

/// An ISO 8601 duration (`PT1H2M3.5S`, `P1DT2H`) in seconds; none for one that isn't (or a number of seconds
/// past a double's range).
pub fn parse_duration(text: &str) -> Option<f64> {
    let t = text.trim();
    let negative = t.starts_with('-');
    let t = t.trim_start_matches('-').strip_prefix('P')?;
    let (mut total, mut number, mut in_time) = (0.0, String::new(), false);
    for c in t.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' | '.' | ',' => number.push(if c == ',' { '.' } else { c }),
            _ => {
                let v: f64 = number.parse().ok()?;
                number.clear();
                total += v * match (c, in_time) {
                    ('Y', false) => 365.0 * 86400.0,
                    ('M', false) => 30.0 * 86400.0,
                    ('W', false) => 7.0 * 86400.0,
                    ('D', false) => 86400.0,
                    ('H', true) => 3600.0,
                    ('M', true) => 60.0,
                    ('S', true) => 1.0,
                    _ => return None,
                };
            }
        }
    }
    (number.is_empty() && total.is_finite()).then_some(if negative { -total } else { total })
}

/// An ISO 8601 date and time, as XML Schema's `dateTime` writes it (`2024-05-01T10:00:00.5Z`, `+02:00` offsets,
/// none: UTC), in Unix milliseconds; none for one that isn't: a field not of digits or out of its range (months 1
/// to 12, the month's days, hours to 24:00:00, minutes and seconds below 60, offsets to 14:00), or a time further
/// from 1970 than an `i64` of milliseconds reaches.
pub fn parse_date_time(text: &str) -> Option<i64> {
    // (decimal digits only: `str::parse` would take a sign, and a float's `inf`, `NaN` or `1e3`)
    fn digits(text: &str) -> Option<i64> {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        text.parse().ok()
    }
    let t = text.trim();
    let (date, time) = t.split_once('T')?;
    let mut d = date.split('-');
    let (y, m, day) = (digits(d.next()?)?, digits(d.next()?)?, digits(d.next()?)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let month_days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if d.next().is_some() || !(1..=12).contains(&m) || !(1..=month_days[m as usize - 1]).contains(&day) {
        return None;
    }
    let (clock, offset_s) = if let Some(c) = time.strip_suffix('Z') {
        (c, 0)
    } else if let Some(at) = time.rfind(['+', '-']) {
        let (c, o) = time.split_at(at);
        let sign = if o.starts_with('-') { -1 } else { 1 };
        let mut parts = o[1..].split(':');
        let (h, mi) = (digits(parts.next()?)?, parts.next().map_or(Some(0), digits)?);
        if parts.next().is_some() || mi >= 60 || h.checked_mul(60)?.checked_add(mi)? > 14 * 60 {
            return None;
        }
        (c, sign * (h * 3600 + mi * 60))
    } else {
        (time, 0)
    };
    let mut c = clock.split(':');
    let (h, mi) = (digits(c.next()?)?, digits(c.next()?)?);
    let s = match c.next() {
        // (whole seconds' digits, then a fraction's)
        Some(s) => {
            let (whole, fraction) = s.split_once('.').unwrap_or((s, "0"));
            if digits(whole).is_none() || fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            s.parse::<f64>().ok()?
        }
        None => 0.0,
    };
    if c.next().is_some() || mi >= 60 || s >= 60.0 || h > 24 || (h == 24 && (mi > 0 || s > 0.0)) {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm), in i128: a year of 18 digits is a time beyond reach,
    // not an overflow.
    let (y, m, day) = (i128::from(y), i128::from(m), i128::from(day));
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let whole_s = days * 86400 + i128::from(h * 3600 + mi * 60 - offset_s);
    i64::try_from(whole_s * 1000 + (s * 1000.0).round() as i128).ok()
}

fn children<'a, 'i>(node: Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    node.children().filter(move |n| n.is_element() && n.tag_name().name() == name)
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &'a str) -> Option<Node<'a, 'i>> {
    children(node, name).next()
}

/// `node`'s `BaseURL` resolved against `base`.
fn base_of(node: Node, base: &str) -> String {
    match child(node, "BaseURL").and_then(|b| b.text()) {
        Some(text) => resolve_url(base, text.trim()),
        None => base.to_string(),
    }
}

/// A segment description merged down the levels it may appear at (Period, AdaptationSet, Representation): its
/// attributes and elements, the lower levels' overriding.
#[derive(Clone, Default)]
struct Segmenting<'a, 'i> {
    kind: Option<&'static str>,
    attributes: BTreeMap<String, String>,
    timeline: Option<Node<'a, 'i>>,
    initialization: Option<Node<'a, 'i>>,
    urls: Vec<Node<'a, 'i>>,
    index_url: Option<Node<'a, 'i>>,
}

impl<'a, 'i> Segmenting<'a, 'i> {
    fn merge(&self, level: Node<'a, 'i>) -> Segmenting<'a, 'i> {
        let mut out = self.clone();
        for kind in ["SegmentTemplate", "SegmentList", "SegmentBase"] {
            let Some(node) = child(level, kind) else { continue };
            out.kind = Some(kind);
            for a in node.attributes() {
                out.attributes.insert(a.name().to_string(), a.value().to_string());
            }
            if let Some(t) = child(node, "SegmentTimeline") {
                out.timeline = Some(t);
            }
            if let Some(i) = child(node, "Initialization") {
                out.initialization = Some(i);
            }
            if let Some(i) = child(node, "RepresentationIndex") {
                out.index_url = Some(i);
            }
            let urls: Vec<_> = children(node, "SegmentURL").collect();
            if !urls.is_empty() {
                out.urls = urls;
            }
        }
        out
    }
    fn number(&self, name: &str) -> Option<u64> {
        self.attributes.get(name).and_then(|v| v.parse().ok())
    }
}

/// The widest a template's `%0<n>d` pads a number to: past a `u64`'s 20 digits it adds only zeros, and a width of
/// millions would be that many bytes in each of a representation's segment URLs (as many as `MAX_SEGMENTS`).
const MAX_WIDTH: usize = 64;

/// `$RepresentationID$`, `$Bandwidth$`, `$Number$`, `$Time$` (each with an optional `%0<n>d` width, at most
/// 64) and `$$` replaced in a template; an identifier of another name or width is left as it is written.
pub fn expand_template(template: &str, id: &str, bandwidth: u64, number: u64, time: u64) -> String {
    let mut out = String::with_capacity(template.len() + 8);
    let mut rest = template;
    while let Some(start) = rest.find('$') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('$') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = &after[..end];
        let (name, format) = match token.find('%') {
            Some(p) => (&token[..p], Some(&token[p..])),
            None => (token, None),
        };
        let width = format
            .and_then(|f| f.strip_prefix("%0"))
            .and_then(|f| f.trim_end_matches(['d', 'i', 'u']).parse::<usize>().ok());
        let value = match name {
            _ if width.is_some_and(|w| w > MAX_WIDTH) => None,
            "" => Some("$".to_string()),
            "RepresentationID" => Some(id.to_string()),
            "Bandwidth" => Some(bandwidth.to_string()),
            "Number" => Some(number.to_string()),
            "Time" => Some(time.to_string()),
            _ => None,
        };
        match value {
            Some(v) => match width {
                Some(w) if name != "RepresentationID" => out.push_str(&format!("{v:0>w$}")),
                _ => out.push_str(&v),
            },
            None => {
                out.push('$');
                out.push_str(token);
                out.push('$');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// What a dynamic MPD makes available now: the period's time span available (seconds from the period's start).
struct Availability {
    dynamic: bool,
    /// Seconds into the period it is now (the live edge), for a dynamic MPD.
    now_in_period: f64,
    /// How far back from it segments stay available, seconds.
    depth: Option<f64>,
}

/// The kind of an adaptation set (or a representation), from its content type, MIME type or codecs.
fn kind_of(node: Node, set: Node) -> Option<TrackType> {
    let get = |n: Node, a: &str| n.attribute(a).map(str::to_string);
    let content = get(set, "contentType").or_else(|| get(node, "contentType"));
    let mime = get(node, "mimeType").or_else(|| get(set, "mimeType")).unwrap_or_default();
    let codecs = get(node, "codecs").or_else(|| get(set, "codecs")).unwrap_or_default();
    let by = |s: &str| match s {
        "video" => Some(TrackType::VIDEO),
        "audio" => Some(TrackType::AUDIO),
        "text" | "application" => Some(TrackType::TEXT),
        _ => None,
    };
    content.as_deref().and_then(by).or_else(|| by(mime.split('/').next().unwrap_or(""))).or_else(|| {
        let c = codecs.split('.').next().unwrap_or("");
        match c {
            "stpp" | "wvtt" => Some(TrackType::TEXT),
            "mp4a" | "opus" | "ac-3" | "ec-3" | "flac" | "vorbis" => Some(TrackType::AUDIO),
            "" => None,
            _ => Some(TrackType::VIDEO),
        }
    })
}

/// An MPD (`text`, read from `url`) as a presentation; `now_ms` the wall clock (Unix ms), what a dynamic MPD's
/// available segments are counted from. Tracks numbered; several periods joined, each representation going on with
/// the one at its place in the next period.
pub fn parse_mpd(text: &str, url: &str, now_ms: i64) -> Result<Presentation, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| format!("DASH: the MPD can't be read ({e})"))?;
    let mpd = doc.root_element();
    if mpd.tag_name().name() != "MPD" {
        return Err("DASH: not an MPD".into());
    }
    let dynamic = mpd.attribute("type") == Some("dynamic");
    let total = mpd.attribute("mediaPresentationDuration").and_then(parse_duration);
    let ast_ms = mpd.attribute("availabilityStartTime").and_then(parse_date_time).unwrap_or(0);
    let depth = mpd.attribute("timeShiftBufferDepth").and_then(parse_duration);
    let mut presentation = Presentation {
        url: url.to_string(),
        live: dynamic,
        duration_us: (!dynamic).then(|| total.map(|t| (t * MICROS) as i64)).flatten(),
        refresh_us: mpd.attribute("minimumUpdatePeriod").and_then(parse_duration).map(|s| (s * MICROS) as i64),
        window_us: depth.map(|d| (d * MICROS) as i64),
        live_delay_us: mpd
            .attribute("suggestedPresentationDelay")
            .and_then(parse_duration)
            .map(|s| (s * MICROS) as i64),
        ..Presentation::default()
    };
    let mpd_base = base_of(mpd, url);
    let periods: Vec<Node> = children(mpd, "Period").collect();
    if periods.is_empty() {
        return Err("DASH: the MPD has no period".into());
    }
    let mut tracks: Vec<StreamTrack> = Vec::new();
    // Tracks by (kind, language, place among the period's of that kind and language): how periods join.
    let mut keys: Vec<(TrackType, Option<String>, usize)> = Vec::new();
    let mut previous_end = 0.0;
    let mut max_segment = 0.0f64;
    let mut protected = 0;
    for (p, period) in periods.iter().enumerate() {
        let start = period.attribute("start").and_then(parse_duration).unwrap_or(previous_end);
        let next_start = periods.get(p + 1).and_then(|n| n.attribute("start")).and_then(parse_duration);
        let duration = period
            .attribute("duration")
            .and_then(parse_duration)
            .or_else(|| next_start.map(|n| n - start))
            .or_else(|| total.map(|t| t - start));
        previous_end = start + duration.unwrap_or(0.0);
        // (in f64: an availability start time may be any i64 of milliseconds, a difference past an i64's range)
        let now_in_period = (now_ms as f64 - ast_ms as f64) / 1000.0 - start;
        let availability = Availability { dynamic, now_in_period, depth };
        let period_base = base_of(*period, &mpd_base);
        let period_seg = Segmenting::default().merge(*period);
        for stream in children(*period, "EventStream") {
            let scheme = stream.attribute("schemeIdUri").unwrap_or("").to_string();
            let value = stream.attribute("value").unwrap_or("").to_string();
            let timescale: f64 = stream.attribute("timescale").and_then(|t| t.parse().ok()).unwrap_or(1.0);
            let pto: f64 = stream.attribute("presentationTimeOffset").and_then(|t| t.parse().ok()).unwrap_or(0.0);
            for event in children(stream, "Event") {
                let at: f64 = event.attribute("presentationTime").and_then(|t| t.parse().ok()).unwrap_or(0.0);
                let length: f64 = event.attribute("duration").and_then(|t| t.parse().ok()).unwrap_or(0.0);
                let data = event
                    .attribute("messageData")
                    .map(str::to_string)
                    .unwrap_or_else(|| event.text().unwrap_or("").trim().to_string());
                presentation.events.push(TimedMetadata {
                    scheme_id_uri: scheme.clone(),
                    value: value.clone(),
                    id: event.attribute("id").unwrap_or("").to_string(),
                    data,
                    presentation_time_ms: ((start + (at - pto) / timescale) * 1000.0).round() as i64,
                    duration_ms: (length / timescale * 1000.0).round() as i64,
                });
            }
        }
        let mut places: BTreeMap<(u8, Option<String>), usize> = BTreeMap::new();
        for set in children(*period, "AdaptationSet") {
            if child(set, "ContentProtection").is_some() {
                // (encrypted: Encrypted Media Extensions and the platforms' DRM aren't KompozR's)
                protected += 1;
                continue;
            }
            let set_base = base_of(set, &period_base);
            let set_seg = period_seg.merge(set);
            let lang = set.attribute("lang").map(str::to_string);
            let main = children(set, "Role").any(|r| r.attribute("value") == Some("main"));
            let label = child(set, "Label").and_then(|l| l.text()).map(|t| t.trim().to_string());
            for rep in children(set, "Representation") {
                let Some(kind) = kind_of(rep, set) else { continue };
                if child(rep, "ContentProtection").is_some() {
                    protected += 1;
                    continue;
                }
                let lang = rep.attribute("lang").map(str::to_string).or_else(|| lang.clone());
                let slot = (kind as u8, lang.clone());
                let place = *places.entry(slot.clone()).and_modify(|n| *n += 1).or_insert(0);
                let key = (kind, lang.clone(), place);
                let base = base_of(rep, &set_base);
                let seg = set_seg.merge(rep);
                let attr = |n: &str| rep.attribute(n).or_else(|| set.attribute(n)).map(str::to_string);
                let id = rep.attribute("id").unwrap_or("").to_string();
                let bandwidth: u64 = rep.attribute("bandwidth").and_then(|b| b.parse().ok()).unwrap_or(0);
                let mut track = StreamTrack::new("", kind);
                track.label = label.clone();
                track.language = lang.clone();
                track.default = main;
                track.bitrate = bandwidth;
                track.width = attr("width").and_then(|w| w.parse().ok()).unwrap_or(0);
                track.height = attr("height").and_then(|h| h.parse().ok()).unwrap_or(0);
                track.frame_rate = attr("frameRate").and_then(|f| match f.split_once('/') {
                    Some((a, b)) => Some(a.parse::<f32>().ok()? / b.parse::<f32>().ok()?),
                    None => f.parse().ok(),
                });
                track.codecs = attr("codecs");
                track.mime_type = attr("mimeType");
                track.container = match track.mime_type.as_deref().unwrap_or("") {
                    m if m.ends_with("/webm") => Container::WebM,
                    "text/vtt" => Container::WebVtt,
                    "application/ttml+xml" => Container::Ttml,
                    _ => Container::Mp4,
                };
                track.attributes.insert("RepresentationID".into(), id.clone());
                // (an anamorphic picture's pixels' shape: what it is shown at, StreamTrack::display_size)
                if let Some(sar) = attr("sar") {
                    track.attributes.insert("sar".into(), sar);
                }
                if let Some(rate) = attr("audioSamplingRate") {
                    track.attributes.insert("audioSamplingRate".into(), rate);
                }
                let segment_info = segments_of(&seg, &base, &id, bandwidth, start, duration, &availability)?;
                max_segment = max_segment.max(segment_info.max_duration);
                match keys.iter().position(|k| *k == key) {
                    Some(i) if p > 0 => {
                        // The same place in a later period: it goes on, its first segment after a discontinuity
                        // (and with its own initialization segment if it differs).
                        let existing = &mut tracks[i];
                        let mut first = true;
                        for mut s in segment_info.segments {
                            if first {
                                s.discontinuity = true;
                                if segment_info.init.as_ref().map(|i| (&i.url, i.range))
                                    != existing.init.as_ref().map(|i| (&i.url, i.range))
                                {
                                    s.init = segment_info.init.clone().map(Box::new);
                                }
                                first = false;
                            } else if s.init.is_none() && segment_info.init != existing.init {
                                s.init = segment_info.init.clone().map(Box::new);
                            }
                            existing.segments.push(s);
                        }
                    }
                    _ => {
                        track.init = segment_info.init;
                        track.segments = segment_info.segments;
                        track.index = segment_info.index;
                        if track.index.is_some() {
                            let offset = start * MICROS - segment_info.pto_seconds * MICROS;
                            track.attributes.insert("indexOffsetUs".into(), (offset as i64).to_string());
                        }
                        if let Some(timescale) = seg.number("timescale") {
                            track.timescale = timescale.max(1);
                        }
                        keys.push(key);
                        tracks.push(track);
                    }
                }
            }
        }
    }
    if tracks.is_empty() {
        return Err(if protected > 0 {
            "DASH: every stream is encrypted (DRM isn't played)".into()
        } else {
            "DASH: the MPD has no playable representation".into()
        });
    }
    if dynamic && presentation.live_delay_us.is_none() {
        presentation.live_delay_us = Some((3.0 * max_segment.max(1.0) * MICROS) as i64);
    }
    // Video variants first, then audio, then text, each in the MPD's order: the ids' numbering.
    tracks.sort_by_key(|t| match t.kind() {
        TrackType::VIDEO => 0,
        TrackType::AUDIO => 1,
        TrackType::TEXT => 2,
    });
    // An audio track marked main is the default; without one, the first of each language group isn't forced.
    presentation.tracks = tracks;
    presentation.number_tracks();
    presentation.events.sort_by_key(|e| e.presentation_time_ms);
    Ok(presentation)
}

struct SegmentInfo {
    init: Option<Segment>,
    segments: Vec<Segment>,
    index: Option<Segment>,
    pto_seconds: f64,
    max_duration: f64,
}

fn parse_range(text: &str) -> Option<ByteRange> {
    let (a, b) = text.trim().split_once('-')?;
    let (a, b): (u64, u64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    // (`then_some` would work out the length of a backward range too)
    let length = b.checked_sub(a)?.checked_add(1)?;
    Some(ByteRange { offset: a, length })
}

/// The segments a representation lists, from `period_start` (seconds) on.
fn segments_of(
    seg: &Segmenting,
    base: &str,
    id: &str,
    bandwidth: u64,
    period_start: f64,
    period_duration: Option<f64>,
    availability: &Availability,
) -> Result<SegmentInfo, String> {
    let timescale = seg.number("timescale").unwrap_or(1).max(1) as f64;
    let pto = seg.number("presentationTimeOffset").unwrap_or(0) as f64;
    let start_number = seg.number("startNumber").unwrap_or(1);
    // (µs as an f64: differences of times are taken before they are made integers, which saturate)
    let to_us = |t: f64| ((period_start + (t - pto) / timescale) * MICROS).round();
    let mut info =
        SegmentInfo { init: None, segments: Vec::new(), index: None, pto_seconds: pto / timescale, max_duration: 0.0 };
    let make = |url: String, t: f64, d: f64, number: u64| {
        let start = to_us(t);
        let mut s = Segment::new(url, start as i64, (to_us(t + d) - start) as i64, number);
        s.time = Some(t as u64);
        s
    };
    // The timeline's (time, duration) entries, `r` repeats expanded (a negative one: until the next entry, the
    // period's end, or the live edge).
    let timeline = |end_time: Option<f64>| -> Vec<(f64, f64)> {
        let Some(t) = seg.timeline else { return Vec::new() };
        let entries: Vec<Node> = children(t, "S").collect();
        let mut out = Vec::new();
        let mut time = 0.0;
        for (i, s) in entries.iter().enumerate() {
            // (`t` and `d` are unsigned integers, `r` an integer: the schema's types)
            if let Some(t) = s.attribute("t").and_then(|t| t.parse::<u64>().ok()) {
                time = t as f64;
            }
            let d = s.attribute("d").and_then(|d| d.parse::<u64>().ok()).unwrap_or(0) as f64;
            if d <= 0.0 {
                continue;
            }
            let r: i64 = s.attribute("r").and_then(|r| r.parse().ok()).unwrap_or(0);
            let repeats = if r >= 0 {
                r
            } else {
                let until = entries
                    .get(i + 1)
                    .and_then(|n| n.attribute("t"))
                    .and_then(|t| t.parse::<u64>().ok())
                    .map(|t| t as f64)
                    .or(end_time)
                    .unwrap_or(time + d);
                (((until - time) / d).ceil() - 1.0).max(0.0) as i64
            };
            // (as many as `MAX_SEGMENTS` all told)
            for _ in 0..=repeats.min((MAX_SEGMENTS - out.len()) as i64 - 1) {
                out.push((time, d));
                time += d;
            }
            if out.len() == MAX_SEGMENTS {
                break;
            }
        }
        out
    };
    let period_end_time = period_duration.map(|d| d * timescale + pto);
    let live_end_time =
        availability.dynamic.then_some(availability.now_in_period * timescale + pto).map(
            |live| match period_end_time {
                Some(end) => live.min(end),
                None => live,
            },
        );
    let keep = |t: f64, d: f64| -> bool {
        if !availability.dynamic {
            return true;
        }
        let now = availability.now_in_period * timescale + pto;
        let available = t + d <= now;
        let in_window = availability.depth.is_none_or(|depth| t + d >= now - depth * timescale);
        available && in_window
    };
    match seg.kind {
        Some("SegmentTemplate") => {
            let media = seg.attributes.get("media").ok_or("DASH: a SegmentTemplate without media")?;
            if let Some(init) = seg.attributes.get("initialization") {
                info.init = Some(Segment::new(resolve_url(base, &expand_template(init, id, bandwidth, 0, 0)), 0, 0, 0));
            }
            let entries = timeline(period_end_time.or(live_end_time));
            if !entries.is_empty() {
                for (n, (t, d)) in entries.into_iter().enumerate() {
                    info.max_duration = info.max_duration.max(d / timescale);
                    if !keep(t, d) {
                        continue;
                    }
                    let number = start_number.saturating_add(n as u64);
                    let url = resolve_url(base, &expand_template(media, id, bandwidth, number, t as u64));
                    info.segments.push(make(url, t, d, number));
                }
            } else {
                let d = seg.number("duration").ok_or("DASH: a SegmentTemplate without duration or timeline")? as f64;
                if d <= 0.0 {
                    return Err("DASH: a SegmentTemplate of no duration".into());
                }
                info.max_duration = d / timescale;
                let (first, count) = if availability.dynamic {
                    // Segments whose end has passed, within the time-shift window (counted in f64, made integers
                    // once: a time an MPD says may be any number of seconds).
                    let now = availability.now_in_period * timescale;
                    let last = ((now / d).floor() - 1.0).max(-1.0);
                    let from = match availability.depth {
                        Some(depth) => ((now - depth * timescale) / d).floor().max(0.0),
                        None => 0.0,
                    };
                    let last = match period_duration {
                        Some(pd) => last.min(((pd * timescale) / d).ceil() - 1.0),
                        None => last,
                    };
                    (from as i64, (last - from + 1.0).max(0.0) as i64)
                } else {
                    let pd = period_duration.ok_or("DASH: a period of unknown duration")?;
                    (0, ((pd * timescale) / d - 1e-9).ceil().max(0.0) as i64)
                };
                for i in first..first.saturating_add(count.min(MAX_SEGMENTS as i64)) {
                    let number = start_number.saturating_add(i as u64);
                    let t = pto + i as f64 * d;
                    let url = resolve_url(base, &expand_template(media, id, bandwidth, number, t as u64));
                    let mut s = make(url, t, d, number);
                    // The last segment ends with the period.
                    if let Some(pd) = period_duration {
                        let end = ((period_start + pd) * MICROS).round();
                        s.duration_us = s.duration_us.min((end - s.start_us as f64) as i64).max(0);
                    }
                    info.segments.push(s);
                }
            }
        }
        Some("SegmentList") => {
            if let Some(init) = seg.initialization {
                let url = init.attribute("sourceURL").map_or_else(|| base.to_string(), |u| resolve_url(base, u));
                let mut s = Segment::new(url, 0, 0, 0);
                s.range = init.attribute("range").and_then(parse_range);
                info.init = Some(s);
            }
            let entries = timeline(period_end_time);
            let d = seg.number("duration").unwrap_or(0) as f64;
            let mut time = pto;
            for (n, node) in seg.urls.iter().enumerate() {
                let (t, length) = match entries.get(n) {
                    Some(e) => *e,
                    None => (time, d),
                };
                time = t + length;
                info.max_duration = info.max_duration.max(length / timescale);
                if !keep(t, length) {
                    continue;
                }
                let url = node.attribute("media").map_or_else(|| base.to_string(), |m| resolve_url(base, m));
                let mut s = make(url, t, length, start_number.saturating_add(n as u64));
                s.range = node.attribute("mediaRange").and_then(parse_range);
                info.segments.push(s);
            }
        }
        Some("SegmentBase") => {
            let index_range = seg.attributes.get("indexRange").and_then(|r| parse_range(r));
            let init_range = seg.initialization.and_then(|i| i.attribute("range")).and_then(parse_range);
            let index_url = seg
                .index_url
                .and_then(|i| i.attribute("sourceURL"))
                .map_or_else(|| base.to_string(), |u| resolve_url(base, u));
            match index_range {
                Some(range) => {
                    let mut index = Segment::new(index_url, 0, 0, 0);
                    index.range = Some(range);
                    info.index = Some(index);
                    let mut init = Segment::new(base.to_string(), 0, 0, 0);
                    // Without its own range, the initialization is what precedes the index.
                    init.range = init_range.or(Some(ByteRange { offset: 0, length: range.offset }));
                    info.init = Some(init);
                }
                None => {
                    // A whole file, one segment.
                    let length = period_duration.unwrap_or(0.0);
                    info.segments.push(make(base.to_string(), pto, length * timescale, start_number));
                    if let Some(r) = init_range {
                        let mut init = Segment::new(base.to_string(), 0, 0, 0);
                        init.range = Some(r);
                        info.init = Some(init);
                    }
                }
            }
        }
        _ => {
            // A lone BaseURL: the whole file is the representation (a WebVTT file, a progressive one).
            let length = period_duration.unwrap_or(0.0);
            info.segments.push(make(base.to_string(), pto, length * timescale, start_number));
        }
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/streams");

    #[test]
    fn durations_and_dates() {
        assert_eq!(parse_duration("PT6S"), Some(6.0));
        assert_eq!(parse_duration("PT1H2M3.5S"), Some(3723.5));
        assert_eq!(parse_duration("P1DT1S"), Some(86401.0));
        assert_eq!(parse_duration("6S"), None);
        assert_eq!(parse_date_time("1970-01-01T00:00:01Z"), Some(1000));
        assert_eq!(parse_date_time("2024-05-01T10:00:00.5Z"), Some(1_714_557_600_500));
        assert_eq!(parse_date_time("2024-05-01T12:00:00+02:00"), Some(1_714_557_600_000));
        assert_eq!(parse_date_time("2024-02-29T24:00:00-00:30"), Some(1_709_253_000_000));
        assert_eq!(parse_duration(&format!("P{}Y", "9".repeat(400))), None);
    }

    #[test]
    fn dates_out_of_range_are_refused() {
        // (the weekly fuzz run's input, run 51679848052: an offset of 3333333333333333 hours overflowed)
        assert_eq!(parse_date_time("0-0-2T3333333333\0\0\0?-3333333333333333"), None);
        assert_eq!(parse_date_time("2024-05-01T10:00:00-3333333333333333"), None);
        for bad in [
            "2024-05-01T10:00:00+15:00",
            "2024-05-01T10:00:00+02:60",
            "2024-05-01T10:00:00+-2:00",
            "2024-13-01T10:00:00Z",
            "2024-00-01T10:00:00Z",
            "2023-02-29T10:00:00Z",
            "2024-05-01T25:00:00Z",
            "2024-05-01T24:00:01Z",
            "2024-05-01T10:60:00Z",
            "2024-05-01T10:00:60Z",
            "2024-05-01T10:00:inf",
            "2024-05-01T10:00:1e1Z",
            "2024-05-01T10:00:05.Z",
            "+2024-05-01T10:00:00Z",
            "2024-05-01-01T10:00:00Z",
            "999999999999999999-12-31T23:59:59Z",
        ] {
            assert_eq!(parse_date_time(bad), None, "{bad}");
        }
        // (the furthest an i64 of milliseconds reaches: year 292278994)
        assert_eq!(parse_date_time("292278994-08-17T07:12:55.807Z"), Some(i64::MAX));
        assert_eq!(parse_date_time("292278994-08-17T07:12:55.808Z"), None);
    }

    #[test]
    fn a_far_availability_start_or_timeline_is_no_overflow() {
        // (tests/media/fuzz/far-times.mpd: a period starting and lasting minus 10^19 seconds, counted from an
        // availability start at the furthest time there is; its segment counts overflowed)
        let mpd = std::fs::read_to_string(format!("{FIXTURES}/../fuzz/far-times.mpd")).unwrap();
        let live = parse_mpd(&mpd, "https://example.com/live.mpd", 1_700_000_000_000).unwrap();
        assert!(live.tracks.iter().all(|t| t.segments.len() <= MAX_SEGMENTS));
        let _ = parse_mpd(&mpd.replace("dynamic", "static"), "https://example.com/live.mpd", 1_700_000_000_000);
    }

    #[test]
    fn templates_expand() {
        assert_eq!(expand_template("$RepresentationID$/seg-$Number%05d$.m4s", "v1", 0, 42, 0), "v1/seg-00042.m4s");
        assert_eq!(expand_template("t$Time$-$Bandwidth$$$.m4s", "x", 800, 0, 9000), "t9000-800$.m4s");
        assert_eq!(expand_template("$Unknown$.m4s", "x", 0, 0, 0), "$Unknown$.m4s");
        // (a width past 64: not padded to, the identifier left as written)
        assert_eq!(expand_template("$Number%064d$", "x", 0, 7, 0), format!("{:0>64}", 7));
        assert_eq!(
            expand_template("$Number%065d$/$Time%09999999999999d$", "x", 0, 7, 0),
            "$Number%065d$/$Time%09999999999999d$"
        );
    }

    // Nucleus's fixtures: dash.mpd, dash-tracks.mpd, dash-events.mpd.
    #[test]
    fn nucleus_fixtures_read() {
        let tracks = std::fs::read_to_string(format!("{FIXTURES}/nucleus/dash-tracks.mpd")).unwrap();
        let p = parse_mpd(&tracks, "http://h/f/dash-tracks.mpd", 0).unwrap();
        let ids: Vec<&str> = p.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["v:0", "v:1", "a:0", "a:1", "t:0"]);
        assert_eq!(p.duration_us, Some(6_000_000));
        let v = &p.tracks[1];
        assert_eq!((v.width, v.height, v.bitrate, v.codecs.as_deref()), (640, 480, 1_500_000, Some("avc1.42c01e")));
        assert_eq!(v.init.as_ref().unwrap().url, "http://h/f/trk-v480-init.mp4");
        assert_eq!(v.segments.len(), 3);
        assert_eq!(
            (v.segments[1].url.as_str(), v.segments[1].start_us, v.segments[1].duration_us),
            ("http://h/f/trk-v480-1.m4s", 2_000_000, 2_000_000)
        );
        let (en, fr) = (&p.tracks[2], &p.tracks[3]);
        assert!(en.default && !fr.default);
        assert_eq!((en.language.as_deref(), fr.language.as_deref()), (Some("en"), Some("fr")));
        let text = &p.tracks[4];
        assert_eq!((text.container, text.segments.len()), (Container::WebVtt, 1));
        assert_eq!(text.segments[0].url, "http://h/f/trk-sub-en.vtt");
        let events = std::fs::read_to_string(format!("{FIXTURES}/nucleus/dash-events.mpd")).unwrap();
        let p = parse_mpd(&events, "http://h/f/dash-events.mpd", 0).unwrap();
        let times: Vec<(i64, &str, &str)> =
            p.events.iter().map(|e| (e.presentation_time_ms, e.id.as_str(), e.data.as_str())).collect();
        assert_eq!(times, [(1000, "1", "one"), (2500, "2", "two"), (4000, "3", "three")]);
        assert_eq!(p.events[0].scheme_id_uri, "urn:nucleus:conformance");
        assert_eq!(p.events[0].duration_ms, 500);
    }

    #[test]
    fn templates_by_number_time_and_timeline() {
        let mpd = r#"<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT5S">
          <BaseURL>media/</BaseURL>
          <Period><AdaptationSet mimeType="video/mp4">
            <SegmentTemplate media="$RepresentationID$-$Number$.m4s" initialization="$RepresentationID$-init.mp4" timescale="1000" duration="2000" startNumber="5"/>
            <Representation id="lo" bandwidth="100" width="160" height="120"/>
            <Representation id="hi" bandwidth="900" width="640" height="480">
              <SegmentTemplate media="hi/$Time$.m4s" timescale="10"><SegmentTimeline><S t="0" d="20" r="1"/><S d="10"/></SegmentTimeline></SegmentTemplate>
            </Representation>
          </AdaptationSet></Period></MPD>"#;
        let p = parse_mpd(mpd, "http://h/a/x.mpd", 0).unwrap();
        let lo = &p.tracks[0];
        assert_eq!(lo.init.as_ref().unwrap().url, "http://h/a/media/lo-init.mp4");
        let urls: Vec<&str> = lo.segments.iter().map(|s| s.url.as_str()).collect();
        assert_eq!(urls, ["http://h/a/media/lo-5.m4s", "http://h/a/media/lo-6.m4s", "http://h/a/media/lo-7.m4s"]);
        assert_eq!(lo.segments[2].duration_us, 1_000_000, "the last ends with the period");
        let hi = &p.tracks[1];
        let times: Vec<(&str, i64)> = hi.segments.iter().map(|s| (s.url.as_str(), s.start_us)).collect();
        assert_eq!(
            times,
            [
                ("http://h/a/media/hi/0.m4s", 0),
                ("http://h/a/media/hi/20.m4s", 2_000_000),
                ("http://h/a/media/hi/40.m4s", 4_000_000)
            ]
        );
        // (the representation's template keeps the set's initialization)
        assert_eq!(hi.init.as_ref().unwrap().url, "http://h/a/media/hi-init.mp4");
    }

    // (found by fuzzing: a backward range overflowed working out its length)
    #[test]
    fn backward_and_endless_ranges_are_none() {
        assert_eq!(parse_range("7780-59"), None);
        assert_eq!(parse_range("0-18446744073709551615"), None);
        assert_eq!(parse_range("10-19"), Some(ByteRange { offset: 10, length: 10 }));
    }

    // (what Smooth Streaming's fuzzing found holds here too: a repeat count or a period's length doesn't ask for
    // more than `MAX_SEGMENTS`)
    #[test]
    fn repeats_and_durations_stop_at_the_most_segments() {
        let mpd = r#"<MPD type="static" mediaPresentationDuration="PT99999999999S">
          <Period><AdaptationSet mimeType="video/mp4">
            <Representation id="a" bandwidth="1"><SegmentTemplate media="$Number$" duration="1" startNumber="18446744073709551615"/></Representation>
            <Representation id="b" bandwidth="1">
              <SegmentTemplate media="$Time$"><SegmentTimeline><S d="1" r="9223372036854775807"/><S d="1"/></SegmentTimeline></SegmentTemplate>
            </Representation>
          </AdaptationSet></Period></MPD>"#;
        let p = parse_mpd(mpd, "http://h/x.mpd", 0).unwrap();
        assert_eq!(p.tracks[0].segments.len(), MAX_SEGMENTS);
        assert_eq!(p.tracks[0].segments[1].number, u64::MAX);
        assert_eq!(p.tracks[1].segments.len(), MAX_SEGMENTS);
    }

    #[test]
    fn a_live_mpd_lists_what_is_available() {
        let mpd = r#"<MPD type="dynamic" availabilityStartTime="1970-01-01T00:00:00Z" timeShiftBufferDepth="PT10S" minimumUpdatePeriod="PT2S">
          <Period start="PT0S"><AdaptationSet mimeType="audio/mp4">
            <SegmentTemplate media="a-$Number$.m4s" timescale="1" duration="2" startNumber="1"/>
            <Representation id="a" bandwidth="64000"/>
          </AdaptationSet></Period></MPD>"#;
        // 101 s after the start: segments ending by then, within 10 s.
        let p = parse_mpd(mpd, "http://h/live.mpd", 101_000).unwrap();
        assert!(p.live);
        assert_eq!(p.refresh_us, Some(2_000_000));
        let a = &p.tracks[0];
        let first = a.segments.first().unwrap();
        let last = a.segments.last().unwrap();
        assert_eq!((first.number, first.start_us), (46, 90_000_000));
        assert_eq!((last.number, last.end_us()), (50, 100_000_000));
        assert_eq!(p.live_delay_us, Some(6_000_000));
    }

    #[test]
    fn segment_base_and_lists_with_ranges() {
        let mpd = r#"<MPD type="static" mediaPresentationDuration="PT4S"><Period>
          <AdaptationSet mimeType="video/mp4"><Representation id="v" bandwidth="1"><BaseURL>v.mp4</BaseURL>
            <SegmentBase indexRange="800-899"><Initialization range="0-799"/></SegmentBase></Representation></AdaptationSet>
          <AdaptationSet mimeType="audio/mp4"><Representation id="a" bandwidth="1"><BaseURL>a.mp4</BaseURL>
            <SegmentList timescale="1000" duration="2000"><Initialization range="0-99"/>
              <SegmentURL mediaRange="100-199"/><SegmentURL mediaRange="200-299"/></SegmentList></Representation></AdaptationSet>
          <AdaptationSet mimeType="video/mp4"><ContentProtection schemeIdUri="urn:mpeg:dash:mp4protection:2011"/>
            <Representation id="drm" bandwidth="1"/></AdaptationSet>
        </Period></MPD>"#;
        let p = parse_mpd(mpd, "http://h/x.mpd", 0).unwrap();
        assert_eq!(p.tracks.len(), 2, "the encrypted set is left out");
        let v = &p.tracks[0];
        assert_eq!(v.index.as_ref().unwrap().range, Some(ByteRange { offset: 800, length: 100 }));
        assert_eq!(v.init.as_ref().unwrap().range, Some(ByteRange { offset: 0, length: 800 }));
        let a = &p.tracks[1];
        assert_eq!(a.init.as_ref().unwrap().url, "http://h/a.mp4");
        assert_eq!(a.segments[1].range, Some(ByteRange { offset: 200, length: 100 }));
        assert_eq!(a.segments[1].start_us, 2_000_000);
    }

    #[test]
    fn periods_join() {
        let mpd = r#"<MPD type="static" mediaPresentationDuration="PT4S">
          <Period duration="PT2S"><AdaptationSet mimeType="video/mp4"><Representation id="v" bandwidth="1">
            <SegmentTemplate media="p1-$Number$.m4s" initialization="p1-init.mp4" duration="2" timescale="1"/></Representation></AdaptationSet></Period>
          <Period duration="PT2S"><AdaptationSet mimeType="video/mp4"><Representation id="w" bandwidth="1">
            <SegmentTemplate media="p2-$Number$.m4s" initialization="p2-init.mp4" duration="2" timescale="1"/></Representation></AdaptationSet></Period>
        </MPD>"#;
        let p = parse_mpd(mpd, "http://h/x.mpd", 0).unwrap();
        assert_eq!(p.tracks.len(), 1);
        let s = &p.tracks[0].segments;
        assert_eq!((s.len(), s[1].start_us, s[1].discontinuity), (2, 2_000_000, true));
        assert_eq!(s[1].init.as_ref().unwrap().url, "http://h/p2-init.mp4");
    }
}
