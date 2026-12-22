//! FileKit on a file dialog of the test's
//! (file_picker_launchers_ask_the_platform_and_give_back_what_it_chose,
//! file_picker_with_state_gives_the_files_as_they_come, filekit_dialogs_in_a_coroutine,
//! file_dialogs_fail_where_the_platform_has_none, platform_file_tells_reads_and_writes,
//! platform_file_reaches_content_uris_through_the_platform).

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
        persist: Arc::new(move |uri| p.lock().unwrap().push(uri.to_string())),
    }));
    let picked = PlatformFile("content://t/picked");
    assert!(picked.is_directory() && picked.name() == "picked" && picked.parent().is_none() && picked.is_absolute());
    let children = picked.list();
    assert!(children.len() == 1 && children[0].name() == "a.txt" && children[0].size() == 3);
    assert_eq!(children[0].mime_type().as_deref(), Some("text/plain"));
    assert_eq!(children[0].last_modified(), SystemTime::UNIX_EPOCH + Duration::from_secs(1));
    assert!(!picked.bookmark_data().is_empty());
    assert_eq!(*persisted.lock().unwrap(), ["content://t/picked"]);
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
    ];
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = Vec::new();
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        if std::panic::catch_unwind(test).is_err() {
            failed.push(*name);
            println!("FAILED {name}");
        } else {
            println!("ok     {name}");
        }
    }
    println!("\n{} failed", failed.len());
    if !failed.is_empty() {
        std::process::exit(1);
    }
}
