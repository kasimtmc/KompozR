//! The recent files API over a list of the test's own: an XBEL file in a temporary folder (never the user's list:
//! the user's place is asked for in a child process whose home is a folder of the test's), written and read back
//! through the suspending calls, several processes noting files in it at once (none lost: the lock), what another
//! app wrote kept.

// (the XBEL list is Linux's and Android's: Windows' is the shell's, tested in its module)
#![cfg(unix)]

use kompoz_recent_files::*;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// A temporary folder of the test's, removed as it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("kompoz-recent-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
    fn file(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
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
    for _ in 0..5000 {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("no answer");
}

/// The process's backend is one: the tests that set it take turns.
static BACKEND_TURN: Mutex<()> = Mutex::new(());

/// The child processes' part: `KOMPOZ_RECENT_CHILD=place` prints the user's list's place; `=add:<list>:<dir>:<n>`
/// notes `n` files of `dir` in the list `list`.
#[test]
fn child() {
    let Ok(what) = std::env::var("KOMPOZ_RECENT_CHILD") else { return };
    if what == "place" {
        println!("PLACE={}", recently_used_xbel_path().map(|p| p.display().to_string()).unwrap_or_default());
        return;
    }
    let mut parts = what.splitn(4, ':').skip(1);
    let (list, dir, n) =
        (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap().parse::<usize>().unwrap());
    let backend = XbelFile::at(list);
    for i in 0..n {
        let path = Path::new(dir).join(format!("f{i}.txt"));
        let entry = RecentEntry {
            path,
            mime_type: "text/plain".into(),
            app_name: format!("app-{dir}"),
            app_exec: "app %u".into(),
            groups: vec![],
            is_private: false,
        };
        backend.add(&entry).unwrap();
    }
}

fn run_child(env: &[(&str, &str)]) -> String {
    let exe = std::env::current_exe().unwrap();
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["--exact", "child", "--nocapture", "--test-threads=1"]);
    cmd.env_remove("XDG_DATA_HOME");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn the_users_list_is_in_its_data_folder() {
    let s = Scratch::new("place");
    let home = s.0.to_str().unwrap();
    let out = run_child(&[("KOMPOZ_RECENT_CHILD", "place"), ("HOME", home)]);
    assert!(out.contains(&format!("PLACE={home}/.local/share/recently-used.xbel")), "{out}");
    let data = format!("{home}/data");
    let out = run_child(&[("KOMPOZ_RECENT_CHILD", "place"), ("HOME", home), ("XDG_DATA_HOME", &data)]);
    assert!(out.contains(&format!("PLACE={data}/recently-used.xbel")), "{out}");
}

#[test]
fn files_are_noted_listed_removed_and_cleared_through_the_calls() {
    let _turn = BACKEND_TURN.lock().unwrap_or_else(|e| e.into_inner());
    let s = Scratch::new("calls");
    let list = s.0.join("data/recently-used.xbel");
    set_recent_files_backend(Some(Arc::new(XbelFile::at(&list))));
    for f in [RecentFilesFeature::Add, RecentFilesFeature::List, RecentFilesFeature::Remove, RecentFilesFeature::Clear]
    {
        assert!(is_recent_files_available(f));
    }
    let report = s.file("docs/report.txt", "report");
    let photo = s.file("pics/cat photo.png", "\u{89}PNG\r\n\u{1a}\n");
    let pause = || std::thread::sleep(std::time::Duration::from_millis(5));
    block_on(add_recent_file(&report)).unwrap();
    pause();
    block_on(add_recent_file_with(
        &photo,
        RecentFileOptions()
            .with_app_name("viewer")
            .with_app_exec("viewer --open %u")
            .with_groups(vec!["graphics".into()])
            .with_private(true),
    ))
    .unwrap();
    pause();
    block_on(add_recent_file(s.0.join("docs"))).unwrap();
    assert_eq!(block_on(add_recent_file(s.0.join("none"))), Err(RecentFilesError::NotFound(s.0.join("none"))));

    let files = block_on(recent_files()).unwrap();
    let paths: Vec<&Path> = files.iter().map(|f| f.path.as_path()).collect();
    assert_eq!(paths, [s.0.join("docs").as_path(), photo.as_path(), report.as_path()], "the latest first");
    assert_eq!(files[0].mime_type, "inode/directory");
    assert_eq!(files[1].mime_type, "image/png");
    assert_eq!(files[1].groups, ["graphics"]);
    assert!(files[1].is_private);
    assert_eq!(files[1].applications[0].name, "viewer");
    assert_eq!(files[1].applications[0].exec, "viewer --open %u");
    assert_eq!(files[2].mime_type, "text/plain");
    assert!(files[2].added.is_some() && files[2].last_used() >= files[2].added);
    let me = &files[2].applications[0];
    assert!(me.exec.ends_with(" %u") && me.count == 1, "{me:?}");
    let text = std::fs::read_to_string(&list).unwrap();
    assert!(text.contains("cat%20photo.png") && text.contains("&apos;viewer --open %u&apos;"), "{text}");
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&list).unwrap().permissions()) & 0o777,
        0o600
    );

    // (noted again: its count raised, made the latest)
    pause();
    block_on(add_recent_file(&report)).unwrap();
    let files = block_on(recent_files()).unwrap();
    assert_eq!(files[0].path, report);
    assert_eq!(files[0].applications[0].count, 2);
    assert_eq!(files.len(), 3);

    block_on(remove_recent_file(&photo)).unwrap();
    block_on(remove_recent_file(s.0.join("never"))).unwrap();
    assert_eq!(block_on(recent_files()).unwrap().len(), 2);
    block_on(clear_recent_files()).unwrap();
    assert_eq!(block_on(recent_files()).unwrap(), []);
    assert!(
        !std::fs::read_dir(list.parent().unwrap()).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".part"))
    );

    set_recent_files_backend(None);
    assert!(!is_recent_files_available(RecentFilesFeature::Add));
    assert_eq!(block_on(recent_files()), Err(RecentFilesError::Unsupported));
    assert_eq!(block_on(add_recent_file(&report)), Err(RecentFilesError::Unsupported));
}

