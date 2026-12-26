//! ID3v2.2, 2.3 and 2.4: the tag at an MP3's start, in a WAV's `id3 ` chunk and an AIFF's `ID3 ` chunk.
//!
//! Read: unsynchronisation (the whole tag's in 2.2 and 2.3, each frame's in 2.4, the 2.4 tag's flag for all its
//! frames), the extended header (skipped), a 2.4 frame's data length indicator, grouping and zlib compression
//! (2.3's and 2.4's), encrypted frames kept as they are; a 2.4 tag whose frame sizes aren't synchsafe (iTunes')
//! read as written. Written in the tag's own version (a new tag: 2.4), its frames kept byte for byte but those of
//! the changed fields; text in UTF-8 in 2.4, in ISO-8859-1 or else UTF-16 in 2.2 and 2.3; without
//! unsynchronisation (needed by no reader since 2.4), the extended header (its CRC would be wrong) and a footer.

use crate::error::{Result, TagError};
use crate::io::Src;
use crate::model::{
    Edits, Fields, Picture, PictureType, RawTag, TagFormat, TagKey, add, add_pair, join_pair, pair_after, total_names,
};
use crate::text;

/// The padding a tag is given when it must grow: room for later edits.
pub(crate) const NEW_PADDING: usize = 2048;

/// A frame: its id, its flags (2.3's and 2.4's) and its body as stored (unsynchronised by the tag aside).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) id: String,
    pub(crate) flags: [u8; 2],
    pub(crate) body: Vec<u8>,
}

/// A tag: its version (2, 3 or 4) and frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tag {
    pub(crate) version: u8,
    pub(crate) frames: Vec<Frame>,
}

fn synchsafe(b: &[u8]) -> u32 {
    b.iter().fold(0u32, |acc, &x| (acc << 7) | u32::from(x & 0x7F))
}

fn to_synchsafe(n: u32) -> [u8; 4] {
    [(n >> 21) as u8 & 0x7F, (n >> 14) as u8 & 0x7F, (n >> 7) as u8 & 0x7F, n as u8 & 0x7F]
}

/// Bytes with unsynchronisation undone (each `FF 00` as `FF`).
pub(crate) fn resync(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        out.push(b[i]);
        if b[i] == 0xFF && b.get(i + 1) == Some(&0) {
            i += 1;
        }
        i += 1;
    }
    out
}

/// The length of the tag at the start of `h` (its 10-byte header: `ID3`, version, flags, size), footer included;
/// none where `h` isn't an ID3v2 header.
pub(crate) fn tag_len(h: &[u8]) -> Option<u64> {
    if h.len() < 10 || &h[..3] != b"ID3" || h[3] == 0xFF || h[4] == 0xFF || h[6..10].iter().any(|&b| b & 0x80 != 0) {
        return None;
    }
    let footer = if h[3] == 4 && h[5] & 0x10 != 0 { 10 } else { 0 };
    Some(10 + u64::from(synchsafe(&h[6..10])) + footer)
}

/// Where the file's data starts after the ID3v2 tags at its start (0 where it has none).
pub(crate) fn skip_front(src: &mut Src<'_>) -> Result<u64> {
    let mut at = 0u64;
    loop {
        let h = src.read_up_to(at, 10)?;
        match tag_len(&h) {
            Some(n) if at + n <= src.len => at += n,
            Some(_) => return Err(TagError::malformed("an ID3v2 tag past the file's end")),
            None => return Ok(at),
        }
    }
}

