//! MP4 (M4A, M4B: AAC, ALAC): iTunes' `moov/udta/meta/ilst` items (`©nam`, `trkn`, `disk`, `covr`, the freeform
//! `----:com.apple.iTunes:…` ones for ReplayGain); the length from `mvhd`; the rate, channels, sample size and
//! bitrate from the first sound track's sample entry (`esds`, `alac`) and sample sizes.
//!
//! The `moov` atom is written anew with its `ilst` changed (its other atoms as they are); it takes the place of
//! the old one and of the `free` atoms beside it (and those beside its `ilst`), a `free` atom filling what is
//! left. Where it doesn't fit: over a path, the file is written anew with the `moov` where it was and the media
//! after it moved, every track's chunk offsets (`stco`, `co64`) moved with it (an `stco` whose offsets outgrow
//! 32 bits made a `co64`); over an open file, the new `moov` is appended at the file's end and the old one made a
//! `free` atom by its type alone, so that no media byte moves and the file has one valid `moov` at every moment.
//! A fragmented MP4 (`mvex`) whose `moov` must grow is refused.

use crate::error::{Result, TagError};
use crate::io::{Plan, Src};
use crate::model::{AudioFormat, Edits, Fields, Picture, PictureType, RawTag, TagFormat, TagKey, add, pair_after};
use crate::{Mode, Parsed, text};

/// The room a grown `moov` is given after it (a `free` atom): for later edits.
const NEW_PADDING: usize = 4096;

/// An atom: its type, where it starts, its header's length, where it ends.
#[derive(Clone, Copy, Debug)]
struct Atom {
    kind: [u8; 4],
    start: u64,
    header: u64,
    end: u64,
    /// Whether its size field says "to the end of the file" (0).
    open_ended: bool,
}

/// The atoms in `b[from..to]`.
fn children(b: &[u8], from: usize, to: usize) -> Vec<Atom> {
    let mut out = Vec::new();
    let mut at = from;
    while at + 8 <= to {
        let size = u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as u64;
        let kind = [b[at + 4], b[at + 5], b[at + 6], b[at + 7]];
        let (len, header) = match size {
            0 => ((to - at) as u64, 8),
            1 if at + 16 <= to => (u64::from_be_bytes(b[at + 8..at + 16].try_into().unwrap_or([0; 8])), 16),
            1 => break,
            n => (n, 8),
        };
        if len < header || len > (to - at) as u64 {
            break;
        }
        out.push(Atom { kind, start: at as u64, header, end: at as u64 + len, open_ended: size == 0 });
        at += len as usize;
    }
    out
}

/// The file's top-level atoms.
fn top_level(src: &mut Src<'_>) -> Result<Vec<Atom>> {
    let mut out = Vec::new();
    let mut at = 0u64;
    while at + 8 <= src.len {
        let h = src.read(at, 8)?;
        let size = u64::from(u32::from_be_bytes([h[0], h[1], h[2], h[3]]));
        let kind = [h[4], h[5], h[6], h[7]];
        let (len, header) = match size {
            0 => (src.len - at, 8),
            1 => (u64::from_be_bytes(src.read_up_to(at + 8, 8)?.try_into().unwrap_or([0; 8])), 16),
            n => (n, 8),
        };
        if len < header || len > src.len - at {
            // (after the moov, what is cut short is left out: the rest of a write that was interrupted, which
            // a player ignores; a save writes over it)
            if out.iter().any(|a: &Atom| &a.kind == b"moov") {
                break;
            }
            return Err(TagError::malformed(format!("an MP4 atom past the file's end at {at}")));
        }
        out.push(Atom { kind, start: at, header, end: at + len, open_ended: size == 0 });
        at += len;
    }
    Ok(out)
}

/// An atom of `kind` around `payload` (a 64-bit size where it needs one).
fn atom(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let len = payload.len() as u64 + 8;
    let mut out = Vec::with_capacity(payload.len() + 16);
    if len > u64::from(u32::MAX) {
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(&(len + 8).to_be_bytes());
    } else {
        out.extend_from_slice(&(len as u32).to_be_bytes());
        out.extend_from_slice(kind);
    }
    out.extend_from_slice(payload);
    out
}

fn free(len: u64) -> Vec<u8> {
    let mut out = (len as u32).to_be_bytes().to_vec();
    out.extend_from_slice(b"free");
    out.resize(len as usize, 0);
    out
}

fn sniff_top(head: &[u8]) -> bool {
    head.len() >= 8 && matches!(&head[4..8], b"ftyp" | b"moov" | b"mdat" | b"free" | b"skip" | b"wide" | b"pnot")
}

/// Whether the file starts as an MP4 does.
pub(crate) fn sniff(head: &[u8]) -> bool {
    sniff_top(head)
}

fn key_of(kind: &[u8; 4]) -> String {
    text::latin1(kind)
}

fn kind_of(key: &str) -> Option<[u8; 4]> {
    let b = text::to_latin1(key)?;
    b.try_into().ok()
}

/// An `ilst` item: its type and its atom's bytes (header included).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    kind: [u8; 4],
    bytes: Vec<u8>,
}

impl Item {
    fn payload(&self) -> &[u8] {
        let h =
            if u32::from_be_bytes([self.bytes[0], self.bytes[1], self.bytes[2], self.bytes[3]]) == 1 { 16 } else { 8 };
        &self.bytes[h..]
    }

