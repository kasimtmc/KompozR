//! kompoz-audio-tags' tests: every format's sample (tests/data, made by make-samples.sh) read; its tags changed and
//! written over a path, an open file and memory, read back; the audio and every tag not changed kept byte for
//! byte; padding used in place, growth moving the audio or appending; an interrupted write's file checked against
//! what `save_to` guarantees.

use kompoz_audio_tags::{
    AudioFormat, AudioTags, Picture, PictureType, RawTag, ReplayGain, SaveOutcome, TagError, TagFile, TagFormat, TagKey,
};
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

const SAMPLES: &[(&str, AudioFormat)] = &[
    ("tone.flac", AudioFormat::Flac),
    ("tone-v23.mp3", AudioFormat::Mp3),
    ("tone-v24.mp3", AudioFormat::Mp3),
    ("tone.m4a", AudioFormat::Mp4),
    ("tone-fast.m4a", AudioFormat::Mp4),
    ("tone.ogg", AudioFormat::OggVorbis),
    ("tone.opus", AudioFormat::OggOpus),
    ("tone.wav", AudioFormat::Wav),
    ("tone.aiff", AudioFormat::Aiff),
    // (stage 21)
    ("tone.wv", AudioFormat::WavPack),
];

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)).unwrap()
}

/// A folder of the test's own under the target folder (not /tmp: it is memory on some machines).
fn scratch(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("audio-tags").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---- what the audio is, by format (read here independently of the library) ----------------------------------------

fn u32be(b: &[u8], at: usize) -> usize {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

fn u32le(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

fn skip_id3(b: &[u8]) -> usize {
    let mut at = 0;
    while b.len() >= at + 10 && &b[at..at + 3] == b"ID3" {
        let size = b[at + 6..at + 10].iter().fold(0usize, |a, &x| (a << 7) | usize::from(x));
        at += 10 + size + if b[at + 5] & 0x10 != 0 { 10 } else { 0 };
    }
    at
}

/// The audio's bytes: FLAC's frames, MP3's frames, MP4's mdat payloads, Ogg's audio packets, WAV's data, AIFF's
/// SSND.
fn audio(b: &[u8]) -> Vec<u8> {
    if b.starts_with(b"OggS") {
        let mut packets: Vec<Vec<u8>> = Vec::new();
        let mut cur = Vec::new();
        let mut at = 0;
        let mut vorbis = false;
        while at + 27 <= b.len() {
            let n = usize::from(b[at + 26]);
            let lacing = &b[at + 27..at + 27 + n];
            let mut body = at + 27 + n;
            for &l in lacing {
                cur.extend_from_slice(&b[body..body + usize::from(l)]);
                body += usize::from(l);
                if l < 255 {
                    if packets.is_empty() {
                        vorbis = cur.starts_with(b"\x01vorbis");
                    }
                    packets.push(std::mem::take(&mut cur));
                }
            }
            at = body;
        }
        return packets.into_iter().skip(if vorbis { 3 } else { 2 }).flatten().collect();
    }
    if b.starts_with(b"RIFF") || b.starts_with(b"FORM") {
        let be = b.starts_with(b"FORM");
        let mut at = 12;
        while at + 8 <= b.len() {
            let size = if be { u32be(b, at + 4) } else { u32le(b, at + 4) };
            if &b[at..at + 4] == b"data" || &b[at..at + 4] == b"SSND" {
                return b[at + 8..at + 8 + size].to_vec();
            }
            at += 8 + size + (size & 1);
        }
        panic!("no audio chunk");
    }
    if &b[4..8] == b"ftyp" {
        let mut out = Vec::new();
        let mut at = 0;
        while at + 8 <= b.len() {
            let size = u32be(b, at);
            if &b[at + 4..at + 8] == b"mdat" {
                out.extend_from_slice(&b[at + 8..at + size]);
            }
            at += size;
        }
        return out;
    }
    let start = skip_id3(b);
    if b[start..].starts_with(b"fLaC") {
        let mut at = start + 4;
        loop {
            let last = b[at] & 0x80 != 0;
            let len = (usize::from(b[at + 1]) << 16) | (usize::from(b[at + 2]) << 8) | usize::from(b[at + 3]);
            at += 4 + len;
            if last {
                return b[at..].to_vec();
            }
        }
    }
    let mut end = b.len();
    if end >= 128 && &b[end - 128..end - 125] == b"TAG" {
        end -= 128;
    }
    if end >= 32 && &b[end - 32..end - 24] == b"APETAGEX" {
        end -= u32le(b, end - 20) + 32;
    }
    b[start..end].to_vec()
}

/// An Ogg file's pages checked: each page's checksum right, its stream's pages numbered one after another.
fn check_ogg_pages(b: &[u8]) {
    let mut at = 0;
    let mut seq = None;
    while at + 27 <= b.len() {
        assert_eq!(&b[at..at + 4], b"OggS", "a page at {at}");
        let n = usize::from(b[at + 26]);
        let body: usize = b[at + 27..at + 27 + n].iter().map(|&l| usize::from(l)).sum();
        let len = 27 + n + body;
        let mut page = b[at..at + len].to_vec();
        let stored = u32le(&page, 22) as u32;
        page[22..26].fill(0);
        assert_eq!(ogg_crc(&page), stored, "the checksum of the page at {at}");
        let s = u32le(b, at + 18);
        if let Some(prev) = seq {
            assert_eq!(s, prev + 1, "the page at {at} numbered after the one before");
        }
        seq = Some(s);
        at += len;
    }
    assert_eq!(at, b.len());
}

fn ogg_crc(b: &[u8]) -> u32 {
    let mut c = 0u32;
    for &x in b {
        c ^= u32::from(x) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 };
        }
    }
    c
}

/// An MP4's sample table checked: every chunk offset points into an mdat atom's payload.
fn check_mp4_offsets(b: &[u8]) {
    let mut mdats = Vec::new();
    let mut moov = None;
    let mut at = 0;
    while at + 8 <= b.len() {
        let size = u32be(b, at);
        match &b[at + 4..at + 8] {
            b"mdat" => mdats.push((at + 8, at + size)),
            b"moov" => moov = Some((at, at + size)),
            _ => {}
        }
        at += size;
    }
    let (ms, me) = moov.expect("a moov");
    let m = &b[ms..me];
    let mut found = 0;
    for i in 0..m.len().saturating_sub(16) {
        let wide = &m[i + 4..i + 8] == b"co64";
        if &m[i + 4..i + 8] == b"stco" || wide {
            let n = u32be(m, i + 12);
            for k in 0..n {
                let o = if wide {
                    u64::from_be_bytes(m[i + 16 + k * 8..i + 24 + k * 8].try_into().unwrap()) as usize
                } else {
                    u32be(m, i + 16 + k * 4)
                };
                assert!(mdats.iter().any(|&(s, e)| (s..e).contains(&o)), "chunk offset {o} in an mdat");
                found += 1;
            }
        }
    }
    assert!(found > 0, "the sample table's offsets");
}

/// The structure checks a format has beyond its audio: Ogg's pages, MP4's offsets.
fn check_structure(b: &[u8]) {
    if b.starts_with(b"OggS") {
        check_ogg_pages(b);
    }
    if b.len() > 8 && &b[4..8] == b"ftyp" {
        check_mp4_offsets(b);
    }
}

// ---- a file that fails after so many bytes written --------------------------------------------------------------

/// A file in memory whose writes fail once `budget` bytes have been written (a crash, a full disk), the bytes of
/// the failing write before the budget written.
struct Failing {
    data: Cursor<Vec<u8>>,
    budget: usize,
}

impl Read for Failing {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.data.read(buf)
    }
}