fn frame_id_ok(id: &[u8]) -> bool {
    id.iter().all(|&c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

impl Tag {
    /// A new, empty tag (2.4).
    pub(crate) fn new() -> Tag {
        Tag { version: 4, frames: Vec::new() }
    }

    /// The tag in `b` (from its header; more bytes after it are left).
    pub(crate) fn parse(b: &[u8]) -> Result<Tag> {
        let len = tag_len(b).ok_or_else(|| TagError::malformed("not an ID3v2 tag"))?;
        let version = b[3];
        if !(2..=4).contains(&version) {
            return Err(TagError::unsupported(format!("ID3v2.{version}")));
        }
        let flags = b[5];
        let end = usize::try_from(10 + u64::from(synchsafe(&b[6..10]))).unwrap_or(usize::MAX).min(b.len());
        let _ = len;
        let mut body = b[10..end].to_vec();
        if version < 4 && flags & 0x80 != 0 {
            body = resync(&body);
        }
        if version == 2 && flags & 0x40 != 0 {
            // (2.2's compression was never defined: such a tag's frames can't be read)
            return Ok(Tag { version, frames: Vec::new() });
        }
        let mut at = 0usize;
        if version >= 3 && flags & 0x40 != 0 && body.len() >= 4 {
            let n = if version == 4 {
                synchsafe(&body[..4]) as usize
            } else {
                (u32::from_be_bytes([body[0], body[1], body[2], body[3]]) as usize).saturating_add(4)
            };
            at = n.min(body.len());
        }
        let all_unsync = version == 4 && flags & 0x80 != 0;
        let (id_len, header_len) = if version == 2 { (3, 6) } else { (4, 10) };
        let mut frames = Vec::new();
        while at + header_len <= body.len() {
            let id = &body[at..at + id_len];
            if id[0] == 0 || !frame_id_ok(id) {
                break;
            }
            let size = match version {
                2 => usize::from(body[at + 3]) << 16 | usize::from(body[at + 4]) << 8 | usize::from(body[at + 5]),
                3 => u32::from_be_bytes([body[at + 4], body[at + 5], body[at + 6], body[at + 7]]) as usize,
                _ => frame_size_v4(&body, at),
            };
            let flags = if version == 2 { [0, 0] } else { [body[at + header_len - 2], body[at + header_len - 1]] };
            let start = at + header_len;
            let Some(stop) = start.checked_add(size).filter(|&s| s <= body.len()) else { break };
            let mut f = Frame { id: text::latin1(id), flags, body: body[start..stop].to_vec() };
            if all_unsync {
                f.body = resync(&f.body);
                f.flags[1] &= !0x02;
            }
            frames.push(f);
            at = stop;
        }
        Ok(Tag { version, frames })
    }

    /// The tag's bytes, header first, padded to `len` bytes where it fits in them, else with
    /// [`NEW_PADDING`]'s room (`len`: none for no padding but that).
    pub(crate) fn to_bytes(&self, len: Option<u64>) -> Result<Vec<u8>> {
        let mut frames = Vec::new();
        for f in &self.frames {
            let id = f.id.as_bytes();
            if self.version == 2 {
                if id.len() != 3 || f.body.len() >= 1 << 24 {
                    continue;
                }
                frames.extend_from_slice(id);
                let n = f.body.len();
                frames.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]);
            } else {
                if id.len() != 4 || f.body.len() >= 1 << 28 {
                    continue;
                }
                frames.extend_from_slice(id);
                let n = f.body.len() as u32;
                if self.version == 4 {
                    frames.extend_from_slice(&to_synchsafe(n));
                } else {
                    frames.extend_from_slice(&n.to_be_bytes());
                }
                frames.extend_from_slice(&f.flags);
            }
            frames.extend_from_slice(&f.body);
        }
        let used = 10 + frames.len() as u64;
        let total = match len {
            Some(l) if l >= used => l,
            _ => used + NEW_PADDING as u64,
        };
        let size = total - 10;
        if size >= 1 << 28 {
            return Err(TagError::unsupported("an ID3v2 tag of 256 MiB or more"));
        }
        let mut out = Vec::with_capacity(total as usize);
        out.extend_from_slice(b"ID3");
        out.extend_from_slice(&[self.version, 0, 0]);
        out.extend_from_slice(&to_synchsafe(size as u32));
        out.extend_from_slice(&frames);
        out.resize(total as usize, 0);
        Ok(out)
    }

    fn id(&self, v34: &'static str) -> &'static str {
        if self.version == 2 { v22(v34) } else { v34 }
    }

    /// The frames' contents of an id (decompressed, unsynchronisation undone; encrypted ones left out).
    fn contents(&self, id: &str) -> Vec<Vec<u8>> {
        self.frames.iter().filter(|f| f.id == id).filter_map(|f| content(self.version, f)).collect()
    }

    fn text_values(&self, id: &str) -> Vec<String> {
        self.contents(id).iter().flat_map(|c| text_frame(c)).collect()
    }

    /// `TXXX`'s values for a description, whatever its case.
    fn user_text(&self, desc: &str) -> Vec<String> {
        self.contents(self.id("TXXX"))
            .iter()
            .filter_map(|c| {
                let mut parts = text_frame(c).into_iter();
                let d = parts.next()?;
                d.eq_ignore_ascii_case(desc).then(|| parts.collect::<Vec<_>>())
            })
            .flatten()
            .collect()
    }

    /// The comment frame read as the comment: the first without a description, else the first not iTunes'
    /// (`iTunNORM`, `iTunSMPB`); its index.
    fn comment_frame(&self) -> Option<usize> {
        let id = self.id("COMM");
        let comms: Vec<(usize, String)> = self
            .frames
            .iter()
            .enumerate()
            .filter(|(_, f)| f.id == id)
            .filter_map(|(i, f)| Some((i, comment_parts(&content(self.version, f)?)?.1)))
            .collect();
        comms
            .iter()
            .find(|(_, d)| d.is_empty())
            .or_else(|| comms.iter().find(|(_, d)| !d.starts_with("iTun")))
            .map(|(i, _)| *i)
    }

    pub(crate) fn fields(&self) -> Fields {
        let mut f = Fields::new();
        for (key, id) in [
            (TagKey::Title, "TIT2"),
            (TagKey::Artist, "TPE1"),
            (TagKey::Album, "TALB"),
            (TagKey::AlbumArtist, "TPE2"),
            (TagKey::Composer, "TCOM"),
        ] {
            for v in self.text_values(self.id(id)) {
                add(&mut f, key, v);
            }
        }
        for v in self.text_values(self.id("TCON")) {
            add(&mut f, TagKey::Genre, text::id3_genre(&v));
        }
        // (`number[/total]`; a total without a number in a TXXX of its own: see `apply`)
        for (number, total, id) in
            [(TagKey::TrackNumber, TagKey::TrackTotal, "TRCK"), (TagKey::DiscNumber, TagKey::DiscTotal, "TPOS")]
        {
            if let Some(v) = self.text_values(self.id(id)).first() {
                add_pair(&mut f, number, total, v);
            }
            for name in total_names(total) {
                if !f.contains_key(&total)
                    && let Some(v) = self.user_text(name).first()
                {
                    add(&mut f, total, v.clone());
                }
            }
        }
        if let Some(d) = self.date() {
            add(&mut f, TagKey::Date, d);
        }
        if let Some(i) = self.comment_frame()
            && let Some((_, _, t)) = content(self.version, &self.frames[i]).as_deref().and_then(comment_parts)
        {
            add(&mut f, TagKey::Comment, t);
        }
        for key in [
            TagKey::ReplayGainTrackGain,
            TagKey::ReplayGainTrackPeak,
            TagKey::ReplayGainAlbumGain,
            TagKey::ReplayGainAlbumPeak,
        ] {
            for v in self.user_text(key.vorbis_name()) {
                add(&mut f, key, v);
            }
        }
        // (RVA2's master volume where there is no TXXX: its gain)
        if self.version == 4 {
            for c in self.contents("RVA2") {
                let Some(nul) = c.iter().position(|&b| b == 0) else { continue };
                let ident = text::latin1(&c[..nul]).to_ascii_lowercase();
                let key = match ident.as_str() {
                    "track" => TagKey::ReplayGainTrackGain,
                    "album" => TagKey::ReplayGainAlbumGain,
                    _ => continue,
                };
                let mut at = nul + 1;
                while at + 4 <= c.len() {
                    let channel = c[at];
                    let gain = i16::from_be_bytes([c[at + 1], c[at + 2]]) as f32 / 512.0;
                    let bits = usize::from(c[at + 3]);
                    if channel == 1 && !f.contains_key(&key) {
                        add(&mut f, key, crate::model::format_gain(gain));
                    }
                    at += 4 + bits.div_ceil(8);
                }
            }
        }
        f
    }

    /// The date: 2.4's `TDRC`, else 2.3's `TYER` with `TDAT`'s day and month (2.2's `TYE`, `TDA`).
    fn date(&self) -> Option<String> {
        if let Some(d) = self.text_values("TDRC").into_iter().next().filter(|d| !d.is_empty()) {
            return Some(d);
        }
        let year = self.text_values(self.id("TYER")).into_iter().next().filter(|y| !y.trim().is_empty())?;
        let year = year.trim().to_string();
        match self.text_values(self.id("TDAT")).first().map(|s| s.trim().to_string()) {
            Some(dm) if dm.len() == 4 && dm.chars().all(|c| c.is_ascii_digit()) && year.len() == 4 => {
                Some(format!("{year}-{}-{}", &dm[2..], &dm[..2]))
            }
            _ => Some(year),
        }
    }

    pub(crate) fn pictures(&self) -> Vec<Picture> {
        self.contents(self.id("APIC")).iter().filter_map(|c| picture(self.version, c)).collect()
    }

    pub(crate) fn raw(&self) -> Vec<RawTag> {
        self.frames
            .iter()
            .map(|f| {
                let c = content(self.version, f);
                let (key, values) = match (f.id.as_str(), &c) {
                    (id, Some(c)) if id == self.id("TXXX") => {
                        let mut parts = text_frame(c).into_iter();
                        let d = parts.next().unwrap_or_default();
                        (format!("{id}:{d}"), parts.collect())
                    }
                    (id, Some(c)) if id == self.id("COMM") || id == self.id("USLT") => match comment_parts(c) {
                        Some((_, d, t)) => (format!("{id}:{d}"), vec![t]),
                        None => (id.to_string(), Vec::new()),
                    },
                    (id, Some(c)) if id.starts_with('T') => (id.to_string(), text_frame(c)),
                    (id, Some(c)) if id.starts_with('W') && id != self.id("WXXX") => {
                        (id.to_string(), vec![text::latin1(text::trim_nuls(c))])
                    }
                    (id, _) => (id.to_string(), Vec::new()),
                };
                RawTag { format: TagFormat::Id3v2, key, values, data: f.body.clone() }
            })
            .collect()
    }

    fn encoding(&self, values: &[&str]) -> u8 {
        if self.version == 4 {
            3
        } else if values.iter().all(|v| text::to_latin1(v).is_some()) {
            0
        } else {
            1
        }
    }

    fn text_frame_of(&self, id: &str, values: &[String]) -> Frame {
        let refs: Vec<&str> = values.iter().map(String::as_str).collect();
        let enc = self.encoding(&refs);
        let mut body = vec![enc];
        for (i, v) in values.iter().enumerate() {
            if i > 0 {
                body.extend_from_slice(terminator(enc));
            }
            body.extend_from_slice(&encode(enc, v));
        }
        Frame { id: id.to_string(), flags: [0, 0], body }
    }

    fn user_text_frame(&self, desc: &str, values: &[String]) -> Frame {
        let mut all = vec![desc.to_string()];
        all.extend(values.iter().cloned());
        self.text_frame_of(self.id("TXXX"), &all)
    }

    /// A `COMM` or `USLT` frame.
    fn comment_frame_of(&self, id: &str, lang: &[u8; 3], desc: &str, value: &str) -> Frame {
        let enc = self.encoding(&[desc, value]);
        let mut body = vec![enc];
        body.extend_from_slice(lang);
        body.extend_from_slice(&encode(enc, desc));
        body.extend_from_slice(terminator(enc));
        body.extend_from_slice(&encode(enc, value));
        Frame { id: id.to_string(), flags: [0, 0], body }
    }

    fn picture_frame(&self, p: &Picture) -> Frame {
        let enc = self.encoding(&[&p.description]);
        let mut body = vec![enc];
        if self.version == 2 {
            let fmt: &[u8; 3] = match p.mime_type.as_str() {
                "image/png" => b"PNG",
                "image/gif" => b"GIF",
                "image/bmp" => b"BMP",
                _ => b"JPG",
            };
            body.extend_from_slice(fmt);
        } else {
            body.extend_from_slice(&text::to_latin1_lossy(&p.mime_type));
            body.push(0);
        }
        body.push(p.picture_type.code() as u8);
        body.extend_from_slice(&encode(enc, &p.description));
        body.extend_from_slice(terminator(enc));
        body.extend_from_slice(&p.data);
        Frame { id: self.id("APIC").to_string(), flags: [0, 0], body }
    }

    /// The frames `remove` picks replaced by `new`, where the first of them was (else at the end); none changed
    /// where `new` is what they are.
    fn replace(&mut self, remove: impl Fn(&Tag, usize, &Frame) -> bool, new: Vec<Frame>) {
        let picked: Vec<usize> = (0..self.frames.len()).filter(|&i| remove(self, i, &self.frames[i])).collect();
        if picked.len() == new.len() && picked.iter().zip(&new).all(|(&i, f)| self.frames[i] == *f) {
            return;
        }
        let pos = picked.first().copied().unwrap_or(self.frames.len());
        let before = picked.iter().filter(|&&i| i < pos).count();
        let mut k = 0;
        self.frames.retain(|_| {
            let keep = !picked.contains(&k);
            k += 1;
            keep
        });
        let at = (pos - before).min(self.frames.len());
        for (i, f) in new.into_iter().enumerate() {
            self.frames.insert(at + i, f);
        }
    }

    fn set_text(&mut self, ids: &[&str], id: &str, values: &[String]) {
        let ids: Vec<String> = ids.iter().map(|i| self.id_of(i)).collect();
        let id = self.id_of(id);
        let new = if values.is_empty() { Vec::new() } else { vec![self.text_frame_of(&id, values)] };
        self.replace(|_, _, f| ids.contains(&f.id), new);
    }

    /// The version's id for a 2.3/2.4 id (2.2's three letters), or an id as given where it is the version's own.
    fn id_of(&self, id: &str) -> String {
        if self.version == 2 && id.len() == 4 { v22(id).to_string() } else { id.to_string() }
    }

    fn set_user_text(&mut self, desc: &str, values: &[String]) {
        let txxx = self.id("TXXX");
        let existing = self
            .frames
            .iter()
            .filter(|f| f.id == txxx)
            .filter_map(|f| content(self.version, f).and_then(|c| text_frame(&c).into_iter().next()))
            .find(|d| d.eq_ignore_ascii_case(desc));
        let desc_written = existing.unwrap_or_else(|| desc.to_string());
        let new = if values.is_empty() { Vec::new() } else { vec![self.user_text_frame(&desc_written, values)] };
        let version = self.version;
        self.replace(
            |_, _, f| {
                f.id == txxx
                    && content(version, f)
                        .and_then(|c| text_frame(&c).into_iter().next())
                        .is_some_and(|d| d.eq_ignore_ascii_case(desc))
            },
            new,
        );
    }

    fn set_comment(&mut self, id: &str, desc: Option<&str>, values: &[String]) {
        let id = self.id_of(id);
        let fallback = if desc.is_none() { self.comment_frame() } else { None };
        let version = self.version;
        let matches = |i: usize, f: &Frame| {
            f.id == id
                && (Some(i) == fallback
                    || content(version, f)
                        .as_deref()
                        .and_then(comment_parts)
                        .is_some_and(|(_, d, _)| d == desc.unwrap_or("")))
        };
        let lang = self
            .frames
            .iter()
            .enumerate()
            .find(|(i, f)| matches(*i, f))
            .and_then(|(_, f)| content(version, f))
            .and_then(|c| c.get(1..4).map(|l| [l[0], l[1], l[2]]))
            .unwrap_or(*b"eng");
        let new = match values.first() {
            Some(v) => vec![self.comment_frame_of(&id, &lang, desc.unwrap_or(""), v)],
            None => Vec::new(),
        };
        self.replace(|_, i, f| matches(i, f), new);
    }

    /// The edits made to the tag.
    pub(crate) fn apply(&mut self, edits: &Edits) -> Result<()> {
        let current = self.fields();
        for (key, values) in &edits.fields {
            match key {
                TagKey::Title => self.set_text(&["TIT2"], "TIT2", values),
                TagKey::Artist => self.set_text(&["TPE1"], "TPE1", values),
                TagKey::Album => self.set_text(&["TALB"], "TALB", values),
                TagKey::AlbumArtist => self.set_text(&["TPE2"], "TPE2", values),
                TagKey::Composer => self.set_text(&["TCOM"], "TCOM", values),
                TagKey::Genre => self.set_text(&["TCON"], "TCON", values),
                TagKey::Comment => self.set_comment("COMM", None, values),
                TagKey::Date => self.set_date(values),
                TagKey::TrackNumber | TagKey::TrackTotal | TagKey::DiscNumber | TagKey::DiscTotal => {}
                k => self.set_user_text(k.vorbis_name(), values),
            }
        }
        for (number, total, id) in
            [(TagKey::TrackNumber, TagKey::TrackTotal, "TRCK"), (TagKey::DiscNumber, TagKey::DiscTotal, "TPOS")]
        {
            if edits.field(number).is_none() && edits.field(total).is_none() {
                continue;
            }
            // (TRCK and TPOS are `number[/total]`: a total without a number can't be said in them — `0/12` is
            // a number 0 to most readers —, so it is kept in a TXXX `TRACKTOTAL`/`DISCTOTAL`, as other taggers
            // keep it and read it; with a number the total is in the frame and no such TXXX is left)
            let (n, t) = pair_after(edits, &current, number, total);
            let v: Vec<String> = join_pair(n.as_deref(), t.as_deref()).into_iter().collect();
            self.set_text(&[id], id, &v);
            let names = total_names(total);
            let alone: Vec<String> = t.filter(|_| n.is_none()).into_iter().collect();
            self.set_user_text(names[0], &alone);
            self.set_user_text(names[1], &[]);
        }
        for (key, values) in edits.raw_last() {
            self.set_raw(&key, &values)?;
        }
        if let Some(pictures) = &edits.pictures {
            let apic = self.id("APIC");
            let version = self.version;
            let old: Vec<(Frame, Option<Picture>)> = self
                .frames
                .iter()
                .filter(|f| f.id == apic)
                .map(|f| (f.clone(), content(version, f).and_then(|c| picture(version, &c))))
                .collect();
            let new = pictures
                .iter()
                .map(|p| match old.iter().find(|(_, o)| o.as_ref() == Some(p)) {
                    Some((f, _)) => f.clone(),
                    None => self.picture_frame(p),
                })
                .collect();
            self.replace(|_, _, f| f.id == apic, new);
        }
        Ok(())
    }

    fn set_date(&mut self, values: &[String]) {
        let v = values.first().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if self.version == 4 {
            self.set_text(&["TYER", "TDAT", "TIME", "TRDA"], "TYER", &[]);
            let new: Vec<String> = v.into_iter().collect();
            self.set_text(&["TDRC"], "TDRC", &new);
            return;
        }
        self.set_text(&["TDRC"], "TDRC", &[]);
        let year: Vec<String> = v.as_ref().map(|d| d.chars().take(4).collect()).into_iter().collect();
        let dm: Vec<String> = v
            .as_ref()
            .filter(|d| d.len() >= 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-')
            .map(|d| format!("{}{}", &d[8..10], &d[5..7]))
            .into_iter()
            .collect();
        self.set_text(&["TYER"], "TYER", &year);
        self.set_text(&["TDAT"], "TDAT", &dm);
        self.set_text(&["TIME", "TRDA"], "TIME", &[]);
    }

    /// A raw frame set (`TXXX:desc`, `COMM:desc`, `USLT:desc`, a text frame `T…`, a URL frame `W…`) or, with no
    /// values, removed (any frame).
    fn set_raw(&mut self, key: &str, values: &[String]) -> Result<()> {
        let (id, desc) = match key.split_once(':') {
            Some((i, d)) => (i.to_string(), Some(d.to_string())),
            None => (key.to_string(), None),
        };
        let id = self.id_of(&id);
        let id_len = if self.version == 2 { 3 } else { 4 };
        if id.len() != id_len || !frame_id_ok(id.as_bytes()) {
            return Err(TagError::unsupported(format!("`{key}` isn't a frame id of ID3v2.{}", self.version)));
        }
        if id == self.id("TXXX") {
            self.set_user_text(desc.as_deref().unwrap_or(""), values);
        } else if id == self.id("COMM") || id == self.id("USLT") {
            self.set_comment(&id, Some(desc.as_deref().unwrap_or("")), values);
        } else if values.is_empty() {
            self.replace(|_, _, f| f.id == id, Vec::new());
        } else if id.starts_with('T') {
            self.set_text(&[&id], &id, values);
        } else if id.starts_with('W') && id != self.id("WXXX") {
            let body = text::to_latin1_lossy(&values[0]);
            self.replace(|_, _, f| f.id == id, vec![Frame { id: id.clone(), flags: [0, 0], body }]);
        } else {
            return Err(TagError::unsupported(format!("the frame {id} set from text (only removed)")));
        }
        Ok(())
    }
}

/// 2.2's id of a 2.3/2.4 frame.
fn v22(id: &str) -> &'static str {
    match id {
        "TIT2" => "TT2",
        "TPE1" => "TP1",
        "TALB" => "TAL",
        "TPE2" => "TP2",
        "TCOM" => "TCM",
        "TCON" => "TCO",
        "TRCK" => "TRK",
        "TPOS" => "TPA",
        "TYER" => "TYE",
        "TDAT" => "TDA",
        "TIME" => "TIM",
        "TRDA" => "TRD",
        "TDRC" => "TDR",
        "TXXX" => "TXX",
        "COMM" => "COM",
        "USLT" => "ULT",
        "APIC" => "PIC",
        "WXXX" => "WXX",
        _ => "???",
    }
}

/// A 2.4 frame's size: synchsafe, or as iTunes wrote it (big-endian) where that is what leads to the next frame.
fn frame_size_v4(body: &[u8], at: usize) -> usize {
    let raw = &body[at + 4..at + 8];
    let safe = synchsafe(raw) as usize;
    let plain = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    if safe == plain {
        return safe;
    }
    let next_ok = |size: usize| {
        let n = at + 10 + size;
        n == body.len() || body.get(n) == Some(&0) || body.get(n..n + 4).is_some_and(frame_id_ok)
    };
    if raw.iter().any(|&b| b & 0x80 != 0) || (!next_ok(safe) && next_ok(plain)) { plain } else { safe }
}

/// A frame's content: its body without what its flags add (grouping, encryption's method, the data length
/// indicator), unsynchronisation undone, decompressed; none where it is encrypted or doesn't decompress.
fn content(version: u8, f: &Frame) -> Option<Vec<u8>> {
    let [_, fl] = f.flags;
    let (compressed, encrypted, grouped, unsync, dli) = match version {
        3 => (fl & 0x80 != 0, fl & 0x40 != 0, fl & 0x20 != 0, false, false),
        4 => (fl & 0x08 != 0, fl & 0x04 != 0, fl & 0x40 != 0, fl & 0x02 != 0, fl & 0x01 != 0),
        _ => (false, false, false, false, false),
    };
    if encrypted {
        return None;
    }
    let mut b = &f.body[..];
    if version == 3 {
        if compressed {
            b = b.get(4..)?;
        }
        if grouped {
            b = b.get(1..)?;
        }
    } else if version == 4 {
        if grouped {
            b = b.get(1..)?;
        }
        if dli {
            b = b.get(4..)?;
        }
    }
    let mut out = if unsync { resync(b) } else { b.to_vec() };
    if compressed {
        out = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&out, 64 << 20).ok()?;
    }
    Some(out)
}

