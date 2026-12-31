//! Android's `AudioFormat` and its builder: the encoding, rate and channels of PCM samples.

/// The encoding, sample rate and channels of PCM samples (Android's `android.media.AudioFormat`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AudioFormat {
    encoding: i32,
    sample_rate: i32,
    channel_mask: i32,
    channel_index_mask: i32,
}

impl Default for AudioFormat {
    fn default() -> Self {
        AudioFormat {
            encoding: AudioFormat::ENCODING_INVALID,
            sample_rate: AudioFormat::SAMPLE_RATE_UNSPECIFIED,
            channel_mask: AudioFormat::CHANNEL_INVALID,
            channel_index_mask: 0,
        }
    }
}

impl AudioFormat {
    /// No valid encoding.
    pub const ENCODING_INVALID: i32 = 0;
    /// The default encoding: 16-bit PCM.
    pub const ENCODING_DEFAULT: i32 = 1;
    /// Signed 16-bit PCM, little-endian (Kotlin's `ShortArray`, or two bytes each).
    pub const ENCODING_PCM_16BIT: i32 = 2;
    /// Unsigned 8-bit PCM (128 the silence).
    pub const ENCODING_PCM_8BIT: i32 = 3;
    /// 32-bit float PCM, -1 to 1 (Kotlin's `FloatArray`, or four bytes each).
    pub const ENCODING_PCM_FLOAT: i32 = 4;
    /// Signed 24-bit PCM packed in three bytes, little-endian.
    pub const ENCODING_PCM_24BIT_PACKED: i32 = 21;
    /// Signed 32-bit PCM, little-endian.
    pub const ENCODING_PCM_32BIT: i32 = 22;

    /// No sample rate said (an [`AudioTrack`](crate::AudioTrack) takes the device's: 48 kHz).
    pub const SAMPLE_RATE_UNSPECIFIED: i32 = 0;

    /// No channel mask said.
    pub const CHANNEL_INVALID: i32 = 0;
    /// The default output: stereo.
    pub const CHANNEL_OUT_DEFAULT: i32 = 1;
    pub const CHANNEL_OUT_FRONT_LEFT: i32 = 0x4;
    pub const CHANNEL_OUT_FRONT_RIGHT: i32 = 0x8;
    pub const CHANNEL_OUT_FRONT_CENTER: i32 = 0x10;
    pub const CHANNEL_OUT_LOW_FREQUENCY: i32 = 0x20;
    pub const CHANNEL_OUT_BACK_LEFT: i32 = 0x40;
    pub const CHANNEL_OUT_BACK_RIGHT: i32 = 0x80;
    pub const CHANNEL_OUT_FRONT_LEFT_OF_CENTER: i32 = 0x100;
    pub const CHANNEL_OUT_FRONT_RIGHT_OF_CENTER: i32 = 0x200;
    pub const CHANNEL_OUT_BACK_CENTER: i32 = 0x400;
    pub const CHANNEL_OUT_SIDE_LEFT: i32 = 0x800;
    pub const CHANNEL_OUT_SIDE_RIGHT: i32 = 0x1000;
    /// One channel.
    pub const CHANNEL_OUT_MONO: i32 = AudioFormat::CHANNEL_OUT_FRONT_LEFT;
    /// Two channels, left and right.
    pub const CHANNEL_OUT_STEREO: i32 = AudioFormat::CHANNEL_OUT_FRONT_LEFT | AudioFormat::CHANNEL_OUT_FRONT_RIGHT;
    /// Four: front and back, left and right.
    pub const CHANNEL_OUT_QUAD: i32 =
        AudioFormat::CHANNEL_OUT_STEREO | AudioFormat::CHANNEL_OUT_BACK_LEFT | AudioFormat::CHANNEL_OUT_BACK_RIGHT;
    /// Four: left, right, centre and back centre.
    pub const CHANNEL_OUT_SURROUND: i32 =
        AudioFormat::CHANNEL_OUT_STEREO | AudioFormat::CHANNEL_OUT_FRONT_CENTER | AudioFormat::CHANNEL_OUT_BACK_CENTER;
    /// 5.1: the quad's, the centre and the low frequencies.
    pub const CHANNEL_OUT_5POINT1: i32 =
        AudioFormat::CHANNEL_OUT_QUAD | AudioFormat::CHANNEL_OUT_FRONT_CENTER | AudioFormat::CHANNEL_OUT_LOW_FREQUENCY;
    /// 7.1: 5.1's and the two sides.
    pub const CHANNEL_OUT_7POINT1_SURROUND: i32 =
        AudioFormat::CHANNEL_OUT_5POINT1 | AudioFormat::CHANNEL_OUT_SIDE_LEFT | AudioFormat::CHANNEL_OUT_SIDE_RIGHT;

