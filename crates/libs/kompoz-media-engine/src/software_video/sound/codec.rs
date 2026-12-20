//! The sound codecs KompozR decodes itself and one decoder over their crates: Opus (`kompoz-opus`), Vorbis
//! (`kompoz-vorbis`), FLAC (`kompoz-flac`), MPEG audio Layers I, II and III (`kompoz-mp3`) and PCM (here). Every
//! decoder gives interleaved `f32` samples in the WAVE order of channels.

use crate::types::ExtensionRendererMode;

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

    fn valid(self) -> bool {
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
            _ => return None,
        })
    }

    /// Whether this build of KompozR decodes it (kompoz-media-engine's `opus`, `vorbis`, `flac` and `mp3`
    /// features, all on by default; PCM always).
    pub fn decodes(self) -> bool {
        match self {
            SoundCodec::Opus => cfg!(feature = "opus"),
            SoundCodec::Vorbis => cfg!(feature = "vorbis"),
            SoundCodec::Flac => cfg!(feature = "flac"),
            SoundCodec::Mpeg { .. } => cfg!(feature = "mp3"),
            SoundCodec::Pcm(f) => f.valid(),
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

/// Whether the platform's decoders or ours play a sound of `mime` under `mode` (the rules of the pictures': ours
/// where the platform has none, ours first with `PREFER`, never with `OFF`), the platform's decoding it or not.
pub fn uses_ours_for_sound(mode: ExtensionRendererMode, mime: &str, platform: bool) -> bool {
    mode.uses_ours(platform, decodes_sound_mime(mime))
}

/// Whether KompozR decodes a sound of a MIME type itself (a sound track's `playable` where the platform doesn't).
pub fn decodes_sound_mime(mime: &str) -> bool {
    SoundCodec::of_mime(mime).is_some_and(SoundCodec::decodes)
}

/// Why a sound decoder can't be made, or a packet decoded.
pub type SoundError = String;

enum Inner {
    #[cfg(feature = "opus")]
    Opus(Box<kompoz_opus::OpusDecoder>),
    #[cfg(feature = "vorbis")]
    Vorbis(Box<kompoz_vorbis::VorbisDecoder>),
    #[cfg(feature = "flac")]
    Flac(Box<kompoz_flac::FlacDecoder>),
    /// (stage 18) A FLAC stream's bytes as they come, not framed (see [`SoundDecoder::stream`]).
    #[cfg(feature = "flac")]
    FlacStream(Box<FlacStream>),
    #[cfg(feature = "mp3")]
    Mpeg(Box<kompoz_mp3::Mp3Decoder>),
    /// (stage 18) MPEG audio's bytes as they come, many frames a piece (see [`SoundDecoder::stream`]).
    #[cfg(feature = "mp3")]
    MpegStream(Box<MpegStream>),
    Pcm(PcmFormat),
    /// (stage 18) Samples decoded elsewhere (the web's decoding worker): [`SoundDecoder::decoded`]'s packets.
    Decoded,
}

/// `OpusHead` of mapping family 0 (one or two channels) for a stream of `rate` and `channels`.
fn opus_head(rate: u32, channels: usize) -> Vec<u8> {
    let mut head = b"OpusHead".to_vec();
    head.extend([1, channels.clamp(1, 2) as u8]);
    head.extend(0u16.to_le_bytes());
    head.extend(rate.max(1).to_le_bytes());
    head.extend(0i16.to_le_bytes());
    head.push(0);
    head
}

/// (stage 18) A FLAC configuration made of what a platform says of a stream whose metadata it keeps none of
/// (Windows' FLAC source: a type of rate, channels and bits per sample, no user data): `fLaC` and a STREAMINFO of
/// those, its block sizes the format's whole range, its length and MD5 unknown. Each frame's header says its block
/// size and, nearly always, its rate and bits; this STREAMINFO is read only where a header refers to it for them.
/// None where they can't be FLAC's (a rate past 2^20 - 1 Hz, 1 to 8 channels, 4 to 32 bits).
pub fn flac_config(rate: u32, channels: usize, bits: u32) -> Option<Vec<u8>> {
    if rate == 0 || rate >= 1 << 20 || !(1..=8).contains(&channels) || !(4..=32).contains(&bits) {
        return None;
    }
    let mut c = b"fLaC\x80\x00\x00\x22".to_vec();
    c.extend(16u16.to_be_bytes()); // (min block)
    c.extend(u16::MAX.to_be_bytes()); // (max block)
    c.extend([0; 6]); // (min and max frame: unknown)
    let packed = (rate as u64) << 44 | ((channels as u64 - 1) << 41) | ((bits as u64 - 1) << 36);
    c.extend(packed.to_be_bytes());
    c.extend([0; 16]); // (MD5: not computed)
    Some(c)
}

/// (stage 18) A FLAC stream read from its bytes as a platform hands them over without framing them (Windows' FLAC
/// source gives the file's bytes in pieces of its own size, its metadata blocks first): the bytes kept until a whole
/// frame is there, each frame then decoded. The stream's own STREAMINFO is read where its `fLaC` comes; the one the
/// decoder was made with (of the type's rate, channels and bits) serves until then.
#[cfg(feature = "flac")]
struct FlacStream {
    decoder: kompoz_flac::FlacDecoder,
    /// The bytes not decoded yet.
    held: Vec<u8>,
    /// Past the metadata blocks (or none were there).
    framed: bool,
    /// The bytes taken in since a frame was last decoded (those passed over looking for one, and those held).
    since_frame: usize,
}

#[cfg(feature = "flac")]
impl FlacStream {
    /// How many bytes may come without a frame in them before the stream is taken as no FLAC (a damaged one): RFC
    /// 9639's largest frame and some.
    const MAX_WITHOUT_FRAME: usize = 4 << 20;

    /// `bytes` taken in; every whole frame decoded into `out`; the sample frames decoded.
    fn decode(&mut self, bytes: &[u8], out: &mut Vec<f32>) -> Result<usize, String> {
        self.held.extend_from_slice(bytes);
        self.since_frame += bytes.len();
        if !self.framed {
            if self.held.len() >= 4 && self.held[..4] != *b"fLaC" {
                self.framed = true;
            } else {
                match kompoz_flac::Metadata::parse_native(&self.held) {
                    Ok((meta, used)) => {
                        self.decoder = kompoz_flac::FlacDecoder::new(&meta.stream_info);
                        self.held.drain(..used);
                        self.framed = true;
                    }
                    Err(kompoz_flac::Error::Truncated) => return Ok(0),
                    Err(e) => return Err(format!("FLAC metadata: {e}")),
                }
            }
        }
        let mut frames = 0;
        let mut at = 0;
        loop {
            // (a frame starts with its sync code: what comes before one isn't a frame's)
            let Some(start) = (at..self.held.len().saturating_sub(1))
                .find(|&i| self.held[i] == 0xFF && self.held[i + 1] & 0xFE == 0xF8)
            else {
                at = self.held.len().saturating_sub(1);
                break;
            };
            at = start;
            match self.decoder.frame_len(&self.held[at..]) {
                Ok(Some(len)) => {
                    frames += self.decoder.decode(&self.held[at..at + len], out).map_err(|e| e.to_string())?;
                    at += len;
                    self.since_frame = self.held.len() - at;
                }
                Ok(None) => break,
                // (a sync code that isn't a frame's: looked for again past it)
                Err(_) => at += 1,
            }
        }
        self.held.drain(..at);
        if self.since_frame > Self::MAX_WITHOUT_FRAME {
            // (what is held goes too: the next bytes start afresh, and the error is said once per 4 MB)
            self.held.clear();
            self.since_frame = 0;
            return Err("no FLAC frame in 4 MB".into());
        }
        Ok(frames)
    }

    /// After a seek: the bytes held belong to where the stream was.
    fn reset(&mut self) {
        self.held.clear();
        self.since_frame = 0;
        self.decoder.reset();
    }
}

/// (stage 18) MPEG audio read from its bytes as a platform hands them over, many frames a piece (Windows' MP3
/// source gives about a second of frames each sample): the bytes kept until a whole frame is there, each frame then
/// decoded in turn — Layer III's bit reservoir reaches into the frames before, so none may be passed over. A
/// Xing/Info or VBRI frame (the encoder's, at the stream's start) decodes to nothing.
#[cfg(feature = "mp3")]
struct MpegStream {
    decoder: kompoz_mp3::Mp3Decoder,
    /// The bytes not decoded yet.
    held: Vec<u8>,
    /// The bytes taken in since a frame was last decoded.
    since_frame: usize,
}

#[cfg(feature = "mp3")]
impl MpegStream {
    /// How many bytes may come without a frame in them before the stream is taken as no MPEG audio.
    const MAX_WITHOUT_FRAME: usize = 1 << 20;

    fn decode(&mut self, bytes: &[u8], out: &mut Vec<f32>) -> Result<usize, String> {
        self.held.extend_from_slice(bytes);
        self.since_frame += bytes.len();
        let mut frames = 0;
        let mut at = 0;
        while at + 4 <= self.held.len() {
            let Some(h) = kompoz_mp3::FrameHeader::parse(&self.held[at..]) else {
                at += 1;
                continue;
            };
            let len = match h.frame_len {
                0 => match kompoz_mp3::FrameHeader::free_format_len(&self.held[at..]) {
                    Some(len) => len,
                    None => break,
                },
                len => len,
            };
            if at + len > self.held.len() {
                break;
            }
            let frame = &self.held[at..at + len];
            if kompoz_mp3::VbrInfo::parse(frame).is_none() {
                frames += self.decoder.decode(frame, out).map_err(|e| e.to_string())?;
            }
            at += len;
            self.since_frame = self.held.len() - at;
        }
        self.held.drain(..at);
        if self.since_frame > Self::MAX_WITHOUT_FRAME {
            self.held.clear();
            self.since_frame = 0;
            return Err("no MPEG audio frame in 1 MB".into());
        }
        Ok(frames)
    }

    fn reset(&mut self) {
        self.held.clear();
        self.since_frame = 0;
        self.decoder.reset();
    }
}

/// A Vorbis comment header without comments (what a stream's two other headers are completed with).
const EMPTY_VORBIS_COMMENT: &[u8] = b"\x03vorbis\0\0\0\0\0\0\0\0\x01";

/// [`SoundDecoder::new`]'s configuration of `codec` from what a platform's description of a stream keeps of it —
/// `blobs`: Media Foundation's `MF_MT_USER_DATA` alone, Media3's `Format.initializationData` (Vorbis's
/// identification and setup headers apart, its comment header left out), a container's codec private data — and its
/// rate and channels; none: it can't be made. Opus: its `OpusHead` (else one made of the rate and channels, one or two
/// of them); Vorbis: its headers Xiph-laced, one after another or two of three; FLAC: `fLaC` and its metadata blocks,
/// or STREAMINFO alone (its block header added); MPEG audio and PCM: nothing.
pub fn decoder_config(codec: SoundCodec, blobs: &[&[u8]], rate: u32, channels: usize) -> Option<Vec<u8>> {
    let first = blobs.first().copied().unwrap_or(&[]);
    let find = |data: &[u8], needle: &[u8]| data.windows(needle.len()).position(|w| w == needle);
    match codec {
        SoundCodec::Opus => match find(first, b"OpusHead") {
            Some(at) => Some(first[at..].to_vec()),
            None => (1..=2).contains(&channels).then(|| opus_head(rate, channels)),
        },
        SoundCodec::Vorbis => {
            if let [id, setup] = blobs
                && id.starts_with(b"\x01vorbis")
                && setup.starts_with(b"\x05vorbis")
            {
                return Some(crate::software_video::xiph_lace(&[id, EMPTY_VORBIS_COMMENT, setup]));
            }
            if first.first() == Some(&2) && crate::software_video::xiph_unlace(first).is_some_and(|p| p.len() == 3) {
                return Some(first.to_vec());
            }
            let (a, b, c) = (find(first, b"\x01vorbis")?, find(first, b"\x03vorbis")?, find(first, b"\x05vorbis")?);
            (a < b && b < c).then(|| crate::software_video::xiph_lace(&[&first[a..b], &first[b..c], &first[c..]]))
        }
        SoundCodec::Flac => {
            if let Some(at) = find(first, b"fLaC") {
                return Some(first[at..].to_vec());
            }
            let mut config = b"fLaC".to_vec();
            match first.len() {
                // (STREAMINFO's 34 bytes alone: its block header added, the last block)
                34 => config.extend([0x80, 0, 0, 34]),
                n if n >= 38 && first[0] & 0x7F == 0 => {}
                _ => return None,
            }
            config.extend_from_slice(first);
            Some(config)
        }
        SoundCodec::Mpeg { .. } | SoundCodec::Pcm(_) => Some(Vec::new()),
    }
}

/// One decoder over KompozR's sound decoders: packets in, interleaved `f32` samples out (WAVE channel order).
pub struct SoundDecoder {
    inner: Inner,
    codec: SoundCodec,
    rate: u32,
    channels: usize,
}

impl std::fmt::Debug for SoundDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SoundDecoder({:?}, {} Hz, {} channels)", self.codec, self.rate, self.channels)
    }
}

