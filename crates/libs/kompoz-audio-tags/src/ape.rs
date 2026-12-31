//! APEv2 (and APEv1, read): the tag at an MP3's end, before ID3v1. Updated where a file has one, its items kept
//! byte for byte but those of the changed fields; written as APEv2 with its header.

use crate::model::{
    Edits, Fields, Picture, PictureType, RawTag, TagFormat, TagKey, add, add_pair, join_pair, pair_after, total_names,
};
use crate::text;

/// An item: its flags, key and value as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) flags: u32,
    pub(crate) key: String,
    pub(crate) value: Vec<u8>,
}

impl Item {
    fn is_text(&self) -> bool {
        self.flags & 0x6 == 0
    }

    fn text_values(&self) -> Vec<String> {
        if !self.is_text() {
            return Vec::new();
        }
        self.value.split(|&b| b == 0).map(text::utf8).filter(|s| !s.is_empty()).collect()
    }
}

/// A tag's items.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tag {
    pub(crate) items: Vec<Item>,
}

/// Where an APE tag ends at `end` (its footer's last byte there): its start (its header's, where it has one) and
/// its footer's version, items' size and count; none where there's no footer.
pub(crate) fn locate(footer: &[u8], end: u64) -> Option<(u64, u32, u32, u32)> {
    if footer.len() != 32 || &footer[..8] != b"APETAGEX" {
        return None;
    }
    let u = |at: usize| u32::from_le_bytes([footer[at], footer[at + 1], footer[at + 2], footer[at + 3]]);
    let (version, size, count, flags) = (u(8), u(12), u(16), u(20));
    if flags & (1 << 29) != 0 || size < 32 {
        return None;
    }
    let total = u64::from(size) + if flags & (1 << 31) != 0 { 32 } else { 0 };
    let start = end.checked_sub(total)?;
    Some((start, version, size, count))
}

impl Tag {
    /// The items of `items` (the bytes between the header and the footer), `count` of them.
    pub(crate) fn parse(items: &[u8], count: u32) -> Tag {
        let mut out = Vec::new();
        let mut at = 0usize;
        for _ in 0..count {
            let Some(h) = items.get(at..at + 8) else { break };
            let len = u32::from_le_bytes([h[0], h[1], h[2], h[3]]) as usize;
            let flags = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
            let Some(nul) = items.get(at + 8..).and_then(|r| r.iter().position(|&b| b == 0)) else { break };
            let key = text::latin1(&items[at + 8..at + 8 + nul]);
            let start = at + 8 + nul + 1;
            let Some(value) = start.checked_add(len).and_then(|e| items.get(start..e)) else { break };
            out.push(Item { flags, key, value: value.to_vec() });
            at = start + len;
        }
        Tag { items: out }
    }