impl Seek for Failing {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.data.seek(pos)
    }
}

impl Write for Failing {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.budget == 0 {
            return Err(io::Error::other("injected failure"));
        }
        let n = buf.len().min(self.budget);
        self.budget -= n;
        self.data.write(&buf[..n])
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl TagFile for Failing {
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        if self.budget == 0 {
            return Err(io::Error::other("injected failure"));
        }
        self.data.get_mut().resize(len as usize, 0);
        Ok(())
    }
}

// ---- the tests -----------------------------------------------------------------------------------------------------

#[test]
fn every_sample_is_read() {
    for (name, format) in SAMPLES {
        let t = AudioTags::read_bytes(&sample(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(t.format(), *format, "{name}");
        assert_eq!(t.title().as_deref(), Some("Şarkı Türkçe"), "{name}");
        assert_eq!(t.artist().as_deref(), Some("Işıl Ğüneş"), "{name}");
        let d = t.duration_ms().unwrap_or_else(|| panic!("{name}: its length"));
        assert!((250..=400).contains(&d), "{name}: {d} ms");
        // (the WAV sample's tags are a LIST INFO chunk's, which has no album artist, composer or disc)
        assert_eq!(t.album().as_deref(), Some("Çağ"), "{name}");
        assert_eq!(t.track_number(), Some(3), "{name}");
        assert_eq!(t.year(), Some(1987), "{name}");
        assert_eq!(t.genre().as_deref(), Some("Türk Sanat Müziği"), "{name}");
        if *format != AudioFormat::Wav {
            assert_eq!(t.track_total(), Some(12), "{name}");
            assert_eq!(t.album_artist().as_deref(), Some("Öykü"), "{name}");
            assert_eq!(t.composer().as_deref(), Some("Ümit"), "{name}");
            assert_eq!(t.disc_number(), Some(1), "{name}");
            assert_eq!(t.disc_total(), Some(2), "{name}");
        }
        assert!(!t.raw_tags().is_empty(), "{name}");
    }
}

/// The audio's properties: its length, sample rate, bits per sample, bitrate and channels.
fn properties(t: &AudioTags) -> (Option<i64>, Option<u32>, Option<u32>, Option<u32>, Option<u32>) {
    (t.duration_ms(), t.sample_rate(), t.bits_per_sample(), t.bitrate(), t.channels())
}

/// Each sample's sample rate, bits per sample, bitrate and channels (what ffprobe says of them: the WAV's and
/// AIFF's 128 kbps of 8 kHz 16-bit mono, the MP3s' 8 kbps, the MP4s' samples' bytes over their length; FLAC's and
/// Ogg's audio's bytes over its length, its metadata, pictures and header pages left out).
#[test]
fn every_sample_s_audio_properties_are_read() {
    let expected: &[(&str, u32, Option<u32>, u32, u32)] = &[
        ("tone.flac", 8000, Some(16), 26800, 1),
        ("tone-v23.mp3", 8000, None, 8000, 1),
        ("tone-v24.mp3", 8000, None, 8000, 1),
        ("tone.m4a", 8000, None, 6515, 1),
        ("tone-fast.m4a", 8000, Some(16), 51413, 1),
        ("tone.ogg", 8000, None, 6080, 1),
        ("tone.opus", 48000, None, 9280, 1),
        ("tone.wav", 8000, Some(16), 128000, 1),
        ("tone.aiff", 8000, Some(16), 128000, 1),
        ("tone.wv", 8000, Some(16), WV_BITRATE, 1),
    ];
    assert_eq!(expected.len(), SAMPLES.len());
    for &(name, rate, bits, bitrate, channels) in expected {
        let t = AudioTags::read_bytes(&sample(name)).unwrap();
        assert_eq!(t.sample_rate(), Some(rate), "{name}");
        assert_eq!(t.bits_per_sample(), bits, "{name}");
        assert_eq!(t.bitrate(), Some(bitrate), "{name}");
        assert_eq!(t.channels(), Some(channels), "{name}");
    }
}

/// A WAV of a `fmt ` chunk and `data` bytes of silence.
fn wav(fmt: &[u8], data: usize) -> Vec<u8> {
    let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    b.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
    b.extend_from_slice(fmt);
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data as u32).to_le_bytes());
    b.resize(b.len() + data, 0);
    let n = (b.len() - 8) as u32;
    b[4..8].copy_from_slice(&n.to_le_bytes());
    b
}

/// A WAVEFORMATEX: its format tag, channels, rate, byte rate, block align and bits.
fn wave_format(tag: u16, channels: u16, rate: u32, byte_rate: u32, align: u16, bits: u16) -> Vec<u8> {
    let mut f = tag.to_le_bytes().to_vec();
    f.extend_from_slice(&channels.to_le_bytes());
    f.extend_from_slice(&rate.to_le_bytes());
    f.extend_from_slice(&byte_rate.to_le_bytes());
    f.extend_from_slice(&align.to_le_bytes());
    f.extend_from_slice(&bits.to_le_bytes());
    f
}

#[test]
fn a_wav_s_properties_are_its_fmt_chunk_s() {
    // (CD audio: 44.1 kHz, 16-bit stereo, 1411.2 kbps; one second of it)
    let t = AudioTags::read_bytes(&wav(&wave_format(1, 2, 44100, 176_400, 4, 16), 176_400)).unwrap();
    assert_eq!(properties(&t), (Some(1000), Some(44100), Some(16), Some(1_411_200), Some(2)));
    // (WAVE_FORMAT_EXTENSIBLE: 24 valid bits in 32-bit containers, 5.1 at 96 kHz, PCM's subformat)
    let mut ext = wave_format(0xFFFE, 6, 96000, 96000 * 24, 24, 32);
    ext.extend_from_slice(&22u16.to_le_bytes());
    ext.extend_from_slice(&24u16.to_le_bytes());
    ext.extend_from_slice(&0x3Fu32.to_le_bytes());
    ext.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    let t = AudioTags::read_bytes(&wav(&ext, 96000 * 24 / 10)).unwrap();
    assert_eq!(properties(&t), (Some(100), Some(96000), Some(24), Some(18_432_000), Some(6)));
    // (32-bit float)
    let t = AudioTags::read_bytes(&wav(&wave_format(3, 2, 48000, 384_000, 8, 32), 38_400)).unwrap();
    assert_eq!(t.bits_per_sample(), Some(32));
    // (MP3 in a WAV, lossy: its byte rate's bitrate, no bits per sample)
    let t = AudioTags::read_bytes(&wav(&wave_format(0x55, 2, 44100, 16000, 1, 0), 16000)).unwrap();
    assert_eq!(properties(&t), (Some(1000), Some(44100), None, Some(128_000), Some(2)));
}

/// An 80-bit IEEE extended float of a whole rate (AIFF's `COMM`).
fn extended(rate: u32) -> [u8; 10] {
    let lz = rate.leading_zeros();
    let mut b = [0u8; 10];
    b[..2].copy_from_slice(&((16383 + 31 - lz) as u16).to_be_bytes());
    b[2..].copy_from_slice(&((u64::from(rate) << 32) << lz).to_be_bytes());
    b
}