    /// The lowest sample rate an [`AudioTrack`](crate::AudioTrack) takes.
    pub const SAMPLE_RATE_HZ_MIN: i32 = 4000;
    /// The highest.
    pub const SAMPLE_RATE_HZ_MAX: i32 = 192_000;

    /// The encoding (`ENCODING_*`).
    pub fn encoding(&self) -> i32 {
        self.encoding
    }

    /// The sample rate in Hz ([`SAMPLE_RATE_UNSPECIFIED`](Self::SAMPLE_RATE_UNSPECIFIED) where none was set).
    pub fn sample_rate(&self) -> i32 {
        self.sample_rate
    }

    /// The channel mask (`CHANNEL_OUT_*`), [`CHANNEL_INVALID`](Self::CHANNEL_INVALID) where none was set.
    pub fn channel_mask(&self) -> i32 {
        self.channel_mask
    }

    /// The channel index mask (a bit per channel by its index; 0: none set).
    pub fn channel_index_mask(&self) -> i32 {
        self.channel_index_mask
    }

    /// The channels of a frame: the channel mask's, else the index mask's (0 where neither was set).
    pub fn channel_count(&self) -> i32 {
        let mask = if self.channel_mask == AudioFormat::CHANNEL_OUT_DEFAULT {
            AudioFormat::CHANNEL_OUT_STEREO
        } else {
            self.channel_mask
        };
        if mask != AudioFormat::CHANNEL_INVALID {
            return mask.count_ones() as i32;
        }
        self.channel_index_mask.count_ones() as i32
    }

    /// The bytes of a frame (a sample of each channel); 1 for an encoding that isn't PCM.
    pub fn frame_size_in_bytes(&self) -> i32 {
        match AudioFormat::bytes_per_sample(self.encoding) {
            Some(bytes) if self.channel_count() > 0 => bytes * self.channel_count(),
            _ => 1,
        }
    }

    /// The bytes of a sample of `encoding`; none for one that isn't linear PCM.
    pub fn bytes_per_sample(encoding: i32) -> Option<i32> {
        match encoding {
            AudioFormat::ENCODING_PCM_8BIT => Some(1),
            AudioFormat::ENCODING_PCM_16BIT | AudioFormat::ENCODING_DEFAULT => Some(2),
            AudioFormat::ENCODING_PCM_24BIT_PACKED => Some(3),
            AudioFormat::ENCODING_PCM_FLOAT | AudioFormat::ENCODING_PCM_32BIT => Some(4),
            _ => None,
        }
    }

    /// Whether `encoding` is linear PCM (one KompozR plays).
    pub fn is_encoding_linear_pcm(encoding: i32) -> bool {
        AudioFormat::bytes_per_sample(encoding).is_some()
    }

    /// The channels of an output channel mask (`CHANNEL_OUT_*`); 0 for an invalid one.
    pub fn channel_count_of_mask(mask: i32) -> i32 {
        match mask {
            AudioFormat::CHANNEL_OUT_DEFAULT => 2,
            m if m <= 0 => 0,
            m => m.count_ones() as i32,
        }
    }
}

/// Builds an [`AudioFormat`] (Android's `AudioFormat.Builder`).
///
/// Kotlin: `AudioFormat.Builder`
#[derive(Clone, Copy, Debug, Default)]
pub struct AudioFormatBuilder {
    format: AudioFormat,
}

/// A builder of nothing set (Kotlin's `AudioFormat.Builder()`).
///
/// Kotlin: `AudioFormat.Builder()`
pub fn AudioFormatBuilder() -> AudioFormatBuilder {
    AudioFormatBuilder::default()
}

impl AudioFormatBuilder {
    pub fn new() -> AudioFormatBuilder {
        AudioFormatBuilder::default()
    }

    /// The encoding (`AudioFormat.ENCODING_*`; [`ENCODING_DEFAULT`](AudioFormat::ENCODING_DEFAULT) is 16-bit PCM).
    pub fn set_encoding(mut self, encoding: i32) -> AudioFormatBuilder {
        self.format.encoding =
            if encoding == AudioFormat::ENCODING_DEFAULT { AudioFormat::ENCODING_PCM_16BIT } else { encoding };
        self
    }

    /// The sample rate in Hz.
    pub fn set_sample_rate(mut self, sample_rate: i32) -> AudioFormatBuilder {
        self.format.sample_rate = sample_rate;
        self
    }

