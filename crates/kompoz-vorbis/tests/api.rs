//! The decoder's interface on a libvorbis stream (headers from Xiph lacing, block sizes without decoding, reset,
//! comments), and damaged input: truncated, random and bit-flipped headers and packets never panic.

mod common;

use kompoz_vorbis::{Error, VorbisDecoder, is_vorbis_header};

/// A stereo stream with tags, its packets.
fn packets() -> Option<Vec<common::Packet>> {
    let path = common::stream(
        "api-tagged",
        &[
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=exprs='0.5*sin(2*PI*440*t)|if(lt(mod(t,0.25),0.01),0.9,0.1)*sin(2*PI*660*t)':c=stereo:s=44100:d=3",
            "-c:a",
            "libvorbis",
            "-q:a",
            "2",
            "-metadata",
            "title=Kompoz Tone",
            "-metadata",
            "artist=KompozR",
        ],
    )?;
    Some(common::ogg_packets(&std::fs::read(path).unwrap()))
}

/// Matroska's Xiph lacing of the three headers.
fn xiph_lace(headers: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![headers.len() as u8 - 1];
    for h in &headers[..headers.len() - 1] {
        out.extend(std::iter::repeat_n(255u8, h.len() / 255));
        out.push((h.len() % 255) as u8);
    }
    for h in headers {
        out.extend_from_slice(h);
    }
    out
}

#[test]
fn headers_comments_and_block_sizes() {
    let Some(packets) = packets() else { return };
    assert_eq!(is_vorbis_header(&packets[0].data), Some(1));
    assert_eq!(is_vorbis_header(&packets[1].data), Some(3));
    assert_eq!(is_vorbis_header(&packets[2].data), Some(5));
    assert_eq!(is_vorbis_header(&packets[3].data), None);
    assert_eq!(is_vorbis_header(b"\x01vorbi"), None);

    let laced = xiph_lace(&[&packets[0].data, &packets[1].data, &packets[2].data]);
    let mut decoder = VorbisDecoder::from_xiph_laced(&laced).unwrap();
    assert_eq!(decoder.sample_rate(), 44100);
    assert_eq!(decoder.channels(), 2);
    assert_eq!(decoder.block_sizes(), (256, 2048));
    assert!(decoder.bitrates()[1].is_some());
    let comments = decoder.comments();
    // ffmpeg writes its own vendor string.
    assert!(comments.vendor.starts_with("Lavf"), "{}", comments.vendor);
    assert_eq!(comments.get("TITLE"), Some("Kompoz Tone"));
    assert_eq!(comments.get("artist"), Some("KompozR"));

    // The block sizes without decoding give the samples each packet decodes to, and the granule positions.
    let mut out = Vec::new();
    let mut previous: Option<usize> = None;
    let mut total = 0usize;
    for p in &packets[3..] {
        let size = decoder.packet_block_size(&p.data).unwrap();
        let frames = decoder.decode(&p.data, &mut out).unwrap();
        assert_eq!(frames, previous.map_or(0, |prev| prev / 4 + size / 4));
        total += frames;
        if let Some(granule) = p.granule
            && !std::ptr::eq(p, packets.last().unwrap())
        {
            assert_eq!(granule as usize, total);
        }
        previous = Some(size);
    }
    assert_eq!(out.len(), total * 2);

    // After a reset the next packet starts again (no samples), then decodes as before.
    let reference = {
        let mut d = VorbisDecoder::from_xiph_laced(&laced).unwrap();
        let mut out = Vec::new();
        for p in &packets[3..13] {
            d.decode(&p.data, &mut out).unwrap();
        }
        out
    };
    let mut d = VorbisDecoder::from_xiph_laced(&laced).unwrap();
    let mut scratch = Vec::new();
    for p in &packets[40..50] {
        d.decode(&p.data, &mut scratch).unwrap();
    }
    d.reset();
    let mut again = Vec::new();
    assert_eq!(d.decode(&packets[3].data, &mut again).unwrap(), 0);
    for p in &packets[4..13] {
        d.decode(&p.data, &mut again).unwrap();
    }
    assert_eq!(again, reference);

    // An empty packet decodes to nothing; a header packet is not audio.
    assert_eq!(d.decode(&[], &mut again), Ok(0));
    assert_eq!(d.decode(&packets[0].data, &mut again), Err(Error::Invalid("not an audio packet")));
    assert_eq!(d.packet_block_size(&packets[0].data), None);
}

