//! (stage 17 V9) What every engine does with what a media file's container says of its video's colours
//! (kompoz-graphics' `video::container`): a camera's log encoding (its frames' transfer: shown as log, made viewable
//! by the player's colour transform), Dolby Vision played by the platform's decoder or as its compatible base layer
//! (the same decision on every platform: `DolbyVisionConfig::decide`; profile 5 without a decoder refused with a
//! clear error), and the HDR10+ metadata of each frame read from the file's own samples where the platform's
//! decoder doesn't hand it over.

use kompoz_video::container::{self, ByteSource, ContainerColor};
use kompoz_video::{ColorPrimaries, ColorTransfer, GpuVideoFrame, Hdr10PlusIndex, YCbCrMatrix};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

type Colors = (ColorTransfer, ColorPrimaries, YCbCrMatrix);

/// A session's container colours. (Public for kompoz-media-exoplayer's engine, stage 20: not an app's API.)
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct MediaColor {
    pub container: ContainerColor,
    /// A Dolby Vision base layer's colours (its decoder doesn't know them from the stream alone).
    pub forced: Option<Colors>,
    /// Why the media can't be played right here (Dolby Vision profile 5 without a Dolby Vision decoder).
    pub refused: Option<String>,
    /// The file's HDR10+ index, once made (on a thread of its own: a long Matroska file's clusters are walked).
    index: Arc<Mutex<Option<Hdr10PlusIndex>>>,
    /// (stage 18) The index's thread is done (made or not).
    indexed: Arc<AtomicBool>,
}

impl std::fmt::Debug for MediaColor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MediaColor({:?}, forced {:?}, refused {:?})", self.container, self.forced, self.refused)
    }
}

impl MediaColor {
    /// What the file `uri` names says (local files: paths, `file:` URIs; nothing for others), the platform having
    /// a Dolby Vision decoder or not (`has_dv_decoder`) and decoders of the base layers' codecs (`has_decoder`).
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn of_uri(uri: &str, has_dv_decoder: bool, has_decoder: impl Fn(&str) -> bool) -> MediaColor {
        let Some(path) = container::local_path(uri).filter(|p| p.is_file()) else {
            return MediaColor::default();
        };
        let Ok(mut file) = std::fs::File::open(&path) else { return MediaColor::default() };
        let probe = container::probe(&mut file);
        let color = MediaColor::of_probe(probe, has_dv_decoder, has_decoder);
        if probe.hdr10plus {
            let (index, indexed) = (color.index.clone(), color.indexed.clone());
            let _ = std::thread::Builder::new().name("kompoz-hdr10plus".into()).spawn(move || {
                if let Some(made) = Hdr10PlusIndex::open_file(&path) {
                    *index.lock().unwrap_or_else(|e| e.into_inner()) = Some(made);
                }
                indexed.store(true, Ordering::Release);
            });
        }
        color
    }

    /// What a source read some other way says (a content provider's descriptor, an asset, HTTP ranges), its HDR10+
    /// index made from it on a thread of its own when its samples carry it.
    #[allow(dead_code)]
    pub fn of_source(
        mut source: Box<dyn ByteSource + Send>,
        has_dv_decoder: bool,
        has_decoder: impl Fn(&str) -> bool,
    ) -> MediaColor {
        let probe = container::probe(source.as_mut());
        let color = MediaColor::of_probe(probe, has_dv_decoder, has_decoder);
        if probe.hdr10plus {
            let (index, indexed) = (color.index.clone(), color.indexed.clone());
            let _ = std::thread::Builder::new().name("kompoz-hdr10plus".into()).spawn(move || {
                if let Some(made) = Hdr10PlusIndex::open(source) {
                    *index.lock().unwrap_or_else(|e| e.into_inner()) = Some(made);
                }
                indexed.store(true, Ordering::Release);
            });
        }
        color
    }

