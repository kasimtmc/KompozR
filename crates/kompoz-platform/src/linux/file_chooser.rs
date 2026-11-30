//! File dialogs on Linux (FileKit's, kompoz-filekit; C++'s file_chooser.cpp): the desktop portal's FileChooser
//! (`org.freedesktop.portal.FileChooser`: GNOME's, KDE's dialogs, over the app's window — `x11:<window>`, or on
//! Wayland `wayland:<handle>` of the window exported with xdg-foreign), else zenity's or kdialog's where there is no
//! portal. Each dialog is shown on a thread of its own (with its own connection to the session bus), its answer
//! handed back from there.
//!
//! `KOMPOZ_FILE_DIALOG=portal|zenity|kdialog`: that one only, even where there is a portal.

use super::dbus::{Connection, MatchRule, Message, MessageType, Type, Value};
use kompoz_ui::file_dialog::{FileDialogDone, FileDialogKind, FileDialogRequest, FileDialogResult, FileKitTypeKind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// How long the portal is given to take the call (the dialog itself is waited for as long as it is open).
const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// Where the dialogs are looked for (the environment's, or a test's).
#[derive(Clone, Debug, Default)]
pub struct ChooserOptions {
    /// The session bus's address; none: there is none (no portal).
    pub address: Option<String>,
    /// `KOMPOZ_FILE_DIALOG`: only that one (`portal`, `zenity`, `kdialog`).
    pub only: Option<String>,
    /// Where zenity and kdialog are looked for before `PATH` (a test's own).
    pub programs: Option<PathBuf>,
}

impl ChooserOptions {
    /// The session bus's, and `KOMPOZ_FILE_DIALOG`.
    pub fn from_env() -> ChooserOptions {
        ChooserOptions {
            address: super::dbus::session_bus_address(),
            only: std::env::var("KOMPOZ_FILE_DIALOG").ok().filter(|s| !s.is_empty()),
            programs: None,
        }
    }
}

/// The dialog's title where the request has none: the library's text for what it does, in the language the app's
/// texts are in (as the app core picks it: `KOMPOZ_LANGUAGE`, else the system's).
pub fn default_title(request: &FileDialogRequest) -> String {
    let language = std::env::var("KOMPOZ_LANGUAGE")
        .ok()
        .filter(|l| !l.is_empty())
        .or_else(crate::system::preferred_language)
        .unwrap_or_default();
    request.title_or(&kompoz_ui::strings::Strings::for_language(&language))
}

/// `request` shown on a thread of its own, over `parent_window` (the portal's `x11:1c00007` or
/// `wayland:<handle>`; empty: none); `done` called from that thread.
pub fn show_file_chooser(parent_window: String, request: &FileDialogRequest, done: FileDialogDone) {
    let request = request.clone();
    let title = default_title(&request);
    let spawned = std::thread::Builder::new()
        .name("kompoz-file-dialog".into())
        .spawn(move || done(choose(&ChooserOptions::from_env(), &parent_window, &title, &request)));
    if let Err(e) = spawned {
        // (the closure, `done` with it, is gone: nothing can be told; a thread that can't be made is a dying process)
        eprintln!("kompoz: no thread for the file dialog: {e}");
    }
}

/// The dialog shown and waited for, here: the portal's, else zenity's, else kdialog's.
pub fn choose(
    options: &ChooserOptions,
    parent_window: &str,
    title: &str,
    request: &FileDialogRequest,
) -> FileDialogResult {
    let only = options.only.as_deref();
    let mut result = None;
    if only.is_none_or(|o| o == "portal") {
        result = options.address.as_deref().and_then(|a| via_portal(a, parent_window, title, request));
    }
    if result.is_none() && only.is_none_or(|o| o == "zenity") {
        result = via_zenity(options, title, request);
    }
    if result.is_none() && only.is_none_or(|o| o == "kdialog") {
        result = via_kdialog(options, title, request);
    }
    result.unwrap_or_else(|| {
        FileDialogResult::failed("kompoz: no file dialog here (no desktop portal, zenity or kdialog)")
    })
}

/// What the request's type offers: patterns (`*.pdf`, both cases: the dialogs match them as written) or MIME types
/// (`image/*`), and the filter's name.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Filter {
    pub name: String,
    pub globs: Vec<String>,
    pub mime_types: Vec<String>,
}

