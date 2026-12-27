//! A single frame of a media at a time, decoded apart from any player (the MediaCodec engine's
//! [`FrameDecoder`](kompoz_media_engine::FrameDecoder): `load_video_thumbnail`): its own extractor and decoder into
//! an ImageReader of YUV in memory, the frame whose interval holds the position (decoded from the key frame before
//! it) or (stage 20, [`SeekMode::CLOSEST_SYNC`]) the key frame nearest it (MediaExtractor's `SEEK_CLOSEST_SYNC`, that
//! frame alone decoded), made RGBA as the renderer would show it (kompoz-graphics' CPU model: colours, crop, turn,
//! pixels' shape).

use super::ffi::*;
use super::frames;
use super::source::Source;
use crate::android::ndk_media::{self, VideoDecoderChoice};
use kompoz_media_engine::engine::VideoFrame;
use kompoz_media_engine::software_video::{VideoCodec, decode_frame};
use kompoz_media_engine::{SeekMode, TrackType};
use kompoz_video::container::Seekable;

/// The frame at `position_ms` of `uri` (or its key frame nearest it, by `mode`), none when it can't be decoded: by
/// the device's decoder, else (stage 18) by
/// KompozR's own (AV1, VP9, VP8 and Theora — a 10-bit AV1 the device's decoder doesn't take, a Theora MediaExtractor
/// doesn't list —, read by KompozR's demuxer).
pub fn frame_at(uri: &str, position_ms: i64, mode: SeekMode, headers: &[u8]) -> Option<VideoFrame> {
    // (stage 20: a stream read as it arrives — a live stream's — has no time to go to: no frame of it)
    let source = Source::open(uri, headers).ok().filter(|s| s.stream().is_none())?;
    let video = source.extractor().ok().and_then(|extractor| {
        let index = (0..extractor.track_count()).find(|&i| {
            extractor
                .track_format(i)
                .and_then(|f| f.string(c"mime"))
                .is_some_and(|m| ndk_media::track_kind(&m) == Some(TrackType::VIDEO))
        })?;
        Some((extractor, index))
    });
    // (whether the video is one KompozR decodes, and whether the device's decoder takes it)
    let (ours, device_takes) = match &video {
        Some((extractor, index)) => {
            let format = super::player::read_format_public(&extractor.track_format(*index)?);
            let ours = VideoCodec::of_mime(&format.mime).is_some_and(VideoCodec::decodes);
            (ours, !ours || super::device_decodes(&format))
        }
        None => (true, false),
    };
    let device = match video {
        Some((extractor, index)) if device_takes => device_frame_at(extractor, index, position_ms, mode),
        _ => None,
    };
    device.or_else(|| {
        if !ours {
            return None;
        }
        // (KompozR's decoder: where the device has none for it, or its own failed on a picture KompozR decodes)
        let reader = source.reader()?;
        let len = reader.len().filter(|n| *n > 0)?;
        decode_frame(Box::new(Seekable(reader, len)), position_ms.max(0) * 1000, mode)
    })
}

/// The frame at `position_ms` of the extractor's video track `index`, by the device's decoder.
fn device_frame_at(extractor: Extractor, index: usize, position_ms: i64, mode: SeekMode) -> Option<VideoFrame> {
    let track_format = extractor.track_format(index)?;
    let format = super::player::read_format_public(&track_format);
    let (mime, forced) = match ndk_media::video_decoder(&format, super::has_decoder) {
        VideoDecoderChoice::Mime { mime, colors } => (mime, colors),
        VideoDecoderChoice::Unsupported(_) => return None,
    };
    if mime != format.mime {
        track_format.set_string(c"mime", &mime);
    }
    let ten_bit = ndk_media::high_depth(&format) || forced.is_some_and(|f| f.0.is_hdr());
    let reader_format = if ten_bit && super::super::ndk::api_level() >= 31 {
        frames::AIMAGE_FORMAT_YCBCR_P010
    } else {
        AIMAGE_FORMAT_YUV_420_888
    };
    let reader = ImageReader::new(
        format.width.max(16),
        format.height.max(16),
        reader_format,
        AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN,
        2,
    )?;
    let mut codec = Codec::decoder(&mime)?;
    if !codec.start(&track_format, reader.window) {
        return None;
    }
    extractor.select(index);
    let target = position_ms.max(0) * 1000;
    // (the key frame nearest: the first frame out of the decoder is it)
    let key_only = mode == SeekMode::CLOSEST_SYNC;
    extractor
        .seek(target, if key_only { AMEDIAEXTRACTOR_SEEK_CLOSEST_SYNC } else { AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC });
    let mut desc = format.video_description(if ten_bit { 10 } else { 8 });
    if let Some((transfer, primaries, matrix)) = forced {
        desc.color.transfer = transfer;
        desc.color.primaries = primaries;
        desc.color.matrix = matrix;
    }
    let (mut input_done, start) = (false, monotonic_ns());
    // (the last frame at or before the target, held until the next shows it is the one: a frame lasts until the
    // next, whatever frame rate the container says or doesn't — a WebM says none, and 30 fps made a 10 fps video's
    // frame at 1450 ms the one after it)
    let mut held: Option<usize> = None;
    // (5 s at most: a broken stream doesn't hold the thumbnail's thread)
    while monotonic_ns() - start < 5_000_000_000 {
        if !input_done && let Some((i, buffer)) = codec.input(2_000) {
            match extractor.sample() {
                Some((time, _, _)) => {
                    let n = extractor.read(buffer).max(0) as usize;
                    codec.queue(i, n, time, 0);
                    extractor.advance();
                }
                None => {
                    codec.queue(i, 0, 0, AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM);
                    input_done = true;
                }
            }
        }
        let (i, info) = codec.output(5_000);
        if i == AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED {
            continue;
        }
        if i <= AMEDIA_ERROR_BASE {
            return None;
        }
        if i < 0 {
            continue;
        }
        let eos = info.flags & AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM != 0;
        let i = i as usize;
        if !key_only && info.presentation_time_us <= target && info.size > 0 && !eos {
            if let Some(before) = held.replace(i) {
                codec.release(before, false);
            }
            continue;
        }
        // (past the target, or the end: the frame held, else this one; the last frame at the end where it is before
        // the target)
        let last = eos && info.size > 0 && info.presentation_time_us <= target;
        match held.take() {
            Some(before) if last => {
                codec.release(before, false);
                codec.release(i, true);
            }
            Some(before) => {
                codec.release(i, false);
                codec.release(before, true);
            }
            None if info.size > 0 => codec.release(i, true),
            None => {
                codec.release(i, false);
                return None;
            }
        }
        // The image the release rendered (it comes a moment later).
        let deadline = monotonic_ns() + 1_000_000_000;
        while monotonic_ns() < deadline {
            if let Some((image, fence)) = reader.next() {
                wait_fence(fence, 1000);
                let gpu = frames::planes_frame(&image, reader_format, &desc)?;
                drop(image);
                // (log footage shown as log; HDR tone mapped to SDR white)
                let (w, h, rgba) = kompoz_video::cpu::to_rgba(&gpu, kompoz_video::cpu::SdrTarget::default())?;
                return Some(VideoFrame::new(w, h, rgba));
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        return None;
    }
    None
}
