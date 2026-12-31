//! KompozR's own demuxers (what its software video and sound play from: MP4, Matroska/WebM, Ogg, IVF, FLAC, MPEG
//! audio, WAV; stage 21: AIFF, CAF, WavPack, Monkey's Audio, DSF, DSDIFF), read frame by frame, then sought to the
//! middle and read on; and the sound tracks of MP4, Matroska and MPEG-TS files as the platform's players read them
//! beside their own: any bytes, never a panic.
#![no_main]

use kompoz_fuzz::MAX_PACKETS;
use kompoz_media_engine::probe::Budget;
use kompoz_media_engine::software_video::demux::VideoDemuxer;
use kompoz_media_engine::software_video::{CodedSource, SourceNext};
use kompoz_media_engine::sound::{SoundNext, SoundReader, container_sound};
use kompoz_video::container::Bytes;
use libfuzzer_sys::fuzz_target;

// (Ogg's Vorbis and FLAC packets timed as an app with their codec libraries has them)
kompoz_media_codec::link_codecs!(kompoz_media_codec_vorbis, kompoz_media_codec_flac);

fuzz_target!(|data: &[u8]| {
    if let Some(mut demuxer) = VideoDemuxer::open_bytes(data.to_vec()) {
        let _ = demuxer.info().video.as_ref().map(|v| v.display_size());
        let mut last = 0;
        for _ in 0..MAX_PACKETS {
            match demuxer.next() {
                SourceNext::Frame(frame) => last = frame.pts_us,
                SourceNext::Pending => continue,
                SourceNext::End => break,
            }
        }
        let _ = demuxer.seek(last / 2);
        for _ in 0..MAX_PACKETS / 4 {
            if let SourceNext::End = demuxer.next() {
                break;
            }
        }
    }
    if let Some(sound) = container_sound(&mut Bytes(data), Budget::LOCAL) {
        let zero = sound.clock_zero(&mut Bytes(data), false, None);
        for index in 0..sound.tracks.len().min(4) {
            let Some(mut reader) = SoundReader::new(Bytes(data), &sound, index, zero) else { continue };
            for _ in 0..MAX_PACKETS {
                match reader.sample() {
                    SoundNext::Sample(_) => reader.advance(),
                    SoundNext::Pending => continue,
                    SoundNext::End => break,
                }
            }
            reader.seek(0);
            let _ = reader.sample();
        }
    }
});
