//! gzip (RFC 1952): its members read (one or several, one after the other, as `gzip -d` reads them), each one's
//! header parsed (its optional fields skipped, its header CRC checked where it has one), its deflate stream
//! inflated, its CRC-32 and length checked: in memory ([`decompress`]) or as a stream ([`GzDecoder`]). The writers
//! (feature `write`): [`GzEncoder`], a stream; [`crate::write::gzip`], a package's reproducible member.

use std::io::{self, Read};

use crate::deflate::Inflate;
use crate::{Crc32, Error, crc32, inflate, to_io};

/// Whether `data` starts as a gzip member does (`1f 8b`, deflate).
pub fn is_gzip(data: &[u8]) -> bool {
    data.len() >= 3 && data[..3] == [0x1f, 0x8b, 8]
}

/// `data`'s members decompressed, one after the other; at most `limit` bytes ([`Error::TooLarge`] past it, the
/// guard against a small file that inflates without end).
pub fn decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    let bad = |why: &str| Err(Error::Malformed(format!("gzip: {why}")));
    if !is_gzip(data) {
        return bad("not a gzip stream");
    }
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let member = &data[at..];
        // (after a member: zeros some writers pad with, as `gzip -d` takes them)
        if member.iter().all(|&b| b == 0) {
            break;
        }
        if !is_gzip(member) {
            return bad("trailing data that isn't a gzip member");
        }
        let start = header_length(member)?;
        let rest = limit - out.len();
        let (bytes, took) = inflate(&member[start..], rest, member.len().saturating_mul(3)).map_err(|e| match e {
            None => Error::TooLarge(format!("gzip: more than {limit} bytes decompressed")),
            Some(why) => Error::Malformed(format!("gzip: {why}")),
        })?;
        let trailer = start + took;
        let Some(t) = member.get(trailer..trailer + 8) else {
            return bad("a member cut short (no CRC-32 and length)");
        };
        if u32::from_le_bytes(t[..4].try_into().unwrap()) != crc32(&bytes) {
            return bad("a member's CRC-32 is wrong");
        }
        if u32::from_le_bytes(t[4..].try_into().unwrap()) != bytes.len() as u32 {
            return bad("a member's length is wrong");
        }
        out.extend_from_slice(&bytes);
        at += trailer + 8;
    }
    Ok(out)
}

/// A gzip stream decoded as it is read: its members one after the other, each one's CRC-32 and length checked (a
/// damaged one an error of kind `InvalidData` holding the [`Error`]: [`crate::from_io`] gives it back).
pub struct GzDecoder<R: Read> {
    inflate: Inflate<R>,
    crc: Crc32,
    length: u32,
    /// Between members (a header to read next), or after the last one.
    state: State,
    /// Whether a member was read (an empty stream isn't one).
    any: bool,
}

#[derive(PartialEq)]
enum State {
    Header,
    Body,
    Ended,
}

fn damaged(why: &str) -> io::Error {
    to_io(Error::Malformed(format!("gzip: {why}")))
}

impl<R: Read> GzDecoder<R> {
    pub fn new(input: R) -> GzDecoder<R> {
        GzDecoder {
            inflate: Inflate::new(input, "gzip"),
            crc: Crc32::new(),
            length: 0,
            state: State::Header,
            any: false,
        }
    }

    /// The stream it reads.
    pub fn into_inner(self) -> R {
        self.inflate.into_inner()
    }

    /// A member's header read; `false` where the stream ended instead (after a member: at its end, or zeros to it).
    fn header(&mut self, first: bool) -> io::Result<bool> {
        let Some(id1) = self.inflate.byte()? else {
            return if first { Err(damaged("an empty stream")) } else { Ok(false) };
        };
        if id1 == 0 && !first {
            while let Some(b) = self.inflate.byte()? {
                if b != 0 {
                    return Err(damaged("trailing data that isn't a gzip member"));
                }
            }
            return Ok(false);
        }
        let [id2, method, flags] = self.inflate.array::<3>()?;
        if id1 != 0x1f || id2 != 0x8b || method != 8 {
            return Err(damaged(if first { "not a gzip stream" } else { "trailing data that isn't a gzip member" }));
        }
        if flags & 0xE0 != 0 {
            return Err(damaged("reserved header flags set"));
        }
        let mut header = Crc32::new();
        header.update(&[id1, id2, method, flags]);
        let rest = self.inflate.array::<6>()?;
        header.update(&rest);
        if flags & 4 != 0 {
            let len = self.inflate.array::<2>()?;
            header.update(&len);
            for _ in 0..u16::from_le_bytes(len) {
                let b = self.inflate.array::<1>()?;
                header.update(&b);
            }
        }
        for field in [8, 16] {
            if flags & field != 0 {
                loop {
                    let b = self.inflate.array::<1>()?;
                    header.update(&b);
                    if b[0] == 0 {
                        break;
                    }
                }
            }
        }
        if flags & 2 != 0 {
            let crc = self.inflate.array::<2>()?;
            if u16::from_le_bytes(crc) != header.value() as u16 {
                return Err(damaged("the header's CRC is wrong"));
            }
        }
        self.inflate.restart();
        (self.crc, self.length) = (Crc32::new(), 0);
        Ok(true)
    }
}