/// An AIFF (an AIFF-C where `compression` is given) of `frames` frames of silence.
fn aiff(channels: u16, frames: u32, bits: u16, rate: u32, compression: Option<&[u8; 4]>, data: usize) -> Vec<u8> {
    let mut comm = channels.to_be_bytes().to_vec();
    comm.extend_from_slice(&frames.to_be_bytes());
    comm.extend_from_slice(&bits.to_be_bytes());
    comm.extend_from_slice(&extended(rate));
    if let Some(c) = compression {
        comm.extend_from_slice(c);
        comm.extend_from_slice(&[0, 0]);
    }
    let mut b = b"FORM\0\0\0\0".to_vec();
    b.extend_from_slice(if compression.is_some() { b"AIFC" } else { b"AIFF" });
    b.extend_from_slice(b"COMM");
    b.extend_from_slice(&(comm.len() as u32).to_be_bytes());
    b.extend_from_slice(&comm);
    b.extend_from_slice(b"SSND");
    b.extend_from_slice(&(data as u32 + 8).to_be_bytes());
    b.resize(b.len() + 8 + data, 0);
    let n = (b.len() - 8) as u32;
    b[4..8].copy_from_slice(&n.to_be_bytes());
    b
}

#[test]
fn an_aiff_s_properties_are_its_comm_chunk_s() {
    // (24-bit stereo at 44.1 kHz, a tenth of a second: 2116.8 kbps)
    let t = AudioTags::read_bytes(&aiff(2, 4410, 24, 44100, None, 4410 * 6)).unwrap();
    assert_eq!(properties(&t), (Some(100), Some(44100), Some(24), Some(2_116_800), Some(2)));
    // (AIFF-C, little-endian 16-bit: uncompressed)
    let t = AudioTags::read_bytes(&aiff(2, 44100, 16, 44100, Some(b"sowt"), 44100 * 4)).unwrap();
    assert_eq!(properties(&t), (Some(1000), Some(44100), Some(16), Some(1_411_200), Some(2)));
    // (AIFF-C, IMA ADPCM: compressed, no bits per sample; its data's average)
    let t = AudioTags::read_bytes(&aiff(1, 22050, 16, 22050, Some(b"ima4"), 11_025)).unwrap();
    assert_eq!(properties(&t), (Some(1000), Some(22050), None, Some(88_200), Some(1)));
}

#[test]
fn a_flac_s_properties_are_its_streaminfo_s() {
    // (96 kHz, 24-bit stereo, one second; its frames' 100000 bytes: 800 kbps)
    let mut b = b"fLaC".to_vec();
    b.extend_from_slice(&[0x80, 0, 0, 34]);
    let mut si = vec![0x10, 0, 0x10, 0, 0, 0, 0, 0, 0, 0];
    let packed: u64 = (96000 << 44) | (1 << 41) | (23 << 36) | 96000;
    si.extend_from_slice(&packed.to_be_bytes());
    si.extend_from_slice(&[0; 16]);
    b.extend_from_slice(&si);
    b.resize(b.len() + 100_000, 0xAB);
    let t = AudioTags::read_bytes(&b).unwrap();
    assert_eq!(properties(&t), (Some(1000), Some(96000), Some(24), Some(800_000), Some(2)));
}

const NONE: &[u8] = &[];

/// An MP3 of `frames`: each a frame header and its bytes (a Xing, Info or VBRI header in the first where given).
fn mp3(frames: &[([u8; 4], usize, &[u8])]) -> Vec<u8> {
    let mut b = Vec::new();
    for (header, len, body) in frames {
        let at = b.len();
        b.extend_from_slice(header);
        b.extend_from_slice(body);
        b.resize(at + len, 0);
    }
    b
}

/// A Xing or Info header after an MPEG-1 stereo frame's side information: its frame and byte counts.
fn xing(tag: &[u8; 4], frames: u32, bytes: u32) -> Vec<u8> {
    let mut x = vec![0u8; 32];
    x.extend_from_slice(tag);
    x.extend_from_slice(&3u32.to_be_bytes());
    x.extend_from_slice(&frames.to_be_bytes());
    x.extend_from_slice(&bytes.to_be_bytes());
    x
}

#[test]
fn an_mp3_s_properties_are_its_frame_header_s_and_its_xing_or_vbri_header_s() {
    // (MPEG-1 layer III, 44.1 kHz stereo; 128 kbps frames are 417 bytes, 320 kbps ones 1044)
    let h128 = [0xFF, 0xFB, 0x90, 0x00];
    let h320 = [0xFF, 0xFB, 0xE0, 0x00];
    // (a Xing header: 1000 frames of 1152 samples, 200000 bytes, their average 61.25 kbps)
    let t = AudioTags::read_bytes(&mp3(&[(h128, 417, &xing(b"Xing", 1000, 200_000)[..]), (h128, 417, NONE)])).unwrap();
    assert_eq!(properties(&t), (Some(26122), Some(44100), None, Some(61_250), Some(2)));
    // (VBRI, 32 bytes after the header: the same counts)
    let mut vbri = vec![0u8; 32];
    vbri.extend_from_slice(b"VBRI\0\x01\0\0\0\x4B");
    vbri.extend_from_slice(&200_000u32.to_be_bytes());
    vbri.extend_from_slice(&1000u32.to_be_bytes());
    vbri.extend_from_slice(&[0; 8]);
    let t = AudioTags::read_bytes(&mp3(&[(h128, 417, &vbri[..]), (h128, 417, NONE)])).unwrap();
    assert_eq!(properties(&t), (Some(26122), Some(44100), None, Some(61_250), Some(2)));
    // (an Info header in a 320 kbps frame, as an encoder makes room for it: the 128 kbps frames after it say the
    // constant bitrate)
    let t = AudioTags::read_bytes(&mp3(&[
        (h320, 1044, &xing(b"Info", 10, 4170)[..]),
        (h128, 417, NONE),
        (h128, 417, NONE),
    ]))
    .unwrap();
    assert_eq!(t.bitrate(), Some(128_000));
    // (no header: the first frame's bitrate; MPEG-2 at 22.05 kHz, 64 kbps, mono)
    let t = AudioTags::read_bytes(&mp3(&[([0xFF, 0xF3, 0x80, 0xC0], 209, NONE); 4])).unwrap();
    assert_eq!(properties(&t), (Some(104), Some(22050), None, Some(64_000), Some(1)));
    // (AAC in ADTS: its rate and channels from its header; LC, 44.1 kHz, stereo)
    let t = AudioTags::read_bytes(&mp3(&[([0xFF, 0xF1, 0x50, 0x80], 64, NONE); 2])).unwrap();
    assert_eq!((t.sample_rate(), t.channels(), t.bits_per_sample()), (Some(44100), Some(2), None));
}

#[test]
fn pictures_and_replay_gain_are_read() {
    let flac = AudioTags::read_bytes(&sample("tone.flac")).unwrap();
    let cover = flac.front_cover().unwrap();
    assert_eq!(cover.mime_type, "image/png");
    assert!(cover.data.starts_with(&[0x89, b'P', b'N', b'G']));
    assert_eq!(flac.replay_gain().track_gain, Some(-6.48));
    assert_eq!(flac.replay_gain().track_peak, Some(0.988547));
    let mp3 = AudioTags::read_bytes(&sample("tone-v23.mp3")).unwrap();
    let cover = mp3.front_cover().unwrap();
    assert_eq!(cover.mime_type, "image/jpeg");
    assert!(cover.data.starts_with(&[0xFF, 0xD8]));
    let m4a = AudioTags::read_bytes(&sample("tone.m4a")).unwrap();
    assert_eq!(m4a.pictures().len(), 1);
    // (ID3v2.3's text in UTF-16, 2.4's in UTF-8; and ID3v1's fields beside the first)
    assert!(mp3.raw_tags().iter().any(|r| r.format == TagFormat::Id3v1 && r.key == "title"));
    let v24 = AudioTags::read_bytes(&sample("tone-v24.mp3")).unwrap();
    let tit2 = v24.raw_tags().into_iter().find(|r| r.key == "TIT2").unwrap();
    assert_eq!(tit2.data[0], 3, "UTF-8");
    let tit2 = mp3.raw_tags().into_iter().find(|r| r.key == "TIT2").unwrap();
    assert_eq!(tit2.data[0], 1, "UTF-16");
}

