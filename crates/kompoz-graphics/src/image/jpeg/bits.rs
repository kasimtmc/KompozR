//! A scan's bits and its Huffman codes.

use std::sync::OnceLock;

/// Where the next 0xFF byte at or after `from` is (the data's end if there is none).
fn find_ff(data: &[u8], from: usize) -> usize {
    let mut at = from.min(data.len());
    for chunk in data[at..].as_chunks::<32>().0 {
        // (The whole chunk looked at: the compiler makes it a vector compare.)
        if chunk.iter().fold(false, |found, &b| found | (b == 0xFF)) {
            break;
        }
        at += 32;
    }
    data[at..].iter().position(|&b| b == 0xFF).map_or(data.len(), |i| at + i)
}

/// The next marker at or after `from`: where what follows it starts, and its code (stuffed zeros and fill bytes
/// aren't markers).
pub(super) fn find_marker(data: &[u8], from: usize) -> Option<(usize, u8)> {
    let mut at = from;
    loop {
        at = find_ff(data, at) + 1;
        while *data.get(at)? == 0xFF {
            at += 1;
        }
        at += 1;
        let code = data[at - 1];
        if code != 0 {
            return Some((at, code));
        }
    }
}

/// The bits of a scan's entropy-coded data, its stuffing removed. At a marker or the data's end it gives zeros, and
/// knows if they were used ([`overran`](Bits::overran)).
#[derive(Clone, Copy)]
pub(super) struct Bits<'a> {
    data: &'a [u8],
    /// The next byte to take: never past a marker.
    pos: usize,
    /// No 0xFF before this one.
    plain: usize,
    /// The next bits, from the top: `count` of them, then some of the next byte's or zeros.
    buffer: u64,
    /// 63 at most.
    count: u32,
    /// How many zeros were given past the end.
    padding: u64,
}

impl<'a> Bits<'a> {
    pub(super) fn new(data: &'a [u8], pos: usize) -> Bits<'a> {
        Bits { data, pos, plain: find_ff(data, pos), buffer: 0, count: 0, padding: 0 }
    }

    pub(super) fn position(&self) -> usize {
        self.pos
    }

    /// Whether more bits were used than there are.
    #[inline(always)]
    pub(super) fn overran(&self) -> bool {
        self.padding > self.count as u64
    }

    /// Whether the next marker is a restart.
    pub(super) fn before_restart(&self) -> bool {
        matches!(find_marker(self.data, self.pos), Some((_, 0xD0..=0xD7)))
    }

    /// On from the next marker if it is a restart (its number not looked at, what is left before it skipped); false
    /// and nothing done if it isn't.
    pub(super) fn restart(&mut self) -> bool {
        match find_marker(self.data, self.pos) {
            Some((after, 0xD0..=0xD7)) => {
                *self = Bits::new(self.data, after);
                true
            }
            _ => false,
        }
    }

    /// At least 56 bits from now on.
    #[inline(always)]
    fn refill(&mut self) {
        if self.pos + 8 <= self.plain
            && let Some(next) = self.data.get(self.pos..).and_then(|rest| rest.first_chunk::<8>())
        {
            // As many whole bytes as fit are counted; the bits of one more that are in the buffer too come again
            // the next time, as the same bits.
            self.buffer |= u64::from_be_bytes(*next) >> self.count;
            self.pos += ((63 - self.count) >> 3) as usize;
            self.count |= 56;
        } else if self.count < 56 {
            *self = self.refill_by_bytes();
        }
    }

    /// Near a 0xFF or the end.
    #[cold]
    #[inline(never)]
    fn refill_by_bytes(mut self) -> Bits<'a> {
        while self.count < 56 {
            let byte = match (self.data.get(self.pos), self.data.get(self.pos + 1)) {
                (Some(0xFF), Some(0)) => {
                    self.pos += 2;
                    self.plain = find_ff(self.data, self.pos);
                    0xFF
                }
                (Some(0xFF) | None, _) => {
                    self.padding += (63 - self.count) as u64;
                    self.count = 63;
                    break;
                }
                (Some(&byte), _) => {
                    self.pos += 1;
                    byte
                }
            };
            self.buffer |= (byte as u64) << (56 - self.count);
            self.count += 8;
        }
        self
    }

    /// At least 32 bits from now on: a code and its value.
    #[inline(always)]
    fn ready(&mut self) {
        // (A branch rather than a refill every time: what comes next needn't wait for it.)
        if self.count < 32 {
            self.refill();
        }
    }

