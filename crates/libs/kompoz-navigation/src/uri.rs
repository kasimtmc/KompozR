//! URIs as navigation reads them (Compose's `NavUri`, Android's `Uri` on Android — whose parsing the other
//! platforms' `NavUri` follows): kompoz-ui's [`Uri`] (Android's `android.net.Uri`: its parts found when asked, its
//! encoding and decoding), which a `NavUri` derefs to.

use std::fmt;
use std::ops::Deref;

pub use kompoz_ui::uri::{Uri, decode, encode};

/// A URI (Compose's `NavUri`): made from its text with [`NavUri()`](fn@NavUri) (or `NavUri::new`), read in parts as
/// the [`Uri`] it is (Android's `typealias NavUri = Uri`). Two are equal when their texts are.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct NavUri {
    uri: Uri,
}

/// The URI `uri_string` (Compose's `NavUri(uriString)`).
#[allow(non_snake_case)]
pub fn NavUri(uri_string: impl Into<String>) -> NavUri {
    NavUri::new(uri_string)
}

impl NavUri {
    /// The URI `uri_string` (Android's `Uri.parse`: nothing is checked, its parts are found when read).
    pub fn new(uri_string: impl Into<String>) -> NavUri {
        NavUri { uri: Uri::parse(uri_string) }
    }

    /// The [`Uri`] it is.
    pub fn as_uri(&self) -> &Uri {
        &self.uri
    }
}

impl Deref for NavUri {
    type Target = Uri;
    fn deref(&self) -> &Uri {
        &self.uri
    }
}

impl fmt::Display for NavUri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.uri, f)
    }
}

impl fmt::Debug for NavUri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NavUri({:?})", self.uri.as_str())
    }
}

impl From<&str> for NavUri {
    fn from(s: &str) -> NavUri {
        NavUri::new(s)
    }
}

impl From<String> for NavUri {
    fn from(s: String) -> NavUri {
        NavUri::new(s)
    }
}

impl From<Uri> for NavUri {
    fn from(uri: Uri) -> NavUri {
        NavUri { uri }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nav_uri_reads_as_androids_uri() {
        let u = NavUri("kompoz://item/4%202/x?q=a%20b+c&q=d#top%21");
        assert_eq!(u.get_scheme().as_deref(), Some("kompoz"));
        assert_eq!(u.get_path_segments(), ["4 2", "x"]);
        assert_eq!(u.get_query_parameters("q"), ["a b c", "d"]);
        assert_eq!(u.get_fragment().as_deref(), Some("top!"));
        assert_eq!(u.to_string(), "kompoz://item/4%202/x?q=a%20b+c&q=d#top%21");
        assert_eq!(Uri::encode("a b", None), "a%20b");
    }
}
