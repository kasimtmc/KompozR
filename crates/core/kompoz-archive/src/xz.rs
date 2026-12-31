//! (feature `xz`) The .xz format (the xz-file-format specification, 1.2): its container KompozR's own — streams one
//! after the other with their padding, each one's header and footer, blocks with their headers, filters, sizes and
//! checks (none, CRC-32, CRC-64, SHA-256), the index checked against the blocks read — and its filters lzma-rust2's
//! (pure Rust): LZMA2, and the delta and BCJ ones before it (x86, PowerPC, IA-64, ARM, ARM-Thumb, SPARC, ARM64,
//! RISC-V). Decoded as a stream ([`XzDecoder`]), the dictionary a block asks for limited (by default 128 MiB, more
//! than `xz -9e`'s 64 MiB) rather than given the memory; (feature `write`) [`XzEncoder`] writes one block of LZMA2,
//! its check CRC-64, as `xz` does.

use std::io::{self, BufRead, BufReader, Read};

use lzma_rust2::Lzma2Reader;
use lzma_rust2::filter::bcj::BcjReader;
use lzma_rust2::filter::delta::DeltaReader;

use crate::{Crc32, Error, to_io};

const MAGIC: [u8; 6] = [0xFD, b'7', b'z', b'X', b'Z', 0];
const FOOTER_MAGIC: [u8; 2] = *b"YZ";
/// The dictionary's default limit: a block asking for more is refused.
pub const DEFAULT_DICTIONARY_LIMIT: u64 = 128 << 20;

/// Whether `data` starts as an xz stream does.
pub fn is_xz(data: &[u8]) -> bool {
    data.starts_with(&MAGIC)
}

fn damaged(why: impl Into<String>) -> io::Error {
    to_io(Error::Malformed(format!("xz: {}", why.into())))
}

/// CRC-64 (ECMA-182, as xz's check type 4 is).
#[derive(Clone, Copy)]
struct Crc64(u64);

const CRC64_TABLE: [u64; 256] = {
    let mut table = [0u64; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u64;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xC96C_5795_D787_0F42 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
};

impl Crc64 {
    fn new() -> Crc64 {
        Crc64(!0)
    }

    fn update(&mut self, data: &[u8]) {
        self.0 = data.iter().fold(self.0, |c, &b| CRC64_TABLE[((c ^ u64::from(b)) & 0xFF) as usize] ^ (c >> 8));
    }

    fn value(&self) -> u64 {
        !self.0
    }
}

/// A block's check, taken as its data is decoded.
enum Check {
    None,
    Crc32(Crc32),
    Crc64(Crc64),
    Sha256(Box<kompoz_crypto::sha256::Sha256>),
    /// A check type this doesn't compute: its size, skipped.
    Other(usize),
}

impl Check {
    fn of(kind: u8) -> Check {
        match kind {
            0 => Check::None,
            1 => Check::Crc32(Crc32::new()),
            4 => Check::Crc64(Crc64::new()),
            10 => Check::Sha256(Box::new(kompoz_crypto::sha256::Sha256::new())),
            k => Check::Other([0, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64][usize::from(k & 15)]),
        }
    }

    fn size(&self) -> usize {
        match self {
            Check::None => 0,
            Check::Crc32(_) => 4,
            Check::Crc64(_) => 8,
            Check::Sha256(_) => 32,
            Check::Other(n) => *n,
        }
    }

    fn update(&mut self, data: &[u8]) {
        match self {
            Check::Crc32(c) => c.update(data),
            Check::Crc64(c) => c.update(data),
            Check::Sha256(c) => c.update(data),
            Check::None | Check::Other(_) => {}
        }
    }

    /// Whether `stored` is the check of what was decoded.
    fn matches(self, stored: &[u8]) -> bool {
        match self {
            Check::None | Check::Other(_) => true,
            Check::Crc32(c) => stored == c.value().to_le_bytes(),
            Check::Crc64(c) => stored == c.value().to_le_bytes(),
            Check::Sha256(c) => stored == c.digest(),
        }
    }
}

/// The input read: the bytes taken from it counted, at most `limit` of them (a block's declared compressed size).
struct Counting<R> {
    inner: R,
    count: u64,
    limit: u64,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let room = self.limit.saturating_sub(self.count);
        if room == 0 {
            return Err(damaged("a block's data past its compressed size"));
        }
        let n = buf.len().min(room.min(usize::MAX as u64) as usize);
        let read = self.inner.read(&mut buf[..n])?;
        self.count += read as u64;
        Ok(read)
    }
}