impl SoundDecoder {
    /// A decoder of `codec` made with `config` (Opus: the `OpusHead` packet; Vorbis: its three headers Xiph-laced;
    /// FLAC: `fLaC` and its metadata blocks; MPEG audio and PCM: nothing), for a stream of `rate` and `channels` as
    /// the container says (what PCM and MPEG audio start from).
    #[cfg_attr(not(any(feature = "opus", feature = "vorbis", feature = "flac")), allow(unused_variables))]
    pub fn new(codec: SoundCodec, config: &[u8], rate: u32, channels: usize) -> Result<SoundDecoder, SoundError> {
        if !codec.decodes() {
            return Err(format!("{} isn't decoded by this build", codec.mime()));
        }
        let inner = match codec {
            #[cfg(feature = "opus")]
            SoundCodec::Opus => {
                let head = kompoz_opus::OpusHead::parse(config).map_err(|e| format!("Opus header: {e}"))?;
                Inner::Opus(Box::new(kompoz_opus::OpusDecoder::new(&head).map_err(|e| format!("Opus: {e}"))?))
            }
            #[cfg(feature = "vorbis")]
            SoundCodec::Vorbis => Inner::Vorbis(Box::new(
                kompoz_vorbis::VorbisDecoder::from_xiph_laced(config).map_err(|e| format!("Vorbis headers: {e}"))?,
            )),
            #[cfg(feature = "flac")]
            SoundCodec::Flac => {
                let (meta, _) =
                    kompoz_flac::Metadata::parse_native(config).map_err(|e| format!("FLAC metadata: {e}"))?;
                Inner::Flac(Box::new(kompoz_flac::FlacDecoder::new(&meta.stream_info)))
            }
            #[cfg(feature = "mp3")]
            SoundCodec::Mpeg { .. } => Inner::Mpeg(Box::new(kompoz_mp3::Mp3Decoder::new())),
            SoundCodec::Pcm(f) => Inner::Pcm(f),
            #[allow(unreachable_patterns)]
            _ => return Err(format!("{} isn't decoded by this build", codec.mime())),
        };
        let mut decoder = SoundDecoder { inner, codec, rate, channels: channels.max(1) };
        decoder.refresh();
        if decoder.rate == 0 && !matches!(codec, SoundCodec::Mpeg { .. }) {
            return Err("the stream's sample rate is unknown".into());
        }
        Ok(decoder)
    }

