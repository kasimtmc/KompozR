//! (stage 20) Hyphenation patterns a program carries: each language's minikin `.hyb` file in a `static` of a
//! KompozR library's (kompoz-hyphenation-patterns: the umbrella's `hyphenation-patterns`, one feature a language),
//! put into a linked section of the program ([`hyphenation_patterns!`](crate::hyphenation_patterns)) and found by
//! the [`HyphenatorMap`](super::HyphenatorMap) when a locale is first looked up — before the platform's patterns,
//! after what the app [adds](super::HyphenatorMap::add). Nothing is registered at run time: what the linker laid
//! out is the list ([`kompoz_platform_sys::linked`]); where a program has no linked section (a static library
//! handed to another linker, a target with none of the object formats) the library's `register()` adds them
//! explicitly ([`add_patterns`]).

use std::sync::Mutex;

/// One language's patterns as a program carries them: what [`hyphenation_patterns!`](crate::hyphenation_patterns)
/// registers.
#[derive(Debug)]
pub struct HyphenationPatterns {
    /// The language's tag as the table has it, in lower case (`en-us`, `de-1996`, `tr`, `und-ethi`).
    pub tag: &'static str,
    /// The fewest characters a hyphenated word keeps before its first point.
    pub min_prefix: usize,
    /// The fewest characters a hyphenated word keeps after its last point.
    pub min_suffix: usize,
    /// The patterns: a minikin `.hyb` file (what AOSP's `mk_hyb_file.py` makes; `cargo xtask hyphen-patterns`).
    pub hyb: &'static [u8],
    /// The tags (lower case) that hyphenate as this one where nothing else says how (`sr` for `sh-cyrl`).
    pub aliases: &'static [&'static str],
}

kompoz_platform_sys::linked_section!(
    /// The patterns' section.
    mod section: HyphenationPatterns;
    elf = "kompoz_hyphenation", macho = "__kompozhyph", pe = ".kpzhyph", wasm = "kompoz_hyphenation$"
);

/// The patterns added explicitly ([`add_patterns`]).
static ADDED: Mutex<Vec<&'static HyphenationPatterns>> = Mutex::new(Vec::new());

/// Adds a language's patterns explicitly (a library's `register()`): where the program has no linked section. A tag
/// already there keeps the patterns it had.
pub fn add_patterns(patterns: &'static HyphenationPatterns) {
    ADDED.lock().unwrap_or_else(|e| e.into_inner()).push(patterns);
    super::HyphenatorMap::system().patterns_changed();
}

/// The patterns of the program: the linked ones (in the linker's order), then those added; a tag once (the first).
pub fn linked_patterns() -> Vec<&'static HyphenationPatterns> {
    let mut all: Vec<&'static HyphenationPatterns> = section::entries();
    all.extend(ADDED.lock().unwrap_or_else(|e| e.into_inner()).iter().copied());
    let mut seen = std::collections::HashSet::new();
    all.retain(|p| seen.insert(p.tag));
    all
}

#[doc(hidden)]
pub mod __private {
    pub use kompoz_platform_sys::linked_slot;
}

/// Registers one language's patterns by linking: `$name` a `pub static` [`HyphenationPatterns`] of the calling crate,
/// put into the patterns' linked section (its export on the web named after the crate's package and `$name`). A
/// `#[cfg(…)]` before it applies to both (a language behind a feature).
///
/// ```ignore
/// kompoz_text::hyphenation_patterns!(TR = kompoz_text::line_break::HyphenationPatterns {
///     tag: "tr",
///     min_prefix: 2,
///     min_suffix: 2,
///     hyb: include_bytes!("../data/hyph-tr.hyb"),
///     aliases: &[],
/// });
/// ```
#[macro_export]
macro_rules! hyphenation_patterns {
    ($name:ident = $patterns:expr $(,)?) => {
        /// This language's patterns: what the patterns' linked section refers to.
        pub static $name: $crate::line_break::HyphenationPatterns = $patterns;

        $crate::line_break::__private::linked_slot!(
            elf = "kompoz_hyphenation",
            macho = "__kompozhyph",
            pe = ".kpzhyph",
            export =
                ::core::concat!("kompoz_hyphenation$", ::core::env!("CARGO_PKG_NAME"), "$", ::core::stringify!($name)),
            $crate::line_break::HyphenationPatterns = &$name
        );
    };
}

/// Anchors pattern libraries by their crates' names, so the program links them even where it names nothing else of
/// them: what the umbrella `kompoz` writes for `hyphenation-patterns`, and an app on the crates directly once
/// (`main.rs`; an Android app's library's `lib.rs`). Each crate named has a `KOMPOZ_HYPHENATION` static at its root
/// (its languages).
///
/// ```ignore
/// kompoz_text::link_hyphenation_patterns!(kompoz_hyphenation_patterns);
/// ```
#[macro_export]
macro_rules! link_hyphenation_patterns {
    ($($krate:ident),* $(,)?) => {
        const _: () = {
            #[used]
            static ANCHORS: &[&&[&$crate::line_break::HyphenationPatterns]] = &[$(&$krate::KOMPOZ_HYPHENATION),*];
        };
    };
}