/// A block's filters, LZMA2 last: what decodes it.
enum Chain<R: Read> {
    Lzma2(Box<Lzma2Reader<Counting<R>>>),
    Delta(Box<DeltaReader<Chain<R>>>),
    Bcj(Box<BcjReader<Chain<R>>>),
}

impl<R: Read> Read for Chain<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Chain::Lzma2(r) => r.read(buf),
            Chain::Delta(r) => r.read(buf),
            Chain::Bcj(r) => r.read(buf),
        }
    }
}

impl<R: Read> Chain<R> {
    fn into_counting(self) -> Counting<R> {
        match self {
            Chain::Lzma2(r) => r.into_inner(),
            Chain::Delta(r) => r.into_inner().into_counting(),
            Chain::Bcj(r) => r.into_inner().into_counting(),
        }
    }
}

/// A filter of a block's header: its id and properties.
struct Filter {
    id: u64,
    properties: Vec<u8>,
}

/// An xz stream (or several) decoded as it is read (a damaged one an error of kind `InvalidData` holding the
/// [`Error`]: [`crate::from_io`] gives it back).
pub struct XzDecoder<R: Read> {
    /// The input, between blocks; in the block's chain while one is read.
    input: Option<BufReader<R>>,
    chain: Option<Chain<BufReader<R>>>,
    dictionary_limit: u64,
    state: Stream,
}

/// Where in the streams it is.
enum Stream {
    /// Before a stream's header (`first`: the input's first).
    Start {
        first: bool,
    },
    /// Between blocks: the stream's check type, and each block's unpadded and uncompressed sizes so far.
    Blocks {
        check: u8,
        header_crc: [u8; 4],
        records: Vec<(u64, u64)>,
    },
    /// In a block.
    Block {
        check: u8,
        header_crc: [u8; 4],
        records: Vec<(u64, u64)>,
        block: BlockState,
    },
    Ended,
}

struct BlockState {
    header_size: u64,
    compressed: Option<u64>,
    uncompressed: Option<u64>,
    decoded: u64,
    check: Check,
}

/// A variable-length integer (xz's multibyte integer: 7 bits a byte, at most 9 bytes).
fn vli(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for i in 0..9 {
        let b = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(b & 0x7F) << (7 * i);
        if b & 0x80 == 0 {
            // (the shortest form only, as xz requires)
            return (b != 0 || i == 0).then_some(value);
        }
    }
    None
}

/// LZMA2's dictionary size from its properties byte.
fn dictionary_size(byte: u8) -> Option<u64> {
    match byte {
        0..=39 => Some(u64::from(2 | (byte & 1)) << (byte / 2 + 11)),
        40 => Some(u64::from(u32::MAX)),
        _ => None,
    }
}

impl<R: Read> XzDecoder<R> {
    /// The decoder of `input`, the dictionary limited to [`DEFAULT_DICTIONARY_LIMIT`].
    pub fn new(input: R) -> XzDecoder<R> {
        XzDecoder {
            input: Some(BufReader::new(input)),
            chain: None,
            dictionary_limit: DEFAULT_DICTIONARY_LIMIT,
            state: Stream::Start { first: true },
        }
    }

    /// The largest dictionary a block may ask for (what decoding it holds in memory).
    pub fn dictionary_limit(mut self, bytes: u64) -> XzDecoder<R> {
        self.dictionary_limit = bytes;
        self
    }

    fn input(&mut self) -> &mut BufReader<R> {
        self.input.as_mut().expect("the input, between blocks")
    }

