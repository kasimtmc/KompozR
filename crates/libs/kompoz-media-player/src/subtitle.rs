//! External subtitles (Nucleus's `subtitle` package and `SubtitleTrack`): a track's file, read as SRT, WebVTT or ASS/SSA
//! into cues with their times, and the composables that draw the cues showing at the player's position over its
//! picture.

#![allow(non_snake_case)]

use kompoz_coroutines::{Dispatcher, LaunchedEffect, delay_ms, with_background};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, CornerSize, Dp, RoundedCornerShape, UnitExt};
use kompoz_media_engine::{EngineConfig, make_playback_engine, media_http_client};
use kompoz_runtime::{KotlinProperties, kompozable, mutable_confined_state_of, remember};
use kompoz_text::{FontWeight, TextAlign, TextStyle};
use kompoz_ui::{Alignment, Modifier};
use std::sync::Arc;

/// An external subtitle track (Nucleus's `SubtitleTrack`): its name shown to the user, its BCP 47 language, and the
/// URL or path of its SRT or WebVTT file.
///
/// Kotlin: `SubtitleTrack(label: String, language: String, src: String)`
#[derive(Clone, Debug, PartialEq, Eq, Hash, KotlinProperties)]
pub struct SubtitleTrack {
    pub label: String,
    pub language: String,
    pub src: String,
}

/// A subtitle track (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn SubtitleTrack(label: impl Into<String>, language: impl Into<String>, src: impl Into<String>) -> SubtitleTrack {
    SubtitleTrack { label: label.into(), language: language.into(), src: src.into() }
}

/// One subtitle with its times (Nucleus's `SubtitleCue`): shown from `start_time` to `end_time` (milliseconds, both
/// included).
///
/// Kotlin: `SubtitleCue(startTime: Long, endTime: Long, text: String)`
#[derive(Clone, Debug, PartialEq, Eq, Hash, KotlinProperties)]
pub struct SubtitleCue {
    pub start_time: i64,
    pub end_time: i64,
    pub text: String,
}

/// A cue (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn SubtitleCue(start_time: i64, end_time: i64, text: impl Into<String>) -> SubtitleCue {
    SubtitleCue { start_time, end_time, text: text.into() }
}

impl SubtitleCue {
    /// Whether it shows at `current_time_ms`.
    pub fn is_active(&self, current_time_ms: i64) -> bool {
        (self.start_time..=self.end_time).contains(&current_time_ms)
    }
}

/// A track's cues (Nucleus's `SubtitleCueList`).
///
/// Kotlin: `SubtitleCueList(cues: List<SubtitleCue> = emptyList())`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, KotlinProperties)]
pub struct SubtitleCueList {
    pub cues: Vec<SubtitleCue>,
}

/// A cue list (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn SubtitleCueList(#[default(Vec::new())] cues: Vec<SubtitleCue>) -> SubtitleCueList {
    SubtitleCueList { cues }
}

impl SubtitleCueList {
    /// The cues showing at `current_time_ms`.
    pub fn get_active_cues(&self, current_time_ms: i64) -> Vec<SubtitleCue> {
        self.cues.iter().filter(|c| c.is_active(current_time_ms)).cloned().collect()
    }
}

/// `hh:mm:ss<sep>mmm` (`sep` `,` for SRT, `.` for WebVTT) at the start of `text`, in milliseconds, and its length.
fn time_with_hours(text: &[u8], sep: u8) -> Option<(i64, usize)> {
    let d = |i: usize| text.get(i).filter(|c| c.is_ascii_digit()).map(|c| (c - b'0') as i64);
    let two = |i: usize| Some(d(i)? * 10 + d(i + 1)?);
    if text.get(2) != Some(&b':') || text.get(5) != Some(&b':') || text.get(8) != Some(&sep) {
        return None;
    }
    let ms = d(9)? * 100 + d(10)? * 10 + d(11)?;
    Some(((two(0)? * 3600 + two(3)? * 60 + two(6)?) * 1000 + ms, 12))
}

