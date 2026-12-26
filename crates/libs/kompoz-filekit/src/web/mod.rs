//! FileKit on the web: the browser's pickers (filekit.js's `pickFiles`:
//! showOpenFilePicker, showDirectoryPicker, showSaveFilePicker where it has them, else a file input), what was
//! picked read as it is picked and kept here, in memory — the page has no file system — under URIs of its own
//! (`content://kompoz/picked/<dialog>/<path>`), reached through kompoz-filekit's `ContentFiles`. What the app writes
//! to one goes to the user's file through the picker's handle (a new file in a picked folder made there), or where
//! there is no handle (a file input's, no save picker) is downloaded under its name; `FileKit.download` downloads.
//!
//! The store and its `ContentFiles` are plain Rust (tested on every host); the page's calls are the web's only (their
//! JavaScript filekit.js beside this file, the crate's `package.metadata.kompoz.web`; the answers come as the page's
//! `filepick` records, handed here by the platform's loop: kompoz_platform::backend::web's record handlers).

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod sys;

use crate::{ContentFileInfo, ContentFiles};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The URIs picked files are kept under.
pub(crate) use kompoz_platform::backend::web::PICKED;

/// A picked file's bytes, or a folder.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entry {
    File(Arc<[u8]>),
    Folder,
}

/// The files picked (and made in picked folders), by their URIs.
pub(crate) type Store = Arc<Mutex<BTreeMap<String, Entry>>>;

/// What the page is told of what the app does to its files: a file written (its key, `<dialog>/<path>`), a folder
/// made, an entry removed.
pub(crate) trait Page: Send + Sync {
    fn write(&self, key: &str, bytes: &[u8]);
    fn folder(&self, key: &str, remove: bool);
}

fn key(uri: &str) -> &str {
    uri.strip_prefix(PICKED).unwrap_or(uri)
}

/// The common types by extension (what a file input's `type` may leave empty).
fn mime_of(name: &str) -> String {
    let e = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let mime = match e.as_str() {
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "",
    };
    mime.to_string()
}

fn lock(s: &Store) -> std::sync::MutexGuard<'_, BTreeMap<String, Entry>> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

/// The store's `ContentFiles` (any thread: the web has one; the background work runs on it), telling `page`.
pub(crate) fn content_files(store: Store, page: Arc<dyn Page>) -> ContentFiles {
    let (s1, s2, s3, s4, s5, s6) = (store.clone(), store.clone(), store.clone(), store.clone(), store.clone(), store);
    let (p1, p2, p3) = (page.clone(), page.clone(), page);
    ContentFiles {
        read: Arc::new(move |uri| match lock(&s1).get(uri) {
            Some(Entry::File(bytes)) => Some(bytes.to_vec()),
            _ => None,
        }),
        write: Arc::new(move |uri, bytes| {
            if !uri.starts_with(PICKED) || matches!(lock(&s2).get(uri), Some(Entry::Folder)) {
                return false;
            }
            lock(&s2).insert(uri.to_string(), Entry::File(Arc::from(bytes)));
            p1.write(key(uri), bytes);
            true
        }),
        query: Arc::new(move |uri| {
            let name = uri.rsplit('/').next().unwrap_or("").to_string();
            match lock(&s3).get(uri)? {
                Entry::File(bytes) => Some(ContentFileInfo {
                    mime_type: mime_of(&name),
                    name,
                    size: bytes.len() as i64,
                    last_modified: 0,
                    directory: false,
                }),
                Entry::Folder => {
                    Some(ContentFileInfo { name, size: -1, directory: true, ..ContentFileInfo::default() })
                }
            }
        }),
        children: Arc::new(move |uri| {
            let prefix = format!("{uri}/");
            lock(&s4)
                .range(prefix.clone()..)
                .take_while(|(k, _)| k.starts_with(&prefix))
                .filter(|(k, _)| !k[prefix.len()..].contains('/'))
                .map(|(k, _)| (k.clone(), k[prefix.len()..].to_string()))
                .collect()
        }),
        create: Arc::new(move |parent, name, folder| {
            if !matches!(lock(&s5).get(parent), Some(Entry::Folder)) || name.is_empty() || name.contains('/') {
                return None;
            }
            let uri = format!("{parent}/{name}");
            let mut store = lock(&s5);
            if folder {
                store.insert(uri.clone(), Entry::Folder);
                drop(store);
                p2.folder(key(&uri), false);
            } else {
                store.entry(uri.clone()).or_insert_with(|| Entry::File(Arc::from(&[][..])));
            }
            Some(uri)
        }),
        remove: Arc::new(move |uri| {
            let prefix = format!("{uri}/");
            let removed = {
                let mut store = lock(&s6);
                let before = store.len();
                store.retain(|k, _| k != uri && !k.starts_with(&prefix));
                store.len() < before
            };
            if removed {
                p3.folder(key(uri), true);
            }
            removed
        }),
        // (the page keeps nothing past its own life)
        persist: Arc::new(|_| Err("a page keeps no file past its own life".into())),
    }
}

