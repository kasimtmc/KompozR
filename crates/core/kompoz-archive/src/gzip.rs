//! gzip (RFC 1952): its members read (one or several, one after the other, as `gzip -d` reads them), each one's
//! header parsed (its optional fields skipped, its header CRC checked where it has one), its deflate stream
//! inflated, its CRC-32 and length checked. The writer is [`crate::write::gzip`] (feature `write`).

use crate::{Error, crc32, inflate};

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
