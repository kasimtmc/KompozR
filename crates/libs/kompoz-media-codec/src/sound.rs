//! The sound codecs KompozR decodes itself (Opus, Vorbis, FLAC, MPEG audio, and (stage 21) ALAC, WavPack, Monkey's
//! Audio and DSD by their codec libraries; PCM by the engine) and what a codec library gives the engine for a sound
//! stream.

/// How PCM samples are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PcmFormat {
    /// Integers of `bits` (8, 16, 24, 32; 8-bit WAV is unsigned), stored in `bytes` each (a 24-bit sample may be
    /// stored in 4).
    Int { bits: u8, bytes: u8, big_endian: bool, signed: bool },
    /// IEEE floats of 32 or 64 bits.
    Float { bits: u8, big_endian: bool },
    /// G.711 A-law.
    ALaw,
    /// G.711 µ-law.
    MuLaw,
}

impl PcmFormat {
    /// The bytes one sample takes.
    pub fn bytes(self) -> usize {
        match self {
            PcmFormat::Int { bytes, .. } => usize::from(bytes),
            PcmFormat::Float { bits, .. } => usize::from(bits / 8),
            PcmFormat::ALaw | PcmFormat::MuLaw => 1,
        }
    }

    /// Whether its fields can be a format's (1 to 4 bytes holding its bits; floats of 32 or 64 bits).
    pub fn valid(self) -> bool {
        match self {
            PcmFormat::Int { bits, bytes, .. } => {
                (1..=4).contains(&bytes) && bits > 0 && u32::from(bits) <= u32::from(bytes) * 8
            }
            PcmFormat::Float { bits, .. } => bits == 32 || bits == 64,
            PcmFormat::ALaw | PcmFormat::MuLaw => true,
        }
    }
}

/// A sound codec KompozR decodes itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundCodec {
    Opus,
    Vorbis,
    Flac,
    /// MPEG-1, -2 and -2.5 audio, Layers I, II and III (the layer is read from each frame).
    Mpeg {
        layer: u8,
    },
    Pcm(PcmFormat),
    /// (stage 21) Apple Lossless.
    Alac,
    /// (stage 21) WavPack 4 and 5 (its packets each a sample range's blocks, every one with its whole header).
    WavPack,
    /// (stage 21) Monkey's Audio (APE: its packets each a frame, as the engine's demuxer frames them — the blocks
    /// it holds and the bytes before it to skip, then its bytes).
    Ape,
    /// (stage 21) DSD, 1-bit audio (DSF's, DSDIFF's), converted to PCM: its packets the bits, bytes of eight with
    /// the earliest bit the most significant, interleaved byte by byte across the channels; its rate the bits'.
    Dsd,
}