    /// (stage 18) A decoder of a stream's bytes as a platform hands them over, not one frame a packet (Windows'
    /// sources: FLAC's the file's bytes in pieces of its own size, its metadata first; MPEG audio's about a second of
    /// frames a piece), `config` [`SoundDecoder::new`]'s: each [`decode`](Self::decode) takes a piece and decodes
    /// the frames it completes. FLAC and MPEG audio; the others as [`new`](Self::new) makes them (their packets are
    /// framed).
    #[cfg_attr(not(any(feature = "flac", feature = "mp3")), allow(unreachable_code))]
    pub fn stream(codec: SoundCodec, config: &[u8], rate: u32, channels: usize) -> Result<SoundDecoder, SoundError> {
        let inner = match codec {
            #[cfg(feature = "flac")]
            SoundCodec::Flac => {
                let (meta, _) =
                    kompoz_flac::Metadata::parse_native(config).map_err(|e| format!("FLAC metadata: {e}"))?;
                let decoder = kompoz_flac::FlacDecoder::new(&meta.stream_info);
                Inner::FlacStream(Box::new(FlacStream { decoder, held: Vec::new(), framed: false, since_frame: 0 }))
            }
            #[cfg(feature = "mp3")]
            SoundCodec::Mpeg { .. } => Inner::MpegStream(Box::new(MpegStream {
                decoder: kompoz_mp3::Mp3Decoder::new(),
                held: Vec::new(),
                since_frame: 0,
            })),
            _ => return SoundDecoder::new(codec, config, rate, channels),
        };
        let mut decoder = SoundDecoder { inner, codec, rate, channels: channels.max(1) };
        decoder.refresh();
        Ok(decoder)
    }

