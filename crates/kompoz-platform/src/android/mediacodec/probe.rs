//! `probe_media` on Android, whichever engine plays: KompozR's own reader over this engine's sources (files,
//! `content://` and `fd:` descriptors, assets, http(s) by ranges), then the NDK's MediaExtractor for what that doesn't
//! know (Ogg, MP3, AVI…; the size of an MPEG-TS file's picture or its duration where the reader found none). What
//! neither knows (an adaptive stream, a descriptor that is a pipe, an endless stream) is left to a session of the
//! engine.

use super::source::Source;
use crate::android::media3::headers_bytes;
use crate::android::ndk_media::{self, TrackFormat};
use kompoz_graphics::video::container::{Seekable, local_path};
use kompoz_media_engine::TrackType;
use kompoz_media_engine::engine::MediaProber;
use kompoz_media_engine::http::{HttpResponse, MediaHttp};
use kompoz_media_engine::probe::{Budget, ProbeOutcome, completed, lacks, measured_rate, probe_http, probe_source};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The largest media of a server without ranges the extractor is given (each of its reads downloads the media again up
/// to there).
const WITHOUT_RANGES: u64 = 4 << 20;

/// The prober of both engines (run on a worker's thread).
pub fn prober() -> MediaProber {
    Arc::new(|uri: &str, headers: &BTreeMap<String, String>| {
        // (the thread attached to the VM for as long as it lives)
        let _ = crate::android::network::thread_env();
        probe(uri, headers)
    })
}

fn probe(uri: &str, headers: &BTreeMap<String, String>) -> ProbeOutcome {
    let bytes = headers_bytes(headers);
    let lower = uri.get(..8).unwrap_or(uri).to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return match probe_http(Arc::new(JavaHttp), uri, headers) {
            found if asks_extractor(&found) && rereadable(uri, &bytes) => match Source::open(uri, &bytes) {
                Ok(source) => with_extractor(found, &source),
                Err(_) => found,
            },
            found => found,
        };
    }
    // (a pipe or a device would block, or never end)
    if local_path(uri).is_some_and(|p| !p.is_file()) {
        return ProbeOutcome::Unreadable;
    }
    let Ok(source) = Source::open(uri, &bytes) else { return ProbeOutcome::Unreadable };
    let Some(reader) = source.reader() else { return ProbeOutcome::Unreadable };
    let len = reader.len().unwrap_or(0);
    if len == 0 {
        // (a provider that streams through a pipe: the engine's player may read it)
        return ProbeOutcome::Unknown;
    }
    let found = probe_source(&mut Seekable(reader, len), Budget::LOCAL);
    if asks_extractor(&found) { with_extractor(found, &source) } else { found }
}

/// Whether the reader left something for the extractor to tell.
fn asks_extractor(found: &ProbeOutcome) -> bool {
    match found {
        ProbeOutcome::Known(probe) => lacks(probe),
        ProbeOutcome::Unknown => true,
        ProbeOutcome::Unreadable => false,
    }
}

/// What the reader `found`, and what only the extractor knows.
fn with_extractor(found: ProbeOutcome, source: &Source) -> ProbeOutcome {
    match (found, extracted(source)) {
        (ProbeOutcome::Known(probe), ProbeOutcome::Known(more)) => ProbeOutcome::Known(completed(probe, Some(more))),
        (ProbeOutcome::Known(probe), _) => ProbeOutcome::Known(probe),
        (_, told) => told,
    }
}

/// Whether the extractor can read `url` here and there without downloading it over and over.
fn rereadable(url: &str, headers: &[u8]) -> bool {
    match super::http_part(url, headers, 0, 1) {
        Some((206, total, _)) => total > 0,
        Some((200, total, _)) => u64::try_from(total).is_ok_and(|t| t <= WITHOUT_RANGES),
        _ => false,
    }
}

/// What the NDK's extractor says of `source`.
fn extracted(source: &Source) -> ProbeOutcome {
    let Ok(extractor) = source.extractor() else { return ProbeOutcome::Unknown };
    let mut formats: Vec<TrackFormat> = (0..extractor.track_count())
        .map(|i| extractor.track_format(i).map(|f| super::player::read_format_public(&f)).unwrap_or_default())
        .collect();
    let container = extractor.file_format().and_then(|f| f.string(c"mime"));
    let video = formats.iter().position(|f| ndk_media::track_kind(&f.mime) == Some(TrackType::VIDEO));
    // (a container without frame rates, as MPEG-TS is: from its first pictures' times)
    if let Some(i) = video.filter(|i| formats[*i].frame_rate.is_none_or(|r| r <= 0.0))
        && extractor.select(i)
    {
        let mut times = Vec::new();
        while times.len() < 24
            && let Some((time, ..)) = extractor.sample()
        {
            times.push(time);
            extractor.advance();
        }
        formats[i].frame_rate = measured_rate(times, 1_000);
    }
    ndk_media::media_probe(&formats, container).map_or(ProbeOutcome::Unknown, ProbeOutcome::Known)
}

/// Java's HttpURLConnection as the probe's client.
struct JavaHttp;

impl MediaHttp for JavaHttp {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
    ) -> Result<HttpResponse, String> {
        let (first, last) = range.unwrap_or((0, None));
        self.get_part(url, headers, first, last.map_or(u64::MAX, |l| l.saturating_sub(first).saturating_add(1)))
    }

    fn get_part(
        &self,
        url: &str,
        headers: &[(String, String)],
        first: u64,
        length: u64,
    ) -> Result<HttpResponse, String> {
        let headers = headers_bytes(&headers.iter().cloned().collect());
        let first = i64::try_from(first).map_err(|_| "a range past any media's end".to_string())?;
        // (no part is as long as this)
        let length = length.min(1 << 30) as i32;
        let (status, total, body) =
            super::http_part(url, &headers, first, length).ok_or_else(|| format!("{url}: no answer"))?;
        Ok(HttpResponse {
            status: status.clamp(0, i32::from(u16::MAX)) as u16,
            body,
            total_length: u64::try_from(total).ok(),
            ..HttpResponse::default()
        })
    }
}
