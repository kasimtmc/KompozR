//! A video's frame as a picture, apart from any player (Nucleus's `loadVideoThumbnail`): seek-bar previews, chapter
//! pictures.

use kompoz_coroutines::with_background;
use kompoz_graphics::ImageBitmap;
use kompoz_media_engine::{EngineConfig, SeekMode, VideoFrame, make_playback_engine};
use kompoz_runtime::kt::KtMap;
use std::collections::BTreeMap;

/// The default bound of [`load_video_thumbnail`]'s longer side, in pixels.
pub const DEFAULT_THUMBNAIL_SIZE: i32 = 320;

/// `width` × `height` scaled to fit `max_size` × `max_size`, never up, at least 1 × 1 (Nucleus's `fitThumbnail`).
pub(crate) fn fit_thumbnail(width: i32, height: i32, max_size: i32) -> (i32, i32) {
    let scale = (max_size as f64 / width.max(height).max(1) as f64).min(1.0);
    (((width as f64 * scale).round() as i32).max(1), ((height as f64 * scale).round() as i32).max(1))
}

/// `frame` scaled to `width` × `height` (down; wider where its pixels are wider than high), each pixel the mean of
/// those it covers (a box filter: a thumbnail of a big frame keeps its detail as linear sampling of every other pixel
/// wouldn't).
fn scaled(frame: &VideoFrame, width: i32, height: i32) -> Vec<u8> {
    if (width, height) == (frame.width, frame.height) {
        return frame.rgba.clone();
    }
    let (sw, sh) = (frame.width as usize, frame.height as usize);
    let (dw, dh) = (width as usize, height as usize);
    let mut out = vec![0u8; dw * dh * 4];
    for y in 0..dh {
        let (y0, y1) = (y * sh / dh, ((y + 1) * sh / dh).max(y * sh / dh + 1).min(sh));
        for x in 0..dw {
            let (x0, x1) = (x * sw / dw, ((x + 1) * sw / dw).max(x * sw / dw + 1).min(sw));
            let mut sum = [0u32; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = &frame.rgba[(sy * sw + sx) * 4..(sy * sw + sx) * 4 + 4];
                    for c in 0..4 {
                        sum[c] += p[c] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            for c in 0..4 {
                out[(y * dw + x) * 4 + c] = (sum[c] / n) as u8;
            }
        }
    }
    out
}

/// The frame of `uri` containing `position_ms` (the frame a paused player would show there), scaled to fit
/// `max_size` × `max_size` with its aspect ratio, decoded apart from any player; `headers` go with its HTTP requests
/// (Nucleus's `loadVideoThumbnail`; the headers Kotlin's map). None when the media can't be read or has no video, or
/// where the platform's engine can't decode frames. A video's cover, a gallery's picture, a seek bar's preview.
///
/// `seek_mode` (KompozR's; [`SeekMode`], as a player's seeks): [`SeekMode::EXACT`] (the default) decodes from the key
/// frame before the position up to it; [`SeekMode::CLOSEST_SYNC`] gives the key frame nearest the position, that
/// frame alone decoded — much faster on a video whose key frames are seconds apart (Android's
/// `MediaMetadataRetriever.OPTION_CLOSEST_SYNC`, what a gallery's covers take).
///
/// The frame is as a player shows it: its pixels' aspect ratio applied (an anamorphic video's stretched), turned as
/// the container says (a phone's upright clip upright). It is decoded by the engine that would play the media, as
/// that engine picks a decoder: Linux, a GStreamer pipeline of its own (KompozR's AV1, VP9, VP8 and Theora decoders
/// where GStreamer has none for the stream); Windows, a Media Foundation source reader of its own (KompozR's demuxer
/// and decoders for IVF and Ogg, and the codecs it decodes better); macOS, an `AVAssetImageGenerator` (zero
/// tolerance, or AVFoundation's nearest key frame), KompozR's decoders for what AVFoundation doesn't open; Android,
/// the device's decoder (MediaCodec) or ExoPlayer's `MediaMetadataRetriever`, KompozR's decoders for what it lacks;
/// the headless platform, KompozR's; the web, a `<video>` of its own, sought there and drawn into a canvas (a media
/// of another origin needs CORS). The decoding runs on a background thread (the web's in the browser): the call
/// suspends meanwhile.
///
/// (stage 20) It may be called from any thread, as Android's `MediaMetadataRetriever` may: a coroutine on the UI
/// thread, or a thread of the app's own polling it with an executor of its own (`block_on`) — the platform's engine is
/// the process's, set as the platform starts, so it decodes there as it would for the UI thread. Called on such a
/// thread before the platform started (no engine yet), it is none, and that is logged once.
///
/// Kotlin: `loadVideoThumbnail(uri: String, positionMs: Long, maxSize: Int = DEFAULT_THUMBNAIL_SIZE, headers: Map<String, String> = emptyMap(), seekMode: SeekMode = SeekMode.EXACT): ImageBitmap?`
#[kompoz_runtime::named]
pub async fn load_video_thumbnail(
    uri: impl Into<String>,
    position_ms: i64,
    #[default(DEFAULT_THUMBNAIL_SIZE)] max_size: i32,
    #[default(KtMap::new())] headers: KtMap<String, String>,
    #[default(SeekMode::EXACT)] seek_mode: SeekMode,
) -> Option<ImageBitmap> {
    let engine = make_playback_engine(&EngineConfig::default());
    let uri = uri.into();
    let headers: BTreeMap<String, String> = headers.into_iter().collect();
    let frame = match engine.frame_loader() {
        // (the web's: no thread to block, the browser decodes)
        Some(loader) => loader(&uri, position_ms.max(0), seek_mode, max_size, &headers).await?,
        None => {
            let decoder = engine.frame_decoder()?;
            with_background(move || decoder(&uri, position_ms.max(0), seek_mode, &headers)).await?
        }
    };
    if frame.width <= 0 || frame.height <= 0 || frame.rgba.len() < (frame.width * frame.height * 4) as usize {
        return None;
    }
    // (fitted as it is shown: an anamorphic frame's pixels stretched to their aspect ratio by the scaling)
    let (w, h) = fit_thumbnail(frame.display_width(), frame.height, max_size);
    ImageBitmap::from_pixels(w, h, scaled(&frame, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_fit_never_up() {
        assert_eq!(fit_thumbnail(1920, 1080, 320), (320, 180));
        assert_eq!(fit_thumbnail(1080, 1920, 320), (180, 320));
        assert_eq!(fit_thumbnail(100, 50, 320), (100, 50));
        assert_eq!(fit_thumbnail(4000, 1, 320), (320, 1));
    }

    #[test]
    fn a_box_filter_averages_what_it_covers() {
        let frame = VideoFrame::new(2, 1, vec![0, 0, 0, 255, 200, 100, 50, 255]);
        assert_eq!(scaled(&frame, 1, 1), [100, 50, 25, 255]);
        // (pixels twice as wide as high: each stored one shown as two)
        let wide = VideoFrame { pixel_aspect_ratio: 2.0, ..frame };
        assert_eq!(wide.display_width(), 4);
        assert_eq!(
            scaled(&wide, wide.display_width(), 1),
            [0, 0, 0, 255, 0, 0, 0, 255, 200, 100, 50, 255, 200, 100, 50, 255]
        );
    }
}
