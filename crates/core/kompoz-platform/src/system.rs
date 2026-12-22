//! What every platform needs of the system without a platform library: the log, the app's id and name, the app's
//! files (as they are, the platform's assets, or next to the program), the program's directory, the app's cache
//! directory, the language the environment asks for — kompoz-platform-sys's ([`kompoz_platform_sys::system`]: the
//! KompozR libraries' platform backends use the same) — and the framework's texts in the app's language
//! ([`app_strings`]). A platform sets what is its own (its log sink, its assets, its cache directory).

pub use kompoz_platform_sys::system::*;

/// The framework's texts in the language the app's are in, as the app core picks it (`KOMPOZ_LANGUAGE`, else
/// [`preferred_language`]): for what the platform says outside composition (a file dialog's title, a media engine's
/// error).
#[cfg(feature = "platform")]
pub fn app_strings() -> kompoz_ui::strings::Strings {
    let language = kompoz_runtime::environment::var("KOMPOZ_LANGUAGE")
        .filter(|l| !l.is_empty())
        .or_else(preferred_language)
        .unwrap_or_default();
    kompoz_ui::strings::Strings::for_language(&language)
}

/// A dropped file's path as a `file:` URI (a `text/uri-list`'s line): kompoz-ui's.
pub use kompoz_ui::clipboard::file_uri;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_paths_are_file_uris() {
        if cfg!(not(windows)) {
            // (A rooted path without a drive is the current drive's on Windows.)
            assert_eq!(file_uri("/home/kasim/Görüntü 1.png"), "file:///home/kasim/G%C3%B6r%C3%BCnt%C3%BC%201.png");
        }
        assert_eq!(file_uri("C:\\Users\\a.txt"), "file:///C:/Users/a.txt");
    }
}
