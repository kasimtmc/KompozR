//! KompozR's HLS (HTTP Live Streaming): Nucleus's media-hls module. Its m3u8 playlists read into kompoz-media-engine's
//! description of an adaptive stream ([`HlsFormat`], a [`StreamingFormat`]), which the platforms that don't play HLS
//! themselves play from:
//!
//! - the web (but Safari): KompozR's own player over Media Source Extensions (kompoz-platform's), which also needs
//!   [transport streams remuxed](ts) into fragmented MP4 and [AES-128 segments decrypted](aes) — what hls.js does for
//!   Nucleus's web module;
//! - Linux: GStreamer plays HLS (hlsdemux2) but doesn't tell its variants: they're read from here, as Nucleus's
//!   Linux engine reads them;
//! - offline downloads (kompoz-media-engine's `MediaDownloads`): every variant, rendition and segment stored, the
//!   playlists rewritten to the stored names (Nucleus's `p<n>.m3u8`, `r<n><ext>`).
//!
//! Android plays HLS with Media3's own HLS module (the `:kompoz-media-hls` Gradle module, an app's project including
//! it as Nucleus's media-hls brings `media3-exoplayer-hls`), Windows' Media Foundation and macOS's AVFoundation with
//! theirs. kompoz-platform registers the format as it sets its engine.

pub mod aes;
pub mod playlist;
pub mod ts;

use kompoz_media_engine::streaming::{
    MediaPlaylistInfo, Presentation, Segment, StorePlan, StoreResource, StreamTrack, StreamingFormat, path_of,
    resolve_url,
};
use std::collections::BTreeMap;
use std::sync::Arc;

pub use playlist::{Reference, apply_media_info, parse_master, parse_media, references, rewrite};

/// HLS's MIME type.
pub const HLS_MIME_TYPE: &str = "application/vnd.apple.mpegurl";

/// HLS as a [`StreamingFormat`] (what kompoz-platform registers).
#[derive(Clone, Copy, Debug, Default)]
pub struct HlsFormat;