    /// The tag's bytes: header, items, footer (APEv2).
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut items = Vec::new();
        for i in &self.items {
            items.extend_from_slice(&(i.value.len() as u32).to_le_bytes());
            items.extend_from_slice(&i.flags.to_le_bytes());
            items.extend_from_slice(i.key.as_bytes());
            items.push(0);
            items.extend_from_slice(&i.value);
        }
        let size = items.len() as u32 + 32;
        let count = self.items.len() as u32;
        let block = |header: bool| {
            let mut b = b"APETAGEX".to_vec();
            b.extend_from_slice(&2000u32.to_le_bytes());
            b.extend_from_slice(&size.to_le_bytes());
            b.extend_from_slice(&count.to_le_bytes());
            let flags: u32 = (1 << 31) | if header { 1 << 29 } else { 0 };
            b.extend_from_slice(&flags.to_le_bytes());
            b.extend_from_slice(&[0; 8]);
            b
        };
        let mut out = block(true);
        out.extend_from_slice(&items);
        out.extend_from_slice(&block(false));
        out
    }

    fn values(&self, keys: &[&str]) -> Vec<String> {
        keys.iter()
            .map(|k| {
                self.items
                    .iter()
                    .filter(|i| i.key.eq_ignore_ascii_case(k))
                    .flat_map(Item::text_values)
                    .collect::<Vec<_>>()
            })
            .find(|v| !v.is_empty())
            .unwrap_or_default()
    }

    pub(crate) fn fields(&self) -> Fields {
        let mut f = Fields::new();
        for key in TagKey::ALL {
            if key.is_number() {
                continue;
            }
            for v in self.values(&keys(key)) {
                add(&mut f, key, v);
            }
        }
        // (`number[/total]`; a total without a number in an item of its own: see `apply`)
        for (number, total, key) in
            [(TagKey::TrackNumber, TagKey::TrackTotal, "Track"), (TagKey::DiscNumber, TagKey::DiscTotal, "Disc")]
        {
            if let Some(v) = self.values(&[key]).first() {
                add_pair(&mut f, number, total, v);
            }
            for name in total_names(total) {
                if !f.contains_key(&total)
                    && let Some(v) = self.values(&[name]).first()
                {
                    add(&mut f, total, v.clone());
                }
            }
        }
        f
    }

    pub(crate) fn pictures(&self) -> Vec<Picture> {
        self.items
            .iter()
            .filter(|i| !i.is_text())
            .filter_map(|i| {
                let t = PictureType::from_ape_key(&i.key)?;
                let nul = i.value.iter().position(|&b| b == 0)?;
                let data = i.value[nul + 1..].to_vec();
                let mime = text::picture_mime(&data).unwrap_or_default();
                Some(Picture {
                    picture_type: t,
                    mime_type: mime.into(),
                    description: text::utf8(&i.value[..nul]),
                    data,
                })
            })
            .collect()
    }

    pub(crate) fn raw(&self) -> Vec<RawTag> {
        self.items
            .iter()
            .map(|i| RawTag {
                format: TagFormat::Ape,
                key: i.key.clone(),
                values: i.text_values(),
                data: i.value.clone(),
            })
            .collect()
    }

    fn set(&mut self, remove: &[&str], key: &str, values: &[String]) {
        let picked = |i: &Item| remove.iter().any(|k| i.key.eq_ignore_ascii_case(k));
        let new: Vec<Item> = if values.is_empty() {
            Vec::new()
        } else {
            let written = self.items.iter().find(|i| picked(i)).map_or(key.to_string(), |i| i.key.clone());
            vec![Item { flags: 0, key: written, value: values.join("\0").into_bytes() }]
        };
        let current: Vec<&Item> = self.items.iter().filter(|i| picked(i)).collect();
        if current.len() == new.len() && current.iter().zip(&new).all(|(a, b)| a.value == b.value) {
            return;
        }
        let pos = self.items.iter().position(picked).unwrap_or(self.items.len());
        let before = self.items[..pos].iter().filter(|i| picked(i)).count();
        self.items.retain(|i| !picked(i));
        let at = (pos - before).min(self.items.len());
        for (k, i) in new.into_iter().enumerate() {
            self.items.insert(at + k, i);
        }
    }

    pub(crate) fn apply(&mut self, edits: &Edits) {
        let current = self.fields();
        for (key, values) in &edits.fields {
            if key.is_number() {
                continue;
            }
            let k = keys(*key);
            self.set(&k, k[0], values);
        }
        for (number, total, key) in
            [(TagKey::TrackNumber, TagKey::TrackTotal, "Track"), (TagKey::DiscNumber, TagKey::DiscTotal, "Disc")]
        {
            if edits.field(number).is_some() || edits.field(total).is_some() {
                // (`Track` and `Disc` are `number[/total]`: a total without a number is kept in an item
                // `TRACKTOTAL`/`DISCTOTAL` of its own, as ID3v2's is in a TXXX)
                let (n, t) = pair_after(edits, &current, number, total);
                let v: Vec<String> = join_pair(n.as_deref(), t.as_deref()).into_iter().collect();
                self.set(&[key], key, &v);
                let alone: Vec<String> = t.filter(|_| n.is_none()).into_iter().collect();
                self.set(&total_names(total), total_names(total)[0], &alone);
            }
        }
        if let Some(pictures) = &edits.pictures {
            let mut items: Vec<Item> = Vec::new();
            for p in pictures {
                let key = p.picture_type.ape_key();
                // (APEv2 holds one picture of a type: the first)
                if items.iter().any(|i| i.key.eq_ignore_ascii_case(key)) {
                    continue;
                }
                let old = self.items.iter().find(|i| {
                    i.key.eq_ignore_ascii_case(key) && Tag { items: vec![(*i).clone()] }.pictures().first() == Some(p)
                });
                items.push(match old {
                    Some(i) => i.clone(),
                    None => {
                        let ext = p.mime_type.rsplit('/').next().unwrap_or("jpg").replace("jpeg", "jpg");
                        let mut value = if p.description.is_empty() {
                            format!("cover.{ext}").into_bytes()
                        } else {
                            p.description.as_bytes().to_vec()
                        };
                        value.push(0);
                        value.extend_from_slice(&p.data);
                        Item { flags: 2, key: key.to_string(), value }
                    }
                });
            }
            let is_picture = |i: &Item| !i.is_text() && PictureType::from_ape_key(&i.key).is_some();
            let pos = self.items.iter().position(is_picture).unwrap_or(self.items.len());
            let before = self.items[..pos].iter().filter(|i| is_picture(i)).count();
            self.items.retain(|i| !is_picture(i));
            let at = (pos - before).min(self.items.len());
            for (k, i) in items.into_iter().enumerate() {
                self.items.insert(at + k, i);
            }
        }
    }

    /// The raw items set (as text) or removed, for a file whose own tag APEv2 is not (an MP3's: the edits go to
    /// its ID3v2; an item of the same key here would be read first by some players).
    pub(crate) fn apply_raw(&mut self, edits: &Edits) {
        self.apply_raw_items(edits, false);
    }

    /// (stage 21) The raw items set (as text) or removed, for a file whose own tag APEv2 is (WavPack's, Monkey's
    /// Audio's): a new key's item added.
    pub(crate) fn apply_raw_own(&mut self, edits: &Edits) {
        self.apply_raw_items(edits, true);
    }

    fn apply_raw_items(&mut self, edits: &Edits, own: bool) {
        for (key, values) in edits.raw_last() {
            if own || self.items.iter().any(|i| i.key.eq_ignore_ascii_case(&key)) {
                self.set(&[&key], &key, &values);
            }
        }
    }
}

