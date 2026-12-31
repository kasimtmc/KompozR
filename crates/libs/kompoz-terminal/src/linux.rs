//! (stage 21) "Open terminal here" on Linux ([`DesktopTerminal`]): the terminal found as the desktop finds its own,
//! the first of
//! 1. `xdg-terminal-exec` (the freedesktop proposal's default terminal launcher; given `--dir=<folder>`);
//! 2. `$TERMINAL` (a program, or a command line: the user's own choice);
//! 3. the desktop's default, by `XDG_CURRENT_DESKTOP`: KDE's `kdeglobals` (`[General] TerminalApplication`, the
//!    user's over the system's; else Konsole), GNOME's settings (`org.gnome.desktop.default-applications.terminal`
//!    `exec`; else Ptyxis, GNOME Console, GNOME Terminal, the first installed), Cinnamon's
//!    (`org.cinnamon.desktop.default-applications.terminal` `exec`) and MATE's (`org.mate.applications-terminal`
//!    `exec`), COSMIC's shortcuts' `Terminal` system action
//!    (`cosmic/com.system76.CosmicSettings.Shortcuts/v1/system_actions`, the user's over the system's; else COSMIC's
//!    terminal), Xfce's `xfce4/helpers.rc` (`TerminalEmulator`; else Xfce's terminal);
//! 4. Debian's `x-terminal-emulator` (its alternatives' choice);
//!
//! each one only if its program is installed (on `PATH`). None: [`TerminalError::NoTerminal`]. The terminal starts
//! with the folder as its working directory, and the flag a known terminal takes for it (Konsole's `--workdir`,
//! GNOME Terminal's `--working-directory=`, kitty's `--directory` …: a terminal that is a server, as GNOME
//! Terminal is, doesn't start where it is started).

use crate::{TerminalApp, TerminalBackend, TerminalError};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How a desktop's setting is read (`schema`, `key`: GSettings'), its value as a text; none where it isn't set.
pub type SettingReader = Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync>;

/// The desktop's terminal: the environment it is looked for in.
#[derive(Clone)]
pub struct DesktopTerminal {
    path: Vec<PathBuf>,
    terminal: Option<String>,
    desktops: Vec<String>,
    config_home: PathBuf,
    config_dirs: Vec<PathBuf>,
    data_dirs: Vec<PathBuf>,
    settings: SettingReader,
}

impl std::fmt::Debug for DesktopTerminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DesktopTerminal").field("desktops", &self.desktops).field("terminal", &self.terminal).finish()
    }
}

/// A list of the environment's (`PATH`'s, `XDG_CONFIG_DIRS`'), its empty parts left out; `default` where unset.
fn dirs(var: &str, default: &str) -> Vec<PathBuf> {
    let value = std::env::var(var).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string());
    value.split(':').filter(|d| !d.is_empty()).map(PathBuf::from).collect()
}

/// GSettings' value of `schema`'s `key` (`gsettings get`), a string's quotes taken off; none where the schema or
/// the key isn't there.
pub fn gsettings_get(schema: &str, key: &str) -> Option<String> {
    let out = std::process::Command::new("gsettings")
        .args(["get", schema, key])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let text = text.strip_prefix("'").and_then(|t| t.strip_suffix("'")).map(String::from).unwrap_or(text);
    Some(text).filter(|t| !t.is_empty())
}

impl DesktopTerminal {
    /// The session's: the environment's `PATH`, `TERMINAL`, `XDG_CURRENT_DESKTOP` and XDG directories, the desktop's
    /// settings read with `gsettings`.
    pub fn session() -> DesktopTerminal {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        DesktopTerminal {
            path: dirs("PATH", "/usr/local/bin:/usr/bin:/bin"),
            terminal: std::env::var("TERMINAL").ok(),
            desktops: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').map(String::from).collect(),
            config_home,
            config_dirs: dirs("XDG_CONFIG_DIRS", "/etc/xdg"),
            data_dirs: dirs("XDG_DATA_DIRS", "/usr/local/share:/usr/share"),
            settings: Arc::new(gsettings_get),
        }
    }

    /// A test's: programs looked for in `path`, `terminal` as `$TERMINAL`, `desktops` as `XDG_CURRENT_DESKTOP`'s,
    /// the user's configuration in `config_home`, the system's in `config_dirs`, its data in `data_dirs`, no
    /// desktop settings ([`with_settings`](Self::with_settings) gives some).
    pub fn at(
        path: Vec<PathBuf>,
        terminal: Option<&str>,
        desktops: &[&str],
        config_home: PathBuf,
        config_dirs: Vec<PathBuf>,
        data_dirs: Vec<PathBuf>,
    ) -> DesktopTerminal {
        DesktopTerminal {
            path,
            terminal: terminal.map(String::from),
            desktops: desktops.iter().map(|d| d.to_string()).collect(),
            config_home,
            config_dirs,
            data_dirs,
            settings: Arc::new(|_, _| None),
        }
    }