    #[inline(always)]
    fn skip(&mut self, n: u32) {
        self.buffer <<= n;
        self.count = self.count.wrapping_sub(n);
    }

    /// The next `n` bits (0 to 32), those a refill made sure of.
    #[inline(always)]
    fn take(&mut self, n: u32) -> u32 {
        let bits = (self.buffer >> 1 >> (63 - n)) as u32;
        self.skip(n);
        bits
    }

    /// One bit (a DC coefficient's later scan).
    pub(super) fn bit(&mut self) -> bool {
        self.ready();
        self.take(1) == 1
    }

    /// The next code, not passed yet; none for bits that are no code.
    #[inline(always)]
    fn code(&self, table: &Huffman) -> Option<Code> {
        let code = table.short[(self.buffer >> (64 - SHORT)) as usize];
        if code.0 != 0 { Some(code) } else { table.long((self.buffer >> 48) as usize) }
    }

    /// Past a code and its value's bits: the value (the standard's RECEIVE and EXTEND; 0 for no bits).
    #[inline(always)]
    fn value(&mut self, code: Code) -> i32 {
        let bits = self.buffer << code.length();
        self.skip(code.total());
        // A value whose first bit is 0 is the negative of its bits turned over. (Written so that the compiler makes no
        // branch of it, which would be mispredicted half the time.)
        let turned = !((bits as i64) >> 63);
        let magnitude = ((bits ^ turned as u64) >> 1 >> (63 - code.size())) as i32;
        (magnitude ^ turned as i32) - turned as i32
    }

    /// A block's DC coefficient's difference.
    #[inline(always)]
    pub(super) fn dc(&mut self, table: &Huffman) -> Option<i32> {
        self.ready();
        let code = self.code(table)?;
        Some(self.value(code))
    }

    /// A sequential block: its coefficients up to the zigzag position `last` put into `block` (all zeros before),
    /// dequantized, the others passed over. Where the last one put there is, plus one; none for a bad code.
    #[inline(never)]
    pub(super) fn block(
        &mut self,
        (dc, ac): (&Huffman, &Huffman),
        quantization: &[u16; 64],
        last: usize,
        prediction: &mut i32,
        block: &mut [i16; 64],
    ) -> Option<usize> {
        // (In a local: in registers.)
        let mut bits = *self;
        *prediction = prediction.wrapping_add(bits.dc(dc)?);
        block[0] = saturated(prediction.saturating_mul(quantization[0] as i32));
        let mut k = 1;
        let mut end = 1;
        while k <= last {
            bits.ready();
            let code = bits.code(ac)?;
            if code.size() != 0 {
                k += code.run();
                let value = bits.value(code);
                // (Past the end in damaged data: the last one.)
                let at = k.min(63);
                block[ZIGZAG[at] as usize & 63] = saturated(value * quantization[at] as i32);
                k += 1;
                end = k;
            } else {
                bits.skip(code.length());
                k += 16;
                if code.run() != 15 {
                    *self = bits;
                    return Some(end.min(64));
                }
            }
        }
        if k < 64 {
            bits.pass_over(ac, k)?;
        }
        *self = bits;
        Some(end.min(64))
    }

    /// The rest of a block from its coefficient `k` on, passed over: a few codes at a time.
    #[inline(always)]
    fn pass_over(&mut self, table: &Huffman, mut k: usize) -> Option<()> {
        let several = table.several();
        while k < 64 {
            self.refill();
            // (Each at most 12 bits: 48 of the 56.)
            for _ in 0..4 {
                let entry = several[(self.buffer >> (64 - SEVERAL)) as usize] as u32;
                let next = k + (entry >> 8 & 0x7F) as usize;
                let ends = entry & END != 0;
                if entry == 0 || next > 64 || (next == 64 && ends) {
                    // One code: a long one, or the block may end among these.
                    self.ready();
                    let code = self.code(table)?;
                    self.skip(code.total());
                    k += code.run() + 1;
                    if code.size() == 0 && code.run() != 15 {
                        return Some(());
                    }
                    break;
                }
                self.skip(entry & 15);
                k = next;
                if ends || k == 64 {
                    return Some(());
                }
            }
        }
        Some(())
    }