    /// Its `data` atoms: (type, payload).
    fn data(&self) -> Vec<(u32, &[u8])> {
        let p = self.payload();
        children(p, 0, p.len())
            .into_iter()
            .filter(|a| &a.kind == b"data" && a.end - a.start >= a.header + 8)
            .map(|a| {
                let s = (a.start + a.header) as usize;
                let t = u32::from_be_bytes([p[s], p[s + 1], p[s + 2], p[s + 3]]) & 0x00FF_FFFF;
                (t, &p[s + 8..a.end as usize])
            })
            .collect()
    }

    /// A freeform item's mean and name.
    fn freeform(&self) -> Option<(String, String)> {
        if &self.kind != b"----" {
            return None;
        }
        let p = self.payload();
        let mut mean = None;
        let mut name = None;
        for a in children(p, 0, p.len()) {
            let s = (a.start + a.header + 4) as usize;
            let v = p.get(s..a.end as usize).map(text::utf8);
            match &a.kind {
                b"mean" => mean = v,
                b"name" => name = v,
                _ => {}
            }
        }
        Some((mean?, name?))
    }

    fn texts(&self) -> Vec<String> {
        self.data()
            .into_iter()
            .filter_map(|(t, d)| match t {
                1 => Some(text::utf8(d)),
                2 => Some(text::utf16(d, true)),
                21 | 22 if !d.is_empty() && d.len() <= 8 => {
                    let mut v: i64 = if t == 21 && d[0] & 0x80 != 0 { -1 } else { 0 };
                    for &b in d {
                        v = (v << 8) | i64::from(b);
                    }
                    Some(v.to_string())
                }
                _ => None,
            })
            .collect()
    }

    fn key(&self) -> String {
        match self.freeform() {
            Some((mean, name)) => format!("----:{mean}:{name}"),
            None => key_of(&self.kind),
        }
    }
}

fn text_item(kind: &[u8; 4], values: &[String]) -> Item {
    let mut payload = Vec::new();
    for v in values {
        let mut d = vec![0, 0, 0, 1, 0, 0, 0, 0];
        d.extend_from_slice(v.as_bytes());
        payload.extend_from_slice(&atom(b"data", &d));
    }
    Item { kind: *kind, bytes: atom(kind, &payload) }
}

fn freeform_item(mean: &str, name: &str, values: &[String]) -> Item {
    let mut payload = Vec::new();
    let mut m = vec![0; 4];
    m.extend_from_slice(mean.as_bytes());
    payload.extend_from_slice(&atom(b"mean", &m));
    let mut n = vec![0; 4];
    n.extend_from_slice(name.as_bytes());
    payload.extend_from_slice(&atom(b"name", &n));
    for v in values {
        let mut d = vec![0, 0, 0, 1, 0, 0, 0, 0];
        d.extend_from_slice(v.as_bytes());
        payload.extend_from_slice(&atom(b"data", &d));
    }
    Item { kind: *b"----", bytes: atom(b"----", &payload) }
}

fn pair_item(kind: &[u8; 4], n: u16, t: u16) -> Item {
    let mut d = vec![0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    d.extend_from_slice(&n.to_be_bytes());
    d.extend_from_slice(&t.to_be_bytes());
    if kind == b"trkn" {
        d.extend_from_slice(&[0, 0]);
    }
    Item { kind: *kind, bytes: atom(kind, &atom(b"data", &d)) }
}

const ITUNES: &str = "com.apple.iTunes";

/// The item types of a key (its first written), none for those freeform or in pairs.
fn kinds(key: TagKey) -> &'static [&'static [u8; 4]] {
    match key {
        TagKey::Title => &[b"\xA9nam"],
        TagKey::Artist => &[b"\xA9ART"],
        TagKey::Album => &[b"\xA9alb"],
        TagKey::AlbumArtist => &[b"aART"],
        TagKey::Composer => &[b"\xA9wrt"],
        TagKey::Date => &[b"\xA9day"],
        TagKey::Genre => &[b"\xA9gen", b"gnre"],
        TagKey::Comment => &[b"\xA9cmt"],
        _ => &[],
    }
}

/// The `moov`'s `ilst` and where it is: the path of atoms down to it within the `moov`'s payload.
struct Ilst {
    items: Vec<Item>,
}

impl Ilst {
    fn parse(b: &[u8]) -> Ilst {
        let items = children(b, 0, b.len())
            .into_iter()
            .map(|a| Item { kind: a.kind, bytes: b[a.start as usize..a.end as usize].to_vec() })
            .collect();
        Ilst { items }
    }

    fn texts(&self, kind: &[u8; 4]) -> Vec<String> {
        self.items.iter().filter(|i| &i.kind == kind).flat_map(Item::texts).collect()
    }

    fn pair(&self, kind: &[u8; 4]) -> (Option<u16>, Option<u16>) {
        let Some(i) = self.items.iter().find(|i| &i.kind == kind) else { return (None, None) };
        let Some((_, d)) = i.data().into_iter().next() else { return (None, None) };
        if d.len() < 6 {
            return (None, None);
        }
        let n = u16::from_be_bytes([d[2], d[3]]);
        let t = u16::from_be_bytes([d[4], d[5]]);
        ((n > 0).then_some(n), (t > 0).then_some(t))
    }

    fn freeform(&self, name: &str) -> Vec<String> {
        self.items
            .iter()
            .filter(|i| i.freeform().is_some_and(|(m, n)| m == ITUNES && n.eq_ignore_ascii_case(name)))
            .flat_map(Item::texts)
            .collect()
    }