    /// The desktop's settings read with `settings` (a test's).
    pub fn with_settings(mut self, settings: SettingReader) -> DesktopTerminal {
        self.settings = settings;
        self
    }

    /// `program`'s file: itself where it is a path, else the first on the `PATH` that is an executable file.
    pub fn find_program(&self, program: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        let runs = |p: &Path| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        if program.contains('/') {
            return Some(PathBuf::from(program)).filter(|p| runs(p));
        }
        self.path.iter().map(|d| d.join(program)).find(|p| runs(p))
    }

    fn on(&self, desktop: &str) -> bool {
        self.desktops.iter().any(|d| d.eq_ignore_ascii_case(desktop))
    }

    /// The first `key=` of `[group]` in `file` (a KDE or Xfce configuration file).
    fn ini_value(file: &Path, group: &str, key: &str) -> Option<String> {
        let text = std::fs::read_to_string(file).ok()?;
        let mut in_group = group.is_empty();
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_group = line == format!("[{group}]");
            } else if in_group
                && let Some((k, v)) = line.split_once('=')
                && k.trim() == key
            {
                return Some(v.trim().to_string()).filter(|v| !v.is_empty());
            }
        }
        None
    }

    /// The desktop's default terminal command line, if its desktop says one (each a command line, the first that
    /// is installed wins).
    fn desktop_defaults(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.on("KDE") {
            let files = std::iter::once(&self.config_home).chain(&self.config_dirs).map(|d| d.join("kdeglobals"));
            out.extend(files.filter_map(|f| Self::ini_value(&f, "General", "TerminalApplication")).take(1));
            out.push("konsole".into());
        }
        let gsettings = [
            ("GNOME", "org.gnome.desktop.default-applications.terminal", &["ptyxis", "kgx", "gnome-terminal"][..]),
            ("Unity", "org.gnome.desktop.default-applications.terminal", &["gnome-terminal"]),
            ("X-Cinnamon", "org.cinnamon.desktop.default-applications.terminal", &["gnome-terminal"]),
            ("Cinnamon", "org.cinnamon.desktop.default-applications.terminal", &["gnome-terminal"]),
            ("MATE", "org.mate.applications-terminal", &["mate-terminal"]),
        ];
        for (desktop, schema, fallbacks) in gsettings {
            if self.on(desktop) {
                out.extend((self.settings)(schema, "exec"));
                out.extend(fallbacks.iter().map(|f| f.to_string()));
            }
        }
        if self.on("COSMIC") {
            let file = "cosmic/com.system76.CosmicSettings.Shortcuts/v1/system_actions";
            let places =
                std::iter::once(self.config_home.join(file)).chain(self.data_dirs.iter().map(|d| d.join(file)));
            out.extend(places.filter_map(|p| cosmic_terminal(&std::fs::read_to_string(p).ok()?)).take(1));
            out.push("cosmic-term".into());
        }
        if self.on("XFCE") {
            let file = self.config_home.join("xfce4/helpers.rc");
            out.extend(Self::ini_value(&file, "", "TerminalEmulator"));
            out.push("xfce4-terminal".into());
        }
        out
    }

    /// The terminal found (module docs) and its command line to open `directory`.
    pub fn command_for(&self, directory: &Path) -> Option<(TerminalApp, Vec<String>)> {
        let dir = directory.to_string_lossy().into_owned();
        if let Some(t) = self.find_program("xdg-terminal-exec") {
            let app = TerminalApp { name: "Terminal".into(), program: t.to_string_lossy().into_owned() };
            return Some((app, vec![app_program(&t), format!("--dir={dir}")]));
        }
        let mut lines: Vec<String> = self.terminal.iter().filter(|t| !t.trim().is_empty()).cloned().collect();
        lines.extend(self.desktop_defaults());
        lines.push("x-terminal-emulator".into());
        for line in lines {
            let mut words = split_command(&line);
            if words.is_empty() {
                continue;
            }
            let Some(found) = self.find_program(&words[0]) else { continue };
            let base = found.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            words[0] = app_program(&found);
            words.extend(directory_flag(&base, &dir));
            let app = TerminalApp { name: terminal_name(&base), program: found.to_string_lossy().into_owned() };
            return Some((app, words));
        }
        None
    }
}