    /// A progressive block's first scan of the coefficients `band`, shifted left by `shift`: those `block` has room
    /// for kept. Which were not zero, and how many more blocks have none (an end-of-band run).
    #[inline(never)]
    pub(super) fn ac_first(
        &mut self,
        table: &Huffman,
        band: (usize, usize),
        shift: u32,
        block: &mut [i16],
    ) -> Option<(u64, u32)> {
        let mut bits = *self;
        let mut nonzero = 0;
        let mut run = 0;
        let mut k = band.0;
        while k <= band.1 {
            bits.ready();
            let code = bits.code(table)?;
            if code.size() != 0 {
                k += code.run();
                let value = bits.value(code);
                let at = k.min(63);
                nonzero |= 1 << at;
                if let Some(c) = block.get_mut(at) {
                    *c = (value << shift) as i16;
                }
                k += 1;
            } else {
                bits.skip(code.length());
                k += 16;
                if code.run() != 15 {
                    run = (1 << code.run()) + bits.take(code.run() as u32) - 1;
                    break;
                }
            }
        }
        *self = bits;
        Some((nonzero, run))
    }

    /// A progressive block's later scan of `band`, which adds the bit `shift`: `nonzero` says which coefficients
    /// aren't zero yet (those `block` has no room for too) and is brought up to date; `run` how many blocks, this one
    /// first, have no new ones.
    #[inline(never)]
    pub(super) fn ac_refine(
        &mut self,
        table: &Huffman,
        band: (usize, usize),
        shift: u32,
        block: &mut [i16],
        nonzero: &mut u64,
        run: &mut u32,
    ) -> Option<()> {
        let mut bits = *self;
        let before = *nonzero;
        let bit = 1i16 << shift;
        // The positions from `k` to the band's end.
        let rest = |k: usize| if k > band.1 { 0 } else { (u64::MAX << k) & (u64::MAX >> (63 - band.1)) };
        let mut k = band.0;
        while *run == 0 && k <= band.1 {
            bits.ready();
            let code = bits.code(table)?;
            bits.skip(code.length());
            let mut value = 0;
            if code.size() != 0 {
                value = if bits.take(1) == 1 { bit } else { -bit };
            } else if code.run() != 15 {
                *run = (1 << code.run()) + bits.take(code.run() as u32);
                break;
            }
            // Over as many zeros as the code says, to the one after them.
            let mut zeros = !before & rest(k);
            for _ in 0..code.run() {
                zeros &= zeros.wrapping_sub(1);
            }
            let at = zeros.trailing_zeros() as usize; // (64: none, in damaged data)
            let passed = if at < 64 { rest(k) & !(u64::MAX << at) } else { rest(k) };
            bits.correct(before & passed, bit, block);
            if at > 63 {
                k = 64;
                break;
            }
            if value != 0 {
                *nonzero |= 1 << at;
                if let Some(c) = block.get_mut(at) {
                    *c = value;
                }
            }
            k = at + 1;
        }
        if *run > 0 {
            bits.correct(before & rest(k), bit, block);
            *run -= 1;
        }
        *self = bits;
        Some(())
    }

    /// The correction bits of the coefficients `which`.
    #[inline(always)]
    fn correct(&mut self, mut which: u64, bit: i16, block: &mut [i16]) {
        while which != 0 {
            let n = which.count_ones().min(32);
            self.ready();
            let mut corrections = self.take(n).reverse_bits() >> (32 - n);
            // (Only those that are 1 do anything.)
            let mut passed = 0;
            while corrections != 0 {
                let skipped = corrections.trailing_zeros();
                for _ in 0..skipped {
                    which &= which - 1;
                }
                if let Some(c) = block.get_mut(which.trailing_zeros() as usize)
                    && *c & bit == 0
                {
                    *c = if *c > 0 { c.wrapping_add(bit) } else { c.wrapping_sub(bit) };
                }
                which &= which - 1;
                corrections = corrections >> skipped >> 1;
                passed += skipped + 1;
            }
            for _ in passed..n {
                which &= which - 1;
            }
        }
    }
}