    fn fields(&self) -> Fields {
        let mut f = Fields::new();
        for key in TagKey::ALL {
            if let Some(kind) = kinds(key).first() {
                for v in self.texts(kind) {
                    add(&mut f, key, v);
                }
            } else if key.is_replay_gain() {
                for v in self.freeform(key.vorbis_name()) {
                    add(&mut f, key, v);
                }
            }
        }
        if !f.contains_key(&TagKey::Genre)
            && let Some(i) = self.items.iter().find(|i| &i.kind == b"gnre")
            && let Some((_, d)) = i.data().into_iter().next()
            && d.len() >= 2
            && let Some(g) = text::GENRES.get(usize::from(u16::from_be_bytes([d[0], d[1]])).wrapping_sub(1))
        {
            add(&mut f, TagKey::Genre, *g);
        }
        for (kind, number, total) in
            [(b"trkn", TagKey::TrackNumber, TagKey::TrackTotal), (b"disk", TagKey::DiscNumber, TagKey::DiscTotal)]
        {
            let (n, t) = self.pair(kind);
            if let Some(n) = n {
                add(&mut f, number, n.to_string());
            }
            if let Some(t) = t {
                add(&mut f, total, t.to_string());
            }
        }
        f
    }

    fn pictures(&self) -> Vec<Picture> {
        self.items
            .iter()
            .filter(|i| &i.kind == b"covr")
            .flat_map(|i| i.data().into_iter().map(|(t, d)| (t, d.to_vec())).collect::<Vec<_>>())
            .map(|(t, d)| {
                let mime = match t {
                    13 => "image/jpeg",
                    14 => "image/png",
                    27 => "image/bmp",
                    12 => "image/gif",
                    _ => text::picture_mime(&d).unwrap_or_default(),
                };
                Picture {
                    picture_type: PictureType::FrontCover,
                    mime_type: mime.into(),
                    description: String::new(),
                    data: d,
                }
            })
            .collect()
    }

    fn raw(&self) -> Vec<RawTag> {
        self.items
            .iter()
            .map(|i| RawTag { format: TagFormat::Mp4, key: i.key(), values: i.texts(), data: i.payload().to_vec() })
            .collect()
    }

    fn replace(&mut self, pick: impl Fn(&Item) -> bool, new: Vec<Item>) {
        let current: Vec<&Item> = self.items.iter().filter(|i| pick(i)).collect();
        if current.len() == new.len() && current.iter().zip(&new).all(|(a, b)| *a == b) {
            return;
        }
        let pos = self.items.iter().position(&pick).unwrap_or(self.items.len());
        let before = self.items[..pos].iter().filter(|i| pick(i)).count();
        self.items.retain(|i| !pick(i));
        let at = (pos - before).min(self.items.len());
        for (k, i) in new.into_iter().enumerate() {
            self.items.insert(at + k, i);
        }
    }

    fn set_freeform(&mut self, mean: &str, name: &str, values: &[String]) {
        let written = self
            .items
            .iter()
            .filter_map(Item::freeform)
            .find(|(m, n)| m == mean && n.eq_ignore_ascii_case(name))
            .map_or(name.to_string(), |(_, n)| n);
        let new = if values.is_empty() { Vec::new() } else { vec![freeform_item(mean, &written, values)] };
        self.replace(|i| i.freeform().is_some_and(|(m, n)| m == mean && n.eq_ignore_ascii_case(name)), new);
    }

    fn apply(&mut self, edits: &Edits) -> Result<()> {
        let current = self.fields();
        for (key, values) in &edits.fields {
            let ks = kinds(*key);
            if let Some(first) = ks.first() {
                let new = if values.is_empty() { Vec::new() } else { vec![text_item(first, values)] };
                self.replace(|i| ks.iter().any(|k| **k == i.kind), new);
            } else if key.is_replay_gain() {
                // (written as foobar2000 and iTunes' ReplayGain readers read them: lowercase, where the file has
                // none of another case)
                self.set_freeform(ITUNES, &key.vorbis_name().to_ascii_lowercase(), values);
            }
        }
        for (kind, number, total) in
            [(b"trkn", TagKey::TrackNumber, TagKey::TrackTotal), (b"disk", TagKey::DiscNumber, TagKey::DiscTotal)]
        {
            if edits.field(number).is_none() && edits.field(total).is_none() {
                continue;
            }
            // (a number 0 beside a total is iTunes' "no number", read back as none)
            let (n, t) = pair_after(edits, &current, number, total);
            let n = n.as_deref().and_then(crate::model::number).and_then(|v| u16::try_from(v).ok()).unwrap_or(0);
            let t = t.as_deref().and_then(crate::model::number).and_then(|v| u16::try_from(v).ok()).unwrap_or(0);
            let new = if n == 0 && t == 0 { Vec::new() } else { vec![pair_item(kind, n, t)] };
            self.replace(|i| &i.kind == kind, new);
        }
        for (key, values) in edits.raw_last() {
            if let Some(rest) = key.strip_prefix("----:") {
                let (mean, name) = rest.split_once(':').unwrap_or((ITUNES, rest));
                self.set_freeform(mean, name, &values);
            } else if let Some(kind) = kind_of(&key) {
                let new = if values.is_empty() { Vec::new() } else { vec![text_item(&kind, &values)] };
                self.replace(|i| i.kind == kind, new);
            } else {
                return Err(TagError::unsupported(format!("`{key}` isn't an MP4 item's type (4 characters)")));
            }
        }
        if let Some(pictures) = &edits.pictures {
            if pictures.is_empty() {
                self.replace(|i| &i.kind == b"covr", Vec::new());
            } else {
                let old: Vec<(u32, Vec<u8>)> = self
                    .items
                    .iter()
                    .filter(|i| &i.kind == b"covr")
                    .flat_map(|i| i.data().into_iter().map(|(t, d)| (t, d.to_vec())).collect::<Vec<_>>())
                    .collect();
                let mut payload = Vec::new();
                for p in pictures {
                    let t = match old.iter().find(|(_, d)| *d == p.data) {
                        Some((t, _)) => *t,
                        None => match p.mime_type.as_str() {
                            "image/png" => 14,
                            "image/bmp" => 27,
                            "image/gif" => 12,
                            "image/jpeg" | "image/jpg" => 13,
                            _ => 0,
                        },
                    };
                    let mut d = t.to_be_bytes().to_vec();
                    d.extend_from_slice(&[0; 4]);
                    d.extend_from_slice(&p.data);
                    payload.extend_from_slice(&atom(b"data", &d));
                }
                self.replace(|i| &i.kind == b"covr", vec![Item { kind: *b"covr", bytes: atom(b"covr", &payload) }]);
            }
        }
        Ok(())
    }