    /// Whether its packets are a stream's bytes, not one frame each ([`flac_stream`](Self::flac_stream)'s).
    pub fn takes_bytes(&self) -> bool {
        #[cfg(feature = "flac")]
        if let Inner::FlacStream(_) = self.inner {
            return true;
        }
        #[cfg(feature = "mp3")]
        if let Inner::MpegStream(_) = self.inner {
            return true;
        }
        false
    }

    /// (stage 18) A decoder of `codec`'s sound decoded elsewhere (the web's decoding worker decodes it off the page's
    /// thread): each packet is [`decoded_packet`]'s — the rate and channels of its samples, then the samples —, its
    /// samples given as they are, the rate and channels following them.
    pub fn decoded(codec: SoundCodec, rate: u32, channels: usize) -> SoundDecoder {
        SoundDecoder { inner: Inner::Decoded, codec, rate, channels: channels.max(1) }
    }

    /// The rate and channels as the decoder knows them now (MPEG audio: its last frame's).
    fn refresh(&mut self) {
        let (rate, channels) = match &self.inner {
            #[cfg(feature = "opus")]
            Inner::Opus(d) => (48_000, d.channels()),
            #[cfg(feature = "vorbis")]
            Inner::Vorbis(d) => (d.sample_rate(), d.channels()),
            #[cfg(feature = "flac")]
            Inner::Flac(d) => (d.sample_rate(), d.channels()),
            #[cfg(feature = "flac")]
            Inner::FlacStream(d) => (d.decoder.sample_rate(), d.decoder.channels()),
            #[cfg(feature = "mp3")]
            Inner::Mpeg(d) => (d.sample_rate(), d.channels()),
            #[cfg(feature = "mp3")]
            Inner::MpegStream(d) => (d.decoder.sample_rate(), d.decoder.channels()),
            Inner::Pcm(_) | Inner::Decoded => (self.rate, self.channels),
        };
        if rate > 0 {
            self.rate = rate;
        }
        if channels > 0 {
            self.channels = channels;
        }
    }

