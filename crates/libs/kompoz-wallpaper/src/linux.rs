//! (stage 21) "Set as wallpaper" on Linux ([`DesktopWallpaper`]): each desktop's own way (the crate's docs list
//! them), chosen by `XDG_CURRENT_DESKTOP` ([`WallpaperDesktop::of`]); inside a sandbox (Flatpak: `/.flatpak-info`;
//! Snap: `$SNAP`), and on a desktop of no way of its own here, the desktop portal's
//! (`org.freedesktop.portal.Wallpaper`), which the desktop's portal backend answers (KDE's, GNOME's, the XApp
//! desktops').

use crate::{WallpaperBackend, WallpaperError, WallpaperTarget, file_uri};
use kompoz_platform_sys::linux::dbus::{Connection, MatchRule, Message, MessageType, Type, Value};
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

pub const PORTAL: &str = "org.freedesktop.portal.Desktop";
pub const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
pub const WALLPAPER: &str = "org.freedesktop.portal.Wallpaper";
pub const REQUEST: &str = "org.freedesktop.portal.Request";
/// Plasma's shell on the session bus.
pub const PLASMA_SHELL: &str = "org.kde.plasmashell";
pub const PLASMA_SHELL_PATH: &str = "/PlasmaShell";
pub const PLASMA_SHELL_INTERFACE: &str = "org.kde.PlasmaShell";
/// COSMIC's background's configuration, under the user's configuration folder.
pub const COSMIC_BACKGROUND: &str = "cosmic/com.system76.CosmicBackground/v1";
/// How long the portal (its question to the user included) or Plasma's shell may take.
const TIMEOUT: Duration = Duration::from_secs(120);

/// How a desktop's wallpaper is set.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WallpaperDesktop {
    /// KDE Plasma: its shell's script, kscreenlockerrc.
    Plasma,
    /// GNOME (Unity, Budgie): `org.gnome.desktop.background`.
    Gnome,
    /// Cinnamon: `org.cinnamon.desktop.background`.
    Cinnamon,
    /// MATE: `org.mate.background`.
    Mate,
    /// COSMIC: its background's configuration.
    Cosmic,
    /// The desktop portal's.
    Portal,
}

impl WallpaperDesktop {
    /// The way of the desktops `XDG_CURRENT_DESKTOP` names (`ubuntu:GNOME`: the first known), the portal's where
    /// none is known or the app is sandboxed.
    pub fn of(current_desktop: &str, sandboxed: bool) -> WallpaperDesktop {
        if sandboxed {
            return WallpaperDesktop::Portal;
        }
        for d in current_desktop.split(':').map(str::to_ascii_uppercase) {
            match d.as_str() {
                "KDE" => return WallpaperDesktop::Plasma,
                "GNOME" | "UNITY" | "BUDGIE" => return WallpaperDesktop::Gnome,
                "X-CINNAMON" | "CINNAMON" => return WallpaperDesktop::Cinnamon,
                "MATE" => return WallpaperDesktop::Mate,
                "COSMIC" => return WallpaperDesktop::Cosmic,
                _ => {}
            }
        }
        WallpaperDesktop::Portal
    }
}

/// Whether this process runs in a Flatpak or a Snap sandbox.
pub fn is_sandboxed() -> bool {
    Path::new("/.flatpak-info").exists() || std::env::var_os("SNAP").is_some()
}

/// Linux's wallpaper: the desktop's way, the session bus, where its programs and configuration are.
#[derive(Clone, Debug)]
pub struct DesktopWallpaper {
    desktop: WallpaperDesktop,
    /// The session bus's address (none: the environment's).
    bus: Option<String>,
    /// The user's configuration folder (`XDG_CONFIG_HOME`): COSMIC's files.
    config_home: PathBuf,
    /// Where programs are looked for (`PATH`): `gsettings`, `kwriteconfig6`.
    path: Vec<PathBuf>,
    /// What the programs started get in their environment besides the app's (a test's own folders).
    env: Vec<(String, String)>,
}