/// Writes the changes `edit` makes to each sample over memory, and checks what was read back.
fn round_trip(edit: impl Fn(&mut AudioTags), check: impl Fn(&str, &AudioTags, &AudioTags)) {
    for (name, _) in SAMPLES {
        let old = sample(name);
        let before = AudioTags::read_bytes(&old).unwrap();
        let mut t = before.clone();
        edit(&mut t);
        let mut c = Cursor::new(old.clone());
        t.save_to(&mut c).unwrap_or_else(|e| panic!("{name}: {e}"));
        let new = c.into_inner();
        assert_eq!(audio(&new), audio(&old), "{name}: the audio kept");
        check_structure(&new);
        let after = AudioTags::read_bytes(&new).unwrap_or_else(|e| panic!("{name}: read again: {e}"));
        assert_eq!(after, t, "{name}: what was saved is what is read, the tags as they were saved");
        check(name, &before, &after);
    }
}

/// The raw tags of a key kind but those of `changed`, the same bytes.
fn unchanged_raw(before: &AudioTags, after: &AudioTags, changed: &[&str]) -> bool {
    let keep = |r: &RawTag| !changed.iter().any(|c| r.key.eq_ignore_ascii_case(c));
    let a: Vec<RawTag> = before.raw_tags().into_iter().filter(keep).collect();
    let b: Vec<RawTag> = after.raw_tags().into_iter().filter(keep).collect();
    a == b
}

#[test]
fn a_changed_title_keeps_every_other_tag_byte_for_byte() {
    round_trip(
        |t| t.set_title(Some("Yeni şarkı".into())),
        |name, before, after| {
            assert_eq!(after.title().as_deref(), Some("Yeni şarkı"), "{name}");
            for k in TagKey::ALL.into_iter().filter(|k| *k != TagKey::Title) {
                assert_eq!(after.get_all(k), before.get_all(k), "{name}: {k:?}");
            }
            assert_eq!(after.pictures(), before.pictures(), "{name}");
            assert!(unchanged_raw(before, after, &["TIT2", "TITLE", "©nam", "INAM", "NAME", "title"]), "{name}");
        },
    );
}

#[test]
fn every_field_is_written_and_removed() {
    round_trip(
        |t| {
            t.set_title(Some("Başlık".into()));
            t.set_artist(Some("Sanatçı".into()));
            t.set_album(Some("Albüm".into()));
            t.set_album_artist(Some("Albüm sanatçısı".into()));
            t.set_track_number(Some(7));
            t.set_track_total(Some(9));
            t.set_disc_number(Some(2));
            t.set_disc_total(Some(3));
            t.set_date(Some("2024-05-19".into()));
            t.set_genre(Some("Halk".into()));
            t.set_comment(Some("Yorum ğ".into()));
            t.set_composer(None);
            t.set_replay_gain(ReplayGain {
                track_gain: Some(-3.5),
                track_peak: Some(0.5),
                album_gain: Some(-4.25),
                album_peak: Some(0.75),
            });
        },
        |name, _, after| {
            assert_eq!(after.title().as_deref(), Some("Başlık"), "{name}");
            assert_eq!(after.artist().as_deref(), Some("Sanatçı"), "{name}");
            assert_eq!(after.album().as_deref(), Some("Albüm"), "{name}");
            assert_eq!(after.album_artist().as_deref(), Some("Albüm sanatçısı"), "{name}");
            assert_eq!(after.track_number(), Some(7), "{name}");
            assert_eq!(after.track_total(), Some(9), "{name}");
            assert_eq!(after.disc_number(), Some(2), "{name}");
            assert_eq!(after.disc_total(), Some(3), "{name}");
            assert_eq!(after.date().as_deref(), Some("2024-05-19"), "{name}");
            assert_eq!(after.year(), Some(2024), "{name}");
            assert_eq!(after.genre().as_deref(), Some("Halk"), "{name}");
            assert_eq!(after.comment().as_deref(), Some("Yorum ğ"), "{name}");
            assert_eq!(after.composer(), None, "{name}");
            let rg = after.replay_gain();
            assert_eq!(rg.track_gain, Some(-3.5), "{name}");
            assert_eq!(rg.album_gain, Some(-4.25), "{name}");
            assert_eq!(rg.track_peak, Some(0.5), "{name}");
            assert_eq!(rg.album_peak, Some(0.75), "{name}");
        },
    );
}

#[test]
fn covers_are_added_replaced_and_removed() {
    let png = {
        let mut p =
            vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 2, 0, 0, 0, 3];
        p.extend_from_slice(&[8, 6, 0, 0, 0]);
        p.extend_from_slice(&[0u8; 40]);
        p
    };
    round_trip(
        |t| {
            t.set_picture(Picture::new(PictureType::FrontCover, "", "Ön", png.clone()));
        },
        |name, _, after| {
            let c = after.front_cover().unwrap_or_else(|| panic!("{name}: its cover"));
            assert_eq!(c.data, png, "{name}");
            assert_eq!(c.mime_type, "image/png", "{name}");
            assert_eq!(after.pictures().iter().filter(|p| p.picture_type == PictureType::FrontCover).count(), 1);
        },
    );
    round_trip(|t| t.remove_all_pictures(), |name, _, after| assert!(after.pictures().is_empty(), "{name}"));
}

#[test]
fn a_back_cover_keeps_its_type_and_description_where_the_format_has_them() {
    for name in ["tone.flac", "tone-v23.mp3", "tone-v24.mp3", "tone.ogg", "tone.opus", "tone.wav", "tone.aiff"] {
        let mut t = AudioTags::read_bytes(&sample(name)).unwrap();
        let back = Picture::new(PictureType::BackCover, "image/jpeg", "Arka kapak", vec![0xFF, 0xD8, 0xFF, 1, 2, 3]);
        t.set_picture(back.clone());
        let mut c = Cursor::new(sample(name));
        t.save_to(&mut c).unwrap();
        let after = AudioTags::read_bytes(c.get_ref()).unwrap();
        assert!(after.pictures().contains(&back), "{name}");
        assert_eq!(after.pictures().len(), t.pictures().len(), "{name}");
    }
}

#[test]
fn unknown_tags_survive_later_saves_byte_for_byte() {
    // (a tag of each format's own kind this doesn't know, set first; then a later change elsewhere)
    let keys = |name: &str| match name {
        n if n.ends_with(".mp3") || n.ends_with(".wav") || n.ends_with(".aiff") => "TXXX:KOMPOZ_UNKNOWN",
        n if n.ends_with(".m4a") => "----:dev.kompozr:unknown",
        _ => "KOMPOZ_UNKNOWN",
    };
    for (name, _) in SAMPLES {
        let mut t = AudioTags::read_bytes(&sample(name)).unwrap();
        t.set_raw(keys(name), vec!["ğüşiöç".into()]);
        let mut c = Cursor::new(sample(name));
        t.save_to(&mut c).unwrap();
        let first = AudioTags::read_bytes(c.get_ref()).unwrap();
        let unknown: Vec<RawTag> =
            first.raw_tags().into_iter().filter(|r| r.values.iter().any(|v| v == "ğüşiöç")).collect();
        assert_eq!(unknown.len(), 1, "{name}: {:?}", first.raw_tags());
        let mut t = first.clone();
        t.set_album(Some("Başka".into()));
        t.save_to(&mut c).unwrap();
        let second = AudioTags::read_bytes(c.get_ref()).unwrap();
        assert!(second.raw_tags().contains(&unknown[0]), "{name}: kept byte for byte");
        // (and removed when asked)
        let mut t = second.clone();
        t.remove_raw(keys(name));
        t.save_to(&mut c).unwrap();
        let third = AudioTags::read_bytes(c.get_ref()).unwrap();
        assert!(!third.raw_tags().iter().any(|r| r.values.iter().any(|v| v == "ğüşiöç")), "{name}: removed");
    }
}