/// A dialog's answer: the items the page read (each `(kind, path)`: `file` or `dir`, its path under the pick) with
/// their bytes kept under the dialog's URIs, as `kind` (0 open, 1 folder, 2 save) gives back.
pub(crate) fn keep_picked(
    store: &Store,
    dialog: u32,
    kind: u32,
    items: Vec<(String, String, Option<Vec<u8>>)>,
) -> Vec<String> {
    let mut chosen = Vec::new();
    let mut s = store.lock().unwrap_or_else(|e| e.into_inner());
    for (what, path, bytes) in items {
        let uri = format!("{PICKED}{dialog}/{path}");
        match what.as_str() {
            "dir" => {
                s.insert(uri.clone(), Entry::Folder);
                if kind == 1 && chosen.is_empty() {
                    chosen.push(uri);
                }
            }
            _ => {
                if kind == 2 {
                    // (where to save: nothing there until it is written)
                    chosen.push(uri);
                    continue;
                }
                s.insert(uri.clone(), Entry::File(Arc::from(bytes.unwrap_or_default())));
                if kind == 0 {
                    chosen.push(uri);
                }
            }
        }
    }
    chosen
}

// ---- the page's ------------------------------------------------------------------------------------------------

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod page {
    use super::{Page, Store, content_files, keep_picked, sys};
    use crate::file_dialog::{FileDialogDone, FileDialogKind, FileDialogRequest, FileDialogResult, FileKitTypeKind};
    use kompoz_platform::backend::web::decoded;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::sync::{Arc, OnceLock};

    struct PageFiles;

    impl Page for PageFiles {
        fn write(&self, key: &str, bytes: &[u8]) {
            sys::file_write(key, bytes);
        }
        fn folder(&self, key: &str, remove: bool) {
            sys::file_folder(key, remove);
        }
    }

    fn store() -> &'static Store {
        static STORE: OnceLock<Store> = OnceLock::new();
        STORE.get_or_init(Store::default)
    }

    /// A picked file's bytes, shared (the media player plays one from them, through a blob URL).
    fn picked_bytes(uri: &str) -> Option<Arc<[u8]>> {
        match store().lock().unwrap_or_else(|e| e.into_inner()).get(uri) {
            Some(super::Entry::File(bytes)) => Some(bytes.clone()),
            _ => None,
        }
    }

    kompoz_runtime::tls::thread_local! {
        /// The dialogs shown and not answered yet: what they do, where their answer goes.
        static PENDING: RefCell<HashMap<u32, (u32, FileDialogDone)>> = RefCell::new(HashMap::new());
        static NEXT: Cell<u32> = const { Cell::new(1) };
    }

    /// The page's files and downloads, its picked files' bytes for the other libraries (the media player's), and
    /// the dialogs' answers taken, set as the platform starts (the library's start hook).
    pub(crate) fn start() {
        crate::set_content_files(Some(content_files(store().clone(), Arc::new(PageFiles))));
        crate::set_download(Some(|bytes, name| kompoz_platform::backend::web::save_file(name, bytes)));
        kompoz_platform::backend::web::set_picked_files(Some(picked_bytes));
        kompoz_platform::backend::web::on_record("filepick", filepick_record);
    }

    /// A `filepick` record (the dialog's id, the transfer of what was picked, why it failed), to its dialog.
    fn filepick_record(fields: &[String]) {
        let number = |i: usize| fields.get(i).and_then(|f| f.parse::<u32>().ok());
        let (Some(id), Some(transfer)) = (number(0), number(1)) else { return };
        picked(id, transfer, fields.get(2).map(String::as_str).unwrap_or(""));
    }

    /// What the browser's input accepts for the request: its extensions (`.pdf,.md`), or images, videos.
    fn accept_of(r: &FileDialogRequest) -> String {
        let extensions = |e: &[String]| e.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(",");
        match r.kind {
            FileDialogKind::SaveFile => extensions(&r.allowed_extensions),
            FileDialogKind::OpenDirectory => String::new(),
            FileDialogKind::OpenFiles => match r.r#type.kind {
                FileKitTypeKind::Image => "image/*".into(),
                FileKitTypeKind::Video => "video/*".into(),
                FileKitTypeKind::ImageAndVideo => "image/*,video/*".into(),
                FileKitTypeKind::File => extensions(&r.r#type.extensions),
            },
        }
    }

    /// The browser's dialog for `request`; `done` called as the page answers (a `filepick` record).
    pub(crate) fn show(request: &FileDialogRequest, done: FileDialogDone) {
        let id = NEXT.with(|n| {
            let id = n.get();
            n.set(id + 1);
            id
        });
        let kind = request.kind as u32;
        PENDING.with(|p| p.borrow_mut().insert(id, (kind, done)));
        let multiple = request.kind == FileDialogKind::OpenFiles && request.multiple;
        sys::file_pick(id, kind, &accept_of(request), multiple, &request.save_name());
    }

    /// The page's answer to dialog `id`: the transfer of what was picked (0: nothing), or why it failed.
    fn picked(id: u32, transfer: u32, error: &str) {
        let Some((kind, done)) = PENDING.with(|p| p.borrow_mut().remove(&id)) else { return };
        if !error.is_empty() {
            return done(FileDialogResult::failed(error));
        }
        if transfer == 0 {
            return done(FileDialogResult::cancelled());
        }
        let mut items = Vec::new();
        for (i, line) in kompoz_platform::backend::web::transfer_items(transfer).lines().enumerate() {
            let mut fields = line.splitn(3, '\t');
            let (what, _mime, path) = (fields.next().unwrap_or(""), fields.next(), fields.next().unwrap_or(""));
            let bytes =
                (what == "file").then(|| kompoz_platform::backend::web::transfer_data(transfer, i as u32)).flatten();
            items.push((what.to_string(), decoded(path), bytes));
        }
        kompoz_web::release(transfer);
        let chosen = keep_picked(store(), id, kind, items);
        done(FileDialogResult::chosen(chosen));
    }
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(crate) use page::{show, start};

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Told(Mutex<Vec<String>>);

    impl Page for Told {
        fn write(&self, key: &str, bytes: &[u8]) {
            self.0.lock().unwrap().push(format!("write {key} {}", bytes.len()));
        }
        fn folder(&self, key: &str, remove: bool) {
            self.0.lock().unwrap().push(format!("{} {key}", if remove { "remove" } else { "folder" }));
        }
    }

    #[test]
    fn picked_files_are_kept_read_written_and_listed() {
        let store = Store::default();
        let told = Arc::new(Told::default());
        let files = content_files(store.clone(), told.clone());
        // Files opened: their URIs, their bytes.
        let items = vec![("file".into(), "a.txt".into(), Some(b"abc".to_vec()))];
        let chosen = keep_picked(&store, 3, 0, items);
        assert_eq!(chosen, ["content://kompoz/picked/3/a.txt"]);
        assert_eq!((files.read)(&chosen[0]).unwrap(), b"abc");
        let info = (files.query)(&chosen[0]).unwrap();
        assert!(info.name == "a.txt" && info.size == 3 && info.mime_type == "text/plain" && !info.directory);
        // A folder: the one picked, its children by their names; a file made in it, written through the page.
        let items = vec![
            ("dir".into(), "docs".into(), None),
            ("file".into(), "docs/b.md".into(), Some(vec![1, 2])),
            ("dir".into(), "docs/sub".into(), None),
            ("file".into(), "docs/sub/c.txt".into(), Some(vec![3])),
        ];
        let chosen = keep_picked(&store, 4, 1, items);
        assert_eq!(chosen, ["content://kompoz/picked/4/docs"]);
        let children: Vec<String> = (files.children)(&chosen[0]).into_iter().map(|(_, n)| n).collect();
        assert_eq!(children, ["b.md", "sub"]);
        assert!((files.query)("content://kompoz/picked/4/docs/sub").unwrap().directory);
        let made = (files.create)(&chosen[0], "new.txt", false).unwrap();
        assert!((files.write)(&made, b"yeni"));
        assert_eq!((files.read)(&made).unwrap(), b"yeni");
        let folder = (files.create)(&chosen[0], "more", true).unwrap();
        assert!((files.query)(&folder).unwrap().directory && !(files.write)(&folder, b"x"));
        assert!((files.remove)("content://kompoz/picked/4/docs/sub"));
        assert!((files.read)("content://kompoz/picked/4/docs/sub/c.txt").is_none());
        assert_eq!(*told.0.lock().unwrap(), ["write 4/docs/new.txt 4", "folder 4/docs/more", "remove 4/docs/sub"]);
        // Where to save: there once written.
        let chosen = keep_picked(&store, 5, 2, vec![("file".into(), "notlar.txt".into(), None)]);
        assert!((files.query)(&chosen[0]).is_none());
        assert!((files.write)(&chosen[0], b"x") && (files.query)(&chosen[0]).is_some());
        assert!(!(files.write)("content://other/x", b"x"));
    }
}