impl SoundCodec {
    /// Its MIME type as Android and Media3 name it.
    pub fn mime(self) -> &'static str {
        match self {
            SoundCodec::Opus => "audio/opus",
            SoundCodec::Vorbis => "audio/vorbis",
            SoundCodec::Flac => "audio/flac",
            SoundCodec::Mpeg { layer: 1 } => "audio/mpeg-L1",
            SoundCodec::Mpeg { layer: 2 } => "audio/mpeg-L2",
            SoundCodec::Mpeg { .. } => "audio/mpeg",
            SoundCodec::Pcm(PcmFormat::ALaw) => "audio/g711-alaw",
            SoundCodec::Pcm(PcmFormat::MuLaw) => "audio/g711-mlaw",
            SoundCodec::Pcm(_) => "audio/raw",
            SoundCodec::Alac => "audio/alac",
            SoundCodec::WavPack => "audio/x-wavpack",
            SoundCodec::Ape => "audio/x-ape",
            SoundCodec::Dsd => "audio/x-dsd",
        }
    }

    /// The codec of an Android / Media3 MIME type (GStreamer's caps names too); PCM as 16-bit little-endian.
    pub fn of_mime(mime: &str) -> Option<SoundCodec> {
        let mime = mime.split([';', ',']).next().unwrap_or("").trim().to_ascii_lowercase();
        Some(match mime.as_str() {
            "audio/opus" | "audio/x-opus" => SoundCodec::Opus,
            "audio/vorbis" | "audio/x-vorbis" => SoundCodec::Vorbis,
            "audio/flac" | "audio/x-flac" => SoundCodec::Flac,
            "audio/mpeg" | "audio/mp3" | "audio/mpeg-l3" => SoundCodec::Mpeg { layer: 3 },
            "audio/mpeg-l2" => SoundCodec::Mpeg { layer: 2 },
            "audio/mpeg-l1" => SoundCodec::Mpeg { layer: 1 },
            "audio/raw" | "audio/x-raw" | "audio/wav" | "audio/l16" => {
                SoundCodec::Pcm(PcmFormat::Int { bits: 16, bytes: 2, big_endian: false, signed: true })
            }
            "audio/g711-alaw" | "audio/x-alaw" => SoundCodec::Pcm(PcmFormat::ALaw),
            "audio/g711-mlaw" | "audio/x-mulaw" => SoundCodec::Pcm(PcmFormat::MuLaw),
            "audio/alac" | "audio/x-alac" => SoundCodec::Alac,
            "audio/x-wavpack" | "audio/wavpack" => SoundCodec::WavPack,
            "audio/x-ape" | "audio/ape" | "audio/x-monkeys-audio" => SoundCodec::Ape,
            "audio/x-dsd" | "audio/dsd" => SoundCodec::Dsd,
            _ => return None,
        })
    }

    /// The codec of a Matroska `CodecID` (PCM's format from the track's bit depth).
    pub fn of_matroska(id: &str, bits: u8) -> Option<SoundCodec> {
        let bytes = bits.div_ceil(8);
        Some(match id {
            "A_OPUS" => SoundCodec::Opus,
            "A_VORBIS" => SoundCodec::Vorbis,
            "A_FLAC" => SoundCodec::Flac,
            "A_MPEG/L3" => SoundCodec::Mpeg { layer: 3 },
            "A_MPEG/L2" => SoundCodec::Mpeg { layer: 2 },
            "A_MPEG/L1" => SoundCodec::Mpeg { layer: 1 },
            "A_PCM/INT/LIT" => SoundCodec::Pcm(PcmFormat::Int { bits, bytes, big_endian: false, signed: bits > 8 }),
            "A_PCM/INT/BIG" => SoundCodec::Pcm(PcmFormat::Int { bits, bytes, big_endian: true, signed: bits > 8 }),
            "A_PCM/FLOAT/IEEE" => SoundCodec::Pcm(PcmFormat::Float { bits, big_endian: false }),
            "A_ALAC" => SoundCodec::Alac,
            "A_WAVPACK4" => SoundCodec::WavPack,
            _ => return None,
        })
    }

    /// Whether the program decodes it: PCM always (the engine's own), the others where a codec library of theirs is
    /// linked or added (`kompoz-media-codec-opus`, `-vorbis`, `-flac`, `-mp3`, `-alac`, `-wavpack`, `-ape`, `-dsd`;
    /// [`crate::decodes_sound`]).
    pub fn decodes(self) -> bool {
        match self {
            SoundCodec::Pcm(f) => f.valid(),
            _ => crate::decodes_sound(self),
        }
    }

    /// How long before a seek's target decoding starts so the samples at the target are whole (Opus's 80 ms
    /// pre-roll, RFC 7845; MPEG audio's bit reservoir reaches a few frames back; Vorbis's first packet only
    /// overlaps).
    pub fn preroll_us(self) -> i64 {
        match self {
            SoundCodec::Opus => 80_000,
            SoundCodec::Mpeg { layer: 3 } => 120_000,
            SoundCodec::Vorbis => 0,
            _ => 0,
        }
    }
}

/// A codec library's decoder of one sound stream (made by its [`CodecLibrary::sound_decoder`](crate::CodecLibrary)
/// with the stream's configuration): packets in, interleaved `f32` samples out, in WAVE's order of channels.
pub trait SoundDecoder: Send {
    /// One packet (or, of a decoder of a stream's bytes, a piece of them): its samples appended to `out`; the number
    /// of sample frames.
    fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, String>;

    /// A lost packet of `frames` sample frames, concealed into `out` (Opus's); none: the engine gives silence.
    fn conceal(&mut self, frames: usize, out: &mut Vec<f32>) -> Option<usize> {
        let _ = (frames, out);
        None
    }

    /// Everything between packets forgotten (after a seek).
    fn reset(&mut self);

    /// The rate and channels as the decoder knows them now (MPEG audio's: its last frame's); 0 where it doesn't yet.
    fn format(&self) -> (u32, usize);

    /// Whether its packets are a stream's bytes as a platform hands them over, not one frame each (a
    /// [`CodecLibrary::sound_stream`](crate::CodecLibrary)'s).
    fn takes_bytes(&self) -> bool {
        false
    }
}

/// How long each packet of a sound stream is, in samples, where the container doesn't say (Ogg's pages time only
/// their last packet: Vorbis's from its block sizes, FLAC's from its frames' headers): a codec library's, made for a
/// stream from its configuration.
pub trait PacketLengths: Send + Sync {
    /// The next packet's length in samples (none: unknown). Packets are given in order; [`reset`](Self::reset)
    /// after a seek.
    fn length(&mut self, packet: &[u8]) -> Option<i64>;

    /// The packets before are forgotten (a seek).
    fn reset(&mut self) {}

    /// A new one for the same stream, with nothing before (each reader of the stream its own).
    fn fresh(&self) -> Box<dyn PacketLengths>;
}