    fn exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.input()
            .read_exact(buf)
            .map_err(|e| if e.kind() == io::ErrorKind::UnexpectedEof { damaged("cut short") } else { e })
    }

    /// A stream's header read: its check type and its flags' CRC (the footer's is the same); `None` at the input's
    /// end (after stream padding, in fours).
    fn stream_header(&mut self, first: bool) -> io::Result<Option<(u8, [u8; 4])>> {
        // (stream padding: zeros, a multiple of four, before a stream or at the end)
        let mut zeros = 0u64;
        loop {
            let available = self.input().fill_buf()?;
            if available.is_empty() {
                if first && zeros == 0 {
                    return Err(damaged("an empty stream"));
                }
                if !zeros.is_multiple_of(4) {
                    return Err(damaged("stream padding that isn't a multiple of four bytes"));
                }
                return Ok(None);
            }
            if available[0] != 0 || first {
                break;
            }
            let n = available.iter().take_while(|&&b| b == 0).count();
            self.input().consume(n);
            zeros += n as u64;
        }
        if !zeros.is_multiple_of(4) {
            return Err(damaged("stream padding that isn't a multiple of four bytes"));
        }
        let mut header = [0u8; 12];
        self.exact(&mut header)?;
        if header[..6] != MAGIC {
            return Err(damaged(if first { "not an xz stream" } else { "data after the last stream" }));
        }
        if header[6] != 0 || header[7] & 0xF0 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                Error::Unsupported("xz: stream flags this doesn't know".into()),
            ));
        }
        let mut crc = Crc32::new();
        crc.update(&header[6..8]);
        if crc.value().to_le_bytes() != header[8..12] {
            return Err(damaged("the stream header's CRC-32 is wrong"));
        }
        Ok(Some((header[7], header[8..12].try_into().unwrap())))
    }

    /// The next block's header read, its filters' chain made; `false` where the index came instead (it and the
    /// footer read and checked).
    fn block_header(
        &mut self,
        check: u8,
        header_crc: [u8; 4],
        records: &[(u64, u64)],
    ) -> io::Result<Option<BlockState>> {
        let mut size = [0u8; 1];
        self.exact(&mut size)?;
        if size[0] == 0 {
            self.index(header_crc, records)?;
            return Ok(None);
        }
        let header_size = (usize::from(size[0]) + 1) * 4;
        let mut header = vec![0u8; header_size];
        header[0] = size[0];
        self.exact(&mut header[1..])?;
        let mut crc = Crc32::new();
        crc.update(&header[..header_size - 4]);
        if crc.value().to_le_bytes() != header[header_size - 4..] {
            return Err(damaged("a block header's CRC-32 is wrong"));
        }
        let bad = || damaged("a damaged block header");
        let flags = header[1];
        if flags & 0x3C != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                Error::Unsupported("xz: block flags this doesn't know".into()),
            ));
        }
        let mut at = 2;
        let body = &header[..header_size - 4];
        let compressed = if flags & 0x40 != 0 { Some(vli(body, &mut at).ok_or_else(bad)?) } else { None };
        let uncompressed = if flags & 0x80 != 0 { Some(vli(body, &mut at).ok_or_else(bad)?) } else { None };
        let mut filters = Vec::new();
        for _ in 0..=(flags & 3) {
            let id = vli(body, &mut at).ok_or_else(bad)?;
            let len = vli(body, &mut at).ok_or_else(bad)? as usize;
            let properties = body.get(at..at + len).ok_or_else(bad)?.to_vec();
            at += len;
            filters.push(Filter { id, properties });
        }
        if body[at..].iter().any(|&b| b != 0) {
            return Err(bad());
        }
        let input = self.input.take().expect("the input");
        let counting = Counting { inner: input, count: 0, limit: compressed.unwrap_or(u64::MAX) };
        match self.filter_chain(filters, counting) {
            Ok(chain) => self.chain = Some(chain),
            Err((e, counting)) => {
                self.input = Some(counting.inner);
                return Err(e);
            }
        }
        Ok(Some(BlockState {
            header_size: header_size as u64,
            compressed,
            uncompressed,
            decoded: 0,
            check: Check::of(check),
        }))
    }

    /// The block's filters as a chain over `counting`, LZMA2 last (the error given with the input back).
    #[allow(clippy::type_complexity)]
    fn filter_chain(
        &self,
        filters: Vec<Filter>,
        counting: Counting<BufReader<R>>,
    ) -> Result<Chain<BufReader<R>>, (io::Error, Counting<BufReader<R>>)> {
        let unsupported =
            |what: String| io::Error::new(io::ErrorKind::InvalidData, Error::Unsupported(format!("xz: {what}")));
        let (last, before) = filters.split_last().expect("one filter at least");
        if last.id != 0x21 || before.iter().any(|f| f.id == 0x21) {
            return Err((unsupported("a filter chain not ending in LZMA2 alone".into()), counting));
        }
        let Some(dictionary) =
            last.properties.first().copied().filter(|_| last.properties.len() == 1).and_then(dictionary_size)
        else {
            return Err((damaged("LZMA2's properties are damaged"), counting));
        };
        if dictionary > self.dictionary_limit {
            let e = to_io(Error::TooLarge(format!(
                "xz: a block's dictionary of {dictionary} bytes, over the limit of {}",
                self.dictionary_limit
            )));
            return Err((e, counting));
        }
        for f in before {
            let ok = match f.id {
                0x03 => f.properties.len() == 1,
                0x04..=0x0B => f.properties.is_empty() || f.properties.len() == 4,
                id => return Err((unsupported(format!("a filter this doesn't read ({id:#x})")), counting)),
            };
            if !ok {
                return Err((damaged("a filter's properties are damaged"), counting));
            }
        }
        let mut chain = Chain::Lzma2(Box::new(Lzma2Reader::new(counting, dictionary as u32, None)));
        for f in before.iter().rev() {
            let start = if f.properties.len() == 4 {
                u32::from_le_bytes(f.properties[..4].try_into().unwrap()) as usize
            } else {
                0
            };
            chain = match f.id {
                0x03 => Chain::Delta(Box::new(DeltaReader::new(chain, usize::from(f.properties[0]) + 1))),
                0x04 => Chain::Bcj(Box::new(BcjReader::new_x86(chain, start))),
                0x05 => Chain::Bcj(Box::new(BcjReader::new_ppc(chain, start))),
                0x06 => Chain::Bcj(Box::new(BcjReader::new_ia64(chain, start))),
                0x07 => Chain::Bcj(Box::new(BcjReader::new_arm(chain, start))),
                0x08 => Chain::Bcj(Box::new(BcjReader::new_arm_thumb(chain, start))),
                0x09 => Chain::Bcj(Box::new(BcjReader::new_sparc(chain, start))),
                0x0A => Chain::Bcj(Box::new(BcjReader::new_arm64(chain, start))),
                _ => Chain::Bcj(Box::new(BcjReader::new_riscv(chain, start))),
            };
        }
        Ok(chain)
    }

    /// The block's end: its sizes, padding and check; its record kept for the index.
    fn end_block(&mut self, block: BlockState, records: &mut Vec<(u64, u64)>) -> io::Result<()> {
        let counting = self.chain.take().expect("a block's chain").into_counting();
        let compressed = counting.count;
        self.input = Some(counting.inner);
        if block.compressed.is_some_and(|c| c != compressed) || block.uncompressed.is_some_and(|u| u != block.decoded) {
            return Err(damaged("a block's sizes aren't its header's"));
        }
        let padding = (4 - (compressed % 4)) % 4;
        let mut pad = [0u8; 3];
        self.exact(&mut pad[..padding as usize])?;
        if pad.iter().any(|&b| b != 0) {
            return Err(damaged("a block's padding isn't zeros"));
        }
        let mut stored = vec![0u8; block.check.size()];
        self.exact(&mut stored)?;
        let unpadded = block.header_size + compressed + stored.len() as u64;
        if !block.check.matches(&stored) {
            return Err(damaged("a block's check is wrong"));
        }
        records.push((unpadded, block.decoded));
        Ok(())
    }

    /// The index (its indicator read) and the footer, checked against the blocks read.
    fn index(&mut self, header_crc: [u8; 4], records: &[(u64, u64)]) -> io::Result<()> {
        let mut crc = Crc32::new();
        crc.update(&[0]);
        let mut size = 1u64;
        fn byte<R: Read>(this: &mut XzDecoder<R>, crc: &mut Crc32, size: &mut u64) -> io::Result<u8> {
            let mut b = [0u8; 1];
            this.exact(&mut b)?;
            crc.update(&b);
            *size += 1;
            Ok(b[0])
        }
        fn read_vli<R: Read>(this: &mut XzDecoder<R>, crc: &mut Crc32, size: &mut u64) -> io::Result<u64> {
            let mut value = 0u64;
            for i in 0..9 {
                let b = byte(this, crc, size)?;
                value |= u64::from(b & 0x7F) << (7 * i);
                if b & 0x80 == 0 {
                    if b == 0 && i > 0 {
                        break;
                    }
                    return Ok(value);
                }
            }
            Err(damaged("a damaged index"))
        }
        let count = read_vli(self, &mut crc, &mut size)?;
        if count != records.len() as u64 {
            return Err(damaged("the index doesn't list the blocks read"));
        }
        for &(unpadded, uncompressed) in records {
            if read_vli(self, &mut crc, &mut size)? != unpadded || read_vli(self, &mut crc, &mut size)? != uncompressed
            {
                return Err(damaged("the index doesn't list the blocks read"));
            }
        }
        while !size.is_multiple_of(4) {
            if byte(self, &mut crc, &mut size)? != 0 {
                return Err(damaged("the index's padding isn't zeros"));
            }
        }
        let mut stored = [0u8; 4];
        self.exact(&mut stored)?;
        if stored != crc.value().to_le_bytes() {
            return Err(damaged("the index's CRC-32 is wrong"));
        }
        let mut footer = [0u8; 12];
        self.exact(&mut footer)?;
        let mut footer_crc = Crc32::new();
        footer_crc.update(&footer[4..10]);
        if footer_crc.value().to_le_bytes() != footer[..4] || footer[10..] != FOOTER_MAGIC {
            return Err(damaged("a damaged stream footer"));
        }
        let backward = (u64::from(u32::from_le_bytes(footer[4..8].try_into().unwrap())) + 1) * 4;
        let mut flags_crc = Crc32::new();
        flags_crc.update(&footer[8..10]);
        if backward != size + 4 || flags_crc.value().to_le_bytes() != header_crc {
            return Err(damaged("the stream footer isn't its header's or its index's"));
        }
        Ok(())
    }
}