fn terminator(enc: u8) -> &'static [u8] {
    if enc == 1 || enc == 2 { &[0, 0] } else { &[0] }
}

fn encode(enc: u8, s: &str) -> Vec<u8> {
    match enc {
        0 => text::to_latin1_lossy(s),
        1 => text::to_utf16_bom(s),
        2 => s.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        _ => s.as_bytes().to_vec(),
    }
}

fn decode(enc: u8, b: &[u8]) -> String {
    match enc {
        0 => text::latin1(b),
        1 => text::utf16(b, false),
        2 => text::utf16(b, true),
        _ => text::utf8(b),
    }
}

/// Bytes split at the encoding's terminators (UTF-16's on even offsets).
fn split(enc: u8, b: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0;
    if enc == 1 || enc == 2 {
        let mut i = 0;
        while i + 1 < b.len() {
            if b[i] == 0 && b[i + 1] == 0 {
                out.push(&b[start..i]);
                start = i + 2;
            }
            i += 2;
        }
    } else {
        for (i, &c) in b.iter().enumerate() {
            if c == 0 {
                out.push(&b[start..i]);
                start = i + 1;
            }
        }
    }
    if start < b.len() {
        out.push(&b[start..]);
    }
    out
}

/// The first string of `b` in the encoding and the bytes after its terminator.
fn first_string(enc: u8, b: &[u8]) -> (String, &[u8]) {
    let step = if enc == 1 || enc == 2 { 2 } else { 1 };
    let mut i = 0;
    while i + step <= b.len() {
        if b[i..i + step].iter().all(|&c| c == 0) {
            return (decode(enc, &b[..i]), &b[i + step..]);
        }
        i += step;
    }
    (decode(enc, b), &[])
}

