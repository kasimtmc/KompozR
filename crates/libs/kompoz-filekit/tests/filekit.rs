//! FileKit on a file dialog of the test's
//! (file_picker_launchers_ask_the_platform_and_give_back_what_it_chose,
//! file_picker_with_state_gives_the_files_as_they_come, filekit_dialogs_in_a_coroutine,
//! file_dialogs_fail_where_the_platform_has_none, platform_file_tells_reads_and_writes,
//! platform_file_reaches_content_uris_through_the_platform; stage 21:
//! platform_file_streams_copies_moves_and_renames_paths, platform_file_content_ops_by_provider_and_as_streams — on a
//! media scanner and a provider of the test's).

#![allow(non_snake_case)]

use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope};
use kompoz_filekit::file_dialog::{FileDialogDone, FileDialogKind, FileDialogRequest, FileDialogResult};
use kompoz_filekit::*;
use kompoz_runtime::kt::{Throwable, catching_async};
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::platform::PlatformCallbacks;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

type Log = Rc<RefCell<Vec<String>>>;

/// The platform's file dialog, as a test gives it: what it was asked, and what it answers.
#[derive(Default)]
struct FakeFileDialog {
    asked: RefCell<Vec<FileDialogRequest>>,
    answer: RefCell<FileDialogResult>,
}

impl FileDialogs for FakeFileDialog {
    fn show(&self, _: &dyn PlatformCallbacks, request: &FileDialogRequest, done: FileDialogDone) {
        self.asked.borrow_mut().push(request.clone());
        done(self.answer.borrow().clone());
    }
}

impl FakeFileDialog {
    fn answer(&self, files: &[&str]) {
        *self.answer.borrow_mut() = FileDialogResult::chosen(files.iter().map(|f| f.to_string()).collect());
    }
    fn fail(&self, why: &str) {
        *self.answer.borrow_mut() = FileDialogResult::failed(why);
    }
    fn asked(&self, i: usize) -> FileDialogRequest {
        self.asked.borrow()[i].clone()
    }
}

fn install(_: &KompozTestRule) -> Rc<FakeFileDialog> {
    let dialog = Rc::new(FakeFileDialog::default());
    set_file_dialogs(Some(dialog.clone()));
    dialog
}

fn tail(log: &Log, n: usize) -> Vec<String> {
    let l = log.borrow();
    l[l.len() - n..].to_vec()
}

