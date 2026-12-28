//! KompozR's audio tags on any file: its tags read (FLAC, MP3's ID3v2, APEv2 and ID3v1, MP4, Ogg Vorbis and Opus,
//! WAV, AIFF), then changed and written over it in memory (a field, a picture that makes it grow, a raw tag) and
//! read again; never a panic, and what is written reads back.
#![no_main]

use kompoz_audio_tags::{AudioTags, Picture, TagKey};
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    let Ok(tags) = AudioTags::read_bytes(data) else { return };
    let _ = (tags.pictures(), tags.raw_tags(), tags.replay_gain(), tags.duration_ms(), tags.track_number());
    let _ = (tags.sample_rate(), tags.bits_per_sample(), tags.bitrate(), tags.channels());
    let mut t = tags.clone();
    t.set_title(Some("Şarkı".into()));
    t.set(TagKey::TrackTotal, Some("12".into()));
    t.set_picture(Picture::front_cover(vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]));
    t.set_raw("KOMPOZ", vec!["x".into()]);
    let mut file = Cursor::new(data.to_vec());
    if t.save_to(&mut file).is_ok() {
        let again = AudioTags::read_bytes(file.get_ref()).expect("what was written reads back");
        assert_eq!(again.title().as_deref(), Some("Şarkı"));
    }
});