    fn of_probe(probe: ContainerColor, has_dv_decoder: bool, has_decoder: impl Fn(&str) -> bool) -> MediaColor {
        let (forced, refused) = match probe.dolby_vision.map(|dv| dv.decide(has_dv_decoder, has_decoder)) {
            Some(Ok(forced)) => (forced, None),
            Some(Err(why)) => (None, Some(why)),
            None => (None, None),
        };
        MediaColor { container: probe, forced, refused, index: Arc::default(), indexed: Arc::default() }
    }

    /// Whether frames need anything of it.
    pub fn is_empty(&self) -> bool {
        self.container.log.is_none() && self.forced.is_none() && !self.container.hdr10plus
    }

    /// A decoder's frame shown at `pts_us` (its media time) given its container's colours and its HDR10+ metadata
    /// (unless its decoder said some).
    pub fn apply(&self, frame: &mut GpuVideoFrame, pts_us: Option<i64>) {
        if self.is_empty() {
            return;
        }
        container::apply_colors(&mut frame.color, self.forced, self.container.log);
        if frame.dynamic_hdr.is_none()
            && matches!(frame.color.transfer, ColorTransfer::Pq | ColorTransfer::Linear)
            && let Some(pts) = pts_us
            && let Some(index) = self.index.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
        {
            frame.dynamic_hdr = index.at(pts);
        }
    }

    /// (stage 18) The HDR10+ metadata carried beside the coded frame at `pts_us` itself (Matroska's BlockAdditional:
    /// VP9's in WebM), what KompozR's decoder is given with that frame where the platform's demuxer drops it — every
    /// frame its own, whatever its transfer; none for a frame without. Waits (a second at most) for the index's
    /// thread the first time (it lists the clusters, then walks their blocks as the times asked for come).
    #[allow(dead_code)]
    pub fn beside(&self, pts_us: i64) -> Option<kompoz_video::DynamicHdr> {
        if !self.container.hdr10plus {
            return None;
        }
        let start = std::time::Instant::now();
        while !self.indexed.load(Ordering::Acquire) && start.elapsed() < std::time::Duration::from_secs(1) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        self.index.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|i| i.exact(pts_us))
    }

    /// The HDR10+ metadata of the frame at `pts_us`, if the file has it (and its index is made).
    #[allow(dead_code)]
    pub fn dynamic_at(&self, pts_us: i64) -> Option<kompoz_video::DynamicHdr> {
        self.index.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|i| i.at(pts_us))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        format!("{}/tests/media/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn every_engine_decides_the_same_from_the_container() {
        let p81 = MediaColor::of_uri(&fixture("dv-p81.mp4"), false, |_| true);
        assert_eq!(p81.forced, Some((ColorTransfer::Pq, ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020)));
        assert!(p81.refused.is_none());
        assert!(MediaColor::of_uri(&fixture("dv-p81.mp4"), true, |_| true).forced.is_none());
        let p5 = MediaColor::of_uri(&format!("file://{}", fixture("dv-p5.mp4")), false, |_| true);
        assert!(p5.refused.as_deref().is_some_and(|w| w.contains("Dolby Vision profile 5")), "{p5:?}");
        assert!(MediaColor::of_uri(&fixture("dv-p5.mp4"), true, |_| true).refused.is_none());
        let log = MediaColor::of_uri(&fixture("log.mkv"), false, |_| true);
        assert_eq!(log.container.log, Some(kompoz_video::LogCurve::SLog3));
        assert!(MediaColor::of_uri("https://example.invalid/a.mp4", false, |_| true).is_empty());
        let plus = MediaColor::of_uri(&fixture("hdr10plus.mp4"), false, |_| true);
        let start = std::time::Instant::now();
        while plus.dynamic_at(0).is_none() && start.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::yield_now();
        }
        assert_eq!(plus.dynamic_at(550_000).map(|d| d.scene_peak_nits), Some(400.0));
    }
}