    /// The channels by their positions (`AudioFormat.CHANNEL_OUT_*`).
    pub fn set_channel_mask(mut self, channel_mask: i32) -> AudioFormatBuilder {
        self.format.channel_mask = channel_mask;
        self
    }

    /// The channels by their indexes (a bit each: `0b11` two), where the positions aren't said.
    pub fn set_channel_index_mask(mut self, channel_index_mask: i32) -> AudioFormatBuilder {
        self.format.channel_index_mask = channel_index_mask;
        self
    }

    /// The format.
    pub fn build(self) -> AudioFormat {
        self.format
    }
}

/// An interleaved buffer's samples as `f32` (-1 to 1), from bytes of `encoding` (little-endian), appended to `out`;
/// the bytes taken (whole samples only).
pub(crate) fn decode_bytes(bytes: &[u8], encoding: i32, out: &mut Vec<f32>) -> usize {
    let Some(size) = AudioFormat::bytes_per_sample(encoding) else { return 0 };
    let size = size as usize;
    let whole = bytes.len() / size * size;
    let bytes = &bytes[..whole];
    match encoding {
        AudioFormat::ENCODING_PCM_8BIT => out.extend(bytes.iter().map(|&b| (f32::from(b) - 128.0) / 128.0)),
        AudioFormat::ENCODING_PCM_16BIT | AudioFormat::ENCODING_DEFAULT => {
            out.extend(bytes.as_chunks::<2>().0.iter().map(|&b| f32::from(i16::from_le_bytes(b)) / 32768.0))
        }
        AudioFormat::ENCODING_PCM_24BIT_PACKED => out.extend(bytes.as_chunks::<3>().0.iter().map(|b| {
            let v = i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8;
            v as f32 / 8_388_608.0
        })),
        AudioFormat::ENCODING_PCM_32BIT => out.extend(
            bytes.as_chunks::<4>().0.iter().map(|&b| (f64::from(i32::from_le_bytes(b)) / 2_147_483_648.0) as f32),
        ),
        AudioFormat::ENCODING_PCM_FLOAT => {
            out.extend(bytes.as_chunks::<4>().0.iter().map(|&b| f32::from_le_bytes(b).clamp(-1.0, 1.0)))
        }
        _ => return 0,
    }
    whole
}

