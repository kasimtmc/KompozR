use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The process's backend is one: the tests that set it take turns.
static BACKEND_TURN: Mutex<()> = Mutex::new(());

/// A folder of the test's own, gone when dropped.
struct TrashScratch(pub PathBuf);

impl TrashScratch {
    pub fn new(name: &str) -> TrashScratch {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kompoz-trash-api-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TrashScratch(dir)
    }

    pub fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }
}

impl Drop for TrashScratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn block_on<T>(f: impl Future<Output = T>) -> T {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..5000 {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("no answer");
}

fn item(id: &str, name: &str, deleted_at: Option<i64>) -> TrashItem {
    TrashItem { id: id.into(), name: name.into(), original_path: None, deleted_at, size: None, is_directory: false }
}

#[test]
fn without_a_backend_there_is_no_trash() {
    let _turn = BACKEND_TURN.lock().unwrap_or_else(|e| e.into_inner());
    set_trash_backend(None);
    assert!(!is_trash_available(TrashFeature::MoveToTrash));
    let here = TrashScratch::new("none");
    let file = here.write("a.txt", "a");
    assert_eq!(block_on(move_to_trash([&file])), Err(TrashError::Unsupported));
    assert_eq!(block_on(trashed_items()), Err(TrashError::Unsupported));
    assert_eq!(block_on(empty_trash()), Err(TrashError::Unsupported));
    // What isn't there is said before any backend is asked; nothing at all is done at once.
    let gone = here.0.join("yok.txt");
    assert_eq!(block_on(move_to_trash([&gone])), Err(TrashError::NotFound(gone)));
    assert_eq!(block_on(move_to_trash(Vec::<PathBuf>::new())), Ok(()));
    assert_eq!(block_on(delete_permanently(Vec::new())), Ok(()));
}

#[test]
fn items_are_listed_the_latest_first_each_once() {
    let items = latest_first(vec![
        item("a", "a", Some(1)),
        item("b", "b", None),
        item("c", "c", Some(3)),
        item("a", "again", Some(9)),
    ]);
    assert_eq!(items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
    assert_eq!(TrashError::NoTrash("/media/usb/x".into()).to_string(), "/media/usb/x can't go to a trash");
}

/// The API over Linux's trash of a fake home (its own `XDG_DATA_HOME` trash) and a top of a file system of the
/// test's own: what a file manager does, start to end.
#[cfg(target_os = "linux")]
#[test]
fn the_freedesktop_trash_through_the_api() {
    use freedesktop::{FreedesktopTrash, Trash};
    let _turn = BACKEND_TURN.lock().unwrap_or_else(|e| e.into_inner());
    let home = TrashScratch::new("home");
    let files = TrashScratch::new("files");
    let trash = Trash::at(home.0.join(".local/share/Trash"));
    set_trash_backend(Some(Arc::new(FreedesktopTrash::at(trash.clone(), vec![files.0.clone()]))));
    for feature in [TrashFeature::MoveToTrash, TrashFeature::Restore, TrashFeature::RestoreTo, TrashFeature::Empty] {
        assert!(is_trash_available(feature));
    }

    // (the files on the home trash's file system: both in the temporary folder)
    let a = files.write("Belgeler/rapor.txt", "rapor");
    let b = files.write("Belgeler/Fotoğraflar/kedi.jpg", "miyav");
    block_on(move_to_trash([&a])).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100)); // (a second later: the dates differ)
    block_on(move_to_trash([b.parent().unwrap()])).unwrap();
    assert!(!a.exists() && !b.exists());

    let items = block_on(trashed_items()).unwrap();
    assert_eq!(items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Fotoğraflar", "rapor.txt"]);
    let (folder, report) = (items[0].clone(), items[1].clone());
    assert_eq!(folder.original_path.as_deref(), b.parent());
    assert_eq!((folder.size, folder.is_directory), (Some(5), true));
    assert_eq!((report.size, report.is_directory), (Some(5), false));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    assert!(report.deleted_at.is_some_and(|t| (now - t).abs() < 10_000), "{:?} vs {now}", report.deleted_at);
    assert!(folder.deleted_at > report.deleted_at);

    // Its place taken: nothing moved, the app asked for another name.
    files.write("Belgeler/rapor.txt", "yeni");
    assert_eq!(block_on(restore_from_trash(report.clone())), Err(TrashError::AlreadyExists(a.clone())));
    let other = files.0.join("Belgeler/rapor (eski).txt");
    assert_eq!(block_on(restore_from_trash_to(report.clone(), &other)), Ok(other.clone()));
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "rapor");
    assert_eq!(block_on(restore_from_trash(report.clone())), Err(TrashError::NoSuchItem(report.id.clone())));

    // Put back where it was, its folders made again.
    std::fs::remove_dir_all(files.0.join("Belgeler")).unwrap();
    assert_eq!(block_on(restore_from_trash(folder.clone())), Ok(b.parent().unwrap().to_path_buf()));
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "miyav");

    // Deleted for good, and emptied.
    block_on(move_to_trash([&b])).unwrap();
    let c = files.write("c.txt", "c");
    block_on(move_to_trash([&c])).unwrap();
    let items = block_on(trashed_items()).unwrap();
    assert_eq!(items.len(), 2);
    let kedi = items.iter().find(|i| i.name == "kedi.jpg").unwrap().clone();
    block_on(delete_permanently([kedi.clone()])).unwrap();
    assert_eq!(block_on(trashed_items()).unwrap().iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["c.txt"]);
    assert_eq!(block_on(delete_permanently([kedi.clone()])), Err(TrashError::NoSuchItem(kedi.id)));
    block_on(empty_trash()).unwrap();
    assert!(block_on(trashed_items()).unwrap().is_empty());
    assert!(trash.files().is_dir(), "the trash itself kept");

    // A file system whose top lets no trash be made: NoTrash, the file left where it is.
    let root = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) == 0;
    let other_fs =
        std::env::current_exe().unwrap().parent().unwrap().join(format!("kompoz-trash-ro-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&other_fs);
    std::fs::create_dir_all(&other_fs).unwrap();
    let dev = |p: &Path| std::os::unix::fs::MetadataExt::dev(&std::fs::metadata(p).unwrap());
    if !root && dev(&other_fs) != dev(&home.0) {
        use std::os::unix::fs::PermissionsExt;
        let stuck = other_fs.join("salt-okunur.txt");
        std::fs::write(&stuck, "s").unwrap();
        set_trash_backend(Some(Arc::new(FreedesktopTrash::at(trash.clone(), vec![other_fs.clone()]))));
        std::fs::set_permissions(&other_fs, std::fs::Permissions::from_mode(0o555)).unwrap();
        let refused = block_on(move_to_trash([&stuck]));
        std::fs::set_permissions(&other_fs, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(refused, Err(TrashError::NoTrash(stuck.clone())));
        assert!(stuck.exists());
    } else {
        println!("(as root, or the target folder on the temporary folder's file system: the refusal not tried)");
    }
    std::fs::remove_dir_all(&other_fs).unwrap();
    set_trash_backend(None);
}