fn file_picker_launchers_ask_the_platform_and_give_back_what_it_chose() {
    let log: Log = Rc::default();
    let showing = mutable_state_of(true);
    type Launchers = (PickerResultLauncher, PickerResultLauncher, PickerResultLauncher, SaverResultLauncher);
    let launchers: Rc<RefCell<Option<Launchers>>> = Rc::default();
    let (l, out, shown) = (log.clone(), launchers.clone(), showing.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if !shown.get() {
            return;
        }
        let (l1, l2, l3, l4, l5) = (l.clone(), l.clone(), l.clone(), l.clone(), l.clone());
        let single = remember_file_picker_launcher(
            r#type = FileKitType::File(["txt", "md"]),
            on_error = Some(Rc::new(move |e: &FileKitDialogException| l1.borrow_mut().push(format!("error: {e}")))),
            move |file: Option<PlatformFile>| l2.borrow_mut().push(file.map_or("null".into(), |f| f.name())),
        );
        let multiple = remember_file_picker_launcher_multiple(
            mode = FileKitMode::Multiple(Some(2)),
            r#type = FileKitType::Image,
            dialog_settings = FileKitDialogSettings(title = Some("Resimler".into())),
            move |files: Option<Vec<PlatformFile>>| {
                let s = match files {
                    None => "null".to_string(),
                    Some(files) => files.iter().map(|f| f.name() + ";").collect(),
                };
                l3.borrow_mut().push(s)
            },
        );
        let folder = remember_directory_picker_launcher(
            directory = Some(PlatformFile("/home/ada")),
            move |d: Option<PlatformFile>| {
                l4.borrow_mut().push(format!("dir {}", d.map_or("null".into(), |d| d.path())))
            },
        );
        let saver = remember_file_saver_launcher(move |f: Option<PlatformFile>| {
            l5.borrow_mut().push(format!("save {}", f.map_or("null".into(), |f| f.path())))
        });
        *out.borrow_mut() = Some((single, multiple, folder, saver));
    }));
    let dialog = install(&rule);
    let (single, multiple, folder, saver) = launchers.borrow().clone().unwrap();
    // One file of the extensions given: the first the platform gave back.
    dialog.answer(&["/home/ada/a.txt", "/home/ada/b.md"]);
    single.launch();
    rule.wait_for_idle();
    let asked = dialog.asked(0);
    assert!(asked.kind == FileDialogKind::OpenFiles && !asked.multiple);
    assert_eq!(asked.r#type.extensions, ["txt", "md"]);
    assert_eq!(*log.borrow(), ["a.txt"]);
    // Several, at most maxItems; images; the dialog's title.
    dialog.answer(&["/p/1.png", "file:///p/2%20b.jpg", "/p/3.gif"]);
    multiple.launch();
    rule.wait_for_idle();
    let asked = dialog.asked(1);
    assert!(asked.multiple && asked.max_items == Some(2) && asked.r#type == FileKitType::Image);
    assert_eq!(asked.title.as_deref(), Some("Resimler"));
    assert_eq!(log.borrow().last().unwrap(), "1.png;2 b.jpg;");
    // Closed without a choice: null; couldn't be shown: onError, then null.
    dialog.answer(&[]);
    multiple.launch();
    single.launch();
    dialog.fail("no portal");
    single.launch();
    rule.wait_for_idle();
    assert_eq!(tail(&log, 4), ["null", "null", "error: no portal", "null"]);
    // A folder, opened where it is given; the save dialog with its suggested name.
    dialog.answer(&["/home/ada/docs"]);
    folder.launch();
    rule.wait_for_idle();
    dialog.answer(&["/home/ada/notes.txt"]);
    saver.launch("notes", Some("txt".into()), vec!["txt".into(), "md".into()], None);
    rule.wait_for_idle();
    let asked = dialog.asked(5);
    assert!(asked.kind == FileDialogKind::OpenDirectory && asked.directory == "/home/ada");
    let save = dialog.asked(6);
    assert!(save.kind == FileDialogKind::SaveFile && save.suggested_name == "notes");
    assert_eq!(save.default_extension.as_deref(), Some("txt"));
    assert_eq!(save.allowed_extensions, ["txt", "md"]);
    assert_eq!(tail(&log, 2), ["dir /home/ada/docs", "save /home/ada/notes.txt"]);
    // A launcher gone from the composition before its answer: nothing comes.
    let before = log.borrow().len();
    dialog.answer(&["/x.txt"]);
    showing.set(false);
    rule.wait_for_idle();
    single.launch();
    rule.wait_for_idle();
    assert_eq!(log.borrow().len(), before);
}

fn file_picker_with_state_gives_the_files_as_they_come() {
    let states: Log = Rc::default();
    let launcher: Rc<RefCell<Option<PickerResultLauncher>>> = Rc::default();
    let (s, out) = (states.clone(), launcher.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = s.clone();
        *out.borrow_mut() = Some(remember_file_picker_launcher_multiple_with_state(
            mode = FileKitMode::MultipleWithState(None),
            move |state: FileKitPickerState<Vec<PlatformFile>>| {
                s.borrow_mut().push(match state {
                    FileKitPickerState::Started { total } => format!("started {total}"),
                    FileKitPickerState::Progress { processed, .. } => format!("progress {}", processed.len()),
                    FileKitPickerState::Completed { result } => format!("completed {}", result.last().unwrap().name()),
                    FileKitPickerState::Cancelled => "cancelled".into(),
                    FileKitPickerState::Failed { cause } => format!("failed {cause}"),
                })
            },
        ));
    }));
    let dialog = install(&rule);
    let launcher = launcher.borrow().clone().unwrap();
    dialog.answer(&["/a.txt", "/b.txt"]);
    launcher.launch();
    rule.wait_for_idle();
    dialog.answer(&[]);
    launcher.launch();
    rule.wait_for_idle();
    dialog.fail("no");
    launcher.launch();
    rule.wait_for_idle();
    assert_eq!(
        *states.borrow(),
        ["started 2", "progress 1", "progress 2", "completed b.txt", "cancelled", "failed no"]
    );
}

fn scope_rule() -> (KompozTestRule, CoroutineScope) {
    let scope: Rc<RefCell<Option<CoroutineScope>>> = Rc::default();
    let sc = scope.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        *sc.borrow_mut() = Some(remember_coroutine_scope());
    }));
    let scope = scope.borrow().clone().unwrap();
    (rule, scope)
}

