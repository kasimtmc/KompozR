//! Clips as they cross to KompozClipboard and KompozDragAndDrop and back (one byte array, not a
//! `byte[][]`, little-endian): an entry of the app's, each item's representations with their bytes, for a
//! ClipData of the system's (text, HTML, URIs, and the app's own types, which Android's items can't hold: carried
//! in the item's Intent); and another app's clip described without being read (its ClipDescription: its MIME types,
//! whether it is sensitive — `ClipDescription.EXTRA_IS_SENSITIVE` — and its time stamp), read as the app asks for a
//! type. Pure: tested on the host.

use kompoz_ui::clipboard::{ClipDataReader, ClipEntry, ClipItem, ClipMetadata, MIMETYPE_TEXT_URILIST};
use std::rc::Rc;

/// Writes the wire's values.
#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u32(&mut self, v: usize) {
        self.0.extend_from_slice(&(v.min(u32::MAX as usize) as u32).to_le_bytes());
    }
    fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len());
        self.0.extend_from_slice(b);
    }
}

/// Reads them (none past the end).
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let b = self.data.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(b)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u32(&mut self) -> Option<usize> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }
    fn i64(&mut self) -> Option<i64> {
        self.take(8).map(|b| i64::from_le_bytes(b.try_into().unwrap_or([0; 8])))
    }
    fn string(&mut self) -> Option<String> {
        let n = self.u32()?;
        Some(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
}

/// An entry of the app's for KompozClipboard's `set` (and a drag's): whether it is sensitive (a byte), its MIME
/// types (a count, then each), its items (a count, then per item its representations: a count, then each one's
/// MIME type and bytes — text as UTF-8, an image as PNG, another app's read now). A representation that can't be
/// read is left out.
pub fn encode_entry(entry: &ClipEntry) -> Vec<u8> {
    let mut w = Writer::default();
    let metadata = entry.clip_metadata();
    w.0.push(metadata.is_sensitive() as u8);
    w.u32(metadata.mime_types().len());
    for mime in metadata.mime_types() {
        w.bytes(mime.as_bytes());
    }
    w.u32(entry.items().len());
    for item in entry.items() {
        let representations: Vec<(String, std::rc::Rc<[u8]>)> = item
            .mime_types()
            .into_iter()
            .filter_map(|mime| {
                let bytes = item.bytes(&mime)?;
                Some((mime, bytes))
            })
            .collect();
        w.u32(representations.len());
        for (mime, bytes) in representations {
            w.bytes(mime.as_bytes());
            w.bytes(&bytes);
        }
    }
    w.0
}

/// Another app's clip as described (KompozClipboard's `description`, a drop's): whether it is sensitive (a byte),
/// its MIME types (a count, then each), its time stamp (8 bytes; what tells a read of a clip replaced since).
#[derive(Clone, PartialEq, Debug)]
pub struct Description {
    pub metadata: ClipMetadata,
    pub timestamp: i64,
}

/// An entry of another app's clip (the clipboard's, a drop's): one item of the types it is described by, and its
/// URIs as a `text/uri-list` besides, read through `reader` (KompozClipboard's `read`). A ClipDescription names the
/// type of what its URIs hold (a gallery's photo is `image/jpeg`), never `text/uri-list`, though every item with a URI
/// can be read as one: without it a target that asks for the URIs (to show or open what was dropped) got nothing.
/// The metadata stays the description's (what the clip says it is).
pub fn entry(description: Description, reader: Rc<dyn ClipDataReader>) -> ClipEntry {
    let mut types = description.metadata.mime_types().to_vec();
    if !types.iter().any(|t| t.split(';').next().is_some_and(|e| e.trim().eq_ignore_ascii_case(MIMETYPE_TEXT_URILIST)))
    {
        types.push(MIMETYPE_TEXT_URILIST.into());
    }
    ClipEntry::with_metadata(vec![ClipItem::from_reader(types, reader)], description.metadata)
}

/// The description's bytes read; none if they aren't one.
pub fn decode_description(bytes: &[u8]) -> Option<Description> {
    let mut r = Reader { data: bytes, at: 0 };
    let sensitive = r.u8()? != 0;
    let count = r.u32()?;
    let mut mime_types = Vec::with_capacity(count.min(64));
    for _ in 0..count {
        let mime = r.string()?;
        if !mime.is_empty() && !mime_types.contains(&mime) {
            mime_types.push(mime);
        }
    }
    let timestamp = r.i64().unwrap_or(0);
    Some(Description { metadata: ClipMetadata::new(mime_types).with_sensitive(sensitive), timestamp })
}

/// A description's bytes as KompozClipboard writes them (for the tests, and what the drag of the app's own is told
/// by).
pub fn encode_description(metadata: &ClipMetadata, timestamp: i64) -> Vec<u8> {
    let mut w = Writer::default();
    w.0.push(metadata.is_sensitive() as u8);
    w.u32(metadata.mime_types().len());
    for mime in metadata.mime_types() {
        w.bytes(mime.as_bytes());
    }
    w.0.extend_from_slice(&timestamp.to_le_bytes());
    w.0
}

/// (stage 19) Which of the clipboard's changes the app is told while it follows them. Android 10 and later call
/// `OnPrimaryClipChangedListener` only for the app with the focus (or the input method), so a clip copied in another
/// app meanwhile is looked for as the window gets the focus back (as the web and Wayland without data-control do):
/// the clip's description's time stamp (`ClipDescription.getTimestamp()`, API 26; read without the clip, a read
/// Android would tell the user of) compared with the last one seen. The same stamp the listener is called for twice
/// (some systems — Xiaomi's HyperOS — call it twice for one copy) is told once.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ClipChanges {
    /// The stamp of the clip last told or seen (none: the clipboard empty).
    last: Last,
    /// Whether the window has the focus (what lets the clipboard's description be read).
    focused: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Last {
    /// Not seen: the watch began without the focus (the description can't be read then).
    #[default]
    Unknown,
    Seen(Option<i64>),
}

impl ClipChanges {
    /// The watch began, the clipboard's description's stamp as it reads now (none: empty, or not readable): a clip
    /// already there is no change.
    pub fn started(&mut self, stamp: Option<i64>) {
        self.last = if self.focused { Last::Seen(stamp) } else { Last::Unknown };
    }

    /// The listener was called, the stamp as it reads now: whether to tell the app.
    pub fn listener_called(&mut self, stamp: Option<i64>) -> bool {
        if stamp.is_some() && self.last == Last::Seen(stamp) {
            return false;
        }
        self.last = Last::Seen(stamp);
        true
    }

    /// The window got the focus (`watching`: the app follows the clipboard), the stamp as it reads now: whether to
    /// tell the app (a clip copied while it hadn't the focus, which the listener wasn't called for).
    pub fn focus_gained(&mut self, watching: bool, stamp: Option<i64>) -> bool {
        self.focused = true;
        if !watching {
            return false;
        }
        match self.last {
            // (The first look: what is there is what the watch began with.)
            Last::Unknown => {
                self.last = Last::Seen(stamp);
                false
            }
            // (Emptied meanwhile, or not readable: nothing to tell — an emptying in the foreground is the
            // listener's.)
            Last::Seen(_) if stamp.is_none() => false,
            Last::Seen(last) if last == stamp => false,
            Last::Seen(_) => {
                self.last = Last::Seen(stamp);
                true
            }
        }
    }

    /// The window lost the focus.
    pub fn focus_lost(&mut self) {
        self.focused = false;
    }
}

/// An encoded entry read back (what the tests check KompozClipboard's reading against): the sensitivity, the
/// types, and per item its representations.
#[cfg(test)]
#[allow(clippy::type_complexity)]
fn decode_entry(bytes: &[u8]) -> Option<(bool, Vec<String>, Vec<Vec<(String, Vec<u8>)>>)> {
    let mut r = Reader { data: bytes, at: 0 };
    let sensitive = r.u8()? != 0;
    let types = (0..r.u32()?).map(|_| r.string()).collect::<Option<Vec<_>>>()?;
    let items = (0..r.u32()?)
        .map(|_| {
            let n = r.u32()?;
            (0..n)
                .map(|_| {
                    let mime = r.string()?;
                    let len = r.u32()?;
                    Some((mime, r.take(len)?.to_vec()))
                })
                .collect::<Option<Vec<_>>>()
        })
        .collect::<Option<Vec<_>>>()?;
    Some((sensitive, types, items))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_ui::clipboard::{ClipItem, ClipValue};

    #[test]
    fn entries_cross_with_every_representation() {
        let item = ClipItem::of(vec![
            ("text/plain".into(), ClipValue::Text("Merhaba 👋".into())),
            ("text/html".into(), ClipValue::Text("<b>Merhaba</b> 👋".into())),
            ("application/x-kompozr-card".into(), ClipValue::Bytes(vec![1, 2, 3].into())),
        ]);
        let uris = ClipItem::with_uri("content://media/1");
        let entry = ClipEntry::with_metadata(
            vec![item, uris],
            ClipMetadata::new(vec!["text/plain".into(), "text/html".into()]).with_sensitive(true),
        );
        let (sensitive, types, items) = decode_entry(&encode_entry(&entry)).expect("an entry");
        assert!(sensitive);
        assert_eq!(types, vec!["text/plain".to_string(), "text/html".to_string()]);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0][0], ("text/plain".to_string(), "Merhaba 👋".as_bytes().to_vec()));
        assert_eq!(items[0][2], ("application/x-kompozr-card".to_string(), vec![1, 2, 3]));
        assert_eq!(items[1][0].0, "text/uri-list");
        assert!(String::from_utf8_lossy(&items[1][0].1).contains("content://media/1"));
    }

    /// A gallery's photo dropped: described as `image/jpeg` only, its content URI read as a `text/uri-list`.
    #[test]
    fn another_apps_clip_gives_its_uris() {
        struct Reader;
        impl ClipDataReader for Reader {
            fn read(&self, mime_type: &str) -> Option<Vec<u8>> {
                (mime_type == MIMETYPE_TEXT_URILIST).then(|| b"content://media/external/images/media/42\r\n".to_vec())
            }
        }
        let description = Description { metadata: ClipMetadata::new(vec!["image/jpeg".into()]), timestamp: 7 };
        let e = entry(description, Rc::new(Reader));
        assert_eq!(e.clip_metadata().mime_types(), ["image/jpeg"]);
        assert_eq!(e.uris(), ["content://media/external/images/media/42"]);
        assert!(e.files().is_empty());
        let listed = Description { metadata: ClipMetadata::new(vec!["text/uri-list".into()]), timestamp: 7 };
        assert_eq!(entry(listed, Rc::new(Reader)).items()[0].mime_types(), ["text/uri-list"]);
    }

    #[test]
    fn descriptions_are_read_without_the_clip() {
        let metadata = ClipMetadata::new(vec!["text/plain".into(), "image/png".into()]).with_sensitive(true);
        let d = decode_description(&encode_description(&metadata, 1234)).expect("a description");
        assert_eq!(d, Description { metadata, timestamp: 1234 });
        assert!(d.metadata.is_sensitive() && d.metadata.has_mime_type("image/png"));
        // (Cut short: what is there; nothing: none.)
        assert!(decode_description(&[]).is_none());
        assert!(decode_description(&[0, 1, 0, 0, 0]).is_none());
        let d = decode_description(&[0, 0, 0, 0, 0]).expect("no types, no time");
        assert_eq!((d.metadata.mime_type_count(), d.timestamp), (0, 0));
    }

    #[test]
    fn clip_changes_while_away_are_told_as_the_focus_comes_back() {
        let mut c = ClipChanges::default();
        assert!(!c.focus_gained(false, Some(1)));
        c.started(Some(1)); // (a clip already there: no change)
        assert!(!c.focus_gained(true, Some(1)));
        // Copied here: the listener tells it, once (HyperOS calls it twice for one copy).
        assert!(c.listener_called(Some(2)));
        assert!(!c.listener_called(Some(2)));
        // Away and back with the same clip: nothing; copied elsewhere meanwhile: told once.
        c.focus_lost();
        assert!(!c.focus_gained(true, Some(2)));
        c.focus_lost();
        assert!(c.focus_gained(true, Some(3)));
        assert!(!c.focus_gained(true, Some(3)));
        // Not readable (or emptied) as the focus comes: nothing told.
        c.focus_lost();
        assert!(!c.focus_gained(true, None));
        // An emptying the listener is called for is told, each time (no stamp to tell two apart).
        assert!(c.listener_called(None));
        assert!(c.listener_called(None));
        // Then a clip copied elsewhere: told as the focus comes back.
        c.focus_lost();
        assert!(c.focus_gained(true, Some(4)));
    }

    #[test]
    fn a_watch_begun_without_the_focus_takes_the_first_look_as_what_was_there() {
        let mut c = ClipChanges::default();
        c.started(None); // (no focus: the description can't be read)
        assert!(!c.focus_gained(true, Some(5)));
        c.focus_lost();
        assert!(c.focus_gained(true, Some(6)));
        // Begun again with the focus: the clip there is no change.
        c.started(Some(6));
        c.focus_lost();
        assert!(!c.focus_gained(true, Some(6)));
    }
}