impl<R: Read> Read for XzDecoder<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            match std::mem::replace(&mut self.state, Stream::Ended) {
                Stream::Ended => return Ok(0),
                Stream::Start { first } => {
                    if let Some((check, header_crc)) = self.stream_header(first)? {
                        self.state = Stream::Blocks { check, header_crc, records: Vec::new() };
                    }
                }
                Stream::Blocks { check, header_crc, records } => {
                    match self.block_header(check, header_crc, &records)? {
                        Some(block) => self.state = Stream::Block { check, header_crc, records, block },
                        None => self.state = Stream::Start { first: false },
                    }
                }
                Stream::Block { check, header_crc, mut records, mut block } => {
                    let n = self.chain.as_mut().expect("a block's chain").read(buf)?;
                    if n > 0 {
                        block.check.update(&buf[..n]);
                        block.decoded += n as u64;
                        if block.uncompressed.is_some_and(|u| block.decoded > u) {
                            return Err(damaged("a block decoding past its uncompressed size"));
                        }
                        self.state = Stream::Block { check, header_crc, records, block };
                        return Ok(n);
                    }
                    self.end_block(block, &mut records)?;
                    self.state = Stream::Blocks { check, header_crc, records };
                }
            }
        }
    }
}

/// `data` (xz streams) decoded: at most `limit` bytes ([`Error::TooLarge`] past it), the dictionary limited to
/// [`DEFAULT_DICTIONARY_LIMIT`].
pub fn decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let read = XzDecoder::new(data).take(limit as u64 + 1).read_to_end(&mut out).map_err(crate::from_io)?;
    if read > limit {
        return Err(Error::TooLarge(format!("xz: more than {limit} bytes decompressed")));
    }
    Ok(out)
}