    fn to_bytes(&self) -> Vec<u8> {
        let mut payload = Vec::new();
        for i in &self.items {
            payload.extend_from_slice(&i.bytes);
        }
        atom(b"ilst", &payload)
    }
}

/// Whether a `meta` atom's payload starts with a full box's version and flags (iTunes') rather than its
/// children (QuickTime's).
fn meta_is_full(p: &[u8]) -> bool {
    !(p.len() >= 8 && &p[4..8] == b"hdlr")
}

/// The `moov`'s `ilst` payload, if it has one.
fn find_ilst(moov: &[u8], m: &Atom) -> Option<Vec<u8>> {
    let base = (m.start + m.header) as usize;
    let udta = children(moov, base, m.end as usize).into_iter().find(|a| &a.kind == b"udta")?;
    let meta = children(moov, (udta.start + udta.header) as usize, udta.end as usize)
        .into_iter()
        .find(|a| &a.kind == b"meta")?;
    let mp = (meta.start + meta.header) as usize;
    let skip = if meta_is_full(&moov[mp..meta.end as usize]) { 4 } else { 0 };
    let ilst = children(moov, mp + skip, meta.end as usize).into_iter().find(|a| &a.kind == b"ilst")?;
    Some(moov[(ilst.start + ilst.header) as usize..ilst.end as usize].to_vec())
}

fn read_moov(src: &mut Src<'_>) -> Result<(Vec<Atom>, usize, Vec<u8>)> {
    let atoms = top_level(src)?;
    if atoms
        .first()
        .is_none_or(|a| !matches!(&a.kind, b"ftyp" | b"moov" | b"free" | b"skip" | b"wide" | b"mdat" | b"pnot"))
    {
        return Err(TagError::UnknownFormat);
    }
    let i = atoms
        .iter()
        .position(|a| &a.kind == b"moov")
        .ok_or_else(|| TagError::malformed("an MP4 file without its moov atom"))?;
    let m = atoms[i];
    if m.end - m.start > 512 << 20 {
        return Err(TagError::unsupported("an MP4 moov atom of more than 512 MiB"));
    }
    let bytes = src.read(m.start, m.end - m.start)?;
    Ok((atoms, i, bytes))
}

pub(crate) fn read(src: &mut Src<'_>) -> Result<Parsed> {
    let (_, _, moov) = read_moov(src)?;
    let m = children(&moov, 0, moov.len()).first().copied().ok_or_else(|| TagError::malformed("a broken moov atom"))?;
    let mut p = Parsed::new(AudioFormat::Mp4);
    if let Some(ilst) = find_ilst(&moov, &m) {
        let l = Ilst::parse(&ilst);
        p.fields = l.fields();
        p.pictures = l.pictures();
        p.raw = l.raw();
    }
    // (mvhd: its time scale and duration)
    if let Some(h) =
        children(&moov, (m.start + m.header) as usize, m.end as usize).into_iter().find(|a| &a.kind == b"mvhd")
    {
        let b = &moov[(h.start + h.header) as usize..h.end as usize];
        let (scale, duration) = match b.first() {
            Some(1) if b.len() >= 32 => (
                u64::from(u32::from_be_bytes([b[20], b[21], b[22], b[23]])),
                u64::from_be_bytes(b[24..32].try_into().unwrap_or([0; 8])),
            ),
            Some(0) if b.len() >= 20 => (
                u64::from(u32::from_be_bytes([b[12], b[13], b[14], b[15]])),
                u64::from(u32::from_be_bytes([b[16], b[17], b[18], b[19]])),
            ),
            _ => (0, 0),
        };
        if scale > 0 && duration != u64::from(u32::MAX) && duration != u64::MAX {
            p.duration_ms = i64::try_from(u128::from(duration) * 1000 / u128::from(scale)).ok();
        }
    }
    audio_track(&moov, &m, &mut p);
    Ok(p)
}

/// The payload of the first child of `kind` of the atom whose payload is `b[from..to]`.
fn child(b: &[u8], from: usize, to: usize, kind: &[u8; 4]) -> Option<(usize, usize)> {
    let _ = b.get(from..to)?;
    children(b, from, to).into_iter().find(|a| &a.kind == kind).map(|a| ((a.start + a.header) as usize, a.end as usize))
}

/// The atom at the path below the payload `b[from..to]`.
fn path(b: &[u8], from: usize, to: usize, kinds: &[&[u8; 4]]) -> Option<(usize, usize)> {
    kinds.iter().try_fold((from, to), |(f, t), k| child(b, f, t, k))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn be16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?)))
}

