use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The process's backend is one: the tests that set it run one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

/// A directory of the test's own, gone when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kompoz-share-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn write(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::write(&p, bytes).unwrap();
        p
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn block_on<T>(f: impl Future<Output = T>) -> T {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..2000 {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("no answer");
}

/// A share sheet of the test's: what it was asked, answering from a thread of its own with `answer`.
struct Fake {
    available: bool,
    asked: Mutex<Vec<ShareRequest>>,
    answer: Result<(), ShareError>,
}

impl ShareBackend for Fake {
    fn is_available(&self) -> bool {
        self.available
    }

    fn share(&self, request: ShareRequest, done: ShareDone) {
        self.asked.lock().unwrap().push(request);
        let answer = self.answer.clone();
        std::thread::spawn(move || done(answer));
    }
}

fn fake(available: bool, answer: Result<(), ShareError>) -> Arc<Fake> {
    let f = Arc::new(Fake { available, asked: Mutex::new(Vec::new()), answer });
    set_share_backend(Some(f.clone()));
    f
}

#[test]
fn the_intents_type_is_the_items_common_one() {
    assert_eq!(common_mime_type::<&str>(&[]), "text/plain");
    assert_eq!(common_mime_type(&["image/png", "image/png"]), "image/png");
    assert_eq!(common_mime_type(&["image/png", "image/jpeg", "image/png"]), "image/*");
    assert_eq!(common_mime_type(&["image/png", "video/mp4"]), "*/*");
    assert_eq!(common_mime_type(&["image/png", ""]), "*/*");
    assert_eq!(common_mime_type(&[""]), "*/*");
}

#[test]
fn files_and_texts_go_to_the_sheet_in_their_order() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Scratch::new("items");
    let png = dir.write("cat.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
    let txt = dir.write("notes.txt", b"merhaba");
    let sheet = fake(true, Ok(()));
    assert!(is_share_available());
    let shared = block_on(share(
        vec![ShareItem::File(png.clone()), ShareItem::Text("Bak".into()), ShareItem::File(txt.clone())],
        Some("Gönder".into()),
    ));
    assert_eq!(shared, Ok(()));
    block_on(share_text("https://example.com")).unwrap();
    block_on(share_files([&png])).unwrap();
    // (a content:// URI as it is, its type its provider's)
    block_on(share_files(["content://p/document/42"])).unwrap();
    let asked = sheet.asked.lock().unwrap();
    assert_eq!(asked.len(), 4);
    assert_eq!(
        asked[0].files,
        [
            SharedFile { path: png.clone(), mime_type: "image/png".into() },
            SharedFile { path: txt, mime_type: "text/plain".into() }
        ]
    );
    assert_eq!(asked[0].texts, ["Bak"]);
    assert_eq!(asked[0].title.as_deref(), Some("Gönder"));
    assert!(asked[0].window.is_none()); // (no composition's coroutine here)
    assert!(asked[1].files.is_empty() && asked[1].texts == ["https://example.com"] && asked[1].title.is_none());
    assert_eq!(asked[2].files.len(), 1);
    assert_eq!(asked[3].files, [SharedFile { path: "content://p/document/42".into(), mime_type: String::new() }]);
    drop(asked);
    set_share_backend(None);
}

#[test]
fn what_cant_be_shared_says_why() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Scratch::new("errors");
    let file = dir.write("a.txt", b"a");
    set_share_backend(None);
    assert!(!is_share_available());
    assert_eq!(block_on(share_text("x")), Err(ShareError::Unsupported));
    // Nothing to share: nothing done, wherever.
    assert_eq!(block_on(share(Vec::new(), None)), Ok(()));
    let sheet = fake(false, Ok(()));
    assert!(!is_share_available());
    assert_eq!(block_on(share_files([&file])), Err(ShareError::Unsupported));
    let sheet2 = fake(true, Err(ShareError::Failed("no app here shares".into())));
    assert_eq!(block_on(share_files([&file])), Err(ShareError::Failed("no app here shares".into())));
    // A file not there, or a folder: not asked of the sheet.
    let missing = dir.0.join("none.txt");
    assert_eq!(block_on(share_files([&missing])), Err(ShareError::NotFound(missing)));
    assert_eq!(block_on(share_files([&dir.0])), Err(ShareError::NotFound(dir.0.clone())));
    assert!(sheet.asked.lock().unwrap().is_empty());
    assert_eq!(sheet2.asked.lock().unwrap().len(), 1);
    assert_eq!(ShareError::Unsupported.to_string(), "there is no share sheet on this platform");
    set_share_backend(None);
}

#[test]
fn a_sheet_without_a_title_gets_one() {
    let request = |files: &[&str], texts: &[&str], title: Option<&str>| ShareRequest {
        files: files.iter().map(|p| SharedFile { path: PathBuf::from(p), mime_type: String::new() }).collect(),
        texts: texts.iter().map(|t| t.to_string()).collect(),
        title: title.map(str::to_string),
        window: None,
    };
    assert_eq!(title_of(&request(&["/a/b.png"], &["x"], Some("T"))), "T");
    assert_eq!(title_of(&request(&["/a/b.png"], &["x"], None)), "b.png");
    assert_eq!(title_of(&request(&[], &["first line\nsecond"], None)), "first line");
    assert_eq!(title_of(&request(&[], &[&"ç".repeat(80)], None)).chars().count(), 60);
}

#[test]
fn androids_wire_carries_the_request() {
    let request = ShareRequest {
        files: vec![
            SharedFile { path: "/sdcard/a.png".into(), mime_type: "image/png".into() },
            SharedFile { path: "content://p/document/7".into(), mime_type: String::new() },
        ],
        texts: vec!["bir".into(), "iki üç".into()],
        title: Some("Paylaş".into()),
        window: None,
    };
    let [paths, types, texts, title] = android::wire(&request);
    assert_eq!(paths, b"/sdcard/a.png\0content://p/document/7\0");
    assert_eq!(types, b"image/png\0\0");
    assert_eq!(texts, "bir\0iki üç\0".as_bytes());
    assert_eq!(title, "Paylaş".as_bytes());
    let untitled = ShareRequest { title: None, ..request };
    assert!(android::wire(&untitled)[3].is_empty());
    assert_eq!(android::answer_of("ok"), Ok(()));
    assert_eq!(android::answer_of("no app here shares"), Err(ShareError::Failed("no app here shares".into())));
}