    pub fn codec(&self) -> SoundCodec {
        self.codec
    }

    /// Samples a second (MPEG audio's may change from frame to frame; 0 before its first).
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// One packet: its samples appended to `out`, interleaved; the number of sample frames.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, SoundError> {
        let n = match &mut self.inner {
            #[cfg(feature = "opus")]
            Inner::Opus(d) => d.decode(packet, out).map_err(|e| e.to_string())?,
            #[cfg(feature = "vorbis")]
            Inner::Vorbis(d) => d.decode(packet, out).map_err(|e| e.to_string())?,
            #[cfg(feature = "flac")]
            Inner::Flac(d) => d.decode(packet, out).map_err(|e| e.to_string())?,
            #[cfg(feature = "flac")]
            Inner::FlacStream(d) => d.decode(packet, out)?,
            #[cfg(feature = "mp3")]
            Inner::Mpeg(d) => d.decode(packet, out).map_err(|e| e.to_string())?,
            #[cfg(feature = "mp3")]
            Inner::MpegStream(d) => d.decode(packet, out)?,
            Inner::Pcm(f) => pcm(*f, self.channels, packet, out),
            Inner::Decoded => {
                let Some((rate, channels, samples)) = of_decoded_packet(packet) else {
                    return Err("a decoded packet without its format".into());
                };
                self.rate = rate;
                self.channels = channels;
                out.reserve(samples.len() / 4);
                out.extend(samples.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
                samples.len() / 4 / channels
            }
        };
        self.refresh();
        Ok(n)
    }