fn app_program(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// COSMIC's `system_actions` (RON: `{ Terminal: "cosmic-term", … }`): its `Terminal` action's command.
pub fn cosmic_terminal(ron: &str) -> Option<String> {
    let at = ron.find("Terminal")?;
    let rest = ron[at + "Terminal".len()..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out).filter(|o| !o.trim().is_empty()),
            '\\' => out.extend(chars.next()),
            c => out.push(c),
        }
    }
    None
}

/// A command line split into its words as a shell would (quotes, backslashes), without expansions.
pub fn split_command(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => word.extend(chars.next()),
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, '\\') => {
                word.extend(chars.next());
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => word.push(c),
        }
    }
    if started || !word.is_empty() {
        words.push(word);
    }
    words
}

/// What a known terminal is given to start in `dir` (none: its working directory alone, which it starts in).
pub fn directory_flag(program: &str, dir: &str) -> Vec<String> {
    let eq = |flag: &str| vec![format!("{flag}={dir}")];
    let two = |flag: &str| vec![flag.to_string(), dir.to_string()];
    match program {
        "konsole" => two("--workdir"),
        "gnome-terminal" | "ptyxis" | "kgx" | "xfce4-terminal" | "mate-terminal" | "tilix" | "terminator"
        | "lxterminal" | "foot" => eq("--working-directory"),
        "alacritty" => two("--working-directory"),
        "kitty" => two("--directory"),
        "qterminal" => two("--workdir"),
        "wezterm" => vec!["start".into(), "--cwd".into(), dir.into()],
        _ => Vec::new(),
    }
}

/// A terminal's name as the user knows it, by its program.
pub fn terminal_name(program: &str) -> String {
    match program {
        "konsole" => "Konsole",
        "gnome-terminal" => "GNOME Terminal",
        "ptyxis" => "Ptyxis",
        "kgx" => "Console",
        "xfce4-terminal" => "Xfce Terminal",
        "mate-terminal" => "MATE Terminal",
        "cosmic-term" => "COSMIC Terminal",
        "tilix" => "Tilix",
        "terminator" => "Terminator",
        "lxterminal" => "LXTerminal",
        "qterminal" => "QTerminal",
        "alacritty" => "Alacritty",
        "kitty" => "kitty",
        "foot" => "foot",
        "wezterm" => "WezTerm",
        "xterm" => "XTerm",
        "x-terminal-emulator" => "Terminal",
        other => return other.to_string(),
    }
    .to_string()
}

impl TerminalBackend for DesktopTerminal {
    fn is_available(&self) -> bool {
        true
    }

    fn terminal(&self) -> Option<TerminalApp> {
        self.command_for(Path::new("/")).map(|(app, _)| app)
    }

    fn open(&self, directory: &Path) -> Result<(), TerminalError> {
        let (_, command) = self.command_for(directory).ok_or(TerminalError::NoTerminal)?;
        crate::spawn(&command, directory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_lines_split_as_a_shell_splits_them() {
        assert_eq!(split_command("konsole --profile 'My Shell'"), ["konsole", "--profile", "My Shell"]);
        assert_eq!(split_command(r#"  a "b \" c" d\ e ''"#), ["a", "b \" c", "d e", ""]);
        assert!(split_command("   ").is_empty());
    }

    #[test]
    fn cosmic_s_terminal_action_is_read() {
        let ron = "{\n    Screenshot: \"cosmic-screenshot\",\n    Terminal: \"alacritty -o \\\"x\\\"\",\n}";
        assert_eq!(cosmic_terminal(ron).as_deref(), Some("alacritty -o \"x\""));
        assert_eq!(cosmic_terminal("{ Terminal: \"\" }"), None);
        assert_eq!(cosmic_terminal("{ WebBrowser: \"firefox\" }"), None);
    }

    #[test]
    fn known_terminals_are_told_their_folder() {
        assert_eq!(directory_flag("konsole", "/a b"), ["--workdir", "/a b"]);
        assert_eq!(directory_flag("gnome-terminal", "/x"), ["--working-directory=/x"]);
        assert_eq!(directory_flag("wezterm", "/x"), ["start", "--cwd", "/x"]);
        assert!(directory_flag("xterm", "/x").is_empty());
        assert_eq!(terminal_name("kgx"), "Console");
        assert_eq!(terminal_name("myterm"), "myterm");
    }
}