fn filekit_dialogs_in_a_coroutine() {
    let (rule, scope) = scope_rule();
    let dialog = install(&rule);
    let log: Log = Rc::default();
    dialog.answer(&["/a.txt", "/b.txt"]);
    let l = log.clone();
    scope.launch(async move {
        let one =
            FileKit::open_file_picker(FileKitType::File(vec!["txt"]), FileKitMode::Single, None, Default::default())
                .await;
        l.borrow_mut().push(one.map_or("null".into(), |f| f.name()));
        let all = FileKit::open_file_picker_multiple(
            FileKitType::default(),
            FileKitMode::Multiple(None),
            None,
            Default::default(),
        )
        .await;
        l.borrow_mut().push(all.map_or(0, |a| a.len()).to_string());
        let saved = FileKit::open_file_saver("x", Some("txt".into()), Vec::new(), None, Default::default()).await;
        l.borrow_mut().push(saved.map_or("null".into(), |f| f.path()));
    });
    rule.wait_for_idle();
    assert_eq!(*log.borrow(), ["a.txt", "2", "/a.txt"]);
    assert_eq!(dialog.asked.borrow().len(), 3);
    let save = dialog.asked(2);
    assert!(save.kind == FileDialogKind::SaveFile && save.suggested_name == "x");
    // Where the dialog can't be shown, it throws.
    dialog.fail("no portal");
    let l = log.clone();
    scope.launch(async move {
        match catching_async(FileKit::open_directory_picker(None, Default::default())).await {
            Ok(_) => l.borrow_mut().push("shown".into()),
            Err(e) => {
                let e: Throwable = e;
                assert!(e.is_a("FileKitDialogException"));
                l.borrow_mut().push(e.message().unwrap_or_default())
            }
        }
    });
    rule.wait_for_idle();
    assert_eq!(log.borrow().last().unwrap(), "no portal");
}

fn file_dialogs_fail_where_the_platform_has_none() {
    set_file_dialogs(None);
    let log: Log = Rc::default();
    let launcher: Rc<RefCell<Option<PickerResultLauncher>>> = Rc::default();
    let (l, out) = (log.clone(), launcher.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (l1, l2) = (l.clone(), l.clone());
        *out.borrow_mut() = Some(remember_directory_picker_launcher(
            on_error = Some(Rc::new(move |_: &FileKitDialogException| l1.borrow_mut().push("error".into()))),
            move |d: Option<PlatformFile>| l2.borrow_mut().push(if d.is_some() { "dir" } else { "null" }.into()),
        ));
    }));
    launcher.borrow().clone().unwrap().launch();
    rule.wait_for_idle();
    assert_eq!(*log.borrow(), ["error", "null"]);
}