/// (feature `write`) An xz stream written to `W` as its data comes: one block of LZMA2 at a preset's settings
/// (`xz -0` to `-9`), its check CRC-64; closed by [`XzEncoder::finish`].
#[cfg(feature = "write")]
pub struct XzEncoder<W: io::Write> {
    writer: Option<lzma_rust2::Lzma2Writer<CountingWrite<W>>>,
    header_size: u64,
    crc: Crc64,
    size: u64,
}

#[cfg(feature = "write")]
struct CountingWrite<W> {
    inner: W,
    count: u64,
}

#[cfg(feature = "write")]
impl<W: io::Write> io::Write for CountingWrite<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.count += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(feature = "write")]
fn crc32_of(data: &[u8]) -> [u8; 4] {
    crate::crc32(data).to_le_bytes()
}

#[cfg(feature = "write")]
impl<W: io::Write> XzEncoder<W> {
    /// The stream at `preset` (0 to 9; 6 xz's default).
    pub fn new(mut out: W, preset: u32) -> io::Result<XzEncoder<W>> {
        let options = lzma_rust2::Lzma2Options::with_preset(preset.min(9));
        let dictionary = u64::from(options.lzma_options.dict_size);
        // (the stream's header: no flags but its check, CRC-64)
        let flags = [0u8, 4];
        let mut header = MAGIC.to_vec();
        header.extend_from_slice(&flags);
        header.extend_from_slice(&crc32_of(&flags));
        out.write_all(&header)?;
        // (the block's header: one filter, LZMA2, its dictionary's byte; no sizes, so it is written as it comes)
        let byte = (0..=40u8).find(|&b| dictionary_size(b).is_some_and(|d| d >= dictionary)).unwrap();
        let mut block = vec![0u8, 0, 0x21, 1, byte];
        block.resize(8, 0);
        block[0] = (block.len() as u8 + 4) / 4 - 1;
        let crc = crc32_of(&block);
        block.extend_from_slice(&crc);
        out.write_all(&block)?;
        let writer = lzma_rust2::Lzma2Writer::new(CountingWrite { inner: out, count: 0 }, options);
        Ok(XzEncoder { writer: Some(writer), header_size: block.len() as u64, crc: Crc64::new(), size: 0 })
    }

