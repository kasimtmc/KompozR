//! (Linux) The desktop's icon theme, as the desktop's own apps read it:
//!
//! 1. on KDE Plasma (`XDG_CURRENT_DESKTOP` names KDE), `kdeglobals`' `[Icons] Theme` (the user's, then the system's
//!    `$XDG_CONFIG_DIRS`), `breeze` where it says none;
//! 2. the X11 desktop's XSETTINGS `Net/IconThemeName` (Xfce, MATE, Cinnamon, LXQt and GNOME's own on X11), as the X11
//!    platform read them;
//! 3. GNOME's `org.gnome.desktop.interface icon-theme`, through the desktop portal's settings
//!    (`org.freedesktop.portal.Settings`, the session bus);
//! 4. GTK's `settings.ini` (`gtk-4.0`, then `gtk-3.0`, the user's then the system's): `gtk-icon-theme-name`;
//! 5. none: `hicolor`.
//!
//! Read again at most every few seconds (the user may change it while the app runs).

use kompoz_platform_sys::linux::dbus::{Connection, Message, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a theme's name read is taken as it is.
const REREAD: Duration = Duration::from_secs(5);
/// How long the portal may take to answer.
const PORTAL_TIMEOUT: Duration = Duration::from_millis(500);

fn config_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".config")))
        .into_iter()
        .collect();
    let system = std::env::var("XDG_CONFIG_DIRS").ok().filter(|d| !d.is_empty());
    dirs.extend(system.as_deref().unwrap_or("/etc/xdg").split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    dirs
}

/// The value of `key` in the group `group` of an ini text (`[group]`, `key=value`; the first one).
pub fn ini_value(text: &str, group: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = name == group;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            let v = v.trim().trim_matches('"');
            return (!v.is_empty()).then(|| v.to_string());
        }
    }
    None
}

/// KDE's theme: kdeglobals' `[Icons] Theme` in `dirs` (the strongest first).
pub fn kde_theme(dirs: &[PathBuf]) -> Option<String> {
    dirs.iter().find_map(|d| ini_value(&std::fs::read_to_string(d.join("kdeglobals")).ok()?, "Icons", "Theme"))
}

/// GTK's theme: `settings.ini`'s `gtk-icon-theme-name` (gtk-4.0's, then gtk-3.0's) in `dirs`.
pub fn gtk_theme(dirs: &[PathBuf]) -> Option<String> {
    ["gtk-4.0", "gtk-3.0"].iter().find_map(|gtk| {
        dirs.iter().find_map(|d| {
            let text = std::fs::read_to_string(d.join(gtk).join("settings.ini")).ok()?;
            ini_value(&text, "Settings", "gtk-icon-theme-name")
        })
    })
}

/// GNOME's theme through the settings portal on the bus at `address` (`ReadOne`, else the older `Read`).
pub fn portal_theme(address: &str) -> Option<String> {
    let mut bus = Connection::open(address).ok()?;
    let call = |member: &str| {
        Message::method_call(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            member,
        )
        .with_body(vec![Value::str("org.gnome.desktop.interface"), Value::str("icon-theme")])
    };
    let reply = bus.call(call("ReadOne"), PORTAL_TIMEOUT).or_else(|_| bus.call(call("Read"), PORTAL_TIMEOUT)).ok()?;
    // (ReadOne's answer a variant of the string; Read's a variant of a variant of it)
    fn text(v: &Value) -> Option<String> {
        match v {
            Value::String(s) => Some(s.clone()),
            Value::Variant(inner) => text(inner),
            _ => None,
        }
    }
    text(reply.body.first()?).filter(|t| !t.is_empty())
}

fn is_kde() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|n| n.eq_ignore_ascii_case("KDE")))
}

/// The theme's name as the desktop has it now (steps 1–4 of the module's; none: hicolor's).
pub fn read() -> Option<String> {
    let dirs = config_dirs();
    if is_kde() {
        return Some(kde_theme(&dirs).unwrap_or_else(|| "breeze".to_string()));
    }
    if let Some(name) = kompoz_platform_sys::linux::xsettings::string("Net/IconThemeName").filter(|n| !n.is_empty()) {
        return Some(name);
    }
    if let Some(name) = kompoz_platform_sys::linux::dbus::session_bus_address().and_then(|a| portal_theme(&a)) {
        return Some(name);
    }
    gtk_theme(&dirs)
}

static CURRENT: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);

/// [`read`], kept for a few seconds.
pub fn current() -> Option<String> {
    let mut kept = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, name)) = kept.as_ref()
        && at.elapsed() < REREAD
    {
        return name.clone();
    }
    let name = read();
    *kept = Some((Instant::now(), name.clone()));
    name
}

/// What [`current`] kept forgotten.
pub fn forget() {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_values() {
        let text = "[General]\nTheme=x\n[Icons]\n Theme = Papirus-Dark \n[Other]\nTheme=y\n";
        assert_eq!(ini_value(text, "Icons", "Theme").as_deref(), Some("Papirus-Dark"));
        assert_eq!(
            ini_value("[Settings]\ngtk-icon-theme-name=\"Adwaita\"\n", "Settings", "gtk-icon-theme-name").as_deref(),
            Some("Adwaita")
        );
        assert_eq!(ini_value("[Icons]\nTheme=\n", "Icons", "Theme"), None);
        assert_eq!(ini_value("Theme=x\n", "Icons", "Theme"), None);
    }
}