#[test]
fn xiph_lacing_errors() {
    assert_eq!(VorbisDecoder::from_xiph_laced(&[]).unwrap_err(), Error::Truncated);
    assert!(VorbisDecoder::from_xiph_laced(&[1, 3, 3]).is_err());
    assert_eq!(VorbisDecoder::from_xiph_laced(&[2, 255]).unwrap_err(), Error::Truncated);
    assert_eq!(VorbisDecoder::from_xiph_laced(&[2, 30, 40, 0, 0]).unwrap_err(), Error::Truncated);
}

/// A deterministic random source (xorshift).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// Rounds of each random damage (more with `KOMPOZ_VORBIS_FUZZ=<rounds>`).
fn rounds() -> usize {
    std::env::var("KOMPOZ_VORBIS_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(300)
}

#[test]
fn damaged_headers_never_panic() {
    let Some(packets) = packets() else { return };
    let [ident, comment, setup] = [&packets[0].data, &packets[1].data, &packets[2].data];
    let mut rng = Random(0x5eed);
    // Every truncation of each header.
    for cut in 0..ident.len() {
        assert!(VorbisDecoder::new(&ident[..cut], comment, setup).is_err());
    }
    for cut in 0..comment.len() {
        let _ = VorbisDecoder::new(ident, &comment[..cut], setup);
    }
    for cut in (0..setup.len()).step_by(7) {
        assert!(VorbisDecoder::new(ident, comment, &setup[..cut]).is_err(), "setup cut at {cut}");
    }
    // Bit flips and random bytes in the setup header (it decodes or fails; it never panics).
    for _ in 0..rounds() {
        let mut s = setup.clone();
        for _ in 0..1 + rng.next() % 4 {
            let at = 7 + (rng.next() as usize % (s.len() - 7));
            s[at] ^= 1 << (rng.next() % 8);
        }
        if let Ok(mut d) = VorbisDecoder::new(ident, comment, &s) {
            let mut out = Vec::new();
            for p in &packets[3..30] {
                let _ = d.decode(&p.data, &mut out);
            }
        }
    }
    for _ in 0..rounds() {
        let mut s = setup[..7].to_vec();
        s.extend((0..rng.next() % 2000).map(|_| rng.next() as u8));
        let _ = VorbisDecoder::new(ident, comment, &s);
    }
    let mut i = ident.clone();
    i[28] = 0x5e; // Block sizes 2^14 and 2^5.
    assert!(VorbisDecoder::new(&i, comment, setup).is_err());
}

#[test]
fn damaged_packets_never_panic() {
    let Some(packets) = packets() else { return };
    let mut decoder = VorbisDecoder::new(&packets[0].data, &packets[1].data, &packets[2].data).unwrap();
    let mut rng = Random(0xfeed_f00d);
    let mut out = Vec::new();
    for p in &packets[3..] {
        let data = &p.data;
        // Truncations, bit flips and random bytes.
        let cut = rng.next() as usize % (data.len() + 1);
        let _ = decoder.decode(&data[..cut], &mut out);
        let mut flipped = data.clone();
        for _ in 0..1 + rng.next() % 8 {
            let at = rng.next() as usize % flipped.len();
            flipped[at] ^= 1 << (rng.next() % 8);
        }
        let _ = decoder.decode(&flipped, &mut out);
        let random: Vec<u8> = (0..rng.next() % 600).map(|_| rng.next() as u8).collect();
        let _ = decoder.decode(&random, &mut out);
        let _ = decoder.packet_block_size(&random);
        // Every value decoded stays finite.
        assert!(out.iter().all(|v| v.is_finite()));
        out.clear();
    }
}