    /// The stream closed (the block's padding and check, the index, the footer) and `W` given back.
    pub fn finish(mut self) -> io::Result<W> {
        let counting = self.writer.take().unwrap().finish()?;
        let (mut out, compressed) = (counting.inner, counting.count);
        out.write_all(&[0u8; 3][..((4 - compressed % 4) % 4) as usize])?;
        out.write_all(&self.crc.value().to_le_bytes())?;
        let unpadded = self.header_size + compressed + 8;
        let mut index = vec![0u8, 1];
        for mut v in [unpadded, self.size] {
            loop {
                let b = (v & 0x7F) as u8;
                v >>= 7;
                if v == 0 {
                    index.push(b);
                    break;
                }
                index.push(b | 0x80);
            }
        }
        while index.len() % 4 != 0 {
            index.push(0);
        }
        let crc = crc32_of(&index);
        index.extend_from_slice(&crc);
        out.write_all(&index)?;
        let mut footer = ((index.len() / 4 - 1) as u32).to_le_bytes().to_vec();
        footer.extend_from_slice(&[0, 4]);
        let crc = crc32_of(&footer);
        out.write_all(&crc)?;
        out.write_all(&footer)?;
        out.write_all(&FOOTER_MAGIC)?;
        out.flush()?;
        Ok(out)
    }
}

#[cfg(feature = "write")]
impl<W: io::Write> io::Write for XzEncoder<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.writer.as_mut().unwrap().write_all(data)?;
        self.crc.update(data);
        self.size += data.len() as u64;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// `data` as one xz stream at `preset` (0 to 9).