/// (stage 21) `samples` (-1 to 1) as `encoding`'s bytes (little-endian) into `out`, which holds as many samples of
/// it: what a device given integers is written. A float of a 16 or 24-bit sample ([`decode_bytes`]', a decoder's)
/// is that sample again, exactly: bit-perfect; 32-bit samples keep a float's 24 bits.
pub fn encode_samples(samples: &[f32], encoding: i32, out: &mut [u8]) {
    fn int(s: f32, bits: u32) -> i64 {
        let scale = (1i64 << (bits - 1)) as f64;
        ((f64::from(s) * scale).round() as i64).clamp(-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1)
    }
    match encoding {
        AudioFormat::ENCODING_PCM_16BIT | AudioFormat::ENCODING_DEFAULT => {
            for (s, o) in samples.iter().zip(out.as_chunks_mut::<2>().0) {
                o.copy_from_slice(&(int(*s, 16) as i16).to_le_bytes());
            }
        }
        AudioFormat::ENCODING_PCM_24BIT_PACKED => {
            for (s, o) in samples.iter().zip(out.as_chunks_mut::<3>().0) {
                o.copy_from_slice(&(int(*s, 24) as i32).to_le_bytes()[..3]);
            }
        }
        AudioFormat::ENCODING_PCM_32BIT => {
            for (s, o) in samples.iter().zip(out.as_chunks_mut::<4>().0) {
                o.copy_from_slice(&(int(*s, 32) as i32).to_le_bytes());
            }
        }
        AudioFormat::ENCODING_PCM_8BIT => {
            for (s, o) in samples.iter().zip(out.iter_mut()) {
                *o = (int(*s, 8) + 128) as u8;
            }
        }
        _ => {
            for (s, o) in samples.iter().zip(out.as_chunks_mut::<4>().0) {
                o.copy_from_slice(&s.to_le_bytes());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_samples_come_back_as_they_were() {
        // (every 24-bit value's float is that value again: bit-perfect)
        let ints: Vec<i32> = vec![-8_388_608, -1, 0, 1, 1234567, 8_388_607];
        let bytes: Vec<u8> = ints.iter().flat_map(|v| v.to_le_bytes()[..3].to_vec()).collect();
        let mut floats = Vec::new();
        decode_bytes(&bytes, AudioFormat::ENCODING_PCM_24BIT_PACKED, &mut floats);
        let mut back = vec![0u8; bytes.len()];
        encode_samples(&floats, AudioFormat::ENCODING_PCM_24BIT_PACKED, &mut back);
        assert_eq!(back, bytes);
        let shorts: Vec<u8> = [-32768i16, -5, 0, 7, 32767].iter().flat_map(|v| v.to_le_bytes()).collect();
        floats.clear();
        decode_bytes(&shorts, AudioFormat::ENCODING_PCM_16BIT, &mut floats);
        let mut back = vec![0u8; shorts.len()];
        encode_samples(&floats, AudioFormat::ENCODING_PCM_16BIT, &mut back);
        assert_eq!(back, shorts);
        // (a 24-bit value in 32 bits: its 24 bits, shifted)
        let mut out = [0u8; 4];
        encode_samples(&[1.0], AudioFormat::ENCODING_PCM_32BIT, &mut out);
        assert_eq!(i32::from_le_bytes(out), i32::MAX);
        encode_samples(&[-0.5], AudioFormat::ENCODING_PCM_32BIT, &mut out);
        assert_eq!(i32::from_le_bytes(out), -(1 << 30));
        encode_samples(&[0.25], AudioFormat::ENCODING_PCM_FLOAT, &mut out);
        assert_eq!(f32::from_le_bytes(out), 0.25);
    }

    #[test]
    fn a_built_format_has_what_was_set() {
        let f = AudioFormatBuilder()
            .set_sample_rate(48_000)
            .set_channel_mask(AudioFormat::CHANNEL_OUT_MONO)
            .set_encoding(AudioFormat::ENCODING_PCM_16BIT)
            .build();
        assert_eq!((f.sample_rate(), f.channel_count(), f.encoding()), (48_000, 1, AudioFormat::ENCODING_PCM_16BIT));
        assert_eq!(f.frame_size_in_bytes(), 2);
        let f = AudioFormatBuilder::new()
            .set_encoding(AudioFormat::ENCODING_PCM_FLOAT)
            .set_channel_mask(AudioFormat::CHANNEL_OUT_5POINT1)
            .build();
        assert_eq!((f.channel_count(), f.frame_size_in_bytes()), (6, 24));
        assert_eq!(AudioFormatBuilder().set_encoding(AudioFormat::ENCODING_DEFAULT).build().encoding(), 2);
        let f = AudioFormatBuilder().set_channel_index_mask(0b111).set_encoding(3).build();
        assert_eq!((f.channel_count(), f.frame_size_in_bytes()), (3, 3));
        assert_eq!(AudioFormat::default().channel_count(), 0);
        assert_eq!(AudioFormat::channel_count_of_mask(AudioFormat::CHANNEL_OUT_7POINT1_SURROUND), 8);
        assert_eq!(AudioFormat::channel_count_of_mask(AudioFormat::CHANNEL_OUT_DEFAULT), 2);
        assert_eq!(AudioFormat::CHANNEL_OUT_STEREO, 12);
        assert!(!AudioFormat::is_encoding_linear_pcm(AudioFormat::ENCODING_INVALID));
    }

    #[test]
    fn bytes_of_each_encoding_become_floats() {
        let mut out = Vec::new();
        assert_eq!(decode_bytes(&[0x00, 0x80, 0xff, 0x7f, 0x00], AudioFormat::ENCODING_PCM_16BIT, &mut out), 4);
        assert_eq!(out[0], -1.0);
        assert!((out[1] - 32767.0 / 32768.0).abs() < 1e-6);
        out.clear();
        decode_bytes(&[0, 128, 255], AudioFormat::ENCODING_PCM_8BIT, &mut out);
        assert_eq!(out[..2], [-1.0, 0.0]);
        out.clear();
        decode_bytes(&[0x00, 0x00, 0x80, 0xff, 0xff, 0x7f], AudioFormat::ENCODING_PCM_24BIT_PACKED, &mut out);
        assert_eq!(out[0], -1.0);
        assert!(out[1] > 0.999);
        out.clear();
        decode_bytes(&0.5f32.to_le_bytes(), AudioFormat::ENCODING_PCM_FLOAT, &mut out);
        decode_bytes(&i32::MIN.to_le_bytes(), AudioFormat::ENCODING_PCM_32BIT, &mut out);
        assert_eq!(out, [0.5, -1.0]);
        assert_eq!(decode_bytes(&[1, 2], AudioFormat::ENCODING_INVALID, &mut out), 0);
    }
}