#[test]
fn a_small_change_is_written_in_place_within_the_padding() {
    for name in
        ["tone.flac", "tone-v23.mp3", "tone-v24.mp3", "tone.ogg", "tone.opus", "tone.aiff", "tone.wav", "tone.m4a"]
    {
        // (first a save that grows the file and gives it padding where it had none; then a change within it)
        let mut c = Cursor::new(sample(name));
        let mut t = AudioTags::read_from(&mut c).unwrap();
        t.set_comment(Some("x".repeat(300)));
        t.save_to(&mut c).unwrap();
        let len = c.get_ref().len();
        let audio_before = audio(c.get_ref());
        let mut t = AudioTags::read_from(&mut c).unwrap();
        t.set_title(Some("Kısa".into()));
        t.set_comment(Some("y".repeat(200)));
        let outcome = t.save_to(&mut c).unwrap();
        assert_eq!(outcome, SaveOutcome::InPlace, "{name}");
        assert_eq!(c.get_ref().len(), len, "{name}");
        assert_eq!(audio(c.get_ref()), audio_before, "{name}");
        let after = AudioTags::read_from(&mut c).unwrap();
        assert_eq!(after.title().as_deref(), Some("Kısa"), "{name}");
        check_structure(c.get_ref());
        // (nothing changed: nothing written)
        let mut same = after.clone();
        same.set_title(Some("Kısa".into()));
        assert!(!same.is_modified());
        assert_eq!(same.save_to(&mut c).unwrap(), SaveOutcome::Unchanged);
    }
}

fn big_picture() -> Picture {
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    jpeg.extend((0..100_000u32).map(|i| (i * 7 % 251) as u8));
    Picture::new(PictureType::FrontCover, "image/jpeg", "büyük", jpeg)
}

#[test]
fn growth_over_an_open_file_moves_or_appends_without_losing_audio() {
    // (the files written are left in the target folder, for a player or ffprobe to look at)
    let dir = scratch("open-growth");
    for (name, _) in SAMPLES {
        let old = sample(name);
        let mut t = AudioTags::read_bytes(&old).unwrap();
        t.set_picture(big_picture());
        let mut c = Cursor::new(old.clone());
        let outcome = t.save_to(&mut c).unwrap();
        let expected = match *name {
            // (stage 21: WavPack's tag at its end, the audio before it where it was)
            n if n.ends_with(".m4a") || n.ends_with(".wav") || n.ends_with(".aiff") || n.ends_with(".wv") => {
                SaveOutcome::Resized
            }
            _ => SaveOutcome::Shifted,
        };
        assert_eq!(outcome, expected, "{name}");
        let new = c.into_inner();
        std::fs::write(dir.join(name), &new).unwrap();
        assert!(new.len() > old.len() + 90_000, "{name}");
        assert_eq!(audio(&new), audio(&old), "{name}");
        check_structure(&new);
        let after = AudioTags::read_bytes(&new).unwrap();
        assert_eq!(after.front_cover().unwrap().data, big_picture().data, "{name}");
        assert_eq!(after.title().as_deref(), Some("Şarkı Türkçe"), "{name}");
        assert_eq!(properties(&after), properties(&t), "{name}: the audio's properties as they were");
    }
}

#[test]
fn growth_over_a_path_replaces_the_file_and_leaves_nothing_beside_it() {
    let dir = scratch("path-growth");
    for (name, _) in SAMPLES {
        let path = dir.join(name);
        std::fs::write(&path, sample(name)).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        }
        let mut t = AudioTags::read(&path).unwrap();
        t.set_picture(big_picture());
        assert_eq!(t.save(&path).unwrap(), SaveOutcome::Replaced, "{name}");
        let new = std::fs::read(&path).unwrap();
        assert_eq!(audio(&new), audio(&sample(name)), "{name}");
        check_structure(&new);
        assert_eq!(AudioTags::read(&path).unwrap().front_cover().unwrap().data, big_picture().data, "{name}");
        assert_eq!(t.front_cover().unwrap().data, big_picture().data, "{name}: the tags read again after the save");
        assert_eq!(properties(&t), properties(&AudioTags::read_bytes(&sample(name)).unwrap()), "{name}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640, "{name}");
        }
        // (then a change in place; (stage 21) WavPack's APEv2 tag has no padding: a tag of another length is a new
        // file)
        t.set_title(Some("Yer".into()));
        let expected = if name.ends_with(".wv") { SaveOutcome::Replaced } else { SaveOutcome::InPlace };
        assert_eq!(t.save(&path).unwrap(), expected, "{name}");
        assert_eq!(AudioTags::read(&path).unwrap().title().as_deref(), Some("Yer"), "{name}");
    }
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left.len(), SAMPLES.len(), "no new file left beside them: {left:?}");
}

#[cfg(unix)]
#[test]
fn a_descriptor_is_read_and_written_and_left_open() {
    use std::os::fd::AsRawFd;
    let dir = scratch("fd");
    let path = dir.join("tone.flac");
    std::fs::write(&path, sample("tone.flac")).unwrap();
    let file = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
    let fd = file.as_raw_fd();
    let mut t = AudioTags::read_fd(fd).unwrap();
    t.set_artist(Some("Tanburi Cemil Bey".into()));
    t.set_picture(big_picture());
    assert_eq!(t.save_fd(fd).unwrap(), SaveOutcome::Shifted);
    assert_eq!(AudioTags::read_fd(fd).unwrap().artist().as_deref(), Some("Tanburi Cemil Bey"));
    drop(file);
    assert_eq!(AudioTags::read(&path).unwrap().front_cover().unwrap(), big_picture());
    assert!(matches!(AudioTags::read_fd(-1), Err(TagError::Io(_))));
}

/// Where `needle` is in `hay`.
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[test]
fn an_interrupted_write_keeps_the_audio() {
    for (name, _) in SAMPLES {
        let old = sample(name);
        let old_audio = audio(&old);
        let mut t = AudioTags::read_bytes(&old).unwrap();
        t.set_picture(big_picture());
        // (how much a whole save writes)
        let mut probe = Failing { data: Cursor::new(old.clone()), budget: usize::MAX };
        t.clone().save_to(&mut probe).unwrap();
        let total = usize::MAX - probe.budget;
        let step = (total / 40).max(1);
        let mut budget = 0;
        while budget < total {
            let mut f = Failing { data: Cursor::new(old.clone()), budget };
            let err = t.clone().save_to(&mut f);
            assert!(matches!(err, Err(TagError::Io(_))), "{name} at {budget}: {err:?}");
            let now = f.data.into_inner();
            // (what save_to guarantees: the audio whole where it was, or whole where it moves — every byte of it
            // in the file, a stretch twice while it moves)
            let whole = find(&now, &old_audio).is_some();
            let moved_in_part = {
                let head = &old_audio[..old_audio.len() / 2];
                let tail = &old_audio[old_audio.len() / 2..];
                find(&now, head).is_some() && find(&now, tail).is_some()
            };
            assert!(whole || moved_in_part, "{name}: the audio in the file after a failure at {budget} of {total}");
            // (the formats whose audio never moves: the file still reads, its old or new tags whole)
            if name.ends_with(".m4a") || name.ends_with(".wav") || name.ends_with(".aiff") {
                assert!(whole, "{name}");
                let read = AudioTags::read_bytes(&now).unwrap_or_else(|e| panic!("{name} at {budget}: {e}"));
                assert_eq!(read.title().as_deref(), Some("Şarkı Türkçe"), "{name} at {budget}");
            }
            budget += step;
        }
    }
}

