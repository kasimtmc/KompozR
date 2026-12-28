//! Vorbis comments (FLAC's VORBIS_COMMENT block, Ogg Vorbis' comment header, Opus' `OpusTags`) and FLAC's PICTURE
//! block (FLAC's own blocks, and Ogg's `METADATA_BLOCK_PICTURE` comments in base64).

use crate::error::{Result, TagError};
use crate::model::{self, Edits, Fields, Picture, PictureType, RawTag, TagFormat, TagKey, add, add_pair, pair_after};
use crate::text;

/// A Vorbis comment list: its vendor string and its comments, each `NAME=value` as stored (its bytes kept).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Comments {
    pub(crate) vendor: Vec<u8>,
    pub(crate) entries: Vec<Vec<u8>>,
}

/// The field name of a comment (before its `=`), uppercased; none where it has no `=`.
fn name_of(entry: &[u8]) -> Option<String> {
    let eq = entry.iter().position(|&b| b == b'=')?;
    Some(String::from_utf8_lossy(&entry[..eq]).to_ascii_uppercase())
}

fn value_of(entry: &[u8]) -> &[u8] {
    entry.iter().position(|&b| b == b'=').map_or(&[][..], |eq| &entry[eq + 1..])
}

impl Comments {
    /// A comment list's bytes (from its vendor length, little-endian), and where it ends.
    pub(crate) fn parse(b: &[u8]) -> Result<(Comments, usize)> {
        let bad = || TagError::malformed("a Vorbis comment list ends early");
        let u32_at = |at: usize| -> Result<usize> {
            let s = text::span(b, at, 4).ok_or_else(bad)?;
            Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
        };
        let vlen = u32_at(0)?;
        let vendor = text::span(b, 4, vlen).ok_or_else(bad)?.to_vec();
        let mut at = 4 + vlen;
        let count = u32_at(at)?;
        at += 4;
        // (each takes at least 4 bytes: a count past what the bytes could hold is a broken one)
        if count > (b.len() - at) / 4 {
            return Err(bad());
        }
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let n = u32_at(at)?;
            at += 4;
            entries.push(text::span(b, at, n).ok_or_else(bad)?.to_vec());
            at += n;
        }
        Ok((Comments { vendor, entries }, at))
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(self.vendor.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.vendor);
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for e in &self.entries {
            out.extend_from_slice(&(e.len() as u32).to_le_bytes());
            out.extend_from_slice(e);
        }
        out
    }

    /// The values of a field, whatever its case.
    pub(crate) fn values(&self, name: &str) -> Vec<String> {
        self.entries.iter().filter(|e| name_of(e).is_some_and(|n| n == name)).map(|e| text::utf8(value_of(e))).collect()
    }

    /// The fields' values, as the keys name them (their other names read where the usual one is missing:
    /// `ALBUM ARTIST`, `TOTALTRACKS`, `YEAR`, `DESCRIPTION`, a `TRACKNUMBER` of `3/12`); `opus`: Opus' R128 gains
    /// read as ReplayGain's (+5 dB: R128's -23 LUFS against ReplayGain's 89 dB).
    pub(crate) fn fields(&self, opus: bool) -> Fields {
        let mut f = Fields::new();
        let first = |names: &[&str]| names.iter().map(|n| self.values(n)).find(|v| !v.is_empty()).unwrap_or_default();
        for key in TagKey::ALL {
            if !key.is_number() {
                for v in first(&names(key)) {
                    add(&mut f, key, v);
                }
            }
        }
        // (a total from the first of its names that has one, 0 being none; else a `TRACKNUMBER` of `3/12`'s)
        for (number, total, nname) in [
            (TagKey::TrackNumber, TagKey::TrackTotal, "TRACKNUMBER"),
            (TagKey::DiscNumber, TagKey::DiscTotal, "DISCNUMBER"),
        ] {
            for name in names(total) {
                if !f.contains_key(&total) {
                    for v in self.values(name) {
                        add(&mut f, total, v);
                    }
                }
            }
            if let Some(v) = self.values(nname).first() {
                add_pair(&mut f, number, total, v);
            }
        }
        if opus {
            for (key, name) in
                [(TagKey::ReplayGainTrackGain, "R128_TRACK_GAIN"), (TagKey::ReplayGainAlbumGain, "R128_ALBUM_GAIN")]
            {
                if !f.contains_key(&key)
                    && let Some(q) = self.values(name).first().and_then(|v| v.trim().parse::<i32>().ok())
                {
                    add(&mut f, key, model::format_gain(q as f32 / 256.0 + 5.0));
                }
            }
        }
        f
    }

    /// The comments as raw tags.
    pub(crate) fn raw(&self) -> Vec<RawTag> {
        self.entries
            .iter()
            .map(|e| {
                let eq = e.iter().position(|&b| b == b'=').unwrap_or(e.len());
                RawTag {
                    format: TagFormat::VorbisComment,
                    key: text::utf8(&e[..eq]),
                    values: vec![text::utf8(value_of(e))],
                    data: e.clone(),
                }
            })
            .collect()
    }

    /// Every field named one of `names` replaced by `values` (as `name`), where the first of them was (else at the
    /// end); the others kept as they are.
    pub(crate) fn replace(&mut self, names: &[&str], name: &str, values: &[String]) {
        let pos = self.entries.iter().position(|e| name_of(e).is_some_and(|n| names.contains(&n.as_str())));
        let new: Vec<Vec<u8>> = values.iter().map(|v| format!("{name}={v}").into_bytes()).collect();
        // (the same values already: nothing changes, not even their order among the others)
        let current: Vec<&Vec<u8>> =
            self.entries.iter().filter(|e| name_of(e).is_some_and(|n| names.contains(&n.as_str()))).collect();
        if current.len() == new.len() && current.iter().zip(&new).all(|(a, b)| *a == b) {
            return;
        }
        self.entries.retain(|e| !name_of(e).is_some_and(|n| names.contains(&n.as_str())));
        let at = pos.unwrap_or(self.entries.len()).min(self.entries.len());
        for (i, e) in new.into_iter().enumerate() {
            self.entries.insert(at + i, e);
        }
    }

    /// The edits made to the comments (pictures aside: the caller's), `opus` for Opus' R128 gains.
    pub(crate) fn apply(&mut self, edits: &Edits, opus: bool) {
        let current = self.fields(opus);
        for (key, values) in &edits.fields {
            match key {
                k if k.is_number() => continue,
                TagKey::ReplayGainTrackGain | TagKey::ReplayGainAlbumGain if opus => {
                    let (r128, rg) = if *key == TagKey::ReplayGainTrackGain {
                        ("R128_TRACK_GAIN", "REPLAYGAIN_TRACK_GAIN")
                    } else {
                        ("R128_ALBUM_GAIN", "REPLAYGAIN_ALBUM_GAIN")
                    };
                    let q: Vec<String> = values
                        .iter()
                        .filter_map(|v| model::parse_gain(v))
                        .map(|db| (((db - 5.0) * 256.0).round().clamp(-32768.0, 32767.0) as i32).to_string())
                        .take(1)
                        .collect();
                    self.replace(&[r128, rg], r128, &q);
                }
                _ => {
                    let n = names(*key);
                    self.replace(&n, key.vorbis_name(), values);
                }
            }
        }
        for (number, total, nname, tnames) in [
            (TagKey::TrackNumber, TagKey::TrackTotal, "TRACKNUMBER", ["TRACKTOTAL", "TOTALTRACKS"]),
            (TagKey::DiscNumber, TagKey::DiscTotal, "DISCNUMBER", ["DISCTOTAL", "TOTALDISCS"]),
        ] {
            if edits.field(number).is_none() && edits.field(total).is_none() {
                continue;
            }
            let (n, t) = pair_after(edits, &current, number, total);
            let numbers: Vec<String> = n.into_iter().collect();
            self.replace(&[nname], nname, &numbers);
            let totals: Vec<String> = t.into_iter().collect();
            self.replace(&tnames, tnames[0], &totals);
        }
        for (key, values) in edits.raw_last() {
            let upper = key.to_ascii_uppercase();
            self.replace(&[upper.as_str()], &key, &values);
        }
    }
}