// (stage 20) A KompozR library: HLS registered with kompoz-media-engine as the program links it (once per
// process, before any platform starts), for every engine, the downloads and the web's player to read.
fn register() {
    kompoz_media_engine::streaming::register_streaming_format(format());
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-media-hls").on_register(register));

/// The format, to register.
pub fn format() -> Arc<dyn StreamingFormat> {
    Arc::new(HlsFormat)
}

/// Whether `uri` names an HLS playlist (by its path's extension, as Nucleus's `HlsJsPlayer.handles`).
pub fn is_hls_uri(uri: &str) -> bool {
    path_of(uri).to_ascii_lowercase().ends_with(".m3u8")
}

impl StreamingFormat for HlsFormat {
    fn name(&self) -> &'static str {
        "HLS"
    }

    fn handles(&self, uri: &str) -> bool {
        is_hls_uri(uri)
    }

    fn mime_type(&self) -> &'static str {
        HLS_MIME_TYPE
    }

    fn parse(&self, text: &str, url: &str, _now_ms: i64) -> Result<Presentation, String> {
        parse_master(text, url)
    }

    fn parse_media(&self, text: &str, url: &str, track: &mut StreamTrack) -> Result<MediaPlaylistInfo, String> {
        parse_media(text, url, track)
    }

    fn finish_segment(
        &self,
        track: &StreamTrack,
        segment: &Segment,
        bytes: Vec<u8>,
        key: Option<&[u8]>,
    ) -> Result<Vec<u8>, String> {
        let clear = match &segment.key {
            Some(k) if k.method == "AES-128" => {
                let key: &[u8; 16] =
                    key.and_then(|k| k.try_into().ok()).ok_or("HLS: an AES-128 key must be 16 bytes")?;
                aes::decrypt_cbc(key, &k.iv.unwrap_or_else(|| aes::iv_of_number(segment.number)), &bytes)?
            }
            Some(k) => return Err(format!("HLS: {} segments are played by the platform's own HLS only", k.method)),
            None => bytes,
        };
        match track.container {
            kompoz_media_engine::streaming::Container::Ts => ts::remux(&clear, segment.start_us),
            kompoz_media_engine::streaming::Container::PackedAudio => ts::remux_packed_audio(&clear, segment.start_us),
            _ => Ok(clear),
        }
    }

    fn store_plan(
        &self,
        text: &str,
        url: &str,
        name: &mut dyn FnMut(&str, bool) -> String,
    ) -> Result<StorePlan, String> {
        if !playlist::is_playlist(text) {
            return Err("HLS: not a playlist (no #EXTM3U)".into());
        }
        if playlist::is_media_playlist(text) {
            let mut probe = StreamTrack::default();
            if !parse_media(text, url, &mut probe)?.ended {
                return Err("HLS: a live stream can't be stored".into());
            }
        }
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        let mut resources = Vec::new();
        for reference in references(text) {
            if names.contains_key(&reference.uri) {
                continue;
            }
            let absolute = resolve_url(url, &reference.uri);
            let local = name(&absolute, reference.is_playlist);
            names.insert(reference.uri.clone(), local.clone());
            resources.push(StoreResource { url: absolute, name: local, manifest: reference.is_playlist });
        }
        let text = rewrite(text, |u| names.get(u).cloned().unwrap_or_else(|| u.to_string()));
        Ok(StorePlan { resources, text })
    }

    /// The master playlist with the variant whose playlist is `keep`'s alone (its renditions kept).
    fn keep_variant(&self, text: &str, url: &str, keep: &StreamTrack) -> Option<String> {
        let wanted = keep.playlist_url.clone().or_else(|| keep.attributes.get("playlist").cloned())?;
        let lines: Vec<&str> = text.lines().collect();
        let mut out = Vec::with_capacity(lines.len());
        let mut kept = false;
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i].trim();
            if line.starts_with("#EXT-X-STREAM-INF") {
                // the tag and its URI line, kept only for the variant wanted
                let uri = lines[i + 1..].iter().map(|l| l.trim()).find(|l| !l.is_empty() && !l.starts_with('#'));
                let keep_it = uri.is_some_and(|u| resolve_url(url, u) == wanted);
                let mut j = i + 1;
                while j < lines.len() && (lines[j].trim().is_empty() || lines[j].trim().starts_with('#')) {
                    j += 1;
                }
                if keep_it {
                    out.extend_from_slice(&lines[i..=j.min(lines.len() - 1)]);
                    kept = true;
                }
                i = j + 1;
                continue;
            }
            if !line.starts_with("#EXT-X-I-FRAME-STREAM-INF") {
                out.push(lines[i]);
            }
            i += 1;
        }
        kept.then(|| out.join("\n") + "\n")
    }

    fn stored_manifest_name(&self) -> &'static str {
        // (Nucleus's `ENTRY_PLAYLIST`)
        "index.m3u8"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Nucleus's OfflineDownloaderTest.storesAStreamUnderLocalNames, the format's half: the names and the rewrite.
    #[test]
    fn a_stream_is_stored_under_local_names() {
        let mut counter = 0;
        let mut namer = |absolute: &str, manifest: bool| {
            counter += 1;
            if manifest {
                format!("p{counter}.m3u8")
            } else {
                format!("r{counter}{}", kompoz_media_engine::streaming::extension_of(absolute))
            }
        };
        let master = HlsFormat
            .store_plan("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nv/p.m3u8\n", "https://h/m.m3u8", &mut namer)
            .unwrap();
        assert_eq!(
            master.resources,
            [StoreResource { url: "https://h/v/p.m3u8".into(), name: "p1.m3u8".into(), manifest: true }]
        );
        assert!(master.text.contains("\np1.m3u8"), "{}", master.text);
        let media = HlsFormat
            .store_plan(
                "#EXTM3U\n#EXT-X-MAP:URI=\"i.mp4\"\n#EXTINF:2,\ns0.m4s\n#EXTINF:2,\ns1.m4s\n#EXT-X-ENDLIST\n",
                "https://h/v/p.m3u8",
                &mut namer,
            )
            .unwrap();
        assert_eq!(
            media.resources[0],
            StoreResource { url: "https://h/v/i.mp4".into(), name: "r2.mp4".into(), manifest: false }
        );
        assert_eq!(media.resources[2].url, "https://h/v/s1.m4s");
        assert_eq!(media.resources[2].name, "r4.m4s");
        assert!(media.text.contains("URI=\"r2.mp4\"") && media.text.contains("\nr3.m4s"));
        // A live playlist isn't stored.
        assert!(HlsFormat.store_plan("#EXTM3U\n#EXTINF:2,\ns0.ts\n", "https://h/l.m3u8", &mut namer).is_err());
    }

    #[test]
    fn hls_is_told_by_its_extension() {
        assert!(is_hls_uri("https://h/a/master.M3U8?token=1#x"));
        assert!(!is_hls_uri("https://h/a/manifest.mpd"));
    }

    #[test]
    fn a_master_keeps_one_variant() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/streams");
        let text = std::fs::read_to_string(format!("{dir}/hls-master.m3u8")).unwrap();
        let url = "http://h/s/hls-master.m3u8";
        let p = parse_master(&text, url).unwrap();
        let kept = HlsFormat.keep_variant(&text, url, &p.tracks[0]).unwrap();
        assert!(kept.contains("\nv120.m3u8") && !kept.contains("v240.m3u8"), "{kept}");
        assert!(kept.contains("TYPE=AUDIO") && kept.contains("TYPE=SUBTITLES"));
        assert_eq!(parse_master(&kept, url).unwrap().tracks_of(kompoz_media_engine::TrackType::VIDEO).count(), 1);
    }
}