impl<R: Read> Read for GzDecoder<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.state {
                State::Ended => return Ok(0),
                State::Header => {
                    self.state = if self.header(!self.any)? { State::Body } else { State::Ended };
                    self.any = true;
                }
                State::Body => {
                    let n = self.inflate.read(out)?;
                    self.crc.update(&out[..n]);
                    self.length = self.length.wrapping_add(n as u32);
                    if n > 0 || out.is_empty() {
                        return Ok(n);
                    }
                    let trailer =
                        self.inflate.array::<8>().map_err(|_| damaged("a member cut short (no CRC-32 and length)"))?;
                    if u32::from_le_bytes(trailer[..4].try_into().unwrap()) != self.crc.value() {
                        return Err(damaged("a member's CRC-32 is wrong"));
                    }
                    if u32::from_le_bytes(trailer[4..].try_into().unwrap()) != self.length {
                        return Err(damaged("a member's length is wrong"));
                    }
                    self.state = State::Header;
                }
            }
        }
    }
}

/// (feature `write`) A gzip member written to `W` as its data comes (no name, the time 0, as `gzip -n` writes),
/// closed by [`GzEncoder::finish`].
#[cfg(feature = "write")]
pub struct GzEncoder<W: io::Write> {
    deflate: crate::deflate::Deflate<W>,
    crc: Crc32,
    length: u32,
}

#[cfg(feature = "write")]
impl<W: io::Write> GzEncoder<W> {
    /// The member at `level` (0, stored, to 9; 6 gzip's default).
    pub fn new(mut out: W, level: u32) -> io::Result<GzEncoder<W>> {
        let level = level.min(9) as u8;
        let extra = match level {
            9 => 2,
            0 | 1 => 4,
            _ => 0,
        };
        // (made on Unix)
        out.write_all(&[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, extra, 3])?;
        Ok(GzEncoder { deflate: crate::deflate::Deflate::new(out, level), crc: Crc32::new(), length: 0 })
    }

    /// The member closed (its CRC-32 and length) and `W` given back.
    pub fn finish(self) -> io::Result<W> {
        let (mut out, _) = self.deflate.finish()?;
        out.write_all(&self.crc.value().to_le_bytes())?;
        out.write_all(&self.length.to_le_bytes())?;
        out.flush()?;
        Ok(out)
    }
}

#[cfg(feature = "write")]
impl<W: io::Write> io::Write for GzEncoder<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.deflate.write_all(data)?;
        self.crc.update(data);
        self.length = self.length.wrapping_add(data.len() as u32);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.deflate.flush()
    }
}