#[inline(always)]
fn saturated(v: i32) -> i16 {
    v.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

/// Where each zigzag position is in a block, row by row.
#[rustfmt::skip]
pub(super) const ZIGZAG: [u8; 64] = [
     0,  1,  8, 16,  9,  2,  3, 10, 17, 24, 32, 25, 18, 11,  4,  5,
    12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13,  6,  7, 14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51,
    58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// What a code says: its length (from bit 16 on), its symbol (from bit 8 on: the size of the value after it, then a
/// run) and the code's length and the value's together (from bit 0 on). 0: no code.
#[derive(Clone, Copy, Default)]
struct Code(u32);

impl Code {
    fn new(length: u32, symbol: u8) -> Code {
        Code(length << 16 | (symbol as u32) << 8 | (length + (symbol as u32 & 15)))
    }
    #[inline(always)]
    fn length(self) -> u32 {
        self.0 >> 16
    }
    #[inline(always)]
    fn total(self) -> u32 {
        self.0 & 31
    }
    #[inline(always)]
    fn size(self) -> u32 {
        self.0 >> 8 & 15
    }
    #[inline(always)]
    fn run(self) -> usize {
        (self.0 >> 12 & 15) as usize
    }
}

/// The codes looked up by the next bits are this long at most.
const SHORT: u32 = 10;
/// The longer ones are looked up by the next 16 bits if those are no more than this.
const MAX_LONG: usize = 4096;
/// How many bits are looked at to pass over several codes at once.
const SEVERAL: u32 = 12;
/// The block ends after these codes.
const END: u32 = 0x8000;

/// A Huffman table.
pub(super) struct Huffman {
    /// By the next bits (none for a longer code's).
    short: [Code; 1 << SHORT],
    /// By the next 16 bits, from the first that start a longer code on.
    long: Vec<Code>,
    /// By length: the first 16 bits no code this long (or shorter) starts with, and a symbol's index less its code.
    ends: [u32; 17],
    offsets: [i32; 17],
    symbols: [u8; 256],
    /// By the next bits, for an AC table: the bits (4) and the coefficients (the high byte's 7) of the codes wholly
    /// among them with their values', and [`END`].
    several: OnceLock<Box<[u16; 1 << SEVERAL]>>,
}

impl Huffman {
    /// A table of `counts` codes of each length (1 to 16) for `symbols`; none if that many can't be.
    pub(super) fn new(counts: &[u8; 16], symbols: &[u8]) -> Option<Huffman> {
        let mut table = Huffman {
            short: [Code(0); 1 << SHORT],
            long: Vec::new(),
            ends: [0; 17],
            offsets: [0; 17],
            symbols: [0; 256],
            several: OnceLock::new(),
        };
        table.symbols.get_mut(..symbols.len())?.copy_from_slice(symbols);
        let (mut code, mut index) = (0u32, 0usize);
        for length in 1..=16u32 {
            table.offsets[length as usize] = index as i32 - code as i32;
            for _ in 0..counts[length as usize - 1] {
                if code >> length != 0 {
                    return None;
                }
                if length <= SHORT {
                    let first = (code << (SHORT - length)) as usize;
                    let entry = Code::new(length, *symbols.get(index)?);
                    table.short[first..first + (1 << (SHORT - length))].fill(entry);
                }
                code += 1;
                index += 1;
            }
            table.ends[length as usize] = code << (16 - length);
            code <<= 1;
        }
        let long = table.ends[SHORT as usize]..table.ends[16];
        if long.len() <= MAX_LONG {
            table.long = long.map(|next| table.search(next).unwrap_or_default()).collect();
        }
        Some(table)
    }

    /// The code longer than [`SHORT`] the next 16 bits start with.
    #[inline(always)]
    fn long(&self, next: usize) -> Option<Code> {
        match self.long.get(next.wrapping_sub(self.ends[SHORT as usize] as usize)) {
            Some(&code) => Some(code),
            None => self.search(next as u32),
        }
    }

    #[cold]
    fn search(&self, next: u32) -> Option<Code> {
        let length = (SHORT as usize + 1..=16).find(|&l| next < self.ends[l])?;
        let index = (next >> (16 - length)) as i32 + self.offsets[length];
        Some(Code::new(length as u32, self.symbols[(index & 0xFF) as usize]))
    }

    fn several(&self) -> &[u16; 1 << SEVERAL] {
        self.several.get_or_init(|| {
            let mut table = Box::new([0; 1 << SEVERAL]);
            for (i, entry) in table.iter_mut().enumerate() {
                let (mut used, mut passed, mut end) = (0, 0, 0);
                loop {
                    let next = (i << used) & ((1 << SEVERAL) - 1);
                    let code = self.short[next >> (SEVERAL - SHORT)];
                    let more = code.run() as u32 + 1;
                    let ends = code.size() == 0 && code.run() != 15;
                    if code.0 == 0 || used + code.total() > SEVERAL || (!ends && passed + more > 64) {
                        break;
                    }
                    used += code.total();
                    if ends {
                        end = END;
                        break;
                    }
                    passed += more;
                }
                *entry = (end | passed << 8 | used) as u16;
            }
            table
        })
    }
}
