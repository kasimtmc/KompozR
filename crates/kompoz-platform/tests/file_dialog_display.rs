//! The platform's own file dialogs for real (`KOMPOZ_DISPLAY_TESTS=1`; on Windows — the common item dialogs, under
//! wine here — and macOS — NSSavePanel and NSOpenPanel —, skipped elsewhere), answered as a user would:
//! - Windows: a save dialog owned by a window of the test's (modal to it, on a thread of its own), found by its
//!   title, a name typed into its file name box and Save pressed (IDOK): the path comes back with the default
//!   extension added; an open dialog offering `.txt` and `.md` (its type box: that filter, then any file), an existing
//!   file's name typed and Open pressed: that file; a folder picker cancelled (IDCANCEL): nothing, no error;
//! - macOS: a free-standing save panel with the suggested name and folder, `ok:`-ed: that path; an open panel for
//!   images (UTType's `public.image`) `cancel:`-ed: nothing, no error.

#[cfg(any(windows, target_os = "macos"))]
mod both {
    use std::path::{Path, PathBuf};

    /// A folder of the test's own, empty, with `a.txt` in it.
    pub fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kompoz-file-dialog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "bir").unwrap();
        dir
    }

    /// Whether `got` is `name` in `dir` (the folders compared as the file system sees them: a temporary folder's
    /// link or short name may be said otherwise).
    pub fn is_in(got: &str, dir: &Path, name: &str) -> bool {
        let got = Path::new(got);
        let same_folder = got.parent().and_then(|p| std::fs::canonicalize(p).ok()) == std::fs::canonicalize(dir).ok();
        same_folder && got.file_name().is_some_and(|n| n == name)
    }
}

#[cfg(windows)]
mod on_windows {
    use super::both::{folder, is_in};
    use kompoz_platform::windows::file_dialog;
    use kompoz_ui::file_dialog::{FileDialogKind, FileDialogRequest, FileDialogResult, FileKitType};
    use std::sync::mpsc::{Receiver, channel};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging as wm;
    use windows::core::{BOOL, PCWSTR, w};

    // The common item dialog's controls (the ids pywinauto and AutoIt know them by): the file name's combo box — an
    // open dialog's cmb13 (0x47c), a save dialog's 1001 (0x3e9: its FloatNotifySink's ComboBox), each with its Edit
    // inside; wine's an Edit of its own, edt1's 0x480 — and the type box (cmb1).
    const FILE_NAME: [i32; 3] = [0x47c, 0x3e9, 0x480];
    const FILE_TYPES: i32 = 0x470;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The thread's messages handled (the owner's: the dialog's thread disables and enables it).
    fn pump() {
        let mut msg = wm::MSG::default();
        // SAFETY: this thread's queue, each message handed to its window.
        unsafe {
            while wm::PeekMessageW(&mut msg, None, 0, 0, wm::PM_REMOVE).as_bool() {
                let _ = wm::TranslateMessage(&msg);
                wm::DispatchMessageW(&msg);
            }
        }
    }

    /// Until `f` gives something (the owner's messages handled meanwhile), at most 30 s.
    fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            pump();
            if let Some(v) = f() {
                return v;
            }
            assert!(Instant::now() < deadline, "no {what} in time");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The dialog's window: a dialog box (`#32770`) with the title.
    fn dialog_titled(title: &str) -> HWND {
        let title = wide(title);
        // SAFETY: a lookup by class and title; the strings live across it.
        until("dialog", || unsafe { wm::FindWindowW(w!("#32770"), PCWSTR(title.as_ptr())) }.ok())
    }

    fn class_of(h: HWND) -> String {
        let mut name = [0u16; 64];
        // SAFETY: the buffer and its length.
        let n = unsafe { wm::GetClassNameW(h, &mut name) };
        String::from_utf16_lossy(&name[..n.max(0) as usize])
    }

    /// Every window under `h`, however deep.
    fn descendants(h: HWND) -> Vec<HWND> {
        unsafe extern "system" fn each(h: HWND, into: LPARAM) -> BOOL {
            // SAFETY: `into` is the Vec below, alive across the enumeration.
            unsafe { (*(into.0 as *mut Vec<HWND>)).push(h) };
            BOOL(1)
        }
        let mut all: Vec<HWND> = Vec::new();
        // SAFETY: the callback writes only into `all`, which outlives the call.
        let _ = unsafe { wm::EnumChildWindows(Some(h), Some(each), LPARAM(&mut all as *mut Vec<HWND> as isize)) };
        all
    }