/// WebVTT's `mm:ss.mmm` at the start of `text`.
fn time_without_hours(text: &[u8]) -> Option<(i64, usize)> {
    let d = |i: usize| text.get(i).filter(|c| c.is_ascii_digit()).map(|c| (c - b'0') as i64);
    let two = |i: usize| Some(d(i)? * 10 + d(i + 1)?);
    if text.get(2) != Some(&b':') || text.get(5) != Some(&b'.') {
        return None;
    }
    let ms = d(6)? * 100 + d(7)? * 10 + d(8)?;
    Some(((two(0)? * 60 + two(3)?) * 1000 + ms, 9))
}

/// The first `<start> --> <end>` in `line` (Nucleus's timing patterns, found anywhere in the line, settings after it
/// allowed), with `time` reading each time.
fn find_timing(line: &str, time: impl Fn(&[u8]) -> Option<(i64, usize)>) -> Option<(i64, i64)> {
    let bytes = line.as_bytes();
    (0..bytes.len()).find_map(|at| {
        let (start, n) = time(&bytes[at..])?;
        let rest = bytes[at + n..].strip_prefix(b" --> ")?;
        let (end, _) = time(rest)?;
        Some((start, end))
    })
}

/// SRT's (SubRip's) reader (Nucleus's `SrtParser`): numbered cues, each a `00:00:01,000 --> 00:00:04,000` line and
/// its text, separated by blank lines; what doesn't fit that is skipped.
///
/// Kotlin: `SrtParser`
#[derive(Clone, Copy, Debug, Default)]
pub struct SrtParser;

impl SrtParser {
    /// The cues of `content`.
    pub fn parse(&self, content: &str) -> SubtitleCueList {
        let lines: Vec<&str> = content.lines().collect();
        let mut cues = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            if lines[i].trim().is_empty() {
                i += 1;
                continue;
            }
            // A sequence number, then a timing line, then the text up to a blank line.
            if lines[i].trim().parse::<i32>().is_err() {
                i += 1;
                continue;
            }
            i += 1;
            if i >= lines.len() {
                break;
            }
            let Some((start, end)) = find_timing(lines[i], |t| time_with_hours(t, b',')) else {
                i += 1;
                continue;
            };
            i += 1;
            let mut text = String::new();
            while i < lines.len() && !lines[i].trim().is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(lines[i]);
                i += 1;
            }
            let text = text.trim();
            if !text.is_empty() {
                cues.push(SubtitleCue { start_time: start, end_time: end, text: text.to_string() });
            }
        }
        SubtitleCueList { cues }
    }

    /// The cues of the SRT file at `url` (empty if it can't be read).
    pub async fn load_from_url(&self, url: &str) -> SubtitleCueList {
        let content = load_subtitle_content(url).await;
        self.parse(&content)
    }
}

/// WebVTT's reader (Nucleus's `WebVttParser`): a `WEBVTT` file's cues, each a timing line (`00:01.000 -->
/// 00:04.000` or with hours, its settings after it ignored) and its text up to an empty line; headers, notes and
/// styles skipped.
///
/// Kotlin: `WebVttParser`
#[derive(Clone, Copy, Debug, Default)]
pub struct WebVttParser;

fn vtt_time(text: &[u8]) -> Option<(i64, usize)> {
    time_with_hours(text, b'.').or_else(|| time_without_hours(text))
}

impl WebVttParser {
    /// The cues of `content` (none if it isn't WebVTT).
    pub fn parse(&self, content: &str) -> SubtitleCueList {
        if !content.trim().starts_with("WEBVTT") {
            return SubtitleCueList::default();
        }
        let lines: Vec<&str> = content.lines().collect();
        let mut cues = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            let Some((start, end)) = find_timing(lines[i], vtt_time) else {
                i += 1;
                continue;
            };
            i += 1;
            let mut text = String::new();
            while i < lines.len() && !lines[i].is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(lines[i]);
                i += 1;
            }
            let text = text.trim();
            if !text.is_empty() {
                cues.push(SubtitleCue { start_time: start, end_time: end, text: text.to_string() });
            }
        }
        SubtitleCueList { cues }
    }

    /// The cues of the WebVTT file at `url` (empty if it can't be read).
    pub async fn load_from_url(&self, url: &str) -> SubtitleCueList {
        let content = load_subtitle_content(url).await;
        self.parse(&content)
    }
}