/// The first sound track's properties (`trak` whose `hdlr` is `soun`): its sample entry's rate, channels and
/// sample size (and its codec's own: AAC's `AudioSpecificConfig`, ALAC's `alac` atom, FLAC's `dfLa`, Opus'
/// `dOps`); its bitrate AAC's `esds` average (else `btrt`'s), else its samples' bytes (`stsz`) over its `mdhd`
/// length.
fn audio_track(moov: &[u8], m: &Atom, p: &mut Parsed) {
    let base = (m.start + m.header) as usize;
    for trak in children(moov, base, m.end as usize).into_iter().filter(|a| &a.kind == b"trak") {
        let t = ((trak.start + trak.header) as usize, trak.end as usize);
        let Some(mdia) = child(moov, t.0, t.1, b"mdia") else { continue };
        let Some(hdlr) = child(moov, mdia.0, mdia.1, b"hdlr") else { continue };
        if moov.get(hdlr.0 + 8..hdlr.0 + 12) != Some(b"soun") {
            continue;
        }
        let Some(stbl) = path(moov, mdia.0, mdia.1, &[b"minf", b"stbl"]) else { return };
        if let Some(stsd) = child(moov, stbl.0, stbl.1, b"stsd")
            && let Some(entry) = children(moov, stsd.0 + 8, stsd.1).first()
        {
            sample_entry(moov, entry, p);
        }
        // (the average over the track's length: lossless audio's, and lossy audio's that says none)
        if p.bitrate.is_none()
            && let Some(mdhd) = child(moov, mdia.0, mdia.1, b"mdhd")
            && let Some(bytes) = sample_bytes(moov, stbl)
        {
            let b = &moov[mdhd.0..mdhd.1];
            let (scale, duration) = match b.first() {
                Some(1) => (be32(b, 20), b.get(24..32).and_then(|d| Some(u64::from_be_bytes(d.try_into().ok()?)))),
                Some(0) => (be32(b, 12), be32(b, 16).map(u64::from)),
                _ => (None, None),
            };
            if let (Some(scale), Some(duration)) = (scale, duration) {
                p.bitrate = crate::average_bitrate(bytes, duration, u64::from(scale));
            }
        }
        return;
    }
}

/// The bytes of the track's samples, from its sample size table (`stsz`, or the compact `stz2`).
fn sample_bytes(moov: &[u8], stbl: (usize, usize)) -> Option<u64> {
    if let Some((from, to)) = child(moov, stbl.0, stbl.1, b"stsz") {
        let b = &moov[from..to];
        let (size, count) = (u64::from(be32(b, 4)?), u64::from(be32(b, 8)?));
        if size > 0 {
            return Some(size * count);
        }
        let table = b.get(12..)?;
        return Some(
            table.as_chunks::<4>().0.iter().take(count as usize).map(|s| u64::from(u32::from_be_bytes(*s))).sum(),
        );
    }
    let (from, to) = child(moov, stbl.0, stbl.1, b"stz2")?;
    let b = &moov[from..to];
    let (field, count) = (*b.get(7)?, be32(b, 8)? as usize);
    let table = b.get(12..)?;
    Some(match field {
        4 => table.iter().flat_map(|&x| [u64::from(x >> 4), u64::from(x & 0x0F)]).take(count).sum(),
        8 => table.iter().take(count).map(|&x| u64::from(x)).sum(),
        16 => table.as_chunks::<2>().0.iter().take(count).map(|s| u64::from(u16::from_be_bytes(*s))).sum(),
        _ => return None,
    })
}

/// An audio sample entry's properties (ISO's, QuickTime's version 1 and 2), and its codec's.
fn sample_entry(moov: &[u8], entry: &Atom, p: &mut Parsed) {
    let b = &moov[(entry.start + entry.header) as usize..entry.end as usize];
    if b.len() < 28 {
        return;
    }
    let (rate, channels, bits, kids) = match be16(b, 8) {
        // (QuickTime's version 2: a double's rate, 32-bit channels and sample size)
        Some(2) if b.len() >= 64 => (
            f64::from_bits(u64::from_be_bytes(b[32..40].try_into().unwrap_or([0; 8]))),
            be32(b, 40).unwrap_or(0),
            be32(b, 48).unwrap_or(0),
            64,
        ),
        Some(1) if b.len() >= 44 => {
            (f64::from(be32(b, 24).unwrap_or(0) >> 16), be16(b, 16).unwrap_or(0), be16(b, 18).unwrap_or(0), 44)
        }
        _ => (f64::from(be32(b, 24).unwrap_or(0) >> 16), be16(b, 16).unwrap_or(0), be16(b, 18).unwrap_or(0), 28),
    };
    if rate.is_finite() && rate >= 1.0 && rate <= f64::from(u32::MAX) {
        p.sample_rate = Some(rate.round() as u32);
    }
    p.channels = crate::positive(u64::from(channels));
    let kind = &entry.kind;
    if matches!(kind, b"lpcm" | b"sowt" | b"twos" | b"raw " | b"in24" | b"in32" | b"fl32" | b"fl64" | b"ipcm" | b"fpcm")
    {
        p.bits_per_sample = crate::positive(u64::from(bits));
    }
    let base = (entry.start + entry.header) as usize;
    let (from, to) = (base + kids, entry.end as usize);
    if from > to {
        return;
    }
    match kind {
        b"mp4a" => {
            if let Some((f, t)) = child(moov, from, to, b"esds") {
                esds(&moov[f..t], p);
            }
            if p.bitrate.is_none()
                && let Some((f, t)) = child(moov, from, to, b"btrt")
            {
                p.bitrate = be32(&moov[f..t], 8).and_then(|n| crate::positive(u64::from(n)));
            }
        }
        b"alac" => {
            if let Some((f, t)) = child(moov, from, to, b"alac")
                && let Some(c) = moov.get(f..t).filter(|c| c.len() >= 28)
            {
                p.bits_per_sample = crate::positive(u64::from(c[9]));
                p.channels = crate::positive(u64::from(c[13])).or(p.channels);
                p.sample_rate = be32(c, 24).and_then(|r| crate::positive(u64::from(r))).or(p.sample_rate);
            }
        }
        b"fLaC" => {
            if let Some((f, t)) = child(moov, from, to, b"dfLa")
                && let Some(c) = moov.get(f..t).filter(|c| c.len() >= 8 + 18 && c[4] & 0x7F == 0)
            {
                let si = crate::flac::StreamInfo::parse(&c[8..]);
                if si.rate > 0 {
                    p.sample_rate = crate::positive(si.rate);
                    p.channels = Some(si.channels);
                    p.bits_per_sample = Some(si.bits);
                }
            }
        }
        b"Opus" => {
            p.sample_rate = Some(48000);
            if let Some((f, t)) = child(moov, from, to, b"dOps")
                && let Some(&n) = moov.get(f + 1).filter(|_| f + 1 < t)
            {
                p.channels = crate::positive(u64::from(n)).or(p.channels);
            }
        }
        _ => {}
    }
}