impl DesktopWallpaper {
    /// The session's: the desktop `XDG_CURRENT_DESKTOP` names, the session bus, the environment's folders.
    pub fn session() -> DesktopWallpaper {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into());
        DesktopWallpaper {
            desktop: WallpaperDesktop::of(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(), is_sandboxed()),
            bus: None,
            config_home,
            path: path.split(':').filter(|d| !d.is_empty()).map(PathBuf::from).collect(),
            env: Vec::new(),
        }
    }

    /// A test's: `desktop`'s way, the bus at `bus`, COSMIC's files in `config_home`, programs looked for in `path`
    /// and started with `env` added to their environment.
    pub fn at(
        desktop: WallpaperDesktop,
        bus: &str,
        config_home: PathBuf,
        path: Vec<PathBuf>,
        env: Vec<(String, String)>,
    ) -> DesktopWallpaper {
        DesktopWallpaper { desktop, bus: Some(bus.to_string()), config_home, path, env }
    }

    /// The desktop's way it sets the wallpaper by.
    pub fn desktop(&self) -> WallpaperDesktop {
        self.desktop
    }

    fn connect(&self) -> Result<Connection, WallpaperError> {
        let bus = match &self.bus {
            Some(address) => Connection::open(address),
            None => Connection::session(),
        };
        bus.map_err(|e| WallpaperError::Failed(format!("no session bus: {e}")))
    }

    fn program(&self, name: &str) -> Option<PathBuf> {
        self.path.iter().map(|d| d.join(name)).find(|p| p.is_file())
    }

    /// `program` run with `args` (and the environment added): done, or what it said went wrong.
    fn run(&self, program: &Path, args: &[&str]) -> Result<(), String> {
        let out = Command::new(program)
            .args(args)
            .envs(self.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{}: {e}", program.display()))?;
        if out.status.success() {
            Ok(())
        } else {
            let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("{}: {}", program.display(), if said.is_empty() { out.status.to_string() } else { said }))
        }
    }

    /// GSettings' `schema` `key` set to the string `value`.
    fn gsettings(&self, schema: &str, key: &str, value: &str) -> Result<(), String> {
        let gsettings = self.program("gsettings").ok_or("gsettings isn't installed")?;
        self.run(&gsettings, &["set", schema, key, &gvariant_string(value)])
    }

    fn set_gnome(&self, path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
        let uri = file_uri(path);
        self.gsettings("org.gnome.desktop.background", "picture-uri", &uri).map_err(WallpaperError::Failed)?;
        // (GNOME 42 and later: the dark style's own; an older GNOME has no such key)
        let _ = self.gsettings("org.gnome.desktop.background", "picture-uri-dark", &uri);
        if target == WallpaperTarget::Both {
            // (the screensaver's own picture, where a lock screen still reads it)
            let _ = self.gsettings("org.gnome.desktop.screensaver", "picture-uri", &uri);
        }
        Ok(())
    }

    fn set_plasma(&self, path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
        let uri = file_uri(path);
        if target != WallpaperTarget::LockScreen {
            let mut bus = self.connect()?;
            let call = Message::method_call(
                Some(PLASMA_SHELL),
                PLASMA_SHELL_PATH,
                Some(PLASMA_SHELL_INTERFACE),
                "evaluateScript",
            )
            .with_body(vec![Value::str(plasma_script(&uri))]);
            bus.call(call, TIMEOUT).map_err(|e| WallpaperError::Failed(format!("Plasma's shell: {e}")))?;
        }
        if target != WallpaperTarget::Desktop {
            let kwriteconfig = self
                .program("kwriteconfig6")
                .or_else(|| self.program("kwriteconfig5"))
                .ok_or_else(|| WallpaperError::Failed("kwriteconfig6 isn't installed".into()))?;
            let file = ["--file", "kscreenlockerrc", "--group", "Greeter"];
            let image = ["--group", "Wallpaper", "--group", "org.kde.image", "--group", "General"];
            let plugin = [&file[..], &["--key", "WallpaperPlugin", "org.kde.image"]].concat();
            let set = |key: &'static str| [&file[..], &image[..], &["--key", key, uri.as_str()]].concat();
            for args in [plugin, set("Image"), set("PreviewImage")] {
                self.run(&kwriteconfig, &args).map_err(WallpaperError::Failed)?;
            }
        }
        Ok(())
    }

    fn set_cosmic(&self, path: &Path) -> Result<(), WallpaperError> {
        let dir = self.config_home.join(COSMIC_BACKGROUND);
        let failed = |e: std::io::Error| WallpaperError::Failed(format!("{}: {e}", dir.display()));
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let all = dir.join("all");
        let entry = cosmic_entry(std::fs::read_to_string(&all).ok().as_deref(), path);
        write_atomically(&all, &entry).map_err(failed)?;
        write_atomically(&dir.join("same-on-all"), "true").map_err(failed)
    }

    /// The portal's `SetWallpaperFile` of `path` on `target`: its answer.
    fn set_portal(&self, path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let failed = |why: String| WallpaperError::Failed(format!("the desktop portal: {why}"));
        let mut bus = self.connect()?;
        let file = std::fs::File::open(path).map_err(|e| failed(format!("{}: {e}", path.display())))?;
        // (the Request's path known before the call, its Responses listened to first: see kompoz-filekit's portal)
        let token = format!("kompoz{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed) + 1);
        let sender = bus.unique_name().trim_start_matches(':').replace('.', "_");
        let mut handle = format!("{PORTAL_PATH}/request/{sender}/{token}");
        bus.add_match(&MatchRule::signal().interface(REQUEST).member("Response")).map_err(|e| failed(e.to_string()))?;
        let set_on = match target {
            WallpaperTarget::Desktop => "background",
            WallpaperTarget::LockScreen => "lockscreen",
            WallpaperTarget::Both => "both",
        };
        let entry = |k: &str, v: Value| (Value::str(k), Value::variant(v));
        let options = vec![
            entry("handle_token", Value::str(&token)),
            entry("set-on", Value::str(set_on)),
            entry("show-preview", Value::Boolean(false)),
        ];
        let call = Message::method_call(Some(PORTAL), PORTAL_PATH, Some(WALLPAPER), "SetWallpaperFile")
            .with_body(vec![Value::str(""), Value::UnixFd(0), Value::dict(Type::String, Type::Variant, options)]);
        let reply = bus.call_with_fds(call, &[file.as_fd()], TIMEOUT).map_err(|e| failed(e.to_string()))?;
        if let Some(Value::ObjectPath(p)) = reply.arg(0) {
            handle = p.clone();
        }
        loop {
            match bus.read(Some(TIMEOUT), None) {
                Ok(Some(m)) if m.is_signal(REQUEST, "Response") && m.path.as_deref() == Some(handle.as_str()) => {
                    return match m.arg(0).and_then(Value::as_u32) {
                        Some(0) => Ok(()),
                        Some(1) => Err(WallpaperError::Cancelled),
                        _ => Err(failed("the wallpaper wasn't set".into())),
                    };
                }
                Ok(Some(call)) if call.kind == MessageType::MethodCall => {
                    let _ = bus.answer_peer(&call);
                }
                Ok(Some(_)) => {}
                Ok(None) => return Err(failed("no answer".into())),
                Err(e) => return Err(failed(e.to_string())),
            }
        }
    }
}

