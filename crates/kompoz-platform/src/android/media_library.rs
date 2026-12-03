//! The media library's tree as it crosses to Android's side (kompoz-media-session's library, `:kompoz-media`'s
//! KompozMediaLibrary): JSON (Android parses it with its own `org.json`, and keeps it on disk as it is, for the
//! system's browsers while the app isn't running), and the items a browser asked to play coming back as their places
//! in it — each item numbered depth first, itself before its children ([`LibraryItem::preorder`]), as the Kotlin side
//! numbers them while reading it. Both sides change the tree on the UI thread only, so a number always means the tree
//! shown last.
//!
//! Pure, tested on the host.

use kompoz_media_session::{LibraryItem, LibraryPlayRequest};
use std::fmt::Write;

/// The tree as JSON: `{"i": id, "t": title, "a": artist, "l": album, "w": artwork, "u": uri, "d": duration ms, "g":
/// group title, "bs" / "ps": the browsable / playable children's style (Media3's value), "c": children}`, the absent
/// ones left out.
pub fn to_json(root: &LibraryItem) -> String {
    let mut out = String::new();
    write_item(&mut out, root);
    out
}

fn write_item(out: &mut String, item: &LibraryItem) {
    out.push('{');
    field(out, "i", &item.id);
    out.push(',');
    field(out, "t", &item.title);
    for (key, value) in
        [("a", &item.artist), ("l", &item.album), ("w", &item.artwork_uri), ("u", &item.uri), ("g", &item.group_title)]
    {
        if let Some(v) = value {
            out.push(',');
            field(out, key, v);
        }
    }
    if item.duration_ms > 0 {
        let _ = write!(out, ",\"d\":{}", item.duration_ms);
    }
    for (key, style) in [("bs", item.browsable_style), ("ps", item.playable_style)] {
        if let Some(s) = style {
            let _ = write!(out, ",\"{key}\":{}", s.media3_value());
        }
    }
    if !item.children.is_empty() {
        out.push_str(",\"c\":[");
        for (n, child) in item.children.iter().enumerate() {
            if n > 0 {
                out.push(',');
            }
            write_item(out, child);
        }
        out.push(']');
    }
    out.push('}');
}

fn field(out: &mut String, key: &str, value: &str) {
    let _ = write!(out, "\"{key}\":");
    string(out, value);
}

/// A JSON string: `"` and `\` escaped, the control characters as `\uXXXX` (the rest UTF-8 as it is).
fn string(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The request a browser made, from the items' numbers (and the one it starts at) in `root`; numbers that aren't a
/// playable item's left out, none left: None.
pub fn resolve(root: &LibraryItem, numbers: &[i32], start: i32) -> Option<LibraryPlayRequest> {
    let all = root.preorder();
    let mut items = Vec::new();
    let mut start_index = 0;
    for (n, number) in numbers.iter().enumerate() {
        let Some(item) = usize::try_from(*number).ok().and_then(|i| all.get(i)).filter(|i| i.is_playable()) else {
            continue;
        };
        if n as i32 == start {
            start_index = items.len() as i32;
        }
        items.push((*item).clone());
    }
    (!items.is_empty()).then_some(LibraryPlayRequest { items, start_index })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_media_session::LibraryContentStyle;

    fn tree() -> LibraryItem {
        LibraryItem {
            browsable_style: Some(LibraryContentStyle::GRID),
            ..LibraryItem::folder(
                "kök",
                "Müzik",
                vec![
                    LibraryItem {
                        playable_style: Some(LibraryContentStyle::LIST),
                        artwork_uri: Some("/data/kapak.png".into()),
                        ..LibraryItem::folder(
                            "albüm",
                            "Albüm \"1\"",
                            vec![
                                LibraryItem {
                                    artist: Some("Sanatçı".into()),
                                    duration_ms: 4_000,
                                    group_title: Some("A\\B".into()),
                                    ..LibraryItem::playable("bir", "Bir\n", "file:///bir.ogg")
                                },
                                LibraryItem::playable("iki", "İki\u{1}", "https://example.org/iki.ogg"),
                            ],
                        )
                    },
                    LibraryItem::playable("tek", "Tek", "tek.ogg"),
                ],
            )
        }
    }

    #[test]
    fn the_tree_crosses_as_json() {
        assert_eq!(
            to_json(&tree()),
            concat!(
                r#"{"i":"kök","t":"Müzik","bs":2,"c":["#,
                r#"{"i":"albüm","t":"Albüm \"1\"","w":"/data/kapak.png","ps":1,"c":["#,
                r#"{"i":"bir","t":"Bir\n","a":"Sanatçı","u":"file:///bir.ogg","g":"A\\B","d":4000},"#,
                r#"{"i":"iki","t":"İki\u0001","u":"https://example.org/iki.ogg"}]},"#,
                r#"{"i":"tek","t":"Tek","u":"tek.ogg"}]}"#
            )
        );
    }

    #[test]
    fn numbers_come_back_as_the_items() {
        let root = tree();
        // (0 kök, 1 albüm, 2 bir, 3 iki, 4 tek)
        let r = resolve(&root, &[2, 3], 1).unwrap();
        assert_eq!(r.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["bir", "iki"]);
        assert_eq!(r.start_index, 1);
        // (a folder's number, and one past the tree, left out; the start follows its item)
        let r = resolve(&root, &[1, 9, 4], 2).unwrap();
        assert_eq!((r.items.len(), r.items[0].id.as_str(), r.start_index), (1, "tek", 0));
        assert_eq!(resolve(&root, &[0, -1], 0), None);
    }

    #[test]
    fn a_browser_plays_an_item_on_into_its_folder() {
        let root = tree();
        let r = root.play_request("iki").unwrap();
        assert_eq!((r.items.len(), r.start_index, r.item().unwrap().id.as_str()), (2, 1, "iki"));
        assert_eq!(r.media_items()[0].uri, "file:///bir.ogg");
        assert_eq!(r.media_items()[0].artist.as_deref(), Some("Sanatçı"));
        let r = root.play_request("tek").unwrap();
        assert_eq!(r.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["tek"]);
        assert_eq!(root.play_request("albüm"), None);
        assert_eq!(root.search("SANAT bir").iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["bir"]);
        assert_eq!(root.search("i").len(), 2);
        assert!(root.search("  ").is_empty());
    }
}