/// A descriptor's tag, its payload's start and end (MPEG-4 Systems' expandable size: up to 4 bytes of 7 bits).
fn descriptor(b: &[u8], at: usize) -> Option<(u8, usize, usize)> {
    let tag = *b.get(at)?;
    let mut len = 0usize;
    let mut i = at + 1;
    for _ in 0..4 {
        let x = *b.get(i)?;
        i += 1;
        len = (len << 7) | usize::from(x & 0x7F);
        if x & 0x80 == 0 {
            break;
        }
    }
    Some((tag, i, (i + len).min(b.len())))
}

/// AAC's `esds`: its `DecoderConfigDescriptor`'s average bitrate, its `AudioSpecificConfig`'s rate and channels.
fn esds(b: &[u8], p: &mut Parsed) {
    let Some((3, mut at, end)) = descriptor(b, 4) else { return };
    // (ES_Descriptor: its id, flags, and what they say follows)
    let Some(&flags) = b.get(at + 2) else { return };
    at += 3;
    if flags & 0x80 != 0 {
        at += 2;
    }
    if flags & 0x40 != 0 {
        at += 1 + usize::from(b.get(at).copied().unwrap_or(0));
    }
    if flags & 0x20 != 0 {
        at += 2;
    }
    let Some((4, dc, dc_end)) = descriptor(b, at).filter(|d| d.2 <= end) else { return };
    if let Some(avg) = be32(b, dc + 9) {
        p.bitrate = crate::positive(u64::from(avg));
    }
    if let Some((5, asc, asc_end)) = descriptor(b, dc + 13).filter(|d| d.2 <= dc_end) {
        audio_specific_config(&b[asc..asc_end], p);
    }
}

/// AAC's `AudioSpecificConfig`: its rate (SBR's extension rate where it says it) and channels (parametric
/// stereo's 2).
fn audio_specific_config(b: &[u8], p: &mut Parsed) {
    let mut bit = 0usize;
    let mut take = |n: usize| -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *b.get(bit / 8)?;
            v = (v << 1) | u32::from((byte >> (7 - bit % 8)) & 1);
            bit += 1;
        }
        Some(v)
    };
    let rate_of = |take: &mut dyn FnMut(usize) -> Option<u32>| -> Option<u32> {
        match take(4)? {
            0x0F => take(24),
            i => crate::mpeg::AAC_RATES.get(i as usize).copied(),
        }
    };
    let Some(mut object) = take(5) else { return };
    if object == 31 {
        let Some(ext) = take(6) else { return };
        object = 32 + ext;
    }
    let Some(rate) = rate_of(&mut take) else { return };
    let Some(config) = take(4) else { return };
    let mut rate = rate;
    let mut channels = crate::mpeg::aac_channels(config as u8);
    if object == 5 || object == 29 {
        if let Some(ext) = rate_of(&mut take) {
            rate = ext;
        }
        if object == 29 && channels == Some(1) {
            channels = Some(2);
        }
    }
    p.sample_rate = crate::positive(u64::from(rate)).or(p.sample_rate);
    p.channels = channels.or(p.channels);
}

/// iTunes' `hdlr` of a `meta` atom (`mdir`, `appl`).
fn itunes_hdlr() -> Vec<u8> {
    let mut p = vec![0; 8];
    p.extend_from_slice(b"mdirappl");
    p.extend_from_slice(&[0; 9]);
    atom(b"hdlr", &p)
}