#[cfg(feature = "write")]
pub fn compress(data: &[u8], preset: u32) -> Vec<u8> {
    use std::io::Write;
    let mut e = XzEncoder::new(Vec::new(), preset).expect("writing to memory");
    e.write_all(data).expect("writing to memory");
    e.finish().expect("writing to memory")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc64_is_ecma_182s() {
        let mut c = Crc64::new();
        c.update(b"123456789");
        assert_eq!(c.value(), 0x995D_C9BB_DF19_39FA);
    }

    #[test]
    fn integers_and_dictionaries_are_read() {
        let mut at = 0;
        assert_eq!(vli(&[0x80, 0x01, 0x05], &mut at), Some(128));
        assert_eq!(vli(&[0x80, 0x01, 0x05], &mut at), Some(5));
        assert_eq!(vli(&[0x80, 0x00], &mut 0), None);
        assert_eq!(dictionary_size(0), Some(4096));
        assert_eq!(dictionary_size(1), Some(6144));
        assert_eq!(dictionary_size(22), Some(8 << 20));
        assert_eq!(dictionary_size(41), None);
    }

    use crate::testdata::{corpus, fixture, input, noise, run, tool};
    use std::io::Read;

    fn decode(data: &[u8]) -> Result<Vec<u8>, Error> {
        decompress(data, 1 << 30)
    }

    #[test]
    fn the_reference_files_decode() {
        for (file, what) in [
            ("text-6", "text"),
            ("short-0", "short"),
            ("short-9e", "short"),
            ("short-sha256", "short"),
            ("short-crc32", "short"),
            ("short-none", "short"),
            ("short-blocks", "short"),
            ("short-x86", "short"),
            ("short-delta", "short"),
            ("noise", "noise"),
            ("mixed", "mixed"),
            ("empty", "empty"),
        ] {
            let data = fixture(&format!("xz/{file}.xz"));
            assert!(is_xz(&data), "{file}");
            assert!(decode(&data).unwrap() == input(what), "{file}");
        }
        // (two streams, stream padding after each)
        assert!(decode(&fixture("xz/streams.xz")).unwrap() == [input("small"), corpus(20_000, 6)].concat());
    }

    #[test]
    fn a_stream_decodes_as_it_is_read_in_small_pieces() {
        let data = fixture("xz/short-blocks.xz");
        let mut decoder = XzDecoder::new(&data[..]);
        let (mut out, mut piece) = (Vec::new(), [0u8; 333]);
        loop {
            let n = decoder.read(&mut piece).unwrap();
            if n == 0 {
                break;
            }
            out.extend_from_slice(&piece[..n]);
        }
        assert!(out == input("short"));
    }

    #[test]
    fn damage_is_found() {
        for file in ["short-sha256", "short-crc32", "text-6", "short-blocks"] {
            let data = fixture(&format!("xz/{file}.xz"));
            // (cut short; its footer, its index, its check changed)
            assert!(decode(&data[..data.len() - 1]).is_err(), "{file}");
            for back in [2, 13, 20] {
                let mut bad = data.clone();
                let at = bad.len() - back;
                bad[at] ^= 1;
                assert!(decode(&bad).is_err(), "{file} at -{back}");
            }
            for at in (12..data.len()).step_by(101) {
                let mut bad = data.clone();
                bad[at] ^= 0x5A;
                let _ = decode(&bad);
            }
        }
        // (bytes after the last stream that aren't padding)
        let mut extra = fixture("xz/short-0.xz");
        extra.extend_from_slice(&[0, 0, 0, 1]);
        assert!(decode(&extra).is_err());
        assert!(matches!(decompress(&fixture("xz/text-6.xz"), 1000), Err(Error::TooLarge(_))));
    }

    #[test]
    fn a_dictionary_past_the_limit_is_refused() {
        // (`xz -9e`: a 64 MiB dictionary)
        let data = fixture("xz/short-9e.xz");
        let refused = XzDecoder::new(&data[..]).dictionary_limit(1 << 20).read_to_end(&mut Vec::new());
        assert!(matches!(crate::from_io(refused.unwrap_err()), Error::TooLarge(_)));
    }

    #[cfg(feature = "write")]
    fn inputs() -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("text", input("text")),
            ("mixed", input("mixed")),
            ("noise", noise(100_000, 9)),
            ("small", input("small")),
            ("empty", Vec::new()),
        ]
    }

    #[cfg(feature = "write")]
    #[test]
    fn what_is_encoded_decodes() {
        for preset in [0, 6] {
            for (name, data) in inputs() {
                assert!(decode(&compress(&data, preset)).unwrap() == data, "{name} at {preset}");
            }
        }
        use std::io::Write;
        let data = input("mixed");
        let mut encoder = XzEncoder::new(Vec::new(), 3).unwrap();
        for piece in data.chunks(999) {
            encoder.write_all(piece).unwrap();
        }
        assert!(decode(&encoder.finish().unwrap()).unwrap() == data);
    }

    #[cfg(feature = "write")]
    #[test]
    fn the_system_xz_reads_what_is_encoded() {
        let Some(xz) = tool("xz") else {
            eprintln!("(no xz installed: not checked)");
            return;
        };
        for (name, data) in inputs() {
            let stream = compress(&data, 6);
            assert!(run(&xz, &["-d", "-c"], &stream) == data, "{name}");
            // (its own test: the index and checks right)
            run(&xz, &["-t"], &stream);
        }
    }
}
