//! The DCT token Huffman tables of the setup header (the specification's 6.4.4): 80 trees, each read as a
//! pre-order walk (a 1 bit is a leaf carrying a 5-bit token), decoded through a lookup of the next
//! [`LOOKUP_BITS`] bits, longer codes through the tree.

use crate::bits::BitReader;
use crate::{Error, Result};

const LOOKUP_BITS: u32 = 10;
/// A lookup entry that isn't a whole code: walk the tree.
const LONG: u16 = 0xffff;

#[derive(Clone)]
pub(crate) struct HuffmanTable {
    /// Indexed by the next [`LOOKUP_BITS`] bits: `token | length << 5`, or [`LONG`].
    lookup: Box<[u16]>,
    /// The tree: a node's two children (`child | LEAF` for a leaf carrying a token).
    nodes: Vec<[u16; 2]>,
    /// A one-entry table's token (its code is empty: no bits are read).
    single: Option<u8>,
}

const LEAF: u16 = 0x8000;

impl HuffmanTable {
    /// Reads one table from the setup header.
    pub(crate) fn read(bits: &mut BitReader) -> Result<HuffmanTable> {
        let mut codes: Vec<(u32, u32, u8)> = Vec::new();
        let mut nodes: Vec<[u16; 2]> = Vec::new();
        let root = read_node(bits, 0, 0, &mut codes, &mut nodes)?;
        if bits.past_end() {
            return Err(Error::BadHeader("the Huffman tables end early"));
        }
        if root & LEAF != 0 {
            return Ok(HuffmanTable { lookup: Box::new([]), nodes, single: Some((root & 0x1f) as u8) });
        }
        let mut lookup = vec![LONG; 1 << LOOKUP_BITS].into_boxed_slice();
        for &(code, length, token) in &codes {
            if length <= LOOKUP_BITS {
                let shift = LOOKUP_BITS - length;
                let start = (code << shift) as usize;
                lookup[start..start + (1 << shift)].fill(token as u16 | (length as u16) << 5);
            }
        }
        Ok(HuffmanTable { lookup, nodes, single: None })
    }

    /// Decodes one token.
    #[inline(always)]
    pub(crate) fn decode(&self, bits: &mut BitReader) -> u8 {
        if let Some(token) = self.single {
            return token;
        }
        let entry = self.lookup[bits.peek(LOOKUP_BITS) as usize];
        if entry != LONG {
            bits.skip((entry >> 5) as u32);
            return (entry & 0x1f) as u8;
        }
        self.decode_long(bits)
    }

    #[cold]
    fn decode_long(&self, bits: &mut BitReader) -> u8 {
        // The root is the last node made (children are made before their parent).
        let mut node = self.nodes.len() - 1;
        loop {
            let child = self.nodes[node][bits.read(1) as usize];
            if child & LEAF != 0 {
                return (child & 0x1f) as u8;
            }
            node = child as usize;
        }
    }
}

/// Reads the subtree whose code so far is `code` (`length` bits): a leaf (`token | LEAF`) or a node's index.
fn read_node(
    bits: &mut BitReader,
    code: u32,
    length: u32,
    codes: &mut Vec<(u32, u32, u8)>,
    nodes: &mut Vec<[u16; 2]>,
) -> Result<u16> {
    if length > 32 || bits.past_end() {
        return Err(Error::BadHeader("a Huffman code is longer than 32 bits"));
    }
    if bits.read_bit() {
        if codes.len() == 32 {
            return Err(Error::BadHeader("a Huffman table has more than 32 entries"));
        }
        let token = bits.read(5) as u8;
        codes.push((code, length, token));
        Ok(token as u16 | LEAF)
    } else {
        if length == 32 {
            return Err(Error::BadHeader("a Huffman code is longer than 32 bits"));
        }
        let zero = read_node(bits, code << 1, length + 1, codes, nodes)?;
        let one = read_node(bits, code << 1 | 1, length + 1, codes, nodes)?;
        nodes.push([zero, one]);
        Ok((nodes.len() - 1) as u16)
    }
}