/// A key's item keys in APEv2, the one written first.
fn keys(key: TagKey) -> Vec<&'static str> {
    match key {
        TagKey::Title => vec!["Title"],
        TagKey::Artist => vec!["Artist"],
        TagKey::Album => vec!["Album"],
        TagKey::AlbumArtist => vec!["Album Artist", "AlbumArtist", "album_artist"],
        TagKey::Date => vec!["Year", "Date"],
        TagKey::Genre => vec!["Genre"],
        TagKey::Comment => vec!["Comment"],
        TagKey::Composer => vec!["Composer"],
        TagKey::TrackNumber | TagKey::TrackTotal => vec!["Track"],
        TagKey::DiscNumber | TagKey::DiscTotal => vec!["Disc"],
        k => vec![k.vorbis_name()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(items: &[(&str, &str)]) -> Tag {
        Tag {
            items: items
                .iter()
                .map(|(k, v)| Item { flags: 0, key: k.to_string(), value: v.as_bytes().to_vec() })
                .collect(),
        }
    }

    fn set_pair(t: &mut Tag, n: Option<&str>, total: Option<&str>) {
        let mut e = Edits::default();
        e.fields.insert(TagKey::TrackNumber, n.into_iter().map(str::to_string).collect());
        e.fields.insert(TagKey::TrackTotal, total.into_iter().map(str::to_string).collect());
        t.apply(&e);
    }

    fn texts(t: &Tag) -> Vec<(String, String)> {
        t.items.iter().map(|i| (i.key.clone(), text::utf8(&i.value))).collect()
    }

    fn pair(k: &str, v: &str) -> (String, String) {
        (k.to_string(), v.to_string())
    }

    #[test]
    fn a_number_0_reads_as_none_and_a_total_alone_is_an_item_of_its_own() {
        let f = tag(&[("Track", "0/12"), ("Disc", "/2")]).fields();
        assert_eq!(f.get(&TagKey::TrackNumber), None);
        assert_eq!(f[&TagKey::TrackTotal], vec!["12"]);
        assert_eq!(f.get(&TagKey::DiscNumber), None);
        assert_eq!(f[&TagKey::DiscTotal], vec!["2"]);
        let f = tag(&[("TOTALDISCS", "3"), ("Track", "0")]).fields();
        assert_eq!(f[&TagKey::DiscTotal], vec!["3"]);
        assert_eq!(f.get(&TagKey::TrackNumber), None);

        let mut t = tag(&[("Title", "a"), ("Track", "3/12")]);
        set_pair(&mut t, None, Some("12"));
        assert_eq!(texts(&t), [pair("Title", "a"), pair("TRACKTOTAL", "12")]);
        let f = t.fields();
        assert_eq!(f.get(&TagKey::TrackNumber), None);
        assert_eq!(f[&TagKey::TrackTotal], vec!["12"]);
        set_pair(&mut t, Some("4"), Some("12"));
        assert_eq!(texts(&t), [pair("Title", "a"), pair("Track", "4/12")], "the total in `Track`, no item left");
        set_pair(&mut t, Some("4"), None);
        assert_eq!(texts(&t), [pair("Title", "a"), pair("Track", "4")]);
        set_pair(&mut t, None, None);
        assert_eq!(texts(&t), [pair("Title", "a")]);
    }
}