#[test]
fn files_of_no_known_format_and_broken_ones_are_refused() {
    assert_eq!(AudioTags::read_bytes(b"hello world, not audio at all").unwrap_err(), TagError::UnknownFormat);
    assert_eq!(AudioTags::read_bytes(b"").unwrap_err(), TagError::UnknownFormat);
    let mut flac = sample("tone.flac");
    flac.truncate(200);
    assert!(matches!(AudioTags::read_bytes(&flac), Err(TagError::Malformed(_))));
    // (a broken file is never written)
    let mut t = AudioTags::read_bytes(&sample("tone.flac")).unwrap();
    t.set_title(Some("x".into()));
    let mut c = Cursor::new(flac.clone());
    assert!(t.save_to(&mut c).is_err());
    assert_eq!(c.into_inner(), flac);
}

#[test]
fn a_file_without_tags_gets_them() {
    // (each sample with its tags removed, then given new ones)
    for (name, _) in SAMPLES {
        let mut t = AudioTags::read_bytes(&sample(name)).unwrap();
        for k in TagKey::ALL {
            t.set(k, None);
        }
        t.remove_all_pictures();
        let mut c = Cursor::new(sample(name));
        t.save_to(&mut c).unwrap();
        let bare = AudioTags::read_bytes(c.get_ref()).unwrap();
        assert_eq!(bare.title(), None, "{name}");
        let mut t = bare;
        t.set_title(Some("İlk".into()));
        t.set_track_number(Some(1));
        t.save_to(&mut c).unwrap();
        let after = AudioTags::read_bytes(c.get_ref()).unwrap();
        assert_eq!(after.title().as_deref(), Some("İlk"), "{name}");
        assert_eq!(after.track_number(), Some(1), "{name}");
        assert_eq!(properties(&after), properties(&AudioTags::read_bytes(&sample(name)).unwrap()), "{name}");
        assert_eq!(audio(c.get_ref()), audio(&sample(name)), "{name}");
    }
}

#[test]
fn several_values_are_kept_as_several() {
    for (name, _) in SAMPLES {
        let mut t = AudioTags::read_bytes(&sample(name)).unwrap();
        t.set_all(TagKey::Artist, vec!["Bir".into(), "İki".into()]);
        let mut c = Cursor::new(sample(name));
        t.save_to(&mut c).unwrap();
        let after = AudioTags::read_bytes(c.get_ref()).unwrap();
        assert_eq!(after.get_all(TagKey::Artist), vec!["Bir", "İki"], "{name}");
        assert_eq!(after.artist().as_deref(), Some("Bir; İki"), "{name}");
    }
}

/// The fuzzer's finds, each a file that once made a panic.
#[test]
fn broken_files_the_fuzzer_found_are_read_without_a_panic() {
    // (an Opus stream whose last page's granule position is past what milliseconds of it fit in 64 bits)
    let mut opus = sample("tone.opus");
    let last = opus.windows(4).rposition(|w| w == b"OggS").unwrap();
    opus[last + 6..last + 14].copy_from_slice(&i64::MAX.to_le_bytes());
    let t = AudioTags::read_bytes(&opus).unwrap();
    assert_eq!(t.title().as_deref(), Some("Şarkı Türkçe"));
    assert!(t.duration_ms().is_some_and(|d| d > 0));
}

/// Tını's report: an MP3 with a disc total, its disc number removed, was written `TPOS` `0/2` and read back as disc
/// 0. Each combination of a number and a total, track and disc, in each format: never a number 0 written, a total
/// kept without its number.
#[test]
fn numbers_and_totals_are_written_in_each_combination_never_as_0() {
    for (n, total) in [(Some(5), Some(9)), (Some(5), None), (None, Some(9)), (None, None)] {
        round_trip(
            |t| {
                t.set_track_number(n);
                t.set_track_total(total);
                t.set_disc_number(n.map(|_| 2));
                t.set_disc_total(total.map(|_| 3));
            },
            |name, _, after| {
                let case = format!("{name}: {n:?}/{total:?}");
                assert_eq!(after.track_number(), n, "{case}");
                assert_eq!(after.track_total(), total, "{case}");
                assert_eq!(after.disc_number(), n.map(|_| 2), "{case}");
                assert_eq!(after.disc_total(), total.map(|_| 3), "{case}");
                for k in [TagKey::TrackNumber, TagKey::TrackTotal, TagKey::DiscNumber, TagKey::DiscTotal] {
                    assert!(after.get_all(k).iter().all(|v| !v.trim_start_matches('0').is_empty()), "{case}: {k:?}");
                }
                for r in after.raw_tags() {
                    let number_field = ["TRCK", "TPOS", "Track", "Disc", "TRACKNUMBER", "DISCNUMBER", "ITRK", "IPRT"]
                        .iter()
                        .any(|k| r.key.eq_ignore_ascii_case(k));
                    if number_field {
                        assert!(r.values.iter().all(|v| !v.starts_with('0') && !v.starts_with('/')), "{case}: {r:?}");
                    }
                }
                // (ID3v1's track byte: 0 for none)
                let v1 = after.raw_tags().into_iter().find(|r| r.format == TagFormat::Id3v1 && r.key == "track");
                if name.ends_with("v23.mp3") {
                    assert_eq!(v1.map(|r| r.values), n.map(|n| vec![n.to_string()]), "{case}");
                }
                // (the WAV's INFO: `IPRT` as ffmpeg wrote it, `number[/total]`, gone without a number)
                if name.ends_with(".wav") {
                    let iprt = after.raw_tags().into_iter().find(|r| r.key == "IPRT").map(|r| r.values);
                    let want = n.map(|n| vec![total.map_or(n.to_string(), |t| format!("{n}/{t}"))]);
                    assert_eq!(iprt, want, "{case}");
                }
            },
        );
    }
}

#[test]
fn a_setter_s_0_is_none() {
    let mut t = AudioTags::read_bytes(&sample("tone-v24.mp3")).unwrap();
    t.set_disc_number(Some(0));
    t.set_track_total(Some(0));
    t.set(TagKey::TrackNumber, Some("00".into()));
    assert_eq!((t.disc_number(), t.track_total(), t.track_number()), (None, None, None));
    assert_eq!(t.get(TagKey::DiscNumber), None);
    assert_eq!(t.get(TagKey::TrackNumber), None);
    assert_eq!(t.disc_total(), Some(2));
}