/// A text frame's values (its encoding byte first; a trailing terminator dropped; a UTF-16 value after the first
/// with its own byte order mark, or the first's order).
fn text_frame(c: &[u8]) -> Vec<String> {
    let Some((&enc, rest)) = c.split_first() else { return Vec::new() };
    let mut out: Vec<String> = split(enc, rest).into_iter().map(|p| decode(enc, p)).collect();
    while out.last().is_some_and(String::is_empty) && out.len() > 1 {
        out.pop();
    }
    if out.len() == 1 && out[0].is_empty() {
        out.clear();
    }
    out
}

/// A `COMM` or `USLT` content: its language, description and text.
fn comment_parts(c: &[u8]) -> Option<([u8; 3], String, String)> {
    let (&enc, rest) = c.split_first()?;
    let lang = [*rest.first()?, *rest.get(1)?, *rest.get(2)?];
    let (desc, after) = first_string(enc, &rest[3..]);
    let text = decode(enc, after);
    Some((lang, desc, text.trim_end_matches('\0').to_string()))
}

/// An `APIC` (2.2's `PIC`) content as a picture.
fn picture(version: u8, c: &[u8]) -> Option<Picture> {
    let (&enc, rest) = c.split_first()?;
    let (mime, rest) = if version == 2 {
        let fmt = rest.get(..3)?;
        let mime = match &fmt.to_ascii_uppercase()[..] {
            b"PNG" => "image/png",
            b"GIF" => "image/gif",
            b"BMP" => "image/bmp",
            _ => "image/jpeg",
        };
        (mime.to_string(), &rest[3..])
    } else {
        let nul = rest.iter().position(|&b| b == 0)?;
        (text::latin1(&rest[..nul]), &rest[nul + 1..])
    };
    let (&kind, rest) = rest.split_first()?;
    let (description, data) = first_string(enc, rest);
    let mut mime_type =
        if mime.contains('/') || mime.is_empty() { mime } else { format!("image/{}", mime.to_ascii_lowercase()) };
    if mime_type == "image/jpg" {
        mime_type = "image/jpeg".into();
    }
    if mime_type.is_empty() || mime_type == "-->" {
        mime_type = text::picture_mime(data).unwrap_or_default().to_string();
    }
    Some(Picture { picture_type: PictureType::from_code(u32::from(kind)), mime_type, description, data: data.to_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag_bytes(version: u8, flags: u8, frames: &[(&str, [u8; 2], Vec<u8>)]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, fl, b) in frames {
            body.extend_from_slice(id.as_bytes());
            let n = b.len() as u32;
            if version == 4 {
                body.extend_from_slice(&to_synchsafe(n));
            } else {
                body.extend_from_slice(&n.to_be_bytes());
            }
            body.extend_from_slice(fl);
            body.extend_from_slice(b);
        }
        let mut out = b"ID3".to_vec();
        out.extend_from_slice(&[version, 0, flags]);
        out.extend_from_slice(&to_synchsafe(body.len() as u32));
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn utf8_in_24_and_utf16_in_23_are_read() {
        let mut v24 = vec![3u8];
        v24.extend_from_slice("Gülümse\0Ölmez".as_bytes());
        let t = Tag::parse(&tag_bytes(4, 0, &[("TIT2", [0, 0], v24)])).unwrap();
        assert_eq!(t.fields()[&TagKey::Title], vec!["Gülümse", "Ölmez"]);
        let mut v23 = vec![1u8];
        v23.extend_from_slice(&text::to_utf16_bom("Işık"));
        v23.extend_from_slice(&[0, 0]);
        let t = Tag::parse(&tag_bytes(3, 0, &[("TPE1", [0, 0], v23)])).unwrap();
        assert_eq!(t.fields()[&TagKey::Artist], vec!["Işık"]);
    }

    #[test]
    fn unsynchronisation_is_undone_for_the_tag_and_a_frame() {
        // (2.3: the whole tag; a picture's FF D8 written as FF 00 D8)
        let mut apic = vec![0u8];
        apic.extend_from_slice(b"image/jpeg\0");
        apic.push(3);
        apic.push(0);
        apic.extend_from_slice(&[0xFF, 0x00, 0xD8, 0xFF, 0x00, 0xE0]);
        // (2.3's sizes are those before unsynchronisation, which is made of the whole tag after)
        let resynced = resync(&apic);
        let mut v23 = tag_bytes(3, 0x80, &[("APIC", [0, 0], resynced.clone())]);
        v23.truncate(10);
        let mut body = b"APIC".to_vec();
        body.extend_from_slice(&(resynced.len() as u32).to_be_bytes());
        body.extend_from_slice(&[0, 0]);
        body.extend_from_slice(&apic);
        v23[6..10].copy_from_slice(&to_synchsafe(body.len() as u32));
        v23.extend_from_slice(&body);
        let t = Tag::parse(&v23).unwrap();
        assert_eq!(t.pictures()[0].data, vec![0xFF, 0xD8, 0xFF, 0xE0]);
        // (2.4: the frame's flag)
        let t = Tag::parse(&tag_bytes(4, 0, &[("APIC", [0, 0x02], apic)])).unwrap();
        assert_eq!(t.pictures()[0].data, vec![0xFF, 0xD8, 0xFF, 0xE0]);
    }

    #[test]
    fn the_extended_header_is_skipped() {
        let mut t = tag_bytes(3, 0x40, &[]);
        let frame = b"TIT2\0\0\0\x04\0\0\0abc";
        let mut body = vec![0, 0, 0, 6, 0, 0, 0, 0, 0, 0];
        body.extend_from_slice(frame);
        t.truncate(6);
        t.extend_from_slice(&to_synchsafe(body.len() as u32));
        t.extend_from_slice(&body);
        assert_eq!(Tag::parse(&t).unwrap().fields()[&TagKey::Title], vec!["abc"]);
    }

    #[test]
    fn compressed_frames_are_read() {
        let mut content = vec![3u8];
        content.extend_from_slice("Sıkıştırılmış".as_bytes());
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&content, 6);
        let mut body = (content.len() as u32).to_be_bytes().to_vec();
        body.extend_from_slice(&z);
        let t = Tag::parse(&tag_bytes(3, 0, &[("TALB", [0, 0x80], body)])).unwrap();
        assert_eq!(t.fields()[&TagKey::Album], vec!["Sıkıştırılmış"]);
    }

    #[test]
    fn edits_keep_unknown_frames_and_write_the_version_s_encoding() {
        let unknown = ("PRIV", [0, 0], b"owner\0\x01\x02\x03".to_vec());
        let bytes = tag_bytes(3, 0, &[("TIT2", [0, 0], b"\x00old".to_vec()), unknown.clone()]);
        let mut t = Tag::parse(&bytes).unwrap();
        let mut e = Edits::default();
        e.fields.insert(TagKey::Title, vec!["Şarkı".into()]);
        e.fields.insert(TagKey::TrackNumber, vec!["4".into()]);
        e.fields.insert(TagKey::Date, vec!["1987-06-15".into()]);
        t.apply(&e).unwrap();
        let back = Tag::parse(&t.to_bytes(None).unwrap()).unwrap();
        assert_eq!(back.frames[1], Frame { id: "PRIV".into(), flags: [0, 0], body: unknown.2 });
        assert_eq!(back.frames[0].body[0], 1, "UTF-16 for what ISO-8859-1 can't hold");
        let f = back.fields();
        assert_eq!(f[&TagKey::Title], vec!["Şarkı"]);
        assert_eq!(f[&TagKey::TrackNumber], vec!["4"]);
        assert_eq!(f[&TagKey::Date], vec!["1987-06-15"]);
        assert!(back.frames.iter().any(|f| f.id == "TDAT"));
    }

    /// A text frame's body: ISO-8859-1, the values NUL-separated.
    fn text_body(values: &[&str]) -> Vec<u8> {
        let mut b = vec![0u8];
        b.extend_from_slice(values.join("\0").as_bytes());
        b
    }

    #[test]
    fn a_number_0_reads_as_none_and_a_total_alone_is_kept_in_a_txxx() {
        let t = Tag::parse(&tag_bytes(
            3,
            0,
            &[("TRCK", [0, 0], text_body(&["0/12"])), ("TPOS", [0, 0], text_body(&["/2"]))],
        ))
        .unwrap();
        let f = t.fields();
        assert_eq!(f.get(&TagKey::TrackNumber), None);
        assert_eq!(f[&TagKey::TrackTotal], vec!["12"]);
        assert_eq!(f.get(&TagKey::DiscNumber), None);
        assert_eq!(f[&TagKey::DiscTotal], vec!["2"]);
        // (another tagger's TXXX, either name)
        let t = Tag::parse(&tag_bytes(4, 0, &[("TXXX", [0, 0], text_body(&["TOTALDISCS", "3"]))])).unwrap();
        assert_eq!(t.fields()[&TagKey::DiscTotal], vec!["3"]);

        let frames = |t: &Tag| -> Vec<(String, Vec<String>)> {
            t.frames.iter().map(|f| (f.id.clone(), text_frame(&content(t.version, f).unwrap()))).collect()
        };
        let frame = |id: &str, values: &[&str]| (id.to_string(), values.iter().map(|v| v.to_string()).collect());
        let set = |t: &Tag, n: Option<&str>, total: Option<&str>| {
            let mut t = t.clone();
            let mut e = Edits::default();
            e.fields.insert(TagKey::DiscNumber, n.into_iter().map(str::to_string).collect());
            e.fields.insert(TagKey::DiscTotal, total.into_iter().map(str::to_string).collect());
            t.apply(&e).unwrap();
            Tag::parse(&t.to_bytes(None).unwrap()).unwrap()
        };
        let t = Tag::parse(&tag_bytes(3, 0, &[("TPOS", [0, 0], text_body(&["1/2"]))])).unwrap();
        let t = set(&t, None, Some("2"));
        assert_eq!(frames(&t), [frame("TXXX", &["DISCTOTAL", "2"])], "never `0/2`");
        assert_eq!(t.fields().get(&TagKey::DiscNumber), None);
        assert_eq!(t.fields()[&TagKey::DiscTotal], vec!["2"]);
        let t = set(&t, Some("1"), Some("2"));
        assert_eq!(frames(&t), [frame("TPOS", &["1/2"])], "the total in TPOS, no TXXX left");
        let t = set(&t, Some("1"), None);
        assert_eq!(frames(&t), [frame("TPOS", &["1"])]);
        let t = set(&t, None, None);
        assert!(t.frames.is_empty());
    }

    #[test]
    fn itunes_plain_sizes_in_24_are_read() {
        let long = vec![b'a'; 200];
        let mut body = vec![0u8];
        body.extend_from_slice(&long);
        let mut frames = Vec::new();
        frames.extend_from_slice(b"TIT2");
        frames.extend_from_slice(&(body.len() as u32).to_be_bytes());
        frames.extend_from_slice(&[0, 0]);
        frames.extend_from_slice(&body);
        frames.extend_from_slice(b"TALB\0\0\0\x02\0\0\0b");
        let mut t = b"ID3\x04\0\0".to_vec();
        t.extend_from_slice(&to_synchsafe(frames.len() as u32));
        t.extend_from_slice(&frames);
        let f = Tag::parse(&t).unwrap().fields();
        assert_eq!(f[&TagKey::Title][0].len(), 200);
        assert_eq!(f[&TagKey::Album], vec!["b"]);
    }
}