    /// A lost packet of `frames` sample frames (Opus conceals it; the others give silence).
    pub fn conceal(&mut self, frames: usize, out: &mut Vec<f32>) -> usize {
        #[cfg(feature = "opus")]
        if let Inner::Opus(d) = &mut self.inner
            && let Ok(n) = d.conceal(frames, out)
        {
            return n;
        }
        out.extend(std::iter::repeat_n(0.0, frames * self.channels));
        frames
    }

    /// Everything between packets forgotten (after a seek).
    pub fn reset(&mut self) {
        match &mut self.inner {
            #[cfg(feature = "opus")]
            Inner::Opus(d) => d.reset(),
            #[cfg(feature = "vorbis")]
            Inner::Vorbis(d) => d.reset(),
            #[cfg(feature = "flac")]
            Inner::Flac(d) => d.reset(),
            #[cfg(feature = "flac")]
            Inner::FlacStream(d) => d.reset(),
            #[cfg(feature = "mp3")]
            Inner::Mpeg(d) => d.reset(),
            #[cfg(feature = "mp3")]
            Inner::MpegStream(d) => d.reset(),
            Inner::Pcm(_) | Inner::Decoded => {}
        }
    }
}

/// (stage 18) A packet of samples decoded elsewhere, as [`SoundDecoder::decoded`] takes it: the rate and the channels
/// (u32 each, little-endian), then the interleaved samples (f32, little-endian).
pub fn decoded_packet(rate: u32, channels: usize, samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + 4 * samples.len());
    out.extend(rate.to_le_bytes());
    out.extend((channels as u32).to_le_bytes());
    for s in samples {
        out.extend(s.to_le_bytes());
    }
    out
}

/// A decoded packet's rate, channels (at least one) and samples' bytes (whole frames).
fn of_decoded_packet(packet: &[u8]) -> Option<(u32, usize, &[u8])> {
    let rate = u32::from_le_bytes(packet.get(..4)?.try_into().ok()?);
    let channels = u32::from_le_bytes(packet.get(4..8)?.try_into().ok()?) as usize;
    if rate == 0 || channels == 0 {
        return None;
    }
    let samples = &packet[8..];
    Some((rate, channels, &samples[..samples.len() / (4 * channels) * 4 * channels]))
}