impl WallpaperBackend for DesktopWallpaper {
    fn supports(&self, target: WallpaperTarget) -> bool {
        match self.desktop {
            WallpaperDesktop::Plasma | WallpaperDesktop::Portal => true,
            // (their lock screens show the desktop's wallpaper: theirs alone can't be set)
            WallpaperDesktop::Gnome
            | WallpaperDesktop::Cinnamon
            | WallpaperDesktop::Mate
            | WallpaperDesktop::Cosmic => target != WallpaperTarget::LockScreen,
        }
    }

    fn set(&self, path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
        if !self.supports(target) {
            return Err(WallpaperError::Unsupported);
        }
        match self.desktop {
            WallpaperDesktop::Plasma => self.set_plasma(path, target),
            WallpaperDesktop::Gnome => self.set_gnome(path, target),
            WallpaperDesktop::Cinnamon => self
                .gsettings("org.cinnamon.desktop.background", "picture-uri", &file_uri(path))
                .map_err(WallpaperError::Failed),
            WallpaperDesktop::Mate => self
                .gsettings("org.mate.background", "picture-filename", &path.to_string_lossy())
                .map_err(WallpaperError::Failed),
            WallpaperDesktop::Cosmic => self.set_cosmic(path),
            WallpaperDesktop::Portal => self.set_portal(path, target),
        }
    }
}