/// The names a key's field has in Vorbis comments, the one written first.
fn names(key: TagKey) -> Vec<&'static str> {
    match key {
        TagKey::AlbumArtist => vec!["ALBUMARTIST", "ALBUM ARTIST", "ALBUM_ARTIST"],
        TagKey::TrackTotal => vec!["TRACKTOTAL", "TOTALTRACKS"],
        TagKey::DiscTotal => vec!["DISCTOTAL", "TOTALDISCS"],
        TagKey::Date => vec!["DATE", "YEAR"],
        TagKey::Comment => vec!["COMMENT", "DESCRIPTION"],
        k => vec![k.vorbis_name()],
    }
}

/// A FLAC PICTURE block's body.
pub(crate) fn parse_picture(b: &[u8]) -> Result<Picture> {
    let bad = || TagError::malformed("a FLAC picture block ends early");
    let mut at = 0usize;
    // (the next n bytes, and the next big-endian u32)
    let mut take = |n: usize| -> Result<&[u8]> {
        let s = text::span(b, at, n).ok_or_else(bad)?;
        at += n;
        Ok(s)
    };
    let be = |s: &[u8]| u32::from_be_bytes([s[0], s[1], s[2], s[3]]);
    let picture_type = PictureType::from_code(be(take(4)?));
    let mlen = be(take(4)?) as usize;
    let mime = take(mlen)?;
    let dlen = be(take(4)?) as usize;
    let desc = take(dlen)?;
    // (width, height, depth, colours)
    take(16)?;
    let n = be(take(4)?) as usize;
    let data = take(n)?.to_vec();
    let mut mime_type = text::latin1(mime);
    if mime_type.is_empty() || mime_type == "-->" {
        mime_type = text::picture_mime(&data).unwrap_or_default().to_string();
    }
    Ok(Picture { picture_type, mime_type, description: text::utf8(desc), data })
}

