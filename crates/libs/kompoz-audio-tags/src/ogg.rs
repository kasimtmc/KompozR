//! Ogg Vorbis and Opus: the first logical stream's comment header (Vorbis' second packet, Opus' `OpusTags`), its
//! pictures as `METADATA_BLOCK_PICTURE` comments; the length from the last page's granule position, the rate and
//! channels from the identification header.
//!
//! Written in place where the new header packets fill the pages the old ones did, padded to them (zeros after
//! the comments: after Vorbis' framing bit, Opus' padding); else laid out on pages of their own, the audio's pages
//! after them moved, and numbered anew where the headers take another number of pages (their checksums made
//! again).

use crate::error::{Result, TagError};
use crate::io::{Plan, Src, TagFileDyn};
use crate::model::{AudioFormat, Edits};
use crate::vorbis::{self, Comments};
use crate::{Mode, Parsed};
use std::io::{SeekFrom, Write};

/// The padding a comment header is given when it must grow: room for later edits.
const NEW_PADDING: usize = 1024;

static CRC: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut r = (i as u32) << 24;
        let mut k = 0;
        while k < 8 {
            r = if r & 0x8000_0000 != 0 { (r << 1) ^ 0x04C1_1DB7 } else { r << 1 };
            k += 1;
        }
        t[i] = r;
        i += 1;
    }
    t
};

/// Ogg's checksum of a page (its checksum's field read as zeros).
fn crc(page: &[u8]) -> u32 {
    let mut c = 0u32;
    for (i, &b) in page.iter().enumerate() {
        let b = if (22..26).contains(&i) { 0 } else { b };
        c = (c << 8) ^ CRC[((c >> 24) as u8 ^ b) as usize];
    }
    c
}

/// A page's header: where it is, its stream, number, flags, lacing values and whole length.
#[derive(Clone, Debug)]
struct Page {
    at: u64,
    flags: u8,
    serial: u32,
    seq: u32,
    lacing: Vec<u8>,
    len: u64,
}

fn page_at(src: &mut Src<'_>, at: u64) -> Result<Page> {
    let h = src.read(at, 27)?;
    if &h[..4] != b"OggS" || h[4] != 0 {
        return Err(TagError::malformed(format!("no Ogg page at {at}")));
    }
    let n = u64::from(h[26]);
    let lacing = src.read(at + 27, n)?;
    let body: u64 = lacing.iter().map(|&l| u64::from(l)).sum();
    let len = 27 + n + body;
    if at + len > src.len {
        return Err(TagError::malformed("an Ogg page past the file's end"));
    }
    Ok(Page {
        at,
        flags: h[5],
        serial: u32::from_le_bytes([h[14], h[15], h[16], h[17]]),
        seq: u32::from_le_bytes([h[18], h[19], h[20], h[21]]),
        lacing,
        len,
    })
}

/// The stream's kind and its header packets: where its first page is, the pages the comment (and setup) headers
/// are on, those packets, where the audio's pages start.
struct Headers {
    format: AudioFormat,
    serial: u32,
    id: Vec<u8>,
    /// The pages after the first up to the one the last header packet ends on.
    pages: Vec<Page>,
    /// The comment packet, and Vorbis' setup packet.
    packets: Vec<Vec<u8>>,
    audio: u64,
    /// Whether another stream's pages are among the header pages (a multiplexed file: not rewritten).
    interleaved: bool,
}

fn headers(src: &mut Src<'_>) -> Result<Headers> {
    let first = page_at(src, 0)?;
    if first.flags & 0x02 == 0 {
        return Err(TagError::malformed("the first Ogg page doesn't begin a stream"));
    }
    let id_len: u64 = first.lacing.iter().map(|&l| u64::from(l)).sum();
    let id = src.read(27 + first.lacing.len() as u64, id_len.min(64))?;
    let (format, wanted) = if id.starts_with(b"\x01vorbis") {
        (AudioFormat::OggVorbis, 2)
    } else if id.starts_with(b"OpusHead") {
        (AudioFormat::OggOpus, 1)
    } else if id.starts_with(b"\x7FFLAC") {
        return Err(TagError::unsupported("Ogg FLAC"));
    } else {
        return Err(TagError::UnknownFormat);
    };
    let serial = first.serial;
    let mut at = first.len;
    let mut pages = Vec::new();
    let mut packets: Vec<Vec<u8>> = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    let mut interleaved = false;
    while packets.len() < wanted {
        let p = page_at(src, at)?;
        at += p.len;
        if p.serial != serial {
            interleaved = true;
            continue;
        }
        let body = src.read(p.at + 27 + p.lacing.len() as u64, p.len - 27 - p.lacing.len() as u64)?;
        let mut off = 0usize;
        for &l in &p.lacing {
            current.extend_from_slice(&body[off..off + usize::from(l)]);
            off += usize::from(l);
            if l < 255 {
                packets.push(std::mem::take(&mut current));
            }
            if current.len() > 64 << 20 {
                return Err(TagError::unsupported("an Ogg header packet of more than 64 MiB"));
            }
        }
        pages.push(p);
        if packets.len() > wanted {
            return Err(TagError::unsupported("an Ogg stream whose audio starts on its last header page"));
        }
    }
    Ok(Headers { format, serial, id, pages, packets, audio: at, interleaved })
}

