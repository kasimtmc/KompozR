//! Xiph lacing: how Matroska's `CodecPrivate` (and KompozR's own configurations) keep Theora's and Vorbis's three
//! headers.

/// Xiph lacing (Matroska's Theora and Vorbis `CodecPrivate`): a count less one, the sizes of all but the last as
/// runs of 255 and a rest, then the packets.
pub fn xiph_unlace(data: &[u8]) -> Option<Vec<&[u8]>> {
    let count = usize::from(*data.first()?) + 1;
    let mut at = 1;
    let mut sizes = Vec::with_capacity(count);
    for _ in 1..count {
        let mut size = 0usize;
        loop {
            let b = *data.get(at)?;
            at += 1;
            size = size.checked_add(usize::from(b))?;
            if b != 255 {
                break;
            }
        }
        sizes.push(size);
    }
    let mut out = Vec::with_capacity(count);
    for size in sizes {
        out.push(data.get(at..at.checked_add(size)?)?);
        at += size;
    }
    out.push(data.get(at..)?);
    Some(out)
}

/// Packets put together with Xiph lacing (what [`xiph_unlace`] takes apart).
pub fn xiph_lace(packets: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![packets.len().saturating_sub(1) as u8];
    for p in &packets[..packets.len().saturating_sub(1)] {
        out.extend(std::iter::repeat_n(255u8, p.len() / 255));
        out.push((p.len() % 255) as u8);
    }
    for p in packets {
        out.extend_from_slice(p);
    }
    out
}