/// A string as GVariant's text writes it (`'…'`, its quotes and backslashes escaped): what `gsettings set` takes.
pub fn gvariant_string(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// A string as a JavaScript (JSON) literal.
fn js_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Plasma's desktop scripting that makes `uri` every desktop's picture (the image plugin's `Image`), as
/// `plasma-apply-wallpaperimage` does.
pub fn plasma_script(uri: &str) -> String {
    format!(
        "var all = desktops();\n\
         for (var i = 0; i < all.length; i++) {{\n\
         \x20   var d = all[i];\n\
         \x20   d.wallpaperPlugin = \"org.kde.image\";\n\
         \x20   d.currentConfigGroup = [\"Wallpaper\", \"org.kde.image\", \"General\"];\n\
         \x20   d.writeConfig(\"Image\", {});\n\
         }}\n",
        js_string(uri)
    )
}

/// A path as a RON string.
fn ron_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// COSMIC's background entry for every display (`all`) with `path` its picture: `existing`'s other fields kept
/// (its scaling, its rotation …), else cosmic-bg's defaults.
pub fn cosmic_entry(existing: Option<&str>, path: &Path) -> String {
    let source = format!("source: Path({}),", ron_string(&path.to_string_lossy()));
    if let Some(text) = existing
        && text.lines().any(|l| l.trim_start().starts_with("source:"))
    {
        let mut out: Vec<String> = Vec::new();
        for line in text.lines() {
            if line.trim_start().starts_with("source:") {
                let indent = &line[..line.len() - line.trim_start().len()];
                out.push(format!("{indent}{source}"));
            } else {
                out.push(line.to_string());
            }
        }
        return out.join("\n") + "\n";
    }
    format!(
        "(\n    output: \"all\",\n    {source}\n    filter_by_theme: false,\n    rotation_frequency: 300,\n    \
         filter_method: Lanczos,\n    scaling_mode: Zoom,\n    sampling_method: Alphanumeric,\n)\n"
    )
}

/// `text` written to a file beside `path`, renamed over it (cosmic-bg reads a whole file, never half of one).
fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    let part = path.with_extension("kompoz-part");
    std::fs::write(&part, text)?;
    std::fs::rename(&part, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktops_are_told_apart() {
        assert_eq!(WallpaperDesktop::of("KDE", false), WallpaperDesktop::Plasma);
        assert_eq!(WallpaperDesktop::of("ubuntu:GNOME", false), WallpaperDesktop::Gnome);
        assert_eq!(WallpaperDesktop::of("X-Cinnamon", false), WallpaperDesktop::Cinnamon);
        assert_eq!(WallpaperDesktop::of("MATE", false), WallpaperDesktop::Mate);
        assert_eq!(WallpaperDesktop::of("COSMIC", false), WallpaperDesktop::Cosmic);
        assert_eq!(WallpaperDesktop::of("XFCE", false), WallpaperDesktop::Portal);
        assert_eq!(WallpaperDesktop::of("KDE", true), WallpaperDesktop::Portal);
    }

    #[test]
    fn texts_are_quoted_for_each_reader() {
        assert_eq!(gvariant_string(r"file:///a'b\c"), r"'file:///a\'b\\c'");
        assert_eq!(js_string("a\"b\\c\n"), r#""a\"b\\c\u000a""#);
        let script = plasma_script("file:///x.png");
        assert!(script.contains("d.writeConfig(\"Image\", \"file:///x.png\");"), "{script}");
    }

    /// COSMIC's entry: its source replaced, the rest kept; none yet: cosmic-bg's defaults.
    #[test]
    fn cosmic_s_entry_keeps_its_other_fields() {
        let old = "(\n    output: \"all\",\n    source: Path(\"/usr/share/backgrounds/a.jpg\"),\n    scaling_mode: Fit((0.0, 0.0, 0.0)),\n)\n";
        let new = cosmic_entry(Some(old), Path::new("/home/me/b \"1\".png"));
        assert_eq!(
            new,
            "(\n    output: \"all\",\n    source: Path(\"/home/me/b \\\"1\\\".png\"),\n    scaling_mode: Fit((0.0, 0.0, 0.0)),\n)\n"
        );
        let fresh = cosmic_entry(None, Path::new("/x.png"));
        assert!(fresh.starts_with("(\n    output: \"all\",\n    source: Path(\"/x.png\"),\n"), "{fresh}");
        assert!(fresh.contains("scaling_mode: Zoom,"));
    }
}