/// The comment packet's comments and what follows them (Opus' data to keep: its first byte's low bit set).
fn comments_of(format: AudioFormat, packet: &[u8]) -> Result<(Comments, Vec<u8>)> {
    let magic: &[u8] = if format == AudioFormat::OggOpus { b"OpusTags" } else { b"\x03vorbis" };
    if !packet.starts_with(magic) {
        return Err(TagError::malformed("the second Ogg packet isn't the comment header"));
    }
    let (c, end) = Comments::parse(&packet[magic.len()..])?;
    let rest = &packet[magic.len() + end..];
    let keep = if format == AudioFormat::OggOpus && rest.first().is_some_and(|b| b & 1 == 1) {
        rest.to_vec()
    } else {
        Vec::new()
    };
    Ok((c, keep))
}

fn comment_packet(format: AudioFormat, c: &Comments, keep: &[u8], padding: usize) -> Vec<u8> {
    let mut out = if format == AudioFormat::OggOpus { b"OpusTags".to_vec() } else { b"\x03vorbis".to_vec() };
    out.extend_from_slice(&c.to_bytes());
    if format == AudioFormat::OggVorbis {
        out.push(1);
    }
    out.extend_from_slice(keep);
    out.resize(out.len() + padding, 0);
    out
}

pub(crate) fn read(src: &mut Src<'_>) -> Result<Parsed> {
    let h = headers(src)?;
    let mut p = Parsed::new(h.format);
    let (c, _) = comments_of(h.format, &h.packets[0])?;
    let opus = h.format == AudioFormat::OggOpus;
    p.fields = c.fields(opus);
    p.pictures = vorbis::comment_pictures(&c);
    p.raw = c.raw();
    stream(src, &h, &mut p)?;
    Ok(p)
}

/// The stream's properties: its rate and channels from its identification header (Opus: decoded at 48 kHz); its
/// length from the last page's granule position over the rate (Opus' pre-skip left out); its bitrate the audio
/// pages' average over that (Vorbis' nominal bitrate where the length isn't known).
fn stream(src: &mut Src<'_>, h: &Headers, p: &mut Parsed) -> Result<()> {
    let (rate, skip, nominal) = if h.format == AudioFormat::OggOpus {
        if h.id.len() < 12 {
            return Ok(());
        }
        p.channels = crate::positive(u64::from(h.id[9]));
        (48000u64, u64::from(u16::from_le_bytes([h.id[10], h.id[11]])), None)
    } else {
        if h.id.len() < 16 {
            return Ok(());
        }
        p.channels = crate::positive(u64::from(h.id[11]));
        let nominal = h.id.get(20..24).and_then(|b| crate::positive(u64::from(u32::from_le_bytes(b.try_into().ok()?))));
        (u64::from(u32::from_le_bytes([h.id[12], h.id[13], h.id[14], h.id[15]])), 0, nominal.filter(|&n| n < 1 << 31))
    };
    p.sample_rate = crate::positive(rate);
    p.bitrate = nominal;
    if rate == 0 {
        return Ok(());
    }
    let Some(granule) = last_granule(src, h)? else { return Ok(()) };
    let samples = granule.saturating_sub(skip);
    p.duration_ms = i64::try_from(u128::from(samples) * 1000 / u128::from(rate)).ok();
    if let Some(b) = crate::average_bitrate(src.len - h.audio, samples, rate) {
        p.bitrate = Some(b);
    }
    Ok(())
}