/// A picture as a FLAC PICTURE block's body (its size and depth read from a PNG's or a JPEG's header).
pub(crate) fn picture_bytes(p: &Picture) -> Vec<u8> {
    let mut out = Vec::with_capacity(p.data.len() + 64);
    out.extend_from_slice(&p.picture_type.code().to_be_bytes());
    out.extend_from_slice(&(p.mime_type.len() as u32).to_be_bytes());
    out.extend_from_slice(p.mime_type.as_bytes());
    out.extend_from_slice(&(p.description.len() as u32).to_be_bytes());
    out.extend_from_slice(p.description.as_bytes());
    let (w, h, depth) = text::picture_size(&p.data).unwrap_or((0, 0, 0));
    for v in [w, h, depth, 0] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(&(p.data.len() as u32).to_be_bytes());
    out.extend_from_slice(&p.data);
    out
}

/// The pictures of `METADATA_BLOCK_PICTURE` comments (Ogg's), and of the old `COVERART` ones (base64 of a picture's
/// file, taken as a front cover).
pub(crate) fn comment_pictures(c: &Comments) -> Vec<Picture> {
    let mut out = Vec::new();
    for e in &c.entries {
        match name_of(e).as_deref() {
            Some("METADATA_BLOCK_PICTURE") => {
                if let Some(p) = text::unbase64(value_of(e)).and_then(|b| parse_picture(&b).ok()) {
                    out.push(p);
                }
            }
            Some("COVERART") => {
                if let Some(b) = text::unbase64(value_of(e)) {
                    out.push(Picture::front_cover(b));
                }
            }
            _ => {}
        }
    }
    out
}

/// The comments' pictures replaced by `pictures` as `METADATA_BLOCK_PICTURE` comments (an old `COVERART` one
/// dropped), where the first was; a picture the comments already have keeps its comment as it is.
pub(crate) fn set_comment_pictures(c: &mut Comments, pictures: &[Picture]) {
    let is_picture = |e: &Vec<u8>| matches!(name_of(e).as_deref(), Some("METADATA_BLOCK_PICTURE" | "COVERART"));
    let old: Vec<(Vec<u8>, Option<Picture>)> = c
        .entries
        .iter()
        .filter(|e| is_picture(e))
        .map(|e| {
            let p = if name_of(e).as_deref() == Some("METADATA_BLOCK_PICTURE") {
                text::unbase64(value_of(e)).and_then(|b| parse_picture(&b).ok())
            } else {
                None
            };
            (e.clone(), p)
        })
        .collect();
    let new: Vec<Vec<u8>> = pictures
        .iter()
        .map(|p| match old.iter().find(|(_, o)| o.as_ref() == Some(p)) {
            Some((e, _)) => e.clone(),
            None => format!("METADATA_BLOCK_PICTURE={}", text::base64(&picture_bytes(p))).into_bytes(),
        })
        .collect();
    let pos = c.entries.iter().position(is_picture).unwrap_or(c.entries.len());
    c.entries.retain(|e| !is_picture(e));
    let at = pos.min(c.entries.len());
    for (i, e) in new.into_iter().enumerate() {
        c.entries.insert(at + i, e);
    }
}

