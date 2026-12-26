//! ID3v1 and ID3v1.1: the 128 bytes at an MP3's end (`TAG`, fixed fields in ISO-8859-1). Updated where a file has
//! one (its fields cut to their room), never added.

use crate::model::{Edits, Fields, RawTag, TagFormat, TagKey, add, number, pair_after};
use crate::text;

/// The tag's fields as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tag {
    pub(crate) bytes: [u8; 128],
}

fn field(b: &[u8]) -> String {
    text::latin1(text::trim_nuls(b)).trim_end().to_string()
}

impl Tag {
    pub(crate) fn parse(b: &[u8]) -> Option<Tag> {
        if b.len() != 128 || &b[..3] != b"TAG" {
            return None;
        }
        let mut bytes = [0u8; 128];
        bytes.copy_from_slice(b);
        Some(Tag { bytes })
    }

    fn track(&self) -> Option<u8> {
        (self.bytes[125] == 0 && self.bytes[126] != 0).then_some(self.bytes[126])
    }

    pub(crate) fn fields(&self) -> Fields {
        let b = &self.bytes;
        let mut f = Fields::new();
        add(&mut f, TagKey::Title, field(&b[3..33]));
        add(&mut f, TagKey::Artist, field(&b[33..63]));
        add(&mut f, TagKey::Album, field(&b[63..93]));
        add(&mut f, TagKey::Date, field(&b[93..97]));
        let comment_end = if self.track().is_some() { 125 } else { 127 };
        add(&mut f, TagKey::Comment, field(&b[97..comment_end]));
        if let Some(t) = self.track() {
            add(&mut f, TagKey::TrackNumber, t.to_string());
        }
        if let Some(g) = text::GENRES.get(usize::from(b[127])) {
            add(&mut f, TagKey::Genre, *g);
        }
        f
    }

    pub(crate) fn raw(&self) -> Vec<RawTag> {
        let b = &self.bytes;
        let mut out = Vec::new();
        let mut push = |key: &str, range: std::ops::Range<usize>, value: String| {
            out.push(RawTag {
                format: TagFormat::Id3v1,
                key: key.into(),
                values: vec![value],
                data: b[range].to_vec(),
            });
        };
        push("title", 3..33, field(&b[3..33]));
        push("artist", 33..63, field(&b[33..63]));
        push("album", 63..93, field(&b[63..93]));
        push("year", 93..97, field(&b[93..97]));
        let comment_end = if self.track().is_some() { 125 } else { 127 };
        push("comment", 97..comment_end, field(&b[97..comment_end]));
        if let Some(t) = self.track() {
            push("track", 126..127, t.to_string());
        }
        push("genre", 127..128, b[127].to_string());
        out
    }

    fn put(&mut self, range: std::ops::Range<usize>, value: &str) {
        let bytes = text::to_latin1_lossy(value);
        for (i, at) in range.enumerate() {
            self.bytes[at] = bytes.get(i).copied().unwrap_or(0);
        }
    }

    /// The edits made to the fields it has (the first value of each, cut to its room).
    pub(crate) fn apply(&mut self, edits: &Edits) {
        let first = |k: TagKey| edits.field(k).map(|v| v.first().cloned().unwrap_or_default());
        if let Some(v) = first(TagKey::Title) {
            self.put(3..33, &v);
        }
        if let Some(v) = first(TagKey::Artist) {
            self.put(33..63, &v);
        }
        if let Some(v) = first(TagKey::Album) {
            self.put(63..93, &v);
        }
        if let Some(v) = first(TagKey::Date) {
            self.put(93..97, &v.chars().take(4).collect::<String>());
        }
        if let Some(g) = first(TagKey::Genre) {
            self.bytes[127] = text::genre_number(&g).unwrap_or(255);
        }
        if edits.field(TagKey::TrackNumber).is_none() && edits.field(TagKey::Comment).is_none() {
            return;
        }
        let track = if edits.field(TagKey::TrackNumber).is_some() {
            let (n, _) = pair_after(edits, &self.fields(), TagKey::TrackNumber, TagKey::TrackTotal);
            n.as_deref().and_then(number).and_then(|n| u8::try_from(n).ok()).filter(|&n| n > 0)
        } else {
            self.track()
        };
        let comment = first(TagKey::Comment).unwrap_or_else(|| {
            let end = if self.track().is_some() { 125 } else { 127 };
            text::latin1(text::trim_nuls(&self.bytes[97..end]))
        });
        match track {
            Some(t) => {
                self.put(97..125, &comment);
                self.bytes[125] = 0;
                self.bytes[126] = t;
            }
            None => self.put(97..127, &comment),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(track: u8) -> Tag {
        let mut bytes = [0u8; 128];
        bytes[..3].copy_from_slice(b"TAG");
        bytes[3..6].copy_from_slice(b"abc");
        bytes[97..104].copy_from_slice(b"comment");
        bytes[126] = track;
        bytes[127] = 255;
        Tag { bytes }
    }

    #[test]
    fn a_track_byte_0_is_no_track_and_none_writes_0() {
        assert_eq!(tag(0).fields().get(&TagKey::TrackNumber), None);
        assert_eq!(tag(3).fields()[&TagKey::TrackNumber], vec!["3"]);
        let mut t = tag(3);
        let mut e = Edits::default();
        e.fields.insert(TagKey::TrackNumber, Vec::new());
        t.apply(&e);
        assert_eq!(t.bytes[126], 0);
        assert_eq!(t.fields().get(&TagKey::TrackNumber), None);
        assert_eq!(t.fields()[&TagKey::Comment], vec!["comment"]);
        e.fields.insert(TagKey::TrackNumber, vec!["7".into()]);
        t.apply(&e);
        assert_eq!((t.bytes[125], t.bytes[126]), (0, 7));
    }
}