/// The granule position of the stream's last page (none where no page of it after the headers has one).
fn last_granule(src: &mut Src<'_>, h: &Headers) -> Result<Option<u64>> {
    let start = src.len.saturating_sub(65536).max(h.audio);
    let tail = src.read_up_to(start, src.len - start)?;
    let mut i = tail.len().saturating_sub(27);
    loop {
        if tail[i..].starts_with(b"OggS") && i + 27 <= tail.len() {
            let serial = u32::from_le_bytes([tail[i + 14], tail[i + 15], tail[i + 16], tail[i + 17]]);
            let g = i64::from_le_bytes(tail[i + 6..i + 14].try_into().unwrap_or([0xFF; 8]));
            if serial == h.serial && g >= 0 {
                return Ok(Some(g as u64));
            }
        }
        if i == 0 {
            return Ok(None);
        }
        i -= 1;
    }
}

/// The lacing values of packets laid out on pages.
fn lacing_of(len: usize) -> usize {
    len / 255 + 1
}

/// Header packets laid out on `count` pages (none where they don't fit), from page number `seq`.
fn paginate(packets: &[Vec<u8>], serial: u32, seq: u32, count: usize) -> Option<Vec<u8>> {
    let mut lacing: Vec<(u8, usize)> = Vec::new(); // (value, packet)
    for (k, p) in packets.iter().enumerate() {
        let n = lacing_of(p.len());
        for i in 0..n {
            lacing.push((if i + 1 == n { (p.len() % 255) as u8 } else { 255 }, k));
        }
    }
    let total = lacing.len();
    if count == 0 || total < count || total > 255 * count {
        return None;
    }
    let mut out = Vec::new();
    let mut li = 0usize;
    let mut body_at = vec![0usize; packets.len()];
    let mut in_packet = false;
    for page in 0..count {
        let n = total / count + usize::from(page < total % count);
        let values = &lacing[li..li + n];
        li += n;
        let ends = values.iter().any(|(v, _)| *v < 255);
        let mut h = b"OggS\0".to_vec();
        h.push(if in_packet { 0x01 } else { 0 });
        let granule: u64 = if ends { 0 } else { u64::MAX };
        h.extend_from_slice(&granule.to_le_bytes());
        h.extend_from_slice(&serial.to_le_bytes());
        h.extend_from_slice(&seq.wrapping_add(page as u32).to_le_bytes());
        h.extend_from_slice(&[0; 4]);
        h.push(n as u8);
        h.extend(values.iter().map(|(v, _)| *v));
        for (v, k) in values {
            let len = usize::from(*v);
            h.extend_from_slice(&packets[*k][body_at[*k]..body_at[*k] + len]);
            body_at[*k] += len;
        }
        in_packet = values.last().is_some_and(|(v, _)| *v == 255);
        let c = crc(&h);
        h[22..26].copy_from_slice(&c.to_le_bytes());
        out.extend_from_slice(&h);
    }
    Some(out)
}

/// The least pages the packets take.
fn pages_needed(packets: &[Vec<u8>]) -> usize {
    packets.iter().map(|p| lacing_of(p.len())).sum::<usize>().div_ceil(255).max(1)
}

pub(crate) fn plan(src: &mut Src<'_>, edits: &Edits, _mode: Mode) -> Result<Plan> {
    let h = headers(src)?;
    if h.interleaved {
        return Err(TagError::unsupported("an Ogg file of several streams interleaved"));
    }
    let (mut c, keep) = comments_of(h.format, &h.packets[0])?;
    let old = c.clone();
    vorbis::apply_all(&mut c, edits, h.format == AudioFormat::OggOpus, true);
    let first_end = h.pages.first().map_or(h.audio, |p| p.at);
    let mut plan = Plan::default();
    plan.copy(0, first_end);
    if c == old {
        plan.copy(first_end, src.len - first_end);
        return Ok(plan);
    }
    let seq = h.pages.first().map_or(1, |p| p.seq);
    let old_pages = h.pages.len();
    let old_bytes = h.audio - first_end;
    let packets_with = |padding: usize| {
        let mut v = vec![comment_packet(h.format, &c, &keep, padding)];
        v.extend(h.packets.iter().skip(1).cloned());
        v
    };
    // (in place: padded to the old pages' bytes on as many pages; the padding can't be where Opus keeps data)
    if keep.is_empty() {
        let base = packets_with(0);
        let fixed: u64 = 27 * old_pages as u64;
        let mut padding = 0usize;
        loop {
            let lens: Vec<usize> =
                base.iter().enumerate().map(|(i, p)| p.len() + if i == 0 { padding } else { 0 }).collect();
            let total = fixed + lens.iter().map(|&l| (l + lacing_of(l)) as u64).sum::<u64>();
            if total >= old_bytes {
                if total == old_bytes
                    && let Some(pages) = paginate(&packets_with(padding), h.serial, seq, old_pages)
                {
                    plan.data(pages);
                    plan.copy(h.audio, src.len - h.audio);
                    return Ok(plan);
                }
                break;
            }
            // (jumps to near the end at once, then byte by byte: a lacing value comes every 255 bytes)
            let short = (old_bytes - total) as usize;
            padding += if short > 512 { short - 256 } else { 1 };
        }
    }
    let padding = if keep.is_empty() { NEW_PADDING } else { 0 };
    let packets = packets_with(padding);
    let count = pages_needed(&packets);
    let pages = paginate(&packets, h.serial, seq, count)
        .ok_or_else(|| TagError::unsupported("the Ogg header packets can't be laid out on pages"))?;
    plan.data(pages);
    let delta = (count as u32).wrapping_sub(old_pages as u32);
    plan.renumber(h.audio, src.len - h.audio, h.serial, delta);
    Ok(plan)
}