/// The request's filter; none: any file.
pub fn filter_of(r: &FileDialogRequest) -> Option<Filter> {
    let mut f = Filter::default();
    let globs = |f: &mut Filter, extensions: &[String]| {
        for e in extensions {
            let (lower, upper) = (e.to_lowercase(), e.to_uppercase());
            f.globs.push(format!("*.{lower}"));
            if upper != lower {
                f.globs.push(format!("*.{upper}"));
            }
            if !f.name.is_empty() {
                f.name.push_str(", ");
            }
            f.name.push_str(&lower);
        }
    };
    let mimes = |f: &mut Filter, types: &[&str]| {
        f.mime_types = types.iter().map(|t| t.to_string()).collect();
        f.name = types.join(", ");
    };
    match r.kind {
        FileDialogKind::SaveFile if !r.allowed_extensions.is_empty() => globs(&mut f, &r.allowed_extensions),
        FileDialogKind::OpenFiles => match r.r#type.kind {
            FileKitTypeKind::File if !r.r#type.extensions.is_empty() => globs(&mut f, &r.r#type.extensions),
            FileKitTypeKind::File => return None,
            FileKitTypeKind::Image => mimes(&mut f, &["image/*"]),
            FileKitTypeKind::Video => mimes(&mut f, &["video/*"]),
            FileKitTypeKind::ImageAndVideo => mimes(&mut f, &["image/*", "video/*"]),
        },
        _ => return None,
    }
    Some(f)
}

// ---- the portal -------------------------------------------------------------------------------------------------

/// `(sa(us))`: the filter's name, then `(0, glob)` / `(1, MIME type)`.
fn filter_value(f: &Filter) -> Value {
    let pattern = |kind: u32, p: &str| Value::Struct(vec![Value::Uint32(kind), Value::str(p)]);
    let patterns: Vec<Value> =
        f.globs.iter().map(|g| pattern(0, g)).chain(f.mime_types.iter().map(|m| pattern(1, m))).collect();
    Value::Struct(vec![Value::str(&f.name), Value::array(Type::Struct(vec![Type::Uint32, Type::String]), patterns)])
}

fn filter_type() -> Type {
    Type::Struct(vec![Type::String, Type::Array(Box::new(Type::Struct(vec![Type::Uint32, Type::String])))])
}

/// The portal's OpenFile / SaveFile options (`a{sv}`) for `request`, its Request answering on `token`.
pub fn portal_options(request: &FileDialogRequest, token: &str) -> Value {
    let entry = |k: &str, v: Value| (Value::str(k), Value::variant(v));
    let mut entries = vec![entry("handle_token", Value::str(token)), entry("modal", Value::Boolean(true))];
    if request.kind == FileDialogKind::OpenFiles && request.multiple {
        entries.push(entry("multiple", Value::Boolean(true)));
    }
    if request.kind == FileDialogKind::OpenDirectory {
        entries.push(entry("directory", Value::Boolean(true)));
    }
    if let Some(f) = filter_of(request) {
        entries.push(entry("filters", Value::array(filter_type(), vec![filter_value(&f)])));
        entries.push(entry("current_filter", filter_value(&f)));
    }
    if request.kind == FileDialogKind::SaveFile {
        entries.push(entry("current_name", Value::str(request.save_name())));
    }
    if !request.directory.is_empty() {
        // (a path as bytes with its terminating NUL: the portal's `ay`)
        let mut bytes: Vec<Value> = request.directory.bytes().map(Value::Byte).collect();
        bytes.push(Value::Byte(0));
        entries.push(entry("current_folder", Value::array(Type::Byte, bytes)));
    }
    Value::dict(Type::String, Type::Variant, entries)
}