    /// The control of `id` under the dialog (where the dialog's views have made it).
    fn control(dialog: HWND, id: i32) -> Option<HWND> {
        // SAFETY: ids of windows just enumerated (a gone one says 0).
        descendants(dialog).into_iter().find(|&h| unsafe { wm::GetDlgCtrlID(h) } == id)
    }

    /// The window's parent's class ("" for none).
    fn parent_class(h: HWND) -> String {
        // SAFETY: a window just enumerated (a gone one has no parent).
        unsafe { wm::GetParent(h) }.map(class_of).unwrap_or_default()
    }

    /// The file name box's Edit: the control of one of the file name ids (the combo box's Edit, or the control
    /// itself where it is one); else the Edit of a combo box that isn't the address bar's (a ComboBoxEx32's) — the
    /// file name's is the dialog's only other editable combo box (the type box is a drop-down list).
    fn name_edit(dialog: HWND) -> HWND {
        let edit_of = |c: HWND| {
            if class_of(c).eq_ignore_ascii_case("Edit") {
                return Some(c);
            }
            descendants(c).into_iter().find(|&h| class_of(h).eq_ignore_ascii_case("Edit"))
        };
        let not_the_address_bars = |edit: HWND| {
            // SAFETY: a window just enumerated.
            unsafe { wm::GetParent(edit) }.is_ok_and(|combo| !parent_class(combo).eq_ignore_ascii_case("ComboBoxEx32"))
        };
        let found = || {
            let all = descendants(dialog);
            // SAFETY: ids of windows just enumerated (a gone one says 0).
            all.iter()
                .filter(|&&h| FILE_NAME.contains(&unsafe { wm::GetDlgCtrlID(h) }))
                .find_map(|&h| edit_of(h))
                .or_else(|| {
                    all.iter().copied().find(|&h| {
                        class_of(h).eq_ignore_ascii_case("Edit")
                            && parent_class(h).eq_ignore_ascii_case("ComboBox")
                            && not_the_address_bars(h)
                    })
                })
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            pump();
            if let Some(edit) = found() {
                return edit;
            }
            // (what the dialog holds said where its box isn't found)
            assert!(Instant::now() < deadline, "no file name box in time; the dialog holds {}", controls(dialog));
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The dialog's controls, each as `class#id<its parent's class`.
    fn controls(dialog: HWND) -> String {
        descendants(dialog)
            .into_iter()
            // SAFETY: windows just enumerated (a gone one says 0).
            .map(|h| format!("{}#{:#x}<{}", class_of(h), unsafe { wm::GetDlgCtrlID(h) }, parent_class(h)))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// A name typed into the file name box, then the dialog's button pressed (`IDOK`, `IDCANCEL`).
    fn answer(dialog: HWND, name: Option<&str>, button: wm::MESSAGEBOX_RESULT) {
        if let Some(name) = name {
            let edit = name_edit(dialog);
            let text = wide(name);
            // SAFETY: WM_SETTEXT's text lives across the (synchronous) call; the dialog's thread answers it.
            unsafe { wm::SendMessageW(edit, wm::WM_SETTEXT, None, Some(LPARAM(text.as_ptr() as isize))) };
        }
        // SAFETY: a command posted to the dialog, as its button sends it.
        unsafe { wm::PostMessageW(Some(dialog), wm::WM_COMMAND, WPARAM(button.0 as usize), LPARAM(0)) }.unwrap();
    }

    /// The type box's entries.
    fn file_types(dialog: HWND) -> Vec<String> {
        let combo = until("type box", || control(dialog, FILE_TYPES));
        // SAFETY: the combo box's own messages, each entry read into a buffer of its length.
        unsafe {
            let n = wm::SendMessageW(combo, wm::CB_GETCOUNT, None, None).0.max(0) as usize;
            (0..n)
                .map(|i| {
                    let len = wm::SendMessageW(combo, wm::CB_GETLBTEXTLEN, Some(WPARAM(i)), None).0.max(0) as usize;
                    let mut text = vec![0u16; len + 1];
                    wm::SendMessageW(
                        combo,
                        wm::CB_GETLBTEXT,
                        Some(WPARAM(i)),
                        Some(LPARAM(text.as_mut_ptr() as isize)),
                    );
                    String::from_utf16_lossy(&text[..len])
                })
                .collect()
        }
    }

    fn shown(owner: HWND, request: FileDialogRequest) -> Receiver<FileDialogResult> {
        let (send, answered) = channel();
        file_dialog::show(owner.0 as isize, request, Box::new(move |r| send.send(r).unwrap()));
        answered
    }

    fn result(answered: &Receiver<FileDialogResult>) -> FileDialogResult {
        until("answer", || answered.try_recv().ok())
    }

    pub fn file_dialogs_answered() {
        let dir = folder();
        // SAFETY: a plain window of the test's own (a static control's class), destroyed at the end.
        let owner = unsafe {
            wm::CreateWindowExW(
                wm::WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Sahip"),
                wm::WS_OVERLAPPEDWINDOW | wm::WS_VISIBLE,
                100,
                100,
                400,
                300,
                None,
                None,
                None,
                None,
            )
        }
        .expect("the owner window");

        // Saved: a name typed, the default extension added.
        let answered = shown(
            owner,
            FileDialogRequest {
                kind: FileDialogKind::SaveFile,
                title: Some("Kompoz Kaydet".into()),
                directory: dir.to_string_lossy().into_owned(),
                suggested_name: "taslak".into(),
                default_extension: Some("txt".into()),
                allowed_extensions: vec!["txt".into()],
                ..Default::default()
            },
        );
        let dialog = dialog_titled("Kompoz Kaydet");
        // SAFETY: the dialog's owner, asked.
        let its_owner = unsafe { wm::GetWindow(dialog, wm::GW_OWNER) }.ok();
        assert_eq!(its_owner, Some(owner), "the dialog is the window's");
        answer(dialog, Some("yazildi"), wm::IDOK);
        let saved = result(&answered);
        assert!(
            saved.error.is_none() && saved.files.len() == 1 && is_in(&saved.files[0], &dir, "yazildi.txt"),
            "saved: {saved:?}"
        );
        println!("ok     saved {:?}", saved.files);

        // Opened: the type box, an existing file chosen.
        let answered = shown(
            owner,
            FileDialogRequest {
                kind: FileDialogKind::OpenFiles,
                r#type: FileKitType::File(["txt", "md"]),
                title: Some("Kompoz Aç".into()),
                directory: dir.to_string_lossy().into_owned(),
                ..Default::default()
            },
        );
        let dialog = dialog_titled("Kompoz Aç");
        let types = file_types(dialog);
        assert!(types.len() == 2 && types[0].starts_with("txt, md") && types[1].starts_with("*.*"), "types: {types:?}");
        answer(dialog, Some("a.txt"), wm::IDOK);
        let opened = result(&answered);
        assert!(
            opened.error.is_none() && opened.files.len() == 1 && is_in(&opened.files[0], &dir, "a.txt"),
            "opened: {opened:?}"
        );
        println!("ok     opened {:?}", opened.files);

        // Cancelled: a folder picker closed without a choice.
        let answered = shown(
            owner,
            FileDialogRequest {
                kind: FileDialogKind::OpenDirectory,
                title: Some("Kompoz Klasör".into()),
                ..Default::default()
            },
        );
        let dialog = dialog_titled("Kompoz Klasör");
        answer(dialog, None, wm::IDCANCEL);
        let cancelled = result(&answered);
        assert_eq!(cancelled, FileDialogResult::cancelled());
        println!("ok     cancelled");

        // SAFETY: the window made above, on this thread.
        let _ = unsafe { wm::DestroyWindow(owner) };
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(target_os = "macos")]
mod on_macos {
    use super::both::{folder, is_in};
    use kompoz_platform::macos::{exception, file_dialog};
    use kompoz_ui::file_dialog::{FileDialogKind, FileDialogRequest, FileDialogResult, FileKitType};
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, msg_send, sel};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventMask, NSSavePanel};
    use objc2_foundation::{NSArray, NSDate, NSDefaultRunLoopMode, NSString};
    use std::sync::mpsc::{Receiver, channel};
    use std::time::{Duration, Instant};

    /// AppKit's events handled for a while (the panels' own, their completion).
    fn pump(app: &NSApplication) {
        let until = NSDate::dateWithTimeIntervalSinceNow(0.05);
        // SAFETY: Foundation's constant, read.
        let mode = unsafe { NSDefaultRunLoopMode };
        while let Some(event) =
            app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true)
        {
            app.sendEvent(&event);
        }
    }

    fn until<T>(app: &NSApplication, what: &str, mut f: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            pump(app);
            if let Some(v) = f() {
                return v;
            }
            assert!(Instant::now() < deadline, "no {what} in time");
        }
    }

    fn shown(
        mtm: MainThreadMarker,
        request: &FileDialogRequest,
    ) -> (Retained<NSSavePanel>, Receiver<FileDialogResult>) {
        let (send, answered) = channel();
        file_dialog::show(mtm, None, request, Box::new(move |r| send.send(r).unwrap()));
        let panel = file_dialog::shown_panels().pop().expect("the panel shown");
        (panel, answered)
    }

    /// The panels answered, an Objective-C exception thrown on the way said (its name, reason and where it was
    /// thrown from) as the test's failure — not left to abort the process at the harness's `catch_unwind`.
    pub fn panels_answered_or_thrown() {
        if let Err(e) = exception::catch(panels_answered) {
            // SAFETY: NSException's `callStackSymbols` (NSStrings), asked only where the object answers it.
            let stack: Vec<String> = unsafe {
                let answers: bool = msg_send![&*e.0, respondsToSelector: sel!(callStackSymbols)];
                let symbols: Option<Retained<NSArray<NSString>>> =
                    if answers { msg_send![&*e.0, callStackSymbols] } else { None };
                symbols.map(|s| s.iter().map(|s| s.to_string()).collect()).unwrap_or_default()
            };
            panic!("an Objective-C exception was thrown: {e}\n{}", stack.join("\n"));
        }
    }

    fn panels_answered() {
        let mtm = MainThreadMarker::new().expect("the main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.finishLaunching();
        let dir = folder();

        // Saved: the suggested name in the suggested folder.
        let (panel, answered) = shown(
            mtm,
            &FileDialogRequest {
                kind: FileDialogKind::SaveFile,
                title: Some("Kompoz Kaydet".into()),
                directory: dir.to_string_lossy().into_owned(),
                suggested_name: "taslak".into(),
                default_extension: Some("txt".into()),
                allowed_extensions: vec!["txt".into()],
                ..Default::default()
            },
        );
        until(&app, "save panel", || panel.isVisible().then_some(()));
        assert_eq!(panel.nameFieldStringValue().to_string(), "taslak.txt");
        assert_eq!(panel.message().to_string(), "Kompoz Kaydet");
        // SAFETY: the panel's default button's action, as a click sends it.
        unsafe { panel.ok(None) };
        let saved = until(&app, "answer", || answered.try_recv().ok());
        assert!(
            saved.error.is_none() && saved.files.len() == 1 && is_in(&saved.files[0], &dir, "taslak.txt"),
            "saved: {saved:?}"
        );
        assert!(file_dialog::shown_panels().is_empty(), "the panel let go");
        println!("ok     saved {:?}", saved.files);

        // Cancelled: an open panel for images.
        let (panel, answered) = shown(
            mtm,
            &FileDialogRequest {
                r#type: FileKitType::Image,
                directory: dir.to_string_lossy().into_owned(),
                ..Default::default()
            },
        );
        until(&app, "open panel", || panel.isVisible().then_some(()));
        // SAFETY: NSSavePanel's `allowedContentTypes` (UTTypes), each one's `identifier`.
        let identifiers: Vec<String> = unsafe {
            let types: Retained<NSArray<AnyObject>> = msg_send![&*panel, allowedContentTypes];
            types
                .iter()
                .map(|t| {
                    let id: Retained<NSString> = msg_send![&*t, identifier];
                    id.to_string()
                })
                .collect()
        };
        assert_eq!(identifiers, ["public.image"]);
        // SAFETY: the panel's Cancel button's action.
        unsafe { panel.cancel(None) };
        let cancelled = until(&app, "answer", || answered.try_recv().ok());
        assert_eq!(cancelled, FileDialogResult::cancelled());
        println!("ok     cancelled");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn main() -> std::process::ExitCode {
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 runs it");
        return std::process::ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    let (name, test): (&str, fn()) = ("file_dialogs_answered", on_windows::file_dialogs_answered);
    #[cfg(target_os = "macos")]
    let (name, test): (&str, fn()) = ("panels_answered", on_macos::panels_answered_or_thrown);
    let ok = std::panic::catch_unwind(test).is_ok();
    println!("{} {name}", if ok { "ok    " } else { "FAILED" });
    if ok { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    println!("skipped: the platforms' own file dialogs are Windows' and macOS's");
}