/// A container's payload with its child of `kind` made by `f` (from the old one's payload, none where it has none),
/// the `free` atoms among its children dropped where `drop_free`.
fn with_child(
    b: &[u8],
    from: usize,
    to: usize,
    kind: &[u8; 4],
    drop_free: bool,
    f: &mut dyn FnMut(Option<&[u8]>) -> Option<Vec<u8>>,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut done = false;
    let kids = children(b, from, to);
    let parsed_to = kids.last().map_or(from, |a| a.end as usize);
    for a in kids {
        if &a.kind == kind && !done {
            done = true;
            if let Some(new) = f(Some(&b[(a.start + a.header) as usize..a.end as usize])) {
                out.extend_from_slice(&atom(kind, &new));
            }
        } else if drop_free && matches!(&a.kind, b"free" | b"skip") {
        } else {
            out.extend_from_slice(&b[a.start as usize..a.end as usize]);
        }
    }
    // (what follows the last whole child is kept as it is)
    out.extend_from_slice(&b[parsed_to..to]);
    if !done && let Some(new) = f(None) {
        out.extend_from_slice(&atom(kind, &new));
    }
    out
}

/// The `moov` with its `ilst` changed by the edits (and its free atoms inside `udta` and `meta` dropped), its
/// chunk offsets at or past `boundary` moved by `delta`; none where its `ilst` is as it was.
fn new_moov(moov: &[u8], edits: &Edits, boundary: u64, delta: i64) -> Result<Option<Vec<u8>>> {
    let m = children(moov, 0, moov.len()).first().copied().ok_or_else(|| TagError::malformed("a broken moov atom"))?;
    let base = (m.start + m.header) as usize;
    let mut changed = false;
    let mut error = None;
    let mut ilst_fn = |old: Option<&[u8]>| -> Option<Vec<u8>> {
        let mut l = Ilst::parse(old.unwrap_or(&[]));
        let before = l.items.clone();
        if let Err(e) = l.apply(edits) {
            error = Some(e);
        }
        changed = l.items != before;
        if old.is_none() && l.items.is_empty() {
            return None;
        }
        let b = l.to_bytes();
        Some(b[8..].to_vec())
    };
    let mut meta_fn = |old: Option<&[u8]>| -> Option<Vec<u8>> {
        let old = old.unwrap_or(&[0, 0, 0, 0]);
        let full = meta_is_full(old);
        let skip = if full { 4 } else { 0 };
        let mut out = old[..skip.min(old.len())].to_vec();
        let mut kids = with_child(old, skip.min(old.len()), old.len(), b"ilst", true, &mut ilst_fn);
        if !children(&kids, 0, kids.len()).iter().any(|a| &a.kind == b"hdlr") {
            let mut k = itunes_hdlr();
            k.extend_from_slice(&kids);
            kids = k;
        }
        out.extend_from_slice(&kids);
        Some(out)
    };
    let mut udta_fn = |old: Option<&[u8]>| -> Option<Vec<u8>> {
        let old = old.unwrap_or(&[]);
        Some(with_child(old, 0, old.len(), b"meta", true, &mut meta_fn))
    };
    let mut payload = with_child(moov, base, m.end as usize, b"udta", false, &mut udta_fn);
    if let Some(e) = error {
        return Err(e);
    }
    if !changed {
        return Ok(None);
    }
    if delta != 0 {
        payload = move_offsets(&payload, boundary, delta)?;
    }
    Ok(Some(atom(b"moov", &payload)))
}

/// A `moov` payload with every track's chunk offsets at or past `boundary` moved by `delta` (an `stco` that
/// can't hold them made a `co64`).
fn move_offsets(b: &[u8], boundary: u64, delta: i64) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(b.len());
    let kids = children(b, 0, b.len());
    let parsed_to = kids.last().map_or(0, |a| a.end as usize);
    for a in kids {
        let p = &b[(a.start + a.header) as usize..a.end as usize];
        match &a.kind {
            b"trak" | b"mdia" | b"minf" | b"stbl" => {
                out.extend_from_slice(&atom(&a.kind, &move_offsets(p, boundary, delta)?))
            }
            b"stco" | b"co64" if p.len() >= 8 => {
                let wide = &a.kind == b"co64";
                let n = u32::from_be_bytes([p[4], p[5], p[6], p[7]]) as usize;
                let w = if wide { 8 } else { 4 };
                if (p.len() - 8) / w < n {
                    return Err(TagError::malformed("a chunk offset table ends early"));
                }
                let mut offsets = Vec::with_capacity(n);
                for i in 0..n {
                    let s = 8 + i * w;
                    let o = if wide {
                        u64::from_be_bytes(p[s..s + 8].try_into().unwrap_or([0; 8]))
                    } else {
                        u64::from(u32::from_be_bytes([p[s], p[s + 1], p[s + 2], p[s + 3]]))
                    };
                    let o = if o >= boundary {
                        o.checked_add_signed(delta).ok_or_else(|| TagError::malformed("a chunk offset out of range"))?
                    } else {
                        o
                    };
                    offsets.push(o);
                }
                let need_wide = wide || offsets.iter().any(|&o| o > u64::from(u32::MAX));
                let mut q = p[..8].to_vec();
                for o in offsets {
                    if need_wide {
                        q.extend_from_slice(&o.to_be_bytes());
                    } else {
                        q.extend_from_slice(&(o as u32).to_be_bytes());
                    }
                }
                out.extend_from_slice(&atom(if need_wide { b"co64" } else { b"stco" }, &q));
            }
            _ => out.extend_from_slice(&b[a.start as usize..a.end as usize]),
        }
    }
    out.extend_from_slice(&b[parsed_to..]);
    Ok(out)
}

