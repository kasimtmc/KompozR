//! (stage 20) What an app's packages ship beside its program for a library KompozR loads at run time, named once
//! for both sides: the packaging that lays the files out (the kompoz tool's AppImage and Flatpak) and the library
//! that finds them. kompoz-mpv keeps these names as its own constants (a run-time library doesn't depend on this
//! crate: nobody builds what they didn't add), held to these by its tests.

/// The folder beside the program an app's own libmpv is shipped in (`lib/<package>/mpv/`).
pub const MPV_FOLDER: &str = "mpv";

/// The file beside that libmpv listing the libraries shipped with it, in the order kompoz-mpv opens them (each after
/// those it needs): a file name a line, `#` a comment.
pub const MPV_LIBRARIES: &str = "kompoz-mpv-libraries.txt";

/// [`MPV_LIBRARIES`]' text for `libraries`, in their order.
pub fn libraries_text(libraries: &[String]) -> String {
    format!(
        "# The libraries shipped with libmpv, in the order kompoz-mpv opens them (each after those it needs).\n{}\n",
        libraries.join("\n")
    )
}

/// The libraries [`MPV_LIBRARIES`]' text names, in its order.
pub fn libraries_of(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_reads_back_what_it_wrote() {
        let libraries = ["libavutil.so.60".to_string(), "libavcodec.so.62".to_string()];
        let text = libraries_text(&libraries);
        assert!(text.starts_with('#'));
        assert_eq!(libraries_of(&text).collect::<Vec<_>>(), libraries);
        assert_eq!(libraries_of(" \n# x\n libz.so.1 \n").collect::<Vec<_>>(), ["libz.so.1"]);
    }
}