#[test]
fn another_apps_list_is_kept_and_a_broken_one_left_alone() {
    let _turn = BACKEND_TURN.lock().unwrap_or_else(|e| e.into_inner());
    let s = Scratch::new("kept");
    let theirs = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbel version=\"1.0\"\n      \
        xmlns:bookmark=\"http://www.freedesktop.org/standards/desktop-bookmarks\"\n      \
        xmlns:mime=\"http://www.freedesktop.org/standards/shared-mime-info\"\n>\n  <bookmark \
        href=\"file:///home/ali/a.odt\" added=\"2026-01-01T00:00:00.000000Z\" modified=\"2026-01-01T00:00:00.000000Z\" \
        visited=\"2026-01-01T00:00:00.000000Z\">\n    <info>\n      <metadata owner=\"http://freedesktop.org\">\n        \
        <mime:mime-type type=\"application/vnd.oasis.opendocument.text\"/>\n        <bookmark:applications>\n          \
        <bookmark:application name=\"LibreOffice\" exec=\"&apos;soffice %u&apos;\" \
        modified=\"2026-01-01T00:00:00.000000Z\" count=\"7\"/>\n        </bookmark:applications>\n      \
        </metadata>\n    </info>\n  </bookmark>\n</xbel>";
    let list = s.file("recently-used.xbel", theirs);
    set_recent_files_backend(Some(Arc::new(XbelFile::at(&list))));
    let mine = s.file("b.txt", "b");
    block_on(add_recent_file(&mine)).unwrap();
    let text = std::fs::read_to_string(&list).unwrap();
    assert!(text.starts_with(&theirs[..theirs.find("</xbel>").unwrap() - 1]), "theirs kept byte for byte:\n{text}");
    let files = block_on(recent_files()).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[1].applications[0].count, 7);

    std::fs::write(&list, "<xbel><bookmark href=").unwrap();
    assert!(matches!(block_on(add_recent_file(&mine)), Err(RecentFilesError::Failed(_))));
    assert_eq!(
        std::fs::read_to_string(&list).unwrap(),
        "<xbel><bookmark href=",
        "a list we can't read isn't written over"
    );
    set_recent_files_backend(None);
}

#[cfg(unix)]
#[test]
fn processes_noting_files_at_once_lose_none() {
    let s = Scratch::new("processes");
    let list = s.0.join("recently-used.xbel");
    let children: Vec<_> = ["a", "b", "c"]
        .iter()
        .map(|name| {
            let dir = s.0.join(name);
            let what = format!("add:{}:{}:40", list.display(), dir.display());
            let exe = std::env::current_exe().unwrap();
            std::process::Command::new(exe)
                .args(["--exact", "child", "--test-threads=1"])
                .env("KOMPOZ_RECENT_CHILD", what)
                .spawn()
                .unwrap()
        })
        .collect();
    for mut c in children {
        assert!(c.wait().unwrap().success());
    }
    let files = XbelFile::at(&list).list().unwrap();
    assert_eq!(files.len(), 120, "each process's 40, none lost");
    let capped = XbelFile::at(&list).with_max_items(50);
    capped
        .add(&RecentEntry {
            path: s.0.join("last.txt"),
            mime_type: "text/plain".into(),
            app_name: "x".into(),
            app_exec: "x %u".into(),
            groups: vec![],
            is_private: false,
        })
        .unwrap();
    let files = capped.list().unwrap();
    assert_eq!(files.len(), 50, "the least lately used dropped");
    assert_eq!(files[0].path, s.0.join("last.txt"));
}