/// The comments' changed fields and pictures (`pictures_in_comments`: Ogg's, else the caller's).
pub(crate) fn apply_all(c: &mut Comments, edits: &Edits, opus: bool, pictures_in_comments: bool) {
    c.apply(edits, opus);
    if pictures_in_comments && let Some(p) = &edits.pictures {
        set_comment_pictures(c, p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comments(entries: &[&str]) -> Comments {
        Comments { vendor: b"test".to_vec(), entries: entries.iter().map(|e| e.as_bytes().to_vec()).collect() }
    }

    #[test]
    fn a_number_0_reads_as_none_and_a_total_alone_keeps_its_own_field() {
        let f = comments(&["TRACKNUMBER=0", "TRACKTOTAL=12", "DISCNUMBER=0/2"]).fields(false);
        assert_eq!(f.get(&TagKey::TrackNumber), None);
        assert_eq!(f[&TagKey::TrackTotal], vec!["12"]);
        assert_eq!(f.get(&TagKey::DiscNumber), None);
        assert_eq!(f[&TagKey::DiscTotal], vec!["2"]);
        // (a total 0 under the usual name: the other name's)
        let f = comments(&["TRACKTOTAL=0", "TOTALTRACKS=9"]).fields(false);
        assert_eq!(f[&TagKey::TrackTotal], vec!["9"]);

        let strings =
            |c: &Comments| c.entries.iter().map(|e| String::from_utf8(e.clone()).unwrap()).collect::<Vec<_>>();
        let set = |c: &mut Comments, n: Option<&str>, total: Option<&str>| {
            let mut e = Edits::default();
            e.fields.insert(TagKey::DiscNumber, n.into_iter().map(str::to_string).collect());
            e.fields.insert(TagKey::DiscTotal, total.into_iter().map(str::to_string).collect());
            c.apply(&e, false);
        };
        let mut c = comments(&["A=1", "DISCNUMBER=1/2", "TOTALDISCS=2"]);
        set(&mut c, None, Some("2"));
        assert_eq!(strings(&c), ["A=1", "DISCTOTAL=2"], "no DISCNUMBER, the total under its usual name");
        set(&mut c, Some("1"), Some("2"));
        assert_eq!(strings(&c), ["A=1", "DISCTOTAL=2", "DISCNUMBER=1"]);
        set(&mut c, Some("1"), None);
        assert_eq!(strings(&c), ["A=1", "DISCNUMBER=1"]);
        set(&mut c, None, None);
        assert_eq!(strings(&c), ["A=1"]);
    }

    #[test]
    fn comments_round_trip_and_read_their_other_names() {
        let c = comments(&["title=Şarkı", "ALBUM ARTIST=Grup", "TRACKNUMBER=3/12", "YEAR=1987", "X-ODD=keep"]);
        let (back, end) = Comments::parse(&c.to_bytes()).unwrap();
        assert_eq!(back, c);
        assert_eq!(end, c.to_bytes().len());
        let f = c.fields(false);
        assert_eq!(f[&TagKey::Title], vec!["Şarkı"]);
        assert_eq!(f[&TagKey::AlbumArtist], vec!["Grup"]);
        assert_eq!(f[&TagKey::TrackNumber], vec!["3"]);
        assert_eq!(f[&TagKey::TrackTotal], vec!["12"]);
        assert_eq!(f[&TagKey::Date], vec!["1987"]);
    }

    #[test]
    fn an_edit_replaces_its_field_where_it_was_and_keeps_the_rest() {
        let mut c = comments(&["A=1", "TITLE=old", "B=2", "TRACKNUMBER=3/12", "C=3"]);
        let mut e = Edits::default();
        e.fields.insert(TagKey::Title, vec!["new".into()]);
        e.fields.insert(TagKey::TrackNumber, vec!["4".into()]);
        c.apply(&e, false);
        let s: Vec<String> = c.entries.iter().map(|e| String::from_utf8(e.clone()).unwrap()).collect();
        assert_eq!(s, ["A=1", "TITLE=new", "B=2", "TRACKNUMBER=4", "C=3", "TRACKTOTAL=12"]);
    }

    #[test]
    fn opus_gains_are_r128() {
        let mut c = comments(&["R128_TRACK_GAIN=-1280"]);
        assert_eq!(c.fields(true)[&TagKey::ReplayGainTrackGain], vec!["+0.00 dB"]);
        let mut e = Edits::default();
        e.fields.insert(TagKey::ReplayGainTrackGain, vec!["-6.00 dB".into()]);
        c.apply(&e, true);
        assert_eq!(c.values("R128_TRACK_GAIN"), vec!["-2816"]);
    }

    #[test]
    fn a_picture_round_trips_through_its_comment() {
        let p = Picture::new(PictureType::BackCover, "image/png", "arka", vec![1, 2, 3]);
        let mut c = comments(&["TITLE=x", "COVERART=AAEC"]);
        set_comment_pictures(&mut c, std::slice::from_ref(&p));
        assert_eq!(comment_pictures(&c), vec![p]);
        assert_eq!(c.entries.len(), 2);
    }
}