pub(crate) fn plan(src: &mut Src<'_>, edits: &Edits, mode: Mode) -> Result<Plan> {
    let (atoms, i, moov) = read_moov(src)?;
    let m = atoms[i];
    let Some(new) = new_moov(&moov, edits, 0, 0)? else {
        let mut plan = Plan::default();
        plan.copy(0, src.len);
        return Ok(plan);
    };
    // (the moov and the free atoms beside it)
    let is_free = |a: &Atom| matches!(&a.kind, b"free" | b"skip") && !a.open_ended;
    let mut lo = i;
    while lo > 0 && is_free(&atoms[lo - 1]) {
        lo -= 1;
    }
    let mut hi = i;
    while hi + 1 < atoms.len() && is_free(&atoms[hi + 1]) {
        hi += 1;
    }
    let (rs, re) = (atoms[lo].start, atoms[hi].end);
    let room = re - rs;
    let n = new.len() as u64;
    let mut plan = Plan::default();
    if n == room || n + 8 <= room {
        plan.copy(0, rs);
        plan.data(new);
        if n < room {
            plan.data(free(room - n));
        }
        plan.copy(re, atoms.last().map_or(re, |a| a.end) - re);
        return Ok(plan);
    }
    let fragmented = children(&moov, m.header as usize, moov.len()).iter().any(|a| &a.kind == b"mvex");
    if fragmented {
        return Err(TagError::unsupported("a fragmented MP4 whose moov must grow"));
    }
    // (an atom running to the file's end without a size — an mdat — would take what is put after it: its size is
    // written, where 32 bits hold it)
    if atoms.iter().any(|a| a.open_ended && a.end - a.start > u64::from(u32::MAX)) {
        return Err(TagError::unsupported(
            "an MP4 whose last atom of 4 GiB or more runs to the file's end without a size",
        ));
    }
    let sized = |plan: &mut Plan, a: &Atom| {
        if a.open_ended {
            plan.data(((a.end - a.start) as u32).to_be_bytes().to_vec());
            plan.copy(a.start + 4, a.end - a.start - 4);
        } else {
            plan.copy(a.start, a.end - a.start);
        }
    };
    match mode {
        Mode::Handle => {
            // (the new moov appended, then the old one a free atom by its type: the file has one valid moov at
            // every moment of the write, and no media byte moves)
            plan.copy(0, m.start);
            if m.open_ended {
                plan.data(((m.end - m.start) as u32).to_be_bytes().to_vec());
            } else {
                plan.copy(m.start, 4);
            }
            plan.data(b"free".to_vec());
            plan.copy(m.start + 8, m.end - m.start - 8);
            for a in &atoms[i + 1..] {
                sized(&mut plan, a);
            }
            plan.data(new);
            plan.data(free(NEW_PADDING as u64));
        }
        Mode::Path => {
            // (the moov where it was with room after it; the media after it moved, their offsets with them)
            let media_after = atoms[hi + 1..].iter().any(|a| &a.kind == b"mdat");
            let mut region = new;
            region.extend_from_slice(&free(NEW_PADDING as u64));
            if media_after {
                let mut delta = region.len() as i64 - room as i64;
                for _ in 0..8 {
                    let mut r = new_moov(&moov, edits, re, delta)?.unwrap_or_default();
                    r.extend_from_slice(&free(NEW_PADDING as u64));
                    let d = r.len() as i64 - room as i64;
                    region = r;
                    if d == delta {
                        break;
                    }
                    delta = d;
                }
                if region.len() as i64 - room as i64 != delta {
                    return Err(TagError::unsupported("the MP4's chunk offsets couldn't be moved"));
                }
            }
            plan.copy(0, rs);
            plan.data(region);
            for a in &atoms[hi + 1..] {
                sized(&mut plan, a);
            }
        }
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asc(b: &[u8]) -> (Option<u32>, Option<u32>) {
        let mut p = Parsed::new(AudioFormat::Mp4);
        audio_specific_config(b, &mut p);
        (p.sample_rate, p.channels)
    }

    #[test]
    fn an_audio_specific_config_says_the_rate_and_channels_heard() {
        // (AAC LC: object 2, 44.1 kHz, stereo)
        assert_eq!(asc(&[0x12, 0x10]), (Some(44100), Some(2)));
        // (HE-AAC with explicit SBR: object 5, a core of 24 kHz, its extension's 48 kHz)
        assert_eq!(asc(&[0x2B, 0x11, 0x88]), (Some(48000), Some(2)));
        // (HE-AAC v2: object 29, parametric stereo over a mono core)
        assert_eq!(asc(&[0xEB, 0x09, 0x88]), (Some(48000), Some(2)));
        // (an explicit rate: index 15, then 24 bits; mono)
        assert_eq!(asc(&[0x17, 0x80, 0x5D, 0xC0, 0x08]), (Some(48000), Some(1)));
        // (cut short: nothing said)
        assert_eq!(asc(&[0x12]), (None, None));
    }

    #[test]
    fn an_esds_says_its_average_bitrate() {
        // (ES_Descriptor, DecoderConfigDescriptor of AAC with 128 kbps, DecoderSpecificInfo: LC 44.1 kHz stereo)
        let mut b = vec![0, 0, 0, 0, 3, 25, 0, 1, 0, 4, 17, 0x40, 0x15, 0, 0, 0];
        b.extend_from_slice(&160_000u32.to_be_bytes());
        b.extend_from_slice(&128_000u32.to_be_bytes());
        b.extend_from_slice(&[5, 2, 0x12, 0x10, 6, 1, 2]);
        let mut p = Parsed::new(AudioFormat::Mp4);
        esds(&b, &mut p);
        assert_eq!((p.bitrate, p.sample_rate, p.channels), (Some(128_000), Some(44100), Some(2)));
    }
}