/// The URIs in a Response's results (`a{sv}`: `uris` `as`).
fn uris_in(results: &Value) -> Vec<String> {
    let uris = results.get("uris").map(Value::unwrap_variants);
    uris.and_then(Value::items)
        .map(|i| i.iter().filter_map(|u| u.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// The portal's dialog: its answer, or none where there is no portal (to try the others then).
fn via_portal(
    address: &str,
    parent_window: &str,
    title: &str,
    request: &FileDialogRequest,
) -> Option<FileDialogResult> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let mut bus = Connection::open(address).ok()?;
    // The Request object's path is known before the call (its handle_token); an older portal answers on one of its
    // own, told in the call's reply. Its Responses are listened to before the call (any Request's: the portal sends
    // them to the caller), so that one coming before the reply is read isn't missed.
    let token = format!("kompoz{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed) + 1);
    let sender = bus.unique_name().trim_start_matches(':').replace('.', "_");
    let mut handle = format!("{PATH}/request/{sender}/{token}");
    bus.add_match(&MatchRule::signal().interface(REQUEST).member("Response")).ok()?;
    let method = if request.kind == FileDialogKind::SaveFile { "SaveFile" } else { "OpenFile" };
    let call = Message::method_call(Some(PORTAL), PATH, Some(FILE_CHOOSER), method).with_body(vec![
        Value::str(parent_window),
        Value::str(title),
        portal_options(request, &token),
    ]);
    // (no portal, or one without a FileChooser: the others are tried)
    let reply = bus.call(call, CALL_TIMEOUT).ok()?;
    if let Some(Value::ObjectPath(path)) = reply.arg(0) {
        handle = path.clone();
    }
    // The answer: Response(u code, a{sv} results); 0 chosen, 1 cancelled, 2 ended otherwise.
    loop {
        match bus.read(None, None) {
            Ok(Some(m)) if m.is_signal(REQUEST, "Response") && m.path.as_deref() == Some(handle.as_str()) => {
                return Some(match m.arg(0).and_then(Value::as_u32) {
                    Some(0) => FileDialogResult::chosen(m.arg(1).map(uris_in).unwrap_or_default()),
                    Some(1) => FileDialogResult::cancelled(),
                    _ => FileDialogResult::failed("kompoz: the desktop's file dialog failed"),
                });
            }
            Ok(Some(call)) if call.kind == MessageType::MethodCall => {
                let _ = bus.answer_peer(&call);
            }
            Ok(_) => {}
            Err(_) => return Some(FileDialogResult::failed("kompoz: the desktop portal went away")),
        }
    }
}

// ---- zenity, kdialog ----------------------------------------------------------------------------------------------

/// Runs `program` with `args` (looked for in `options.programs` first): its exit code and what it wrote; none: it
/// isn't there.
fn run(options: &ChooserOptions, program: &str, args: &[String]) -> Option<(i32, String)> {
    let path = options
        .programs
        .as_ref()
        .map(|dir| dir.join(program))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(program));
    let out = Command::new(&path).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let code = out.status.code().unwrap_or(-1);
    (code != 127).then(|| (code, String::from_utf8_lossy(&out.stdout).into_owned()))
}

fn lines(text: &str) -> Vec<String> {
    text.lines().filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// What a dialog program's exit says: 0 chosen (its lines), 1 cancelled, else failed.
fn answer_of(program: &str, (code, text): (i32, String)) -> FileDialogResult {
    match code {
        0 => FileDialogResult::chosen(lines(&text)),
        1 => FileDialogResult::cancelled(),
        _ => FileDialogResult::failed(format!("kompoz: {program}'s file dialog failed")),
    }
}

/// zenity's arguments for `request`.
pub fn zenity_args(title: &str, r: &FileDialogRequest) -> Vec<String> {
    let mut a = vec!["--file-selection".to_string(), format!("--title={title}")];
    if r.kind == FileDialogKind::OpenFiles && r.multiple {
        a.extend(["--multiple".into(), "--separator=\n".into()]);
    }
    if r.kind == FileDialogKind::OpenDirectory {
        a.push("--directory".into());
    }
    if r.kind == FileDialogKind::SaveFile {
        a.extend(["--save".into(), "--confirm-overwrite".into()]);
        let folder = if r.directory.is_empty() { String::new() } else { format!("{}/", r.directory) };
        a.push(format!("--filename={folder}{}", r.save_name()));
    } else if !r.directory.is_empty() {
        a.push(format!("--filename={}/", r.directory));
    }
    if let Some(f) = filter_of(r) {
        // (zenity takes patterns only: the common extensions of images and videos)
        let mut patterns = f.globs.clone();
        for m in &f.mime_types {
            let common = if m == "image/*" {
                "*.png *.jpg *.jpeg *.gif *.webp *.bmp *.svg *.heic *.avif"
            } else {
                "*.mp4 *.webm *.mov *.mkv *.avi *.m4v"
            };
            patterns.push(common.into());
        }
        a.push(format!("--file-filter={} | {}", f.name, patterns.join(" ")));
    }
    a
}

fn via_zenity(options: &ChooserOptions, title: &str, r: &FileDialogRequest) -> Option<FileDialogResult> {
    run(options, "zenity", &zenity_args(title, r)).map(|out| answer_of("zenity", out))
}

/// kdialog's arguments for `request`.
pub fn kdialog_args(title: &str, r: &FileDialogRequest) -> Vec<String> {
    let mut a = vec!["--title".to_string(), title.to_string()];
    let start = if r.directory.is_empty() { ".".to_string() } else { r.directory.clone() };
    let filter = filter_of(r).map(|f| [f.globs, f.mime_types].concat().join(" ")).unwrap_or_default();
    match r.kind {
        FileDialogKind::OpenFiles => {
            a.extend(["--getopenfilename".into(), start]);
            if !filter.is_empty() {
                a.push(filter);
            }
            if r.multiple {
                a.extend(["--multiple".into(), "--separate-output".into()]);
            }
        }
        FileDialogKind::OpenDirectory => a.extend(["--getexistingdirectory".into(), start]),
        FileDialogKind::SaveFile => {
            let at = Path::new(&start).join(r.save_name());
            a.extend(["--getsavefilename".into(), at.to_string_lossy().into_owned()]);
            if !filter.is_empty() {
                a.push(filter);
            }
        }
    }
    a
}

fn via_kdialog(options: &ChooserOptions, title: &str, r: &FileDialogRequest) -> Option<FileDialogResult> {
    run(options, "kdialog", &kdialog_args(title, r)).map(|out| answer_of("kdialog", out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_ui::file_dialog::FileKitType;

    #[test]
    fn filters_are_the_types_patterns_or_mime_types() {
        let open = |t: FileKitType| FileDialogRequest { r#type: t, ..FileDialogRequest::default() };
        let f = filter_of(&open(FileKitType::File(["txt", "Md"]))).unwrap();
        assert_eq!(f.globs, ["*.txt", "*.TXT", "*.md", "*.MD"]);
        assert_eq!(f.name, "txt, md");
        assert!(filter_of(&open(FileKitType::File(Vec::<String>::new()))).is_none());
        assert_eq!(filter_of(&open(FileKitType::ImageAndVideo)).unwrap().mime_types, ["image/*", "video/*"]);
        let save = FileDialogRequest {
            kind: FileDialogKind::SaveFile,
            allowed_extensions: vec!["csv".into()],
            ..FileDialogRequest::default()
        };
        assert_eq!(filter_of(&save).unwrap().globs, ["*.csv", "*.CSV"]);
        let folder = FileDialogRequest { kind: FileDialogKind::OpenDirectory, ..open(FileKitType::Image) };
        assert!(filter_of(&folder).is_none());
    }

    #[test]
    fn zenity_and_kdialog_are_asked_as_c_kompoz_asks_them() {
        let save = FileDialogRequest {
            kind: FileDialogKind::SaveFile,
            suggested_name: "notlar".into(),
            default_extension: Some("txt".into()),
            directory: "/home/ada".into(),
            ..FileDialogRequest::default()
        };
        assert_eq!(
            zenity_args("Kaydet", &save),
            ["--file-selection", "--title=Kaydet", "--save", "--confirm-overwrite", "--filename=/home/ada/notlar.txt"]
        );
        assert_eq!(kdialog_args("Kaydet", &save), ["--title", "Kaydet", "--getsavefilename", "/home/ada/notlar.txt"]);
        let many = FileDialogRequest { multiple: true, r#type: FileKitType::Image, ..FileDialogRequest::default() };
        let z = zenity_args("Aç", &many);
        assert!(
            z.contains(&"--multiple".to_string()) && z.last().unwrap().starts_with("--file-filter=image/* | *.png")
        );
        assert_eq!(
            kdialog_args("Aç", &many),
            ["--title", "Aç", "--getopenfilename", ".", "image/*", "--multiple", "--separate-output"]
        );
    }

    #[test]
    fn portal_options_carry_what_the_request_says() {
        let r = FileDialogRequest {
            multiple: true,
            r#type: FileKitType::File(["pdf"]),
            directory: "/tmp".into(),
            ..FileDialogRequest::default()
        };
        let o = portal_options(&r, "t1");
        assert_eq!(o.get("handle_token").map(Value::unwrap_variants).and_then(Value::as_str), Some("t1"));
        assert_eq!(o.get("multiple").map(Value::unwrap_variants).and_then(Value::as_bool), Some(true));
        let folder = o.get("current_folder").map(Value::unwrap_variants).and_then(Value::items).unwrap();
        assert_eq!(folder.len(), 5); // "/tmp" and its NUL
        assert_eq!(o.type_of().signature(), "a{sv}");
        let filters = o.get("filters").map(Value::unwrap_variants).unwrap();
        assert_eq!(filters.type_of().signature(), "a(sa(us))");
    }
}
