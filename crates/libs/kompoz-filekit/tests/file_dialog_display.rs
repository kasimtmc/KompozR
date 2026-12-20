//! The platform's own file dialogs for real (`KOMPOZ_DISPLAY_TESTS=1`; on Windows — the common item dialogs, under
//! wine here — and macOS — NSSavePanel and NSOpenPanel —, skipped elsewhere), answered as a user would:
//! - Windows: a save dialog owned by a window of the test's (modal to it, on a thread of its own), found by its
//!   title, a name typed into its file name box and Save pressed (IDOK): the path comes back with the default
//!   extension added; an open dialog offering `.txt` and `.md` (its type box: that filter, then any file), an existing
//!   file's name typed and Open pressed: that file; a folder picker cancelled (IDCANCEL): nothing, no error;
//! - macOS: a save panel, a sheet of a window of the test's, with the suggested name and folder, its sheet ended with
//!   OK: that path; an open panel for images (UTType's `public.image`) ended with Cancel: nothing, no error.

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
    use kompoz_filekit::file_dialog::{FileDialogKind, FileDialogRequest, FileDialogResult, FileKitType};
    use kompoz_filekit::windows as file_dialog;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::Controls::EM_SETSEL;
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

    /// The windows from `h` up to the dialog (`h` first, the dialog left out).
    fn ancestry(dialog: HWND, h: HWND) -> Vec<HWND> {
        let mut chain = vec![h];
        let mut at = h;
        // SAFETY: windows just enumerated (a gone one has no parent: the walk ends).
        while let Ok(parent) = unsafe { wm::GetParent(at) } {
            if parent == dialog || chain.len() > 16 {
                break;
            }
            chain.push(parent);
            at = parent;
        }
        chain
    }

    /// The file name box's Edit: a visible Edit under a control of one of the file name ids (the combo box's Edit,
    /// or the control itself where it is one), outside the address bar (its band, its breadcrumb: the address bar's
    /// own ComboBoxEx32 and Edit, hidden until it is clicked, come first among the dialog's windows, and a band of
    /// the dialog's toolbar can have an id the save dialog's name box has); else a visible Edit of a combo box
    /// outside the address bar — the file name's is the dialog's only other editable combo box (the type box is a
    /// drop-down list). The dialog's Edits are logged once with what each is in (what CI's runner shows of a
    /// dialog that answers otherwise).
    fn name_edit(dialog: HWND) -> HWND {
        const ADDRESS_BAR: [&str; 4] = ["ReBarWindow32", "Address Band Root", "msctls_progress32", "Breadcrumb Parent"];
        let in_address_bar =
            |chain: &[HWND]| chain.iter().any(|&h| ADDRESS_BAR.iter().any(|c| class_of(h).eq_ignore_ascii_case(c)));
        // SAFETY: windows just enumerated (a gone one is neither visible nor has an id).
        let visible = |h: HWND| unsafe { wm::IsWindowVisible(h) }.as_bool();
        let id = |h: HWND| unsafe { wm::GetDlgCtrlID(h) };
        let found = || {
            let edits: Vec<(HWND, Vec<HWND>)> = descendants(dialog)
                .into_iter()
                .filter(|&h| class_of(h).eq_ignore_ascii_case("Edit") && visible(h))
                .map(|h| (h, ancestry(dialog, h)))
                .filter(|(_, chain)| !in_address_bar(chain))
                .collect();
            // (by the ids' order: an open dialog's name box, a save dialog's, wine's)
            FILE_NAME
                .iter()
                .find_map(|want| edits.iter().find(|(_, chain)| chain.iter().any(|&h| id(h) == *want)))
                .or_else(|| {
                    edits.iter().find(|(h, chain)| {
                        // SAFETY: a window just enumerated.
                        let parent = unsafe { wm::GetParent(*h) }.ok();
                        parent.is_some_and(|p| class_of(p).eq_ignore_ascii_case("ComboBox"))
                            && !chain
                                .iter()
                                .any(|&c| class_of(c).eq_ignore_ascii_case("ComboBoxEx32") && id(c) == 0xa205)
                    })
                })
                .map(|(h, _)| *h)
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            pump();
            if let Some(edit) = found() {
                if LOGGED.with(|l| l.replace(Some(dialog)) != Some(dialog)) {
                    println!("the dialog's Edits (the name box: {:?}):\n{}", edit.0, edits_of(dialog));
                }
                return edit;
            }
            // (what the dialog holds said where its box isn't found)
            assert!(Instant::now() < deadline, "no file name box in time; the dialog holds {}", controls(dialog));
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    thread_local! {
        /// The dialog whose Edits were logged last.
        static LOGGED: std::cell::Cell<Option<HWND>> = const { std::cell::Cell::new(None) };
    }

    /// Each of the dialog's Edits on a line: its handle, whether it is visible, its text, and what it is in
    /// (`class#id` up to the dialog).
    fn edits_of(dialog: HWND) -> String {
        descendants(dialog)
            .into_iter()
            .filter(|&h| class_of(h).eq_ignore_ascii_case("Edit"))
            .map(|h| {
                let chain = ancestry(dialog, h)
                    .into_iter()
                    // SAFETY: windows just enumerated (a gone one says 0).
                    .map(|c| format!("{}#{:#x}", class_of(c), unsafe { wm::GetDlgCtrlID(c) }))
                    .collect::<Vec<_>>()
                    .join(" < ");
                // SAFETY: as above.
                let visible = unsafe { wm::IsWindowVisible(h) }.as_bool();
                format!("  {:?} visible {visible} text {:?}: {chain}", h.0, text_of(h))
            })
            .collect::<Vec<_>>()
            .join("\n")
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
    ///
    /// The name is typed as a user types it (each character's WM_CHAR), not set: after a WM_SETTEXT into its box and
    /// a bare IDOK, Windows' save dialog saved the name it suggested (its common item dialog keeps the name apart
    /// from the box's text). The box's text is selected first, so the typing replaces it, and read back after. The
    /// button is clicked (BM_CLICK: a click as the mouse's), a bare WM_COMMAND where the dialog has no such button.
    fn answer(dialog: HWND, name: Option<&str>, button: wm::MESSAGEBOX_RESULT) {
        if let Some(name) = name {
            let edit = name_edit(dialog);
            // (Typed again until the box holds it: a dialog still finishing its showing sets its box — the save
            // dialog's suggested name, the open dialog's empty one — over what came before, as CI's runner showed.)
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                // SAFETY: the box's own messages, sent (answered on the dialog's thread before each returns).
                unsafe {
                    wm::SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                    for unit in name.encode_utf16() {
                        wm::SendMessageW(edit, wm::WM_CHAR, Some(WPARAM(unit as usize)), Some(LPARAM(1)));
                    }
                }
                pump();
                std::thread::sleep(Duration::from_millis(200));
                pump();
                if text_of(edit) == name || Instant::now() > deadline {
                    break;
                }
            }
            assert_eq!(
                text_of(edit),
                name,
                "the file name box after typing; the dialog's Edits:\n{}",
                edits_of(dialog)
            );
        }
        // (the dialog's own button of that id: Save or Open, Cancel)
        // SAFETY: ids of the dialog's children just enumerated.
        let pressed = descendants(dialog).into_iter().find(|&h| {
            class_of(h).eq_ignore_ascii_case("Button")
                && unsafe { wm::GetDlgCtrlID(h) } == button.0
                && unsafe { wm::IsWindowVisible(h) }.as_bool()
        });
        match pressed {
            // SAFETY: a click posted to the button, as the mouse's is.
            Some(b) => unsafe { wm::PostMessageW(Some(b), wm::BM_CLICK, WPARAM(0), LPARAM(0)) }.unwrap(),
            // SAFETY: a command posted to the dialog, as its button sends it.
            None => {
                unsafe { wm::PostMessageW(Some(dialog), wm::WM_COMMAND, WPARAM(button.0 as usize), LPARAM(0)) }.unwrap()
            }
        }
    }

    /// A control's text.
    fn text_of(h: HWND) -> String {
        let mut text = [0u16; 260];
        // SAFETY: WM_GETTEXT into the buffer, its length given; answered on the control's thread before it returns.
        let n = unsafe {
            wm::SendMessageW(h, wm::WM_GETTEXT, Some(WPARAM(text.len())), Some(LPARAM(text.as_mut_ptr() as isize)))
        };
        String::from_utf16_lossy(&text[..n.0.clamp(0, text.len() as isize) as usize])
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
        // The suggested name in its box before anything is typed: the dialog fills the box as it finishes showing
        // (after its window is there), and a name typed before that would be replaced by the suggested one.
        until("the suggested name in the file name box", || {
            text_of(name_edit(dialog)).starts_with("taslak").then_some(())
        });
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
    use kompoz_filekit::file_dialog::{FileDialogKind, FileDialogRequest, FileDialogResult, FileKitType};
    use kompoz_filekit::macos as file_dialog;
    use kompoz_platform_sys::macos::exception;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, msg_send, sel};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEventMask, NSModalResponse,
        NSModalResponseCancel, NSModalResponseOK, NSSavePanel, NSWindow, NSWindowStyleMask,
    };
    use objc2_foundation::{NSArray, NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize, NSString};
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
        window: &NSWindow,
        request: &FileDialogRequest,
    ) -> (Retained<NSSavePanel>, Receiver<FileDialogResult>) {
        let (send, answered) = channel();
        file_dialog::show(mtm, Some(window), request, Box::new(move |r| send.send(r).unwrap()));
        let panel = file_dialog::shown_panels().pop().expect("the panel shown");
        (panel, answered)
    }

    /// The panel's sheet ended as its button would end it (`NSModalResponseOK`, `NSModalResponseCancel`). Not with
    /// the panel's `ok:` and `cancel:`: macOS's panels run out of the app's process (the open and save panel
    /// service), and the panel the app holds doesn't implement them ("-[NSSavePanel ok:] : not implemented"); a
    /// sheet's session is the window's, ended by NSWindow's own `endSheet:returnCode:`.
    fn end_sheet(app: &NSApplication, window: &NSWindow, response: NSModalResponse) {
        let sheet = until(app, "the panel's sheet", || window.attachedSheet());
        window.endSheet_returnCode(&sheet, response);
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
        // SAFETY: a plain titled window of the test's, on the main thread, kept until the end.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                NSRect::new(NSPoint::new(100.0, 100.0), NSSize::new(600.0, 500.0)),
                NSWindowStyleMask::Titled,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        // SAFETY: the window is ours; AppKit doesn't release it on close.
        unsafe { window.setReleasedWhenClosed(false) };
        window.makeKeyAndOrderFront(None);

        // Saved: the suggested name in the suggested folder.
        let (panel, answered) = shown(
            mtm,
            &window,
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
        assert_eq!(panel.nameFieldStringValue().to_string(), "taslak.txt");
        assert_eq!(panel.message().to_string(), "Kompoz Kaydet");
        end_sheet(&app, &window, NSModalResponseOK);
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
            &window,
            &FileDialogRequest {
                r#type: FileKitType::Image,
                directory: dir.to_string_lossy().into_owned(),
                ..Default::default()
            },
        );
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
        end_sheet(&app, &window, NSModalResponseCancel);
        let cancelled = until(&app, "answer", || answered.try_recv().ok());
        assert_eq!(cancelled, FileDialogResult::cancelled());
        assert!(file_dialog::shown_panels().is_empty(), "the panel let go");
        println!("ok     cancelled");
        window.close();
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