fn platform_file_tells_reads_and_writes() {
    let root = std::env::temp_dir().join(format!("kompoz-platform-file-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = PlatformFile(root.clone());
    let notes = &(&dir / "sub") / "notes.txt";
    assert!(notes.name() == "notes.txt" && notes.extension() == "txt" && notes.name_without_extension() == "notes");
    assert!(PlatformFile("/a/.hidden").extension() == "hidden" && PlatformFile("/a/README").extension().is_empty());
    assert!(!notes.exists() && notes.size() == -1 && notes.is_absolute() && !PlatformFile("rel/x").is_absolute());
    assert_eq!(notes.parent().unwrap().name(), "sub");
    assert_eq!(notes.parent().unwrap().parent().unwrap().path(), root.to_string_lossy());
    assert_eq!(PlatformFile((&dir, "x.md")).path(), root.join("x.md").to_string_lossy());
    let (rule, scope) = scope_rule();
    let log: Log = Rc::default();
    let (l, n, d) = (log.clone(), notes.clone(), dir.clone());
    scope.launch(async move {
        n.write_string("merhaba").await; // (its folder made too)
        {
            let s = n.read_string().await;
            l.borrow_mut().push(s);
        }
        let bytes = &d / "b.bin";
        bytes.write(vec![1u8, 2, 3]).await;
        let back = bytes.read_bytes().await;
        l.borrow_mut().push(format!("{}:{}", back.len(), back[2]));
        let copy = &d / "copy.txt";
        copy.write(&n).await;
        {
            let s = copy.read_string().await;
            l.borrow_mut().push(s);
        }
        if catching_async((&d / "none.txt").read_bytes()).await.is_err() {
            l.borrow_mut().push("missing".into());
        }
    });
    rule.wait_for_idle();
    assert_eq!(*log.borrow(), ["merhaba", "3:3", "merhaba", "missing"]);
    assert!(notes.exists() && notes.is_regular_file() && !notes.is_directory() && notes.size() == 7);
    assert_eq!(notes.mime_type().as_deref(), Some("text/plain"));
    assert!(dir.mime_type().is_none());
    assert!(notes.last_modified() > SystemTime::now() - Duration::from_secs(300));
    let names: Vec<String> = dir.list().iter().map(|f| f.name()).collect();
    assert_eq!(names, ["b.bin", "copy.txt", "sub"]);
    notes.copy_to(&(&dir / "sub")); // (into a folder: under its own name; it is there already)
    let deep = &(&dir / "x") / "y";
    deep.create_directories();
    assert!(deep.is_directory());
    notes.copy_to(&deep);
    assert_eq!((&deep / "notes.txt").size(), 7);
    assert_eq!(PlatformFile::from_bookmark_data(&notes.bookmark_data()), notes);
    (&dir / "x").delete(true);
    assert!(!deep.exists());
    let threw = kompoz_runtime::kt::catching(|| (&dir / "x").delete(true)).is_err();
    (&dir / "x").delete(false);
    assert!(threw);
    let _ = std::fs::remove_dir_all(&root);
}

fn platform_file_reaches_content_uris_through_the_platform() {
    // A fake provider: content://t/<path under root>, a folder's children listed, files made.
    let root = std::env::temp_dir().join(format!("kompoz-content-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("picked")).unwrap();
    std::fs::write(root.join("picked").join("a.txt"), "abc").unwrap();
    let at = {
        let root = root.clone();
        Arc::new(move |uri: &str| -> PathBuf { root.join(&uri["content://t/".len()..]) })
    };
    let persisted: Arc<Mutex<Vec<String>>> = Arc::default();
    let (a1, a2, a3, a4, a5, a6, p) =
        (at.clone(), at.clone(), at.clone(), at.clone(), at.clone(), at.clone(), persisted.clone());
    set_content_files(Some(ContentFiles {
        read: Arc::new(move |uri| std::fs::read(a1(uri)).ok()),
        write: Arc::new(move |uri, bytes| std::fs::write(a2(uri), bytes).is_ok()),
        query: Arc::new(move |uri| {
            let p = a3(uri);
            let meta = std::fs::metadata(&p).ok()?;
            let d = meta.is_dir();
            Some(ContentFileInfo {
                name: p.file_name().unwrap().to_string_lossy().into_owned(),
                size: if d { -1 } else { meta.len() as i64 },
                mime_type: if d { String::new() } else { "text/plain".into() },
                last_modified: 1000,
                directory: d,
            })
        }),
        children: Arc::new(move |uri| {
            let mut out: Vec<(String, String)> = std::fs::read_dir(a4(uri))
                .unwrap()
                .flatten()
                .map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    (format!("{uri}/{name}"), name)
                })
                .collect();
            out.sort();
            out
        }),
        create: Arc::new(move |parent, name, directory| {
            let p = a5(parent).join(name);
            if directory {
                std::fs::create_dir_all(&p).ok()?;
            } else {
                std::fs::write(&p, "").ok()?;
            }
            Some(format!("{parent}/{name}"))
        }),
        remove: Arc::new(move |uri| std::fs::remove_dir_all(a6(uri)).is_ok()),
        persist: Arc::new(move |uri| {
            p.lock().unwrap().push(uri.to_string());
            // (a file whose access can't be kept: why, logged; the bookmark still its URI)
            if uri.ends_with("a.txt") {
                Err("SecurityException: No persistable permission grants found".into())
            } else {
                Ok(())
            }
        }),
        ..ContentFiles::default()
    }));
    let picked = PlatformFile("content://t/picked");
    assert!(picked.is_directory() && picked.name() == "picked" && picked.parent().is_none() && picked.is_absolute());
    let children = picked.list();
    assert!(children.len() == 1 && children[0].name() == "a.txt" && children[0].size() == 3);
    assert_eq!(children[0].mime_type().as_deref(), Some("text/plain"));
    assert_eq!(children[0].last_modified(), SystemTime::UNIX_EPOCH + Duration::from_secs(1));
    assert!(!picked.bookmark_data().is_empty());
    assert_eq!(*persisted.lock().unwrap(), ["content://t/picked"]);
    assert_eq!(children[0].bookmark_data(), b"content://t/picked/a.txt");
    assert_eq!(*persisted.lock().unwrap(), ["content://t/picked", "content://t/picked/a.txt"]);
    let (rule, scope) = scope_rule();
    let log: Log = Rc::default();
    let (l, pk) = (log.clone(), picked.clone());
    scope.launch(async move {
        {
            let s = (&pk / "a.txt").read_string().await;
            l.borrow_mut().push(s);
        }
        let fresh = &(&pk / "new") / "b.txt"; // (neither there yet: made as it is written)
        l.borrow_mut().push(format!("{}{}", fresh.name(), if fresh.exists() { " there" } else { " not there" }));
        fresh.write_string("yeni").await;
        {
            let s = pk.resolve("new/b.txt").read_string().await;
            l.borrow_mut().push(s);
        }
    });
    rule.wait_for_idle();
    assert_eq!(*log.borrow(), ["abc", "b.txt not there", "yeni"]);
    assert!(root.join("picked/new/b.txt").exists());
    (&picked / "new").delete(true);
    assert!(!root.join("picked/new").exists());
    set_content_files(None);
    let _ = std::fs::remove_dir_all(&root);
}

/// (stage 21) A media scanner of the test's: the paths it was told, each one's URI `media://<name>` (none for a
/// path that isn't there: its entry removed).
fn fake_scanner() -> Arc<Mutex<Vec<String>>> {
    let told: Arc<Mutex<Vec<String>>> = Arc::default();
    let t = told.clone();
    set_media_scanner(Some(Arc::new(move |paths: &[String]| {
        t.lock().unwrap().extend(paths.iter().cloned());
        paths
            .iter()
            .map(|p| {
                let path = std::path::Path::new(p);
                path.exists().then(|| format!("media://{}", path.file_name().unwrap().to_string_lossy()))
            })
            .collect()
    })));
    told
}

/// What the scanner was told, once the workers it is told on are done.
fn scanned(told: &Arc<Mutex<Vec<String>>>, root: &std::path::Path) -> Vec<String> {
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while kompoz_coroutines::background_work_in_flight() > 0 && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut out: Vec<String> = std::mem::take(&mut *told.lock().unwrap())
        .into_iter()
        .map(|p| {
            let rel = p.strip_prefix(&*root.to_string_lossy()).unwrap_or(&p);
            rel.trim_start_matches(['/', std::path::MAIN_SEPARATOR]).to_string()
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

fn platform_file_streams_copies_moves_and_renames_paths() {
    use std::io::{Read, Write};
    let root = std::env::temp_dir().join(format!("kompoz-file-ops-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let told = fake_scanner();
    let dir = PlatformFile(root.clone());
    // A stream written, appended to and read back.
    let log_file = &dir / "log.txt";
    {
        let mut sink = log_file.sink(false);
        sink.write_all(b"bir ").unwrap();
    }
    log_file.sink(true).write_all(b"iki").unwrap();
    let mut text = String::new();
    log_file.source().read_to_string(&mut text).unwrap();
    assert_eq!(text, "bir iki");
    assert!(kompoz_runtime::kt::catching(|| dir.source()).is_err()); // (a folder isn't read as a stream)
    assert_eq!(scanned(&told, &root), ["log.txt"]);

    // A large file copied as a stream, its progress told on the coroutine's thread as it goes.
    let big = &dir / "big.bin";
    let bytes: Vec<u8> = (0..3 * 1024 * 1024 + 17).map(|i| (i % 251) as u8).collect();
    std::fs::write(root.join("big.bin"), &bytes).unwrap();
    let (rule, scope) = scope_rule();
    let steps: Rc<RefCell<Vec<(i64, i64)>>> = Rc::default();
    let log: Log = Rc::default();
    let ui = std::thread::current().id();
    (&dir / "copies").create_directories();
    let (s, l, b, d) = (steps.clone(), log.clone(), big.clone(), dir.clone());
    scope.launch(async move {
        let s2 = s.clone();
        let copy = b
            .copy_to_with_progress(&(&d / "copies"), move |copied, total| {
                assert_eq!(std::thread::current().id(), ui);
                s2.borrow_mut().push((copied, total));
            })
            .await;
        l.borrow_mut().push(copy.name());
        // A folder copied with all it holds, into another.
        (&d / "tree/a/b").create_directories();
        (&d / "tree/a/b/c.txt").write_string("c").await;
        (&d / "tree/top.txt").write_string("top").await;
        let tree = (&d / "tree").copy_to_with_progress(&(&d / "copies"), |_, _| {}).await;
        let c = (&tree / "a/b/c.txt").read_string().await;
        l.borrow_mut().push(format!("{}:{c}", tree.name()));
        // Moved into a folder, then as another name; renamed.
        let moved = (&d / "log.txt").move_to(&(&d / "copies")).await;
        l.borrow_mut().push(moved.path().strip_prefix(&*d.path()).unwrap().to_string());
        let again = moved.move_to(&(&d / "copies/log2.txt")).await;
        let renamed = again.rename("günlük.txt").await;
        let text = renamed.read_string().await;
        l.borrow_mut().push(format!("{}:{text}", renamed.name()));
        // A name taken, or not a name, throws.
        let taken = catching_async((&d / "copies/big.bin").rename("günlük.txt")).await.is_err();
        let bad = catching_async(renamed.rename("a/b")).await.is_err();
        l.borrow_mut().push(format!("taken {taken}, bad {bad}"));
        // A folder moved; the scanner asked of files directly.
        let tree2 = (&d / "copies/tree").move_to(&(&d / "moved-tree")).await;
        let uris = FileKit::scan_files(vec![&tree2 / "top.txt", &d / "none.txt"]).await;
        l.borrow_mut().push(format!("{uris:?}"));
    });
    rule.wait_for_idle();
    let until = std::time::Instant::now() + Duration::from_secs(20);
    while log.borrow().len() < 6 && std::time::Instant::now() < until {
        rule.wait_for_idle();
        std::thread::sleep(Duration::from_millis(5));
    }
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(
        *log.borrow(),
        [
            "big.bin".to_string(),
            "tree:c".into(),
            format!("{sep}copies{sep}log.txt"),
            "günlük.txt:bir iki".into(),
            "taken true, bad true".into(),
            "[Some(\"media://top.txt\"), None]".into(),
        ]
    );
    let steps = steps.borrow();
    let total = bytes.len() as i64;
    // (the latest each time the coroutine runs: a copy done before it runs again is told once, at its end, as on a
    // fast disk; that it is told as it goes is platform_file's progress_is_told_as_the_work_goes)
    assert!(!steps.is_empty(), "{steps:?}");
    assert!(steps.windows(2).all(|w| w[0].0 <= w[1].0) && steps.iter().all(|s| s.1 == total));
    assert_eq!(*steps.last().unwrap(), (total, total));
    assert_eq!(std::fs::read(root.join("copies/big.bin")).unwrap(), bytes);
    assert!(!root.join("log.txt").exists() && !root.join("copies/log2.txt").exists());
    assert!(root.join("moved-tree/a/b/c.txt").exists() && !root.join("copies/tree").exists());
    assert!(root.join("tree/a/b/c.txt").exists()); // (the original of the copy left)
    let s = scanned(&told, &root);
    for changed in ["copies/big.bin", "copies/tree", "log.txt", "copies/log.txt", "copies/günlük.txt", "moved-tree"] {
        assert!(s.contains(&changed.replace('/', &sep.to_string())), "{changed} not scanned: {s:?}");
    }
    // Copied onto itself: left as it is; a folder into itself: an IOException.
    big.copy_to(&dir);
    assert_eq!(std::fs::read(root.join("big.bin")).unwrap(), bytes);
    assert!(kompoz_runtime::kt::catching(|| (&dir / "tree").copy_to(&(&dir / "tree/a"))).is_err());
    (&dir / "copies").delete(true);
    assert!(scanned(&told, &root).contains(&"copies".to_string()));
    set_media_scanner(None);
    assert!(!FileKit::is_media_scanner_available());
    let _ = std::fs::remove_dir_all(&root);
}

/// (stage 21) A provider of the test's: `content://<authority>/<path>` under `root/<authority>`. Authority `p`'s
/// documents are opened by file descriptor and renamed, copied and moved by it; `q`'s by none of that (streams read and
/// written whole, renamed as copied and deleted).
fn fake_provider(root: &std::path::Path, done: Arc<Mutex<Vec<String>>>) -> ContentFiles {
    let root = root.to_path_buf();
    let at = Arc::new(move |uri: &str| -> PathBuf { root.join(&uri["content://".len()..]) });
    let uri_of = |path: &str, name: &str| format!("{path}/{name}");
    let provider = |uri: &str| uri["content://".len()..].split('/').next().unwrap_or("").to_string();
    let (a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11) = (
        at.clone(),
        at.clone(),
        at.clone(),
        at.clone(),
        at.clone(),
        at.clone(),
        at.clone(),
        at.clone(),
        at.clone(),
        at.clone(),
        at.clone(),
    );
    let (d1, d2, d3, d4) = (done.clone(), done.clone(), done.clone(), done);
    ContentFiles {
        read: Arc::new(move |uri| std::fs::read(a1(uri)).ok()),
        write: Arc::new(move |uri, bytes| {
            d4.lock().unwrap().push(format!("whole {}", &uri["content://".len()..]));
            std::fs::write(a2(uri), bytes).is_ok()
        }),
        query: Arc::new(move |uri| {
            let p = a3(uri);
            let meta = std::fs::metadata(&p).ok()?;
            Some(ContentFileInfo {
                name: p.file_name().unwrap().to_string_lossy().into_owned(),
                size: if meta.is_dir() { -1 } else { meta.len() as i64 },
                directory: meta.is_dir(),
                ..ContentFileInfo::default()
            })
        }),
        children: Arc::new(move |uri| {
            let mut out: Vec<(String, String)> = std::fs::read_dir(a4(uri))
                .map(|d| {
                    d.flatten()
                        .map(|e| {
                            let name = e.file_name().to_string_lossy().into_owned();
                            (uri_of(uri, &name), name)
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.sort();
            out
        }),
        create: Arc::new(move |parent, name, directory| {
            let p = a5(parent).join(name);
            if directory {
                std::fs::create_dir_all(&p).ok()?
            } else {
                std::fs::write(&p, "").ok()?
            }
            Some(uri_of(parent, name))
        }),
        remove: Arc::new(move |uri| {
            let p = a6(uri);
            if p.is_dir() { std::fs::remove_dir_all(p).is_ok() } else { std::fs::remove_file(p).is_ok() }
        }),
        persist: Arc::new(|_| Ok(())),
        open: Arc::new(move |uri, mode| {
            if provider(uri) != "p" {
                return None;
            }
            let p = a7(uri);
            match mode {
                "r" => std::fs::File::open(p).ok(),
                "wt" => std::fs::File::create(p).ok(),
                "wa" => std::fs::OpenOptions::new().append(true).open(p).ok(),
                _ => None,
            }
        }),
        rename: Arc::new(move |uri, name| {
            if provider(uri) != "p" {
                return None;
            }
            d1.lock().unwrap().push(format!("rename {}", &uri["content://".len()..]));
            let p = a8(uri);
            std::fs::rename(&p, p.with_file_name(name)).ok()?;
            Some(uri_of(uri.rsplit_once('/').unwrap().0, name))
        }),
        copy: Arc::new(move |uri, folder| {
            if provider(uri) != "p" {
                return None;
            }
            d2.lock().unwrap().push(format!("copy {}", &uri["content://".len()..]));
            let (from, name) = (a9(uri), uri.rsplit('/').next().unwrap().to_string());
            std::fs::copy(from, a9(folder).join(&name)).ok()?;
            Some(uri_of(folder, &name))
        }),
        move_to: Arc::new(move |uri, folder| {
            if provider(uri) != "p" {
                return None;
            }
            d3.lock().unwrap().push(format!("move {}", &uri["content://".len()..]));
            let name = uri.rsplit('/').next().unwrap().to_string();
            std::fs::rename(a10(uri), a10(folder).join(&name)).ok()?;
            Some(uri_of(folder, &name))
        }),
        parent: Arc::new(move |uri| {
            let (folder, _) = uri.rsplit_once('/')?;
            a11(folder).is_dir().then(|| folder.to_string())
        }),
    }
}

fn platform_file_content_ops_by_provider_and_as_streams() {
    use std::io::{Read, Write};
    let root = std::env::temp_dir().join(format!("kompoz-content-ops-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for dir in ["p/tree/in", "p/tree/out", "q/tree"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("p/tree/in/a.txt"), "aaa").unwrap();
    let done: Arc<Mutex<Vec<String>>> = Arc::default();
    set_content_files(Some(fake_provider(&root, done.clone())));
    let take = || std::mem::take(&mut *done.lock().unwrap());
    let (p, q) = (PlatformFile("content://p/tree"), PlatformFile("content://q/tree"));
    // Streams: by file descriptor (p's), whole (q's: written as the sink is dropped).
    let mut text = String::new();
    (&p / "in/a.txt").source().read_to_string(&mut text).unwrap();
    assert_eq!(text, "aaa");
    (&p / "in/a.txt").sink(true).write_all(b"+").unwrap();
    {
        let mut sink = (&q / "new.txt").sink(false); // (made in the folder first)
        sink.write_all(b"q").unwrap();
        sink.write_all(b"q").unwrap();
        assert!(sink.file().path().ends_with("q/tree/new.txt"));
    }
    assert_eq!(std::fs::read_to_string(root.join("p/tree/in/a.txt")).unwrap(), "aaa+");
    assert_eq!(std::fs::read_to_string(root.join("q/tree/new.txt")).unwrap(), "qq");
    assert_eq!(take(), ["whole q/tree/new.txt"]);
    let (rule, scope) = scope_rule();
    let log: Log = Rc::default();
    let (l, p2, q2) = (log.clone(), p.clone(), q.clone());
    scope.launch(async move {
        // One provider's: copied, moved and renamed by it.
        let copy = (&p2 / "in/a.txt").copy_to_with_progress(&(&p2 / "out"), |_, _| {}).await;
        (&p2 / "in/sub").create_directories();
        let moved = copy.move_to(&(&p2 / "in/sub")).await; // (into a folder made in it)
        let renamed = moved.rename("b.txt").await;
        l.borrow_mut().push(renamed.path());
        // Across providers: as streams; renamed on q's as copied and deleted.
        let across = renamed.copy_to_with_progress(&q2, |_, _| {}).await;
        let back = across.rename("c.txt").await;
        let text = back.read_string().await;
        l.borrow_mut().push(format!("{} {text}", back.path()));
        let gone = catching_async(across.read_bytes()).await.is_err();
        l.borrow_mut().push(format!("old name gone: {gone}"));
        // A folder copied out of a provider to a path, with what it holds.
        let out = PlatformFile(root_path_of(&p2).join("copied"));
        let tree = (&p2 / "in").copy_to_with_progress(&out, |_, _| {}).await;
        l.borrow_mut().push(format!("{:?}", tree.list().iter().map(|f| f.name()).collect::<Vec<_>>()));
    });
    rule.wait_for_idle();
    let until = std::time::Instant::now() + Duration::from_secs(20);
    while log.borrow().len() < 4 && std::time::Instant::now() < until {
        rule.wait_for_idle();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        *log.borrow(),
        ["content://p/tree/in/sub/b.txt", "content://q/tree/c.txt aaa+", "old name gone: true", "[\"a.txt\", \"sub\"]"]
    );
    assert_eq!(
        take(),
        [
            "copy p/tree/in/a.txt",
            "move p/tree/out/a.txt",
            "rename p/tree/in/sub/a.txt",
            "whole q/tree/b.txt",
            "whole q/tree/c.txt"
        ]
    );
    assert!(root.join("p/copied/sub/b.txt").exists() && root.join("p/copied/a.txt").exists());
    set_content_files(None);
    let _ = std::fs::remove_dir_all(&root);
}

/// The folder a fake provider's files are under (the test's root), from one of them.
fn root_path_of(file: &PlatformFile) -> PathBuf {
    let rel = &file.path()["content://".len()..];
    std::env::temp_dir()
        .join(format!("kompoz-content-ops-test-{}", std::process::id()))
        .join(rel.split('/').next().unwrap())
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        (
            "file_picker_launchers_ask_the_platform_and_give_back_what_it_chose",
            file_picker_launchers_ask_the_platform_and_give_back_what_it_chose,
        ),
        ("file_picker_with_state_gives_the_files_as_they_come", file_picker_with_state_gives_the_files_as_they_come),
        ("filekit_dialogs_in_a_coroutine", filekit_dialogs_in_a_coroutine),
        ("file_dialogs_fail_where_the_platform_has_none", file_dialogs_fail_where_the_platform_has_none),
        ("platform_file_tells_reads_and_writes", platform_file_tells_reads_and_writes),
        (
            "platform_file_reaches_content_uris_through_the_platform",
            platform_file_reaches_content_uris_through_the_platform,
        ),
        ("platform_file_streams_copies_moves_and_renames_paths", platform_file_streams_copies_moves_and_renames_paths),
        ("platform_file_content_ops_by_provider_and_as_streams", platform_file_content_ops_by_provider_and_as_streams),
    ];
    kompoz_test_runner::run(tests);
}