/// The pages `from..from + len` of `src` written to `out`, those of `serial` numbered `delta` more.
pub(crate) fn renumber_copy(
    src: &mut Src<'_>,
    from: u64,
    len: u64,
    serial: u32,
    delta: u32,
    out: &mut dyn Write,
) -> Result<()> {
    let end = from + len;
    let mut at = from;
    let io = |e: std::io::Error| TagError::Io(e.to_string());
    while at < end {
        let Ok(p) = page_at(src, at).map_err(|_| ()) else {
            // (not a page: the rest copied as it is)
            let mut done = at;
            while done < end {
                let n = (end - done).min(1 << 20);
                out.write_all(&src.read(done, n)?).map_err(io)?;
                done += n;
            }
            return Ok(());
        };
        let n = p.len.min(end - at);
        let mut page = src.read(at, n)?;
        if p.serial == serial && n == p.len {
            page[18..22].copy_from_slice(&p.seq.wrapping_add(delta).to_le_bytes());
            let c = crc(&page);
            page[22..26].copy_from_slice(&c.to_le_bytes());
        }
        out.write_all(&page).map_err(io)?;
        at += n;
    }
    Ok(())
}

/// The pages at `at..at + len` of the open file numbered anew in place (those of `serial`, `delta` more).
pub(crate) fn renumber_in_place(f: &mut dyn TagFileDyn, at: u64, len: u64, serial: u32, delta: u32) -> Result<()> {
    let end = at + len;
    let mut pos = at;
    while pos < end {
        let p = {
            let mut src = Src::new(f.as_read_seek())?;
            match page_at(&mut src, pos) {
                Ok(p) => p,
                Err(_) => return Ok(()),
            }
        };
        if p.serial == serial && pos + p.len <= end {
            let mut page = vec![0u8; p.len as usize];
            f.seek(SeekFrom::Start(pos))?;
            f.read_exact(&mut page)?;
            page[18..22].copy_from_slice(&p.seq.wrapping_add(delta).to_le_bytes());
            let c = crc(&page);
            page[22..26].copy_from_slice(&c.to_le_bytes());
            f.seek(SeekFrom::Start(pos))?;
            f.write_all(&page[..27]).map_err(|e| TagError::Io(e.to_string()))?;
        }
        pos += p.len;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_is_ogg_s() {
        // (a page's checksum over itself with its field zeroed: what libogg computes for this page)
        let mut page = b"OggS\0\x02\0\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x01\x01a".to_vec();
        let c = crc(&page);
        page[22..26].copy_from_slice(&c.to_le_bytes());
        assert_eq!(crc(&page), c, "the field is read as zeros");
        assert_ne!(c, 0);
    }

    #[test]
    fn packets_are_laid_out_on_as_many_pages_as_asked() {
        let packets = vec![vec![1u8; 600], vec![2u8; 300]];
        assert_eq!(pages_needed(&packets), 1);
        let one = paginate(&packets, 7, 1, 1).unwrap();
        assert_eq!(one.len(), 27 + 5 + 900);
        let three = paginate(&packets, 7, 1, 3).unwrap();
        assert_eq!(three.len(), 27 * 3 + 5 + 900);
        assert!(paginate(&packets, 7, 1, 6).is_none(), "more pages than lacing values");
    }
}