/// Files another tagger wrote with a number 0 beside a total (`0/12`, `/2`, `TRACKNUMBER=0`, MP4's binary 0): the
/// number read as none, the total kept, through later saves.
#[test]
fn a_number_0_another_tagger_wrote_reads_as_none() {
    for (name, format) in SAMPLES {
        let bytes = if *format == AudioFormat::Mp4 {
            // (trkn's and disk's number 0 in their `data` atoms: size, `data`, version and flags, locale, then
            // 0, number, total)
            let mut b = sample(name);
            for kind in [b"trkn", b"disk"] {
                let at = find(&b, kind).unwrap();
                assert_eq!(&b[at + 8..at + 12], b"data", "{name}");
                b[at + 22] = 0;
                b[at + 23] = 0;
            }
            b
        } else {
            let mut t = AudioTags::read_bytes(&sample(name)).unwrap();
            match format {
                AudioFormat::Flac | AudioFormat::OggVorbis | AudioFormat::OggOpus => {
                    t.set_raw("TRACKNUMBER", vec!["0".into()]);
                    t.set_raw("TRACKTOTAL", vec!["12".into()]);
                    t.set_raw("DISCNUMBER", vec!["0/2".into()]);
                    t.set_raw("DISCTOTAL", Vec::new());
                }
                AudioFormat::WavPack => {
                    t.set_raw("Track", vec!["0/12".into()]);
                    t.set_raw("Disc", vec!["/2".into()]);
                }
                _ => {
                    t.set_raw("TRCK", vec!["0/12".into()]);
                    t.set_raw("TPOS", vec!["/2".into()]);
                }
            }
            let mut c = Cursor::new(sample(name));
            t.save_to(&mut c).unwrap();
            c.into_inner()
        };
        let t = AudioTags::read_bytes(&bytes).unwrap();
        // (where an ID3v1 or a WAV's INFO says the track's number, that is read: it isn't 0)
        let other_track = *name == "tone-v23.mp3" || *format == AudioFormat::Wav;
        assert_eq!(t.track_number(), other_track.then_some(3), "{name}");
        assert_eq!(t.get(TagKey::TrackNumber), other_track.then(|| "3".to_string()), "{name}");
        assert_eq!(t.track_total(), Some(12), "{name}");
        assert_eq!(t.disc_number(), None, "{name}");
        assert_eq!(t.get(TagKey::DiscNumber), None, "{name}");
        assert_eq!(t.disc_total(), Some(2), "{name}");
        // (a change elsewhere leaves them as they are)
        let mut changed = t.clone();
        changed.set_title(Some("Başka".into()));
        let mut c = Cursor::new(bytes.clone());
        changed.save_to(&mut c).unwrap();
        let again = AudioTags::read_bytes(c.get_ref()).unwrap();
        assert_eq!((again.disc_number(), again.disc_total()), (None, Some(2)), "{name}");
        // (the disc's total changed, its number still none: no number 0 written)
        let mut t = t;
        t.set_disc_total(Some(4));
        let mut c = Cursor::new(bytes);
        t.save_to(&mut c).unwrap();
        let again = AudioTags::read_bytes(c.get_ref()).unwrap();
        assert_eq!((again.disc_number(), again.disc_total()), (None, Some(4)), "{name}");
        assert!(
            !again.raw_tags().iter().any(|r| r.key == "TPOS" || r.key.eq_ignore_ascii_case("DISCNUMBER")),
            "{name}"
        );
    }
}

/// Tını's steps: an MP3 with a disc number and total, the number removed.
#[test]
fn an_mp3_s_disc_number_removed_keeps_its_total() {
    for name in ["tone-v23.mp3", "tone-v24.mp3"] {
        let mut t = AudioTags::read_bytes(&sample(name)).unwrap();
        assert_eq!((t.disc_number(), t.disc_total()), (Some(1), Some(2)), "{name}");
        t.set_disc_number(None);
        let mut c = Cursor::new(sample(name));
        t.save_to(&mut c).unwrap();
        let after = AudioTags::read_bytes(c.get_ref()).unwrap();
        assert_eq!((after.disc_number(), after.disc_total()), (None, Some(2)), "{name}");
        assert!(!after.raw_tags().iter().any(|r| r.key == "TPOS"), "{name}: no `0/2`");
        let txxx = after.raw_tags().into_iter().find(|r| r.key == "TXXX:DISCTOTAL").unwrap();
        assert_eq!(txxx.values, vec!["2"], "{name}");
    }
}

// ---- (stage 21) WavPack, Monkey's Audio, DSF, DSDIFF, CAF -----------------------------------------------------------

/// The WavPack sample's audio's bytes (its APEv2 tag left out), and their bitrate over its 2400 samples.
const WV_AUDIO_BYTES: u32 = 2118;
const WV_BITRATE: u32 = WV_AUDIO_BYTES * 8 * 8000 / 2400;

/// What FFprobe reads of a file's tags (none without FFprobe here): its format's tags, their keys lowercased.
fn ffprobe_tags(bytes: &[u8], name: &str) -> Option<std::collections::BTreeMap<String, String>> {
    let path = scratch(&format!("ffprobe-{name}")).join(name);
    std::fs::write(&path, bytes).unwrap();
    let out = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format_tags", "-of", "default=noprint_wrappers=1"])
        .arg(&path)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    Some(
        text.lines()
            .filter_map(|l| l.strip_prefix("TAG:")?.split_once('='))
            .map(|(k, v)| (k.to_ascii_lowercase(), v.to_string()))
            .collect(),
    )
}

/// A file given a title, an artist and a track number, saved in memory: the file, read back.
fn tagged(bytes: &[u8]) -> (Vec<u8>, AudioTags) {
    let mut t = AudioTags::read_bytes(bytes).unwrap();
    t.set_title(Some("Şarkı Türkçe".into()));
    t.set_artist(Some("Işıl Ğüneş".into()));
    t.set_track_number(Some(3));
    let mut c = Cursor::new(bytes.to_vec());
    t.save_to(&mut c).unwrap();
    let out = c.into_inner();
    let read = AudioTags::read_bytes(&out).unwrap();
    assert_eq!(read.title().as_deref(), Some("Şarkı Türkçe"));
    assert_eq!(read.artist().as_deref(), Some("Işıl Ğüneş"));
    assert_eq!(read.track_number(), Some(3));
    (out, read)
}

#[test]
fn wavpack_s_tag_is_its_apev2_tag_as_ffmpeg_reads_it() {
    let b = sample("tone.wv");
    assert_eq!(audio(&b).len() as u32, WV_AUDIO_BYTES);
    let t = AudioTags::read_bytes(&b).unwrap();
    assert_eq!(t.duration_ms(), Some(300));
    let (out, _) = tagged(&b);
    if let Some(tags) = ffprobe_tags(&out, "tagged.wv") {
        assert_eq!(tags.get("title").map(String::as_str), Some("Şarkı Türkçe"), "{tags:?}");
        assert_eq!(tags.get("track").map(String::as_str), Some("3/12"), "{tags:?}");
    }
}

/// The Monkey's Audio file kompoz-media's tests play (kompoz-ape's tests' encoder's: no Monkey's Audio encoder here):
/// a second of 48 kHz 16-bit stereo, no tag.
fn ape_file() -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kompoz-media/tests/media/tone.ape")).unwrap()
}

#[test]
fn monkeys_audio_gets_an_apev2_tag_ffmpeg_reads() {
    let b = ape_file();
    let t = AudioTags::read_bytes(&b).unwrap();
    assert_eq!(t.format(), AudioFormat::MonkeysAudio);
    assert_eq!(t.title(), None);
    assert_eq!(
        (t.duration_ms(), t.sample_rate(), t.bits_per_sample(), t.channels()),
        (Some(1000), Some(48000), Some(16), Some(2))
    );
    let (out, read) = tagged(&b);
    assert_eq!(&out[..b.len()], &b[..], "the audio as it was, the tag after it");
    assert_eq!(read.duration_ms(), Some(1000));
    if let Some(tags) = ffprobe_tags(&out, "tagged.ape") {
        assert_eq!(tags.get("title").map(String::as_str), Some("Şarkı Türkçe"), "{tags:?}");
        assert_eq!(tags.get("artist").map(String::as_str), Some("Işıl Ğüneş"), "{tags:?}");
    }
    // (an ID3v2 tag before it: read past)
    let mut front = b"ID3\x04\x00\x00\x00\x00\x00\x0a".to_vec();
    front.extend([0; 10]);
    front.extend(&out);
    let t = AudioTags::read_bytes(&front).unwrap();
    assert_eq!((t.format(), t.title().as_deref()), (AudioFormat::MonkeysAudio, Some("Şarkı Türkçe")));
}