/// The length of a member's header (its fixed 10 bytes and the optional fields its flags say).
fn header_length(m: &[u8]) -> Result<usize, Error> {
    let short = || Error::Malformed("gzip: a header cut short".into());
    const FHCRC: u8 = 2;
    const FEXTRA: u8 = 4;
    const FNAME: u8 = 8;
    const FCOMMENT: u8 = 16;
    let flags = *m.get(3).ok_or_else(short)?;
    if flags & 0xE0 != 0 {
        return Err(Error::Malformed("gzip: reserved header flags set".into()));
    }
    let mut at = 10;
    if m.len() < at {
        return Err(short());
    }
    if flags & FEXTRA != 0 {
        let len = m.get(at..at + 2).ok_or_else(short)?;
        at += 2 + usize::from(u16::from_le_bytes([len[0], len[1]]));
    }
    for field in [FNAME, FCOMMENT] {
        if flags & field != 0 {
            let end = m.get(at..).and_then(|r| r.iter().position(|&b| b == 0)).ok_or_else(short)?;
            at += end + 1;
        }
    }
    if flags & FHCRC != 0 {
        let crc = m.get(at..at + 2).ok_or_else(short)?;
        if u16::from_le_bytes([crc[0], crc[1]]) != crc32(&m[..at]) as u16 {
            return Err(Error::Malformed("gzip: the header's CRC is wrong".into()));
        }
        at += 2;
    }
    if at > m.len() {
        return Err(short());
    }
    Ok(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A member as `gzip` writes one: its header with the flags and fields given, then the deflated data.
    fn member(data: &[u8], flags: u8, fields: &[u8]) -> Vec<u8> {
        let mut out = vec![0x1f, 0x8b, 8, flags, 0, 0, 0, 0, 0, 3];
        out.extend_from_slice(fields);
        if flags & 2 != 0 {
            out.extend_from_slice(&(crc32(&out) as u16).to_le_bytes());
        }
        out.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(data, 6));
        out.extend_from_slice(&crc32(data).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out
    }

    #[test]
    fn members_and_their_fields_are_read() {
        assert_eq!(decompress(&member(b"hello", 0, b""), 100).unwrap(), b"hello");
        let fields = [&[3, 0, 1, 2, 3][..], b"name.txt\0", b"a comment\0"].concat();
        assert_eq!(decompress(&member(b"hello", 4 | 8 | 16 | 2, &fields), 100).unwrap(), b"hello");
        let mut two = member(b"one ", 8, b"a\0");
        two.extend_from_slice(&member(b"two", 0, b""));
        two.extend_from_slice(&[0; 7]);
        assert_eq!(decompress(&two, 100).unwrap(), b"one two");
        assert_eq!(decompress(&member(b"", 0, b""), 0).unwrap(), b"");
    }

    #[test]
    fn streams_decode_as_memory_does() {
        let mut two = member(b"one ", 8 | 2, b"a\0");
        two.extend_from_slice(&member(&[9; 100_000], 4 | 16, &[2, 0, 7, 7, b'c', 0]));
        two.extend_from_slice(&[0; 3]);
        let mut out = Vec::new();
        GzDecoder::new(&two[..]).read_to_end(&mut out).unwrap();
        assert_eq!(out, decompress(&two, 200_000).unwrap());
        for bad in [&two[..two.len() - 12], &[0x1f, 0x8b, 8, 0][..], b"", b"PK"] {
            let err = GzDecoder::new(bad).read_to_end(&mut Vec::new()).unwrap_err();
            assert!(matches!(crate::from_io(err), Error::Malformed(_)));
        }
        let mut crc = member(b"x", 0, b"");
        let n = crc.len();
        crc[n - 8] ^= 1;
        assert!(GzDecoder::new(&crc[..]).read_to_end(&mut Vec::new()).is_err());
    }

    #[cfg(feature = "write")]
    #[test]
    fn what_is_encoded_decodes() {
        use std::io::Write;
        let data: Vec<u8> = (0..100_000u32).map(|i| (i % 97) as u8).collect();
        let mut e = GzEncoder::new(Vec::new(), 6).unwrap();
        e.write_all(&data[..5]).unwrap();
        e.write_all(&data[5..]).unwrap();
        let gz = e.finish().unwrap();
        assert_eq!(decompress(&gz, data.len()).unwrap(), data);
    }

    #[test]
    fn damage_and_excess_are_refused() {
        let good = member(&[5; 1000], 0, b"");
        assert!(matches!(decompress(&good, 999), Err(Error::TooLarge(_))));
        assert!(matches!(decompress(&good[..good.len() - 3], 1000), Err(Error::Malformed(_))));
        assert!(matches!(decompress(&good[..good.len() / 2], 1000), Err(Error::Malformed(_))));
        let mut crc = good.clone();
        let n = crc.len();
        crc[n - 8] ^= 1;
        assert!(matches!(decompress(&crc, 1000), Err(Error::Malformed(_))));
        let mut length = good.clone();
        length[n - 1] ^= 1;
        assert!(matches!(decompress(&length, 1000), Err(Error::Malformed(_))));
        let mut header = member(b"x", 2, b"");
        header[4] ^= 1;
        assert!(matches!(decompress(&header, 10), Err(Error::Malformed(_))));
        let mut reserved = good.clone();
        reserved[3] = 0x20;
        assert!(matches!(decompress(&reserved, 1000), Err(Error::Malformed(_))));
        let mut trailing = good.clone();
        trailing.extend_from_slice(b"junk");
        assert!(matches!(decompress(&trailing, 1000), Err(Error::Malformed(_))));
        assert!(matches!(decompress(b"PK\x03\x04", 10), Err(Error::Malformed(_))));
        // (the limit is the whole stream's: two members of 600)
        let mut both = member(&[1; 600], 0, b"");
        both.extend_from_slice(&member(&[2; 600], 0, b""));
        assert!(matches!(decompress(&both, 1000), Err(Error::TooLarge(_))));
    }
}
