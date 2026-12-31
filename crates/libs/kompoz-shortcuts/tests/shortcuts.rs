//! Shortcuts as desktop entries in a folder of the test's own (never the user's Desktop): written, replaced, taken
//! away, their `Exec` quoted as the Desktop Entry Specification says (and read back as GLib reads it, where Python's
//! GLib binding is on the machine); a shortcut checked; the JNI fields.

use kompoz_shortcuts::desktop_entry::{DesktopShortcuts, exec_argument};
use kompoz_shortcuts::{ShortcutError, ShortcutInfo, ShortcutsBackend, answer_of, encode_shortcut};
use std::path::{Path, PathBuf};

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-shortcuts").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn desktop(dir: &Path) -> DesktopShortcuts {
    DesktopShortcuts {
        dir: dir.to_path_buf(),
        app_id: "com.plyg.raf".into(),
        program: vec!["/opt/Raf Files/raf".into()],
        icon_name: "com.plyg.raf".into(),
    }
}

#[test]
fn a_desktop_entry_is_written_replaced_and_removed() {
    let dir = folder("entries");
    let d = desktop(&dir);
    assert!(d.is_supported());
    let mut s = ShortcutInfo("downloads", "Downloads", "raf://folder/Downloads%20old");
    s.long_label = Some("The Downloads folder\nin Raf".into());
    d.request_pin(&s).unwrap();
    let file = dir.join("com.plyg.raf.downloads.desktop");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("[Desktop Entry]\nType=Application\n"), "{text}");
    assert!(text.contains("\nName=Downloads\n"));
    assert!(text.contains("\nComment=The Downloads folder\\nin Raf\n"));
    assert!(text.contains("\nExec=\"/opt/Raf Files/raf\" raf://folder/Downloads%%20old\n"), "{text}");
    assert!(text.contains("\nIcon=com.plyg.raf\n"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o111, 0o111, "executable");
    }
    // The same id: replaced (its icon now the PNG given).
    s.icon = Some(PathBuf::from("/tmp/x.png"));
    d.request_pin(&s).unwrap();
    assert!(std::fs::read_to_string(&file).unwrap().contains("\nIcon=/tmp/x.png\n"));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing else left");
    d.remove("downloads").unwrap();
    assert!(!file.exists());
    assert_eq!(d.remove("downloads"), Err(ShortcutError::NotFound("downloads".into())));
    let gone = desktop(&dir.join("missing"));
    assert!(!gone.is_supported());
    assert_eq!(gone.request_pin(&s), Err(ShortcutError::Unsupported));
}

#[test]
fn exec_arguments_are_quoted_as_the_specification_says() {
    assert_eq!(exec_argument("raf://a"), "raf://a");
    assert_eq!(exec_argument("a b"), "\"a b\"");
    assert_eq!(exec_argument("$HOME`x`\"q\"\\"), "\"\\$HOME\\`x\\`\\\"q\\\"\\\\\"");
    assert_eq!(exec_argument("100%"), "100%%");
    assert_eq!(exec_argument(""), "\"\"");
    // GLib's own reading of the Exec line, where it is there (g_shell_parse_argv after the field codes).
    let args = ["/opt/Raf Files/raf", "raf://x?a=1&b=$2", "it's \"here\""];
    let exec: Vec<String> = args.iter().map(|a| exec_argument(a)).collect();
    let line = exec.join(" ").replace("%%", "%");
    let script = "import sys; from gi.repository import GLib; print('\\0'.join(GLib.shell_parse_argv(sys.argv[1])[1]))";
    let Ok(out) = std::process::Command::new("python3").args(["-c", script, &line]).output() else { return };
    if !out.status.success() {
        println!("  (no Python GLib binding: skipped)");
        return;
    }
    let parsed = String::from_utf8(out.stdout).unwrap();
    assert_eq!(parsed.trim_end_matches('\n').split('\0').collect::<Vec<_>>(), args);
}

#[test]
fn a_shortcut_is_checked_and_crosses_jni() {
    assert_eq!(ShortcutInfo("a.b-c_1", "A", "x://y").check(), Ok(()));
    for bad in [ShortcutInfo("", "A", "x://"), ShortcutInfo("a/b", "A", "x://"), ShortcutInfo(".a", "A", "x://")] {
        assert!(matches!(bad.check(), Err(ShortcutError::Invalid(_))), "{bad:?}");
    }
    assert!(matches!(ShortcutInfo("a", " ", "x://").check(), Err(ShortcutError::Invalid(_))));
    assert!(matches!(ShortcutInfo("a", "A", "").check(), Err(ShortcutError::Invalid(_))));
    let mut s = ShortcutInfo("downloads", "Downloads", "raf://d");
    s.icon = Some(PathBuf::from("/i.png"));
    assert_eq!(encode_shortcut(&s), b"downloads\0Downloads\0\0/i.png\0raf://d\0");
    assert_eq!(answer_of("ok", "a"), Ok(()));
    assert_eq!(answer_of("unsupported", "a"), Err(ShortcutError::Unsupported));
    assert_eq!(answer_of("not found", "a"), Err(ShortcutError::NotFound("a".into())));
    assert_eq!(answer_of("boom", "a"), Err(ShortcutError::Failed("boom".into())));
    // (no test sets the process's backend: none here)
    assert_eq!(kompoz_shortcuts::request_pin_shortcut(&s), Err(ShortcutError::Unsupported));
    assert!(!kompoz_shortcuts::is_request_pin_shortcut_supported());
}