/// A DSF file of 32768 samples (4096 bytes) a channel, two channels at 2.8224 MHz, no tag.
fn dsf_file() -> Vec<u8> {
    let data_len = 12 + 2 * 4096u64;
    let mut b = b"DSD ".to_vec();
    b.extend(28u64.to_le_bytes());
    b.extend((28 + 52 + data_len).to_le_bytes());
    b.extend(0u64.to_le_bytes());
    b.extend(b"fmt ");
    b.extend(52u64.to_le_bytes());
    for v in [1u32, 0, 2, 2, 2_822_400, 1] {
        b.extend(v.to_le_bytes());
    }
    b.extend(32768u64.to_le_bytes());
    b.extend(4096u32.to_le_bytes());
    b.extend(0u32.to_le_bytes());
    b.extend(b"data");
    b.extend(data_len.to_le_bytes());
    b.extend((0..2 * 4096).map(|i| [0x69u8, 0x96][i % 2]));
    b
}

/// A DSDIFF chunk.
fn dff_chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut c = id.to_vec();
    c.extend((data.len() as u64).to_be_bytes());
    c.extend(data);
    if data.len() % 2 == 1 {
        c.push(0);
    }
    c
}

/// A DSDIFF file of two channels at 2.8224 MHz, 8192 bytes of sound, its DIIN's title `title`.
fn dff_file(title: &str) -> Vec<u8> {
    let mut prop = b"SND ".to_vec();
    prop.extend(dff_chunk(b"FS  ", &2_822_400u32.to_be_bytes()));
    prop.extend(dff_chunk(b"CHNL", b"\x00\x02SLFTSRGT"));
    prop.extend(dff_chunk(b"CMPR", b"DSD \x0enot compressed\x00"));
    let mut diti = (title.len() as u32).to_be_bytes().to_vec();
    diti.extend(title.as_bytes());
    let mut body = b"DSD ".to_vec();
    body.extend(dff_chunk(b"FVER", &0x0105_0000u32.to_be_bytes()));
    body.extend(dff_chunk(b"PROP", &prop));
    body.extend(dff_chunk(b"DIIN", &dff_chunk(b"DITI", &diti)));
    body.extend(dff_chunk(b"DSD ", &[0x69; 8192]));
    let mut b = b"FRM8".to_vec();
    b.extend((body.len() as u64).to_be_bytes());
    b.extend(body);
    b
}

#[test]
fn dsf_s_tag_is_an_id3v2_tag_at_its_end_as_ffmpeg_reads_it() {
    let b = dsf_file();
    let t = AudioTags::read_bytes(&b).unwrap();
    assert_eq!(t.format(), AudioFormat::Dsf);
    assert_eq!(
        (t.duration_ms(), t.sample_rate(), t.bits_per_sample(), t.channels(), t.bitrate()),
        (Some(11), Some(2_822_400), Some(1), Some(2), Some(5_644_800))
    );
    let (out, read) = tagged(&b);
    assert_eq!(&out[28..b.len()], &b[28..], "the audio as it was");
    assert_eq!(u64::from_le_bytes(out[12..20].try_into().unwrap()), out.len() as u64);
    assert_eq!(u64::from_le_bytes(out[20..28].try_into().unwrap()), b.len() as u64);
    assert_eq!(read.duration_ms(), Some(11));
    if let Some(tags) = ffprobe_tags(&out, "tagged.dsf") {
        assert_eq!(tags.get("title").map(String::as_str), Some("Şarkı Türkçe"), "{tags:?}");
    }
    // (every tag removed: no tag, the pointer 0, the file as it was)
    let mut t = read;
    for k in TagKey::ALL {
        t.set(k, None);
    }
    let mut c = Cursor::new(out);
    t.save_to(&mut c).unwrap();
    assert_eq!(c.into_inner(), b);
}

#[test]
fn dsdiff_s_tag_is_an_id3_chunk_and_its_diin_title_is_read() {
    let b = dff_file("Ön Başlık");
    let t = AudioTags::read_bytes(&b).unwrap();
    assert_eq!(t.format(), AudioFormat::Dff);
    assert_eq!(t.title().as_deref(), Some("Ön Başlık"));
    assert_eq!((t.duration_ms(), t.sample_rate(), t.channels()), (Some(11), Some(2_822_400), Some(2)));
    let (out, _) = tagged(&b);
    assert_eq!(&out[16..b.len()], &b[16..], "the chunks as they were, the ID3 chunk after them");
    assert_eq!(u64::from_be_bytes(out[4..12].try_into().unwrap()), out.len() as u64 - 12);
    // (changed again: the chunk replaced where it is)
    let mut t = AudioTags::read_bytes(&out).unwrap();
    t.set_title(Some("İkinci".into()));
    let mut c = Cursor::new(out);
    t.save_to(&mut c).unwrap();
    let again = c.into_inner();
    assert_eq!(AudioTags::read_bytes(&again).unwrap().title().as_deref(), Some("İkinci"));
    assert_eq!(u64::from_be_bytes(again[4..12].try_into().unwrap()), again.len() as u64 - 12);
}

#[test]
fn caf_s_info_chunk_is_read_and_not_written() {
    let b = sample("tone.caf");
    let t = AudioTags::read_bytes(&b).unwrap();
    assert_eq!(t.format(), AudioFormat::Caf);
    assert_eq!(t.title().as_deref(), Some("Şarkı Türkçe"));
    assert_eq!(t.album_artist().as_deref(), Some("Öykü"));
    assert_eq!((t.track_number(), t.track_total(), t.year()), (Some(3), Some(12), Some(1987)));
    assert_eq!(
        (t.duration_ms(), t.sample_rate(), t.bits_per_sample(), t.channels(), t.bitrate()),
        (Some(300), Some(8000), Some(16), Some(1), Some(128_000))
    );
    assert!(t.raw_tags().iter().any(|r| r.format == TagFormat::CafInfo && r.key == "title"));
    let mut t = t;
    t.set_title(Some("Yeni".into()));
    assert!(matches!(t.save_to(&mut Cursor::new(b)), Err(TagError::Unsupported(_))));
}

/// (stage 21) The new formats' readers and writers on damaged files: cut anywhere, bytes changed: never a panic.
#[test]
fn damaged_new_formats_never_panic() {
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    for b in [sample("tone.wv"), sample("tone.caf"), ape_file(), tagged(&dsf_file()).0, tagged(&dff_file("t")).0] {
        for i in 0..64 {
            let _ = AudioTags::read_bytes(&b[..b.len() * i / 64]);
            let mut d = b.clone();
            for _ in 0..4 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let at = (x % d.len() as u64) as usize;
                let at = if x & 1 == 0 { at % 128 } else { at };
                d[at] = (x >> 8) as u8;
            }
            if let Ok(mut t) = AudioTags::read_bytes(&d) {
                t.set_title(Some("x".into()));
                let _ = t.save_to(&mut Cursor::new(d));
            }
        }
    }
}
