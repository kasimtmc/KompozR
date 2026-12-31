//! (stage 20, KompozR's own) A window of another process's that a `Window` opens over, as its child: what a desktop
//! portal's backend is handed with each request (xdg-desktop-portal's `parent_window`, its "window identifier"), so
//! that the dialog it shows is the calling app's own — kept over it, centred on it where the window manager does so
//! (cosmic-comp, KWin, Mutter). Compose for Desktop has no counterpart (its dialogs' owners are its own windows).
//!
//! ```text
//! Window(
//!     onCloseRequest = { requests.remove(request) },
//!     title = "Open a file",
//!     foreignParent = ForeignParent.parse(request.parentWindow),
//!     minimizable = false,
//!     maximizable = false,
//! ) { FileChooser(request) }
//! ```
//!
//! [`ForeignParent::parse`] reads the portal's string: `wayland:<handle>` (a toplevel the calling app exported with
//! xdg-foreign v2), `x11:<window id in hex>`, anything else none — an empty string (no parent), a malformed or
//! unknown one. It never fails: a window whose parent is none, or one the platform can't use, opens unparented.
//!
//! - Wayland: the handle imported (`zxdg_importer_v2.import_toplevel`) and made the window's parent
//!   (`zxdg_imported_v2.set_parent_of`) before it first shows; the parent going (`zxdg_imported_v2.destroyed`: its
//!   app closed it, or the compositor rejected the handle) leaves the window open, unparented; the imported object
//!   destroyed with the window. Where the compositor has no `zxdg_importer_v2`, or the handle is an X11 one, the
//!   window opens unparented.
//! - X11: `WM_TRANSIENT_FOR` set to the parent's window (ICCCM's, what the portal spec means by it); a Wayland handle
//!   is no window here: unparented.
//! - Windows, macOS, Android, the web: no such parent (their portals' dialogs are the system's own): ignored.
//!
//! What the platform couldn't use is told once on the log (KompozR's log has no levels: one line, once per kind).

use std::fmt;

/// A window of another process's, the parent a `Window` opens over (`Window(foreign_parent = …)`, module docs): the
/// calling app's window as a desktop portal names it. Read where it opens, and followed as it changes.
///
/// Kotlin: `ForeignParent`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum ForeignParent {
    /// A Wayland toplevel its app exported with xdg-foreign v2: the handle it got (`zxdg_exported_v2.handle`).
    Wayland(String),
    /// An X11 window, by its id.
    X11(u32),
}

impl ForeignParent {
    /// The parent a desktop portal's window identifier names (`parent_window`): `wayland:<handle>`,
    /// `x11:<window id in hex>` (with or without `0x`); none for an empty string, a malformed one (no handle, an id
    /// that isn't hex or is 0) or one of a kind KompozR doesn't know. Never fails: the window opens unparented then.
    /// Spaces around the string or its parts are left out.
    ///
    /// Kotlin: `ForeignParent.parse(handle: String): ForeignParent?`
    pub fn parse(handle: &str) -> Option<ForeignParent> {
        let handle = handle.trim();
        let (kind, rest) = handle.split_once(':')?;
        let rest = rest.trim();
        match kind.trim() {
            "wayland" if !rest.is_empty() && !rest.chars().any(|c| c.is_control() || c.is_whitespace()) => {
                Some(ForeignParent::Wayland(rest.to_string()))
            }
            "x11" => {
                let hex = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")).unwrap_or(rest);
                u32::from_str_radix(hex, 16).ok().filter(|&id| id != 0).map(ForeignParent::X11)
            }
            _ => None,
        }
    }

    /// The window identifier as a desktop portal writes it (`wayland:<handle>`, `x11:<hex id>`): what
    /// [`parse`](Self::parse) reads back.
    ///
    /// Kotlin: `handle`
    pub fn handle(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for ForeignParent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ForeignParent::Wayland(handle) => write!(f, "wayland:{handle}"),
            ForeignParent::X11(id) => write!(f, "x11:{id:x}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_portals_window_identifiers_are_read() {
        assert_eq!(ForeignParent::parse("wayland:abc-123_DEF"), Some(ForeignParent::Wayland("abc-123_DEF".into())));
        assert_eq!(ForeignParent::parse("  wayland: 7f3a  "), Some(ForeignParent::Wayland("7f3a".into())));
        assert_eq!(ForeignParent::parse("x11:4a0000b"), Some(ForeignParent::X11(0x4a0000b)));
        assert_eq!(ForeignParent::parse("x11:0x4A0000B"), Some(ForeignParent::X11(0x4a0000b)));
        assert_eq!(ForeignParent::parse("x11:ffffffff"), Some(ForeignParent::X11(u32::MAX)));
    }

    #[test]
    fn what_names_no_window_is_none() {
        // (no parent)
        assert_eq!(ForeignParent::parse(""), None);
        assert_eq!(ForeignParent::parse("   "), None);
        // (malformed: no kind, no handle, a handle with spaces or control characters in it)
        assert_eq!(ForeignParent::parse("abc"), None);
        assert_eq!(ForeignParent::parse(":abc"), None);
        assert_eq!(ForeignParent::parse("wayland:"), None);
        assert_eq!(ForeignParent::parse("wayland:a b"), None);
        assert_eq!(ForeignParent::parse("wayland:a\nb"), None);
        // (an X11 id that isn't hex, is empty, too large or 0: X11's None)
        assert_eq!(ForeignParent::parse("x11:"), None);
        assert_eq!(ForeignParent::parse("x11:0x"), None);
        assert_eq!(ForeignParent::parse("x11:xyz"), None);
        assert_eq!(ForeignParent::parse("x11:-1"), None);
        assert_eq!(ForeignParent::parse("x11:100000000"), None);
        assert_eq!(ForeignParent::parse("x11:0"), None);
        // (a kind KompozR doesn't know, or one in another case: the spec's are lower case)
        assert_eq!(ForeignParent::parse("win32:1234"), None);
        assert_eq!(ForeignParent::parse("Wayland:abc"), None);
    }

    #[test]
    fn a_parent_is_written_as_it_is_read() {
        for handle in ["wayland:abc-123", "x11:4a0000b"] {
            let parent = ForeignParent::parse(handle).expect("a parent");
            assert_eq!(parent.handle(), handle);
            assert_eq!(ForeignParent::parse(&parent.handle()), Some(parent));
        }
    }
}
