//! A `mime.cache`, the shared MIME info specification's binary form of a directory's database (major version 1;
//! every number big-endian): its aliases, parents, literal globs, suffix tree, other globs and magic. Every offset is
//! checked: a cache that isn't one, or is cut, is an error (the directory's text files are read then).

use super::{DirData, Magic, Matchlet, RawGlob};

/// Why a cache can't be read.
#[derive(Debug, PartialEq)]
pub(crate) struct Malformed;

type Result<T> = std::result::Result<T, Malformed>;

/// How deep the suffix tree and the matchlets may go (no cache has a suffix or a magic rule this deep).
const MAX_DEPTH: usize = 256;

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u16(&self, at: usize) -> Result<u16> {
        let b = self.0.get(at..at.checked_add(2).ok_or(Malformed)?).ok_or(Malformed)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&self, at: usize) -> Result<u32> {
        let b = self.0.get(at..at.checked_add(4).ok_or(Malformed)?).ok_or(Malformed)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn offset(&self, at: usize) -> Result<usize> {
        self.u32(at).map(|v| v as usize)
    }

    /// The NUL-ended string at `at`.
    fn string(&self, at: usize) -> Result<String> {
        let rest = self.0.get(at..).ok_or(Malformed)?;
        let end = rest.iter().position(|&b| b == 0).ok_or(Malformed)?;
        String::from_utf8(rest[..end].to_vec()).map_err(|_| Malformed)
    }

    fn bytes(&self, at: usize, len: usize) -> Result<Vec<u8>> {
        Ok(self.0.get(at..at.checked_add(len).ok_or(Malformed)?).ok_or(Malformed)?.to_vec())
    }

    /// The `count` records of `size` bytes from `at`: their offsets (each one checked to be in the cache).
    fn records(&self, at: usize, count: usize, size: usize) -> Result<impl Iterator<Item = usize>> {
        let end = count.checked_mul(size).and_then(|n| n.checked_add(at)).ok_or(Malformed)?;
        if end > self.0.len() {
            return Err(Malformed);
        }
        Ok((0..count).map(move |i| at + i * size))
    }
}

/// A cache's data.
pub(crate) fn parse(bytes: &[u8]) -> Result<DirData> {
    let r = Reader(bytes);
    if r.u16(0)? != 1 {
        return Err(Malformed);
    }
    let [alias_list, parent_list, literal_list, suffix_tree, glob_list, magic_list] =
        [4, 8, 12, 16, 20, 24].map(|at| r.offset(at));
    let mut data = DirData::default();
    // ---- aliases: (alias, type)
    let alias_list = alias_list?;
    for e in r.records(alias_list + 4, r.offset(alias_list)?, 8)? {
        data.aliases.push((r.string(r.offset(e)?)?, r.string(r.offset(e + 4)?)?));
    }
    // ---- parents: (type, its parents' list)
    let parent_list = parent_list?;
    for e in r.records(parent_list + 4, r.offset(parent_list)?, 8)? {
        let mime = r.string(r.offset(e)?)?;
        let list = r.offset(e + 4)?;
        for p in r.records(list + 4, r.offset(list)?, 4)? {
            data.parents.push((mime.clone(), r.string(r.offset(p)?)?));
        }
    }
    // ---- literals, then the other globs: (pattern, type, weight with its case-sensitive bit)
    for list in [literal_list?, glob_list?] {
        for e in r.records(list + 4, r.offset(list)?, 12)? {
            data.globs.push(glob(r.string(r.offset(e)?)?, r.string(r.offset(e + 4)?)?, r.u32(e + 8)?));
        }
    }
    // ---- the suffix tree: per node its character (a leaf: 0), its children's count and first
    let suffix_tree = suffix_tree?;
    let mut suffix = Vec::new();
    suffixes(&r, r.offset(suffix_tree)?, r.offset(suffix_tree + 4)?, &mut suffix, &mut data.globs, 0)?;
    // ---- magic: (priority, type, matchlets' count and first)
    let magic_list = magic_list?;
    for m in r.records(r.offset(magic_list + 8)?, r.offset(magic_list)?, 16)? {
        data.magic.push(Magic {
            priority: r.u32(m)?,
            mime: r.string(r.offset(m + 4)?)?,
            matchlets: matchlets(&r, r.offset(m + 8)?, r.offset(m + 12)?, 0)?,
        });
    }
    Ok(data)
}

fn glob(pattern: String, mime: String, weight: u32) -> RawGlob {
    RawGlob { weight: weight & 0xff, mime, pattern, case_sensitive: weight & 0x100 != 0 }
}

/// The suffix tree's nodes from `at` (`count` of them), under `suffix` (the characters on the way, the name's last
/// first): each leaf a glob `*<suffix>`.
fn suffixes(
    r: &Reader<'_>,
    count: usize,
    at: usize,
    suffix: &mut Vec<char>,
    out: &mut Vec<RawGlob>,
    depth: usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Malformed);
    }
    for node in r.records(at, count, 12)? {
        let character = r.u32(node)?;
        if character == 0 {
            let pattern: String = std::iter::once('*').chain(suffix.iter().rev().copied()).collect();
            out.push(glob(pattern, r.string(r.offset(node + 4)?)?, r.u32(node + 8)?));
        } else {
            suffix.push(char::from_u32(character).ok_or(Malformed)?);
            suffixes(r, r.offset(node + 4)?, r.offset(node + 8)?, suffix, out, depth + 1)?;
            suffix.pop();
        }
    }
    Ok(())
}

/// `count` matchlets from `at`, with their children. A host-order word's value and mask (word size 2 or 4) are
/// written big-endian, as in the text files: swapped on a little-endian machine.
fn matchlets(r: &Reader<'_>, count: usize, at: usize, depth: usize) -> Result<Vec<Matchlet>> {
    if depth > MAX_DEPTH {
        return Err(Malformed);
    }
    let mut out = Vec::new();
    for m in r.records(at, count, 32)? {
        let len = r.offset(m + 12)?;
        let mask_at = r.offset(m + 20)?;
        let mut value = r.bytes(r.offset(m + 16)?, len)?;
        let mut mask = if mask_at == 0 { None } else { Some(r.bytes(mask_at, len)?) };
        super::text::host_order(r.offset(m + 8)?, &mut value, mask.as_mut());
        out.push(Matchlet {
            start: r.offset(m)?,
            range: r.offset(m + 4)?,
            value,
            mask,
            children: matchlets(r, r.offset(m + 24)?, r.offset(m + 28)?, depth + 1)?,
        });
    }
    Ok(out)
}