/// (stage 17 V8) ASS/SSA's reader (Advanced SubStation Alpha, what Aegisub and anime fansubs write): the `[Events]`
/// section's `Dialogue:` lines by its `Format:` line (Start, End, Text; SSA's `Marked=` field too), their text made
/// plain (override tags dropped, `\N` line breaks: [`ass_plain_text`](kompoz_media_engine::ass_plain_text)); styles,
/// positions and effects are not drawn — the cues show as other subtitles do.
///
/// Kotlin: `AssParser`
#[derive(Clone, Copy, Debug, Default)]
pub struct AssParser;

impl AssParser {
    /// The cues of `content` (sorted by their start).
    pub fn parse(&self, content: &str) -> SubtitleCueList {
        let mut in_events = false;
        let mut format: Vec<String> =
            ["Layer", "Start", "End", "Style", "Name", "MarginL", "MarginR", "MarginV", "Effect", "Text"]
                .iter()
                .map(|s| s.to_string())
                .collect();
        let mut cues = Vec::new();
        for line in content.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_events = line.eq_ignore_ascii_case("[events]");
                continue;
            }
            if !in_events {
                continue;
            }
            if let Some(rest) = line.strip_prefix("Format:") {
                format = rest.split(',').map(|f| f.trim().to_string()).collect();
                continue;
            }
            let Some(rest) = line.strip_prefix("Dialogue:") else { continue };
            // (the last field, the text, keeps its commas)
            let fields: Vec<&str> = rest.trim_start().splitn(format.len().max(1), ',').collect();
            let field =
                |name: &str| format.iter().position(|f| f.eq_ignore_ascii_case(name)).and_then(|i| fields.get(i));
            let (Some(start), Some(end), Some(text)) = (field("Start"), field("End"), field("Text")) else { continue };
            let (Some(start), Some(end)) = (kompoz_media_engine::ass_time(start), kompoz_media_engine::ass_time(end))
            else {
                continue;
            };
            let text = kompoz_media_engine::ass_plain_text(text);
            if !text.is_empty() && end > start {
                cues.push(SubtitleCue { start_time: start, end_time: end, text });
            }
        }
        cues.sort_by_key(|c| c.start_time);
        SubtitleCueList { cues }
    }

    /// The cues of the ASS/SSA file at `url` (empty if it can't be read).
    pub async fn load_from_url(&self, url: &str) -> SubtitleCueList {
        let content = load_subtitle_content(url).await;
        self.parse(&content)
    }
}

/// Whether `src`'s content is ASS/SSA: its name says `.ass`/`.ssa`, or it begins with `[Script Info]`.
pub(crate) fn is_ass(src: &str, content: &str) -> bool {
    let name = src.to_ascii_lowercase();
    name.ends_with(".ass") || name.ends_with(".ssa") || content.trim_start().starts_with("[Script Info]")
}

/// The text of a subtitle file (Nucleus's `loadSubtitleContent`), read off the UI thread: an http(s) URL through
/// the platform's HTTP client, a `file://` URI, a path; empty when it can't be read.
pub(crate) async fn load_subtitle_content(src: &str) -> String {
    // (the web's: fetched by the page, no thread to block)
    if let Some(fetch) = make_playback_engine(&EngineConfig::default()).fetcher() {
        let bytes = fetch(src).await;
        return bytes
            .map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string())
            .unwrap_or_default();
    }
    let src = src.to_string();
    with_background(move || read_subtitle_content(&src)).await
}

fn read_subtitle_content(src: &str) -> String {
    let bytes = if src.starts_with("http://") || src.starts_with("https://") {
        media_http_client().and_then(|get| get(src))
    } else if let Some(path) = src.strip_prefix("file://") {
        std::fs::read(percent_decode(path)).ok()
    } else {
        std::fs::read(src).ok()
    };
    bytes.map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string()).unwrap_or_default()
}

