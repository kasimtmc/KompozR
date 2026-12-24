use kompoz::prelude::*;

// A phone's media sound as it arrives over the network: 48 kHz mono 16-bit, played as it is written.
pub fn phone_sound() -> AudioTrack {
    let format = AudioFormatBuilder()
        .set_sample_rate(48_000)
        .set_channel_mask(AudioFormat::CHANNEL_OUT_MONO)
        .set_encoding(AudioFormat::ENCODING_PCM_16BIT)
        .build();
    let attributes = AudioAttributesBuilder()
        .set_usage(AudioAttributes::USAGE_MEDIA)
        .set_content_type(AudioAttributes::CONTENT_TYPE_MUSIC)
        .build();
    let least = AudioTrack::get_min_buffer_size(48_000, AudioFormat::CHANNEL_OUT_MONO, AudioFormat::ENCODING_PCM_16BIT);
    AudioTrackBuilder()
        .set_audio_attributes(attributes)
        .set_audio_format(format)
        .set_buffer_size_in_bytes(least * 10)
        .set_transfer_mode(AudioTrack::MODE_STREAM)
        .build()
}

// A tenth of a second of a quiet square wave (about 436 Hz), written as a chunk would arrive.
pub fn beep(track: &AudioTrack) -> i32 {
    let chunk: Vec<i16> = (0..4800).map(|i| if (i / 55) % 2 == 0 { 1000 } else { -1000 }).collect();
    track.play();
    track.write(&chunk, 0, chunk.len() as i32)
}