/// PCM samples to floats.
fn pcm(format: PcmFormat, channels: usize, data: &[u8], out: &mut Vec<f32>) -> usize {
    let size = format.bytes();
    let frame = size * channels.max(1);
    let frames = data.len() / frame;
    out.reserve(frames * channels);
    for s in data[..frames * frame].chunks_exact(size) {
        out.push(match format {
            PcmFormat::Int { bits, bytes, big_endian, signed } => {
                let mut v: u32 = 0;
                for i in 0..usize::from(bytes) {
                    let b = if big_endian { s[i] } else { s[usize::from(bytes) - 1 - i] };
                    v = (v << 8) | u32::from(b);
                }
                let total = u32::from(bytes) * 8;
                // (the sample in the top bits of an i32)
                let mut x = (v << (32 - total)) as i32;
                if !signed {
                    x = (x as u32 ^ 0x8000_0000) as i32;
                }
                let _ = bits;
                x as f32 / 2_147_483_648.0
            }
            PcmFormat::Float { bits: 32, big_endian } => {
                let b = [s[0], s[1], s[2], s[3]];
                if big_endian { f32::from_be_bytes(b) } else { f32::from_le_bytes(b) }
            }
            PcmFormat::Float { big_endian, .. } => {
                let b: [u8; 8] = s.try_into().unwrap_or([0; 8]);
                (if big_endian { f64::from_be_bytes(b) } else { f64::from_le_bytes(b) }) as f32
            }
            PcmFormat::ALaw => alaw(s[0]),
            PcmFormat::MuLaw => mulaw(s[0]),
        });
    }
    frames
}

/// G.711 A-law (ITU-T G.711 table 1a) to a float.
fn alaw(b: u8) -> f32 {
    let a = b ^ 0x55;
    let exponent = (a >> 4) & 7;
    let mantissa = i32::from(a & 15);
    let mut v = if exponent == 0 { (mantissa << 4) + 8 } else { ((mantissa << 4) + 0x108) << (exponent - 1) };
    if a & 0x80 == 0 {
        v = -v;
    }
    v as f32 / 32768.0
}

/// G.711 µ-law (ITU-T G.711 table 2a) to a float.
fn mulaw(b: u8) -> f32 {
    let u = !b;
    let exponent = (u >> 4) & 7;
    let mantissa = i32::from(u & 15);
    let v = (((mantissa << 3) + 0x84) << exponent) - 0x84;
    (if u & 0x80 != 0 { -v } else { v }) as f32 / 32768.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_formats_come_out_as_floats() {
        let mut out = Vec::new();
        let s16 = PcmFormat::Int { bits: 16, bytes: 2, big_endian: false, signed: true };
        assert_eq!(pcm(s16, 2, &[0x00, 0x40, 0x00, 0xC0, 0xFF], &mut out), 1);
        assert_eq!(out, [0.5, -0.5]);
        out.clear();
        let u8f = PcmFormat::Int { bits: 8, bytes: 1, big_endian: false, signed: false };
        pcm(u8f, 1, &[0x80, 0xFF, 0x00], &mut out);
        assert_eq!(out, [0.0, 127.0 / 128.0, -1.0]);
        out.clear();
        let s24be = PcmFormat::Int { bits: 24, bytes: 3, big_endian: true, signed: true };
        pcm(s24be, 1, &[0x80, 0, 0, 0x40, 0, 0], &mut out);
        assert_eq!(out, [-1.0, 0.5]);
        out.clear();
        pcm(PcmFormat::Float { bits: 64, big_endian: true }, 1, &0.25f64.to_be_bytes(), &mut out);
        assert_eq!(out, [0.25]);
        // (G.711: the largest codes, and the smallest step about zero)
        assert_eq!(alaw(0xAA), 32256.0 / 32768.0);
        assert_eq!(alaw(0x2A), -32256.0 / 32768.0);
        assert_eq!(mulaw(0x80), 32124.0 / 32768.0);
        assert_eq!(mulaw(0xFF), 0.0);
    }

    #[test]
    fn codecs_are_named_as_android_names_them() {
        for c in [SoundCodec::Opus, SoundCodec::Vorbis, SoundCodec::Flac, SoundCodec::Mpeg { layer: 2 }] {
            assert_eq!(SoundCodec::of_mime(c.mime()), Some(c));
        }
        assert_eq!(SoundCodec::of_matroska("A_MPEG/L3", 0), Some(SoundCodec::Mpeg { layer: 3 }));
        assert!(!decodes_sound_mime("audio/mp4a-latm"));
        assert!(!decodes_sound_mime("audio/ac3"));
        assert!(decodes_sound_mime("audio/raw"));
    }
}