/// A URI path's `%XX` escapes decoded.
fn percent_decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(v) = path.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether `src`'s content is SRT rather than WebVTT: its name says `.srt`, or it begins as SRT does (a number, then
/// a timing line with a comma) without WebVTT's header.
pub(crate) fn is_srt(src: &str, content: &str) -> bool {
    if src.to_ascii_lowercase().ends_with(".srt") {
        return true;
    }
    let trimmed = content.trim();
    let mut lines = trimmed.lines();
    let by_content = matches!((lines.next(), lines.next()), (Some(a), Some(b))
        if a.trim().parse::<i32>().is_ok() && b.contains("-->") && b.contains(','));
    by_content && !trimmed.starts_with("WEBVTT")
}

/// How subtitles are written by default: white, 18 sp, normal weight, centred.
pub(crate) fn subtitle_style() -> TextStyle {
    TextStyle {
        color: Color::White,
        font_size: 18.sp(),
        font_weight: Some(FontWeight::Normal),
        text_align: TextAlign::Center,
        ..TextStyle::Default
    }
}

fn half_black() -> Color {
    kompoz_runtime::named_args!(Color::Black.copy(alpha = 0.5))
}

/// Draws the subtitles of `subtitle_track` showing at `current_time_ms` over a player (Nucleus's
/// `ComposeSubtitleLayer`): its file loaded and read (SRT by its name or content, WebVTT otherwise) when the track
/// changes, nothing while there is none or they are disabled; the time moves on by itself between the player's
/// updates while it plays.
///
/// Kotlin: `ComposeSubtitleLayer(currentTimeMs: Long, durationMs: Long, isPlaying: Boolean, subtitleTrack: SubtitleTrack?, subtitlesEnabled: Boolean, modifier: Modifier = Modifier, textStyle: TextStyle = TextStyle(color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.Normal, textAlign = TextAlign.Center), backgroundColor: Color = Color.Black.copy(alpha = 0.5f))`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn ComposeSubtitleLayer(
    current_time_ms: i64,
    duration_ms: i64,
    is_playing: bool,
    subtitle_track: Option<SubtitleTrack>,
    subtitles_enabled: bool,
    #[default(Modifier)] modifier: Modifier,
    #[default(subtitle_style())] text_style: TextStyle,
    #[default(half_black())] background_color: Color,
) {
    let _ = duration_ms;
    let subtitles = remember(|| mutable_confined_state_of(None::<SubtitleCueList>));
    {
        let (subtitles, track) = (subtitles.clone(), subtitle_track.clone());
        LaunchedEffect(subtitle_track.clone(), async move {
            let loaded = match track {
                Some(track) if subtitles_enabled => {
                    let content = load_subtitle_content(&track.src).await;
                    Some(if is_ass(&track.src, &content) {
                        AssParser.parse(&content)
                    } else if is_srt(&track.src, &content) {
                        SrtParser.parse(&content)
                    } else {
                        WebVttParser.parse(&content)
                    })
                }
                _ => None,
            };
            subtitles.set(loaded);
        });
    }
    let cues = subtitles.get();
    Box(
        modifier = modifier.fill_max_size(),
        content_alignment = Alignment::BottomCenter,
        content = move || {
            if let Some(cue_list) = cues.clone()
                && subtitles_enabled
            {
                AutoUpdatingSubtitleDisplay(
                    subtitles = cue_list,
                    current_time_ms = current_time_ms,
                    is_playing = is_playing,
                    text_style = text_style.clone(),
                    background_color = background_color,
                );
            }
        },
    );
}

/// Draws the cues of `subtitles` showing at `current_time_ms` (Nucleus's `SubtitleDisplay`): their texts on lines
/// of their own, on `background_color` with rounded corners, at the bottom; nothing between cues.
///
/// Kotlin: `SubtitleDisplay(subtitles: SubtitleCueList, currentTimeMs: Long, modifier: Modifier = Modifier, textStyle: TextStyle = TextStyle(color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.Normal, textAlign = TextAlign.Center), backgroundColor: Color = Color.Black.copy(alpha = 0.5f))`
#[kompozable]
pub fn SubtitleDisplay(
    subtitles: SubtitleCueList,
    current_time_ms: i64,
    #[default(Modifier)] modifier: Modifier,
    #[default(subtitle_style())] text_style: TextStyle,
    #[default(half_black())] background_color: Color,
) {
    let active = subtitles.get_active_cues(current_time_ms);
    if active.is_empty() {
        return;
    }
    let text = active.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("\n");
    Box(
        modifier = modifier.fill_max_width().padding_hv(horizontal = 16.dp(), vertical = 8.dp()),
        content_alignment = Alignment::BottomCenter,
        content = move || {
            BasicText(
                text.clone(),
                style = text_style.clone(),
                modifier = Modifier
                    .background(background_color, shape = Arc::new(RoundedCornerShape(CornerSize::dp(Dp(4.0)))))
                    .padding_hv(horizontal = 8.dp(), vertical = 4.dp()),
            );
        },
    );
}

/// [`SubtitleDisplay`] whose time moves on by itself while `is_playing` (Nucleus's `AutoUpdatingSubtitleDisplay`):
/// from each `current_time_ms` the player gives, by the time elapsed since (on the frame clock), so the cues change
/// on time between the player's position updates.
///
/// Kotlin: `AutoUpdatingSubtitleDisplay(subtitles: SubtitleCueList, currentTimeMs: Long, isPlaying: Boolean, modifier: Modifier = Modifier, textStyle: TextStyle = TextStyle(color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.Normal, textAlign = TextAlign.Center), backgroundColor: Color = Color.Black.copy(alpha = 0.5f))`
#[kompozable]
pub fn AutoUpdatingSubtitleDisplay(
    subtitles: SubtitleCueList,
    current_time_ms: i64,
    is_playing: bool,
    #[default(Modifier)] modifier: Modifier,
    #[default(subtitle_style())] text_style: TextStyle,
    #[default(half_black())] background_color: Color,
) {
    let display_time = remember(|| mutable_confined_state_of(current_time_ms));
    {
        let display_time = display_time.clone();
        LaunchedEffect(current_time_ms, async move {
            display_time.set(current_time_ms);
        });
    }
    {
        let display_time = display_time.clone();
        LaunchedEffect((is_playing, current_time_ms), async move {
            if !is_playing {
                return;
            }
            let dispatcher = Dispatcher::current();
            let mut mark = dispatcher.now();
            loop {
                delay_ms(16).await;
                let now = dispatcher.now();
                display_time.set(display_time.peek() + (now - mark) / 1_000_000);
                mark = now;
            }
        });
    }
    SubtitleDisplay(
        subtitles = subtitles,
        current_time_ms = display_time.get(),
        modifier = modifier,
        text_style = text_style,
        background_color = background_color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_and_vtt_are_told_apart() {
        assert!(is_srt("a.SRT", ""));
        assert!(is_ass("a.ass", "") && is_ass("x", "[Script Info]\nTitle: t") && !is_ass("a.srt", "1"));
        let ass = "[Script Info]\nScriptType: v4.00+\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, \
                   MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:02.00,0:00:04.50,Default,,0,0,0,,{\\i1}Hi,\\Nthere\n\
                   Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,First\nComment: 0,0:00:05.00,0:00:06.00,,,0,0,0,,no\n";
        let cues = AssParser.parse(ass).cues;
        assert_eq!(cues, vec![SubtitleCue(1000, 2000, "First"), SubtitleCue(2000, 4500, "Hi,\nthere")]);
        assert!(is_srt("a", "1\n00:00:01,000 --> 00:00:02,000\nhi"));
        assert!(!is_srt("a.vtt", "WEBVTT\n\n00:01.000 --> 00:02.000\nhi"));
        assert_eq!(percent_decode("/a%20b/c.srt"), "/a b/c.srt");
    }
}
