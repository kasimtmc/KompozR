//! Registries gathered by the linker: each entry is a [`Slot`] (a reference to a `static`) that a crate puts into one
//! section of the program ([`linked_slot!`](crate::linked_slot)), and the registry reads that section back as an
//! array between its bounds ([`linked_section!`](crate::linked_section)). No constructor runs before `main` and
//! nothing is registered at run time: what the linker laid out is the list, whichever crates of the program its
//! entries are in. What the KompozR libraries' installers (kompoz-platform-sys's `library`), the previews
//! (kompoz-preview's `#[preview]`), the media codecs, the line breaker's patterns and the Kotlin names of the
//! libraries' types (`kt`'s, what a value's `::class` names: `kt_renamed!`) are gathered with. In the runtime, which
//! every KompozR crate is built on, so that a registry can be any crate's (kompoz-platform-sys re-exports it).
//!
//! A crate is in the program when the program uses it: any path into it (`use`, a call, a type), or one of the
//! crates the program uses does (the umbrella `kompoz` uses every library it re-exports). A crate only named in a
//! `Cargo.toml` and never used is not linked (rustc leaves it out as any unused crate), and so neither are its
//! entries: `use some_library as _;` (or `extern crate some_library;`) brings one in.
//!
//! Each object format names the bounds its own way:
//! - **ELF** (Linux, Android, the BSDs): a section whose name is a C identifier (`kompoz_libraries`) gets
//!   `__start_<name>` and `__stop_<name>` from the linker (GNU ld, gold, lld, mold). The slots are `#[used]`: rustc
//!   marks them retained (`SHF_GNU_RETAIN`), so `--gc-sections` (rustc's default for every ELF program and shared
//!   library, an Android app's `cdylib` too) keeps them; rustc's link names each `#[used]` static of the rlibs it
//!   links (its own symbols object), so an rlib's object with slots is linked even when nothing else of it is used.
//! - **Mach-O** (macOS, iOS): the section `__DATA,<name>` (`no_dead_strip`: the linker keeps it whole; at most 16
//!   characters), its bounds `section$start$__DATA$<name>` and `section$end$…`, which ld64 defines for any section.
//! - **PE** (Windows): COFF sections named `<name>$<x>` are merged into `<name>`, sorted by what follows the `$` (as
//!   the C runtime's own `.CRT$XCA`…`.CRT$XCZ` initializers are): the start marker is the empty array in `<name>$a`,
//!   the slots are in `<name>$m`, the end marker in `<name>$z`. With MSVC's link.exe and lld a static in a section
//!   named by `link_section` is in no COMDAT (LLVM makes one only for a global that has a comdat, which rustc gives
//!   no plain static), so `/OPT:REF` — which drops unreferenced COMDATs only — and `/OPT:ICF` — which folds COMDATs
//!   only: the two empty markers can't become one — leave every object's `<name>$m` whole. GNU ld's
//!   `--gc-sections` drops any section nothing refers to, so on `windows-gnu` each slot also has a pointer in
//!   `.CRT$XCU` — a section the MinGW linker script always keeps — to a function that only names the slot (keeping
//!   it alive; the C runtime calls it before `main`, and it does nothing). A linker may pad between the parts with
//!   zeros: a slot is an `Option`, a zero is `None`, skipped.
//! - **wasm** has no sections a module can read itself (`#[link_section]` makes a custom section, outside the
//!   memory). Instead each slot is exported by a name with the registry's prefix (a wasm global holding the slot's
//!   address); the page's glue lists the module's exports of that prefix and hands the addresses back
//!   (`kompoz_web::exported_addresses`, which kompoz-web's `start` hands the runtime: [`set_export_reader`]; none
//!   before that). The page reads them as data: no Rust runs inside its call.
//! - A **static library** (`staticlib`) handed to another linker, and targets with none of those formats (WASI, …),
//!   gather nothing: what the explicit registration of a registry is for (the libraries': `App::library`).
//!
//! On ELF and Mach-O a registry has a slot of its own (`None`) in its section, so that the section is there, and
//! the linker's bounds defined, in a program without entries (PE's bounds are the markers themselves).
//!
//! The order of the slots is the linker's (crate by crate, as it read their objects): a registry sorts what it
//! reads when its order matters.

/// An entry's place in a linked section: a reference to it (`None`: the registry's own slot, or a linker's padding).
#[repr(transparent)]
pub struct Slot<T: 'static>(Option<&'static T>);

impl<T: 'static> Slot<T> {
    /// The slot of `entry` (what [`linked_slot!`](crate::linked_slot) puts into the section).
    pub const fn new(entry: &'static T) -> Slot<T> {
        Slot(Some(entry))
    }

    /// A registry's own empty slot (ELF's and Mach-O's section: PE's bounds are markers, the web has none).
    pub const EMPTY: Slot<T> = Slot(None);

    /// The entry (none: an empty slot).
    pub const fn get(&self) -> Option<&'static T> {
        self.0
    }
}

// SAFETY: a slot is a shared reference to an entry that is only read, never written: shared between threads as the
// entry itself is (`T: Sync`).
#[allow(unsafe_code)]
unsafe impl<T: Sync> Sync for Slot<T> {}

/// The entries between a section's bounds, as the linker laid them out (the empty slots left out).
///
/// # Safety
/// `start` and `stop` must be the bounds of a linked section that holds only `Slot<T>`s (and zero padding, a `None`),
/// aligned as a slot is, alive for the whole program: what [`linked_section!`](crate::linked_section) passes.
#[doc(hidden)]
#[allow(unsafe_code)]
pub unsafe fn entries_between<T: 'static>(start: *const Slot<T>, stop: *const Slot<T>) -> Vec<&'static T> {
    let bytes = (stop as usize).saturating_sub(start as usize);
    let count = bytes / std::mem::size_of::<Slot<T>>();
    if count == 0 {
        return Vec::new();
    }
    // SAFETY: (the caller's) only slots between the bounds: `count` of them from `start`, aligned, alive for good.
    let slots = unsafe { std::slice::from_raw_parts(start, count) };
    slots.iter().filter_map(Slot::get).collect()
}

/// What lists the addresses the module's exports of a prefix hold on the web (the page's glue's).
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
static EXPORT_READER: std::sync::OnceLock<fn(&str) -> Vec<u32>> = std::sync::OnceLock::new();

/// Says what lists the addresses the module's exports whose names start with a prefix hold, in the module's order
/// (the page's glue: kompoz-web's `start` says `kompoz_web::exported_addresses`): what the registries read on the web.
/// Said once; later calls change nothing.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub fn set_export_reader(reader: fn(&str) -> Vec<u32>) {
    let _ = EXPORT_READER.set(reader);
}

/// The entries exported by name with `prefix` on the web, their addresses from the page's glue (none before it was
/// said: [`set_export_reader`]).
///
/// # Safety
/// Every export of the module whose name starts with `prefix` must be a `Slot<T>` static placed by
/// [`linked_slot!`](crate::linked_slot) for this registry.
#[doc(hidden)]
#[allow(unsafe_code)]
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub unsafe fn exported_entries<T: 'static>(prefix: &str) -> Vec<&'static T> {
    let Some(read) = EXPORT_READER.get() else { return Vec::new() };
    read(prefix)
        .into_iter()
        .filter(|&address| address != 0)
        // SAFETY: (the caller's) each export of that prefix is a `Slot<T>` static (its global holds the static's
        // address in the memory), alive for the whole program.
        .filter_map(|address| unsafe { (*(address as usize as *const Slot<T>)).get() })
        .collect()
}

/// Places `&$value` (a `$T`, `'static` and `Sync`) as a slot into a linked section, under the calling crate's cfgs
/// (the target is the program's). The section's names, one per object format, are the registry's (as its
/// [`linked_section!`](crate::linked_section) gives them): `elf` a C identifier, `macho` at most 16 characters
/// (`__…`), `pe` starting with a dot, at most 8 characters; `export` the slot's export name on the web, the
/// registry's prefix followed by what makes it unique in the program.
///
/// ```ignore
/// kompoz_runtime::linked_slot!(
///     elf = "kompoz_previews", macho = "__kompozprev", pe = ".kpzprev",
///     export = "kompoz_preview$my_crate$card$0",
///     PreviewEntry = ENTRY
/// );
/// ```
// (rustfmt indents the attributes' arguments in a macro's body further on each run: skipped, through cfg_attr — a
// tool attribute on it would make it a macro-expanded `macro_export` macro, which the runtime itself couldn't name by
// path, as its `kt_renamed!` does)
#[allow(clippy::deprecated_cfg_attr)]
#[cfg_attr(rustfmt, rustfmt::skip)]
#[macro_export]
macro_rules! linked_slot {
    (elf = $elf:literal, macho = $macho:literal, pe = $pe:literal, export = $export:expr, $T:ty = $value:expr $(,)?) => {
        #[allow(unsafe_code)]
        const _: () = {
            #[used]
            #[cfg_attr(
                any(
                    target_os = "linux",
                    target_os = "android",
                    target_os = "freebsd",
                    target_os = "netbsd",
                    target_os = "openbsd",
                    target_os = "dragonfly",
                    target_os = "illumos",
                    target_os = "solaris",
                    target_os = "fuchsia",
                ),
                unsafe(link_section = $elf)
            )]
            #[cfg_attr(
                target_vendor = "apple",
                unsafe(link_section = ::core::concat!("__DATA,", $macho, ",regular,no_dead_strip"))
            )]
            #[cfg_attr(windows, unsafe(link_section = ::core::concat!($pe, "$m")))]
            #[cfg_attr(target_family = "wasm", unsafe(export_name = $export))]
            static SLOT: $crate::linked::Slot<$T> = $crate::linked::Slot::new($value);

            // (GNU ld's `--gc-sections` on Windows: kept through `.CRT$XCU`, see `kompoz_runtime::linked`.)
            #[cfg(all(windows, target_env = "gnu"))]
            #[used]
            #[unsafe(link_section = ".CRT$XCU")]
            static KEEP: unsafe extern "C" fn() = {
                unsafe extern "C" fn keep() {
                    ::core::hint::black_box(&SLOT);
                }
                keep
            };
        };
    };
}

/// Defines `mod $name` with the entries of a linked section — `entries() -> Vec<&'static $T>`, as the linker laid
/// them out (crate by crate), and `layout() -> (usize, usize, usize)`, the section's bounds and how many slots are
/// between them (the registry's own and a linker's padding counted: for a test's log) — from the registry's own slot
/// in the section (ELF, Mach-O), its bounds, the web's exports of `$wasm`. The names are as
/// [`linked_slot!`](crate::linked_slot) takes them; `$wasm` the prefix of the slots' export names. `$T` is named as
/// the module's parent names it. On a target with none of those formats, no entries; none under Miri either (its
/// interpreter links nothing: a test of what was linked is left out there).
///
/// ```ignore
/// kompoz_runtime::linked_section!(
///     pub mod section: PreviewEntry;
///     elf = "kompoz_previews", macho = "__kompozprev", pe = ".kpzprev", wasm = "kompoz_preview$"
/// );
/// let previews = section::entries();
/// ```
#[macro_export]
macro_rules! linked_section {
    (
        $(#[$meta:meta])*
        $vis:vis mod $name:ident: $T:ty;
        elf = $elf:literal, macho = $macho:literal, pe = $pe:literal, wasm = $wasm:literal $(,)?
    ) => {
        $(#[$meta])*
        #[allow(unsafe_code, unreachable_code, dead_code, unused_imports)]
        $vis mod $name {
            use super::*;

            /// The section's bounds (none: the web's, a target without sections, or Miri's interpreter, which has
            /// no linker: its bounds' symbols are extern statics, which it doesn't support).
            fn bounds() -> ::core::option::Option<(*const $crate::linked::Slot<$T>, *const $crate::linked::Slot<$T>)> {
                #[cfg(miri)]
                return ::core::option::Option::None;
                #[cfg(any(
                    target_os = "linux",
                    target_os = "android",
                    target_os = "freebsd",
                    target_os = "netbsd",
                    target_os = "openbsd",
                    target_os = "dragonfly",
                    target_os = "illumos",
                    target_os = "solaris",
                    target_os = "fuchsia",
                ))]
                {
                    #[used]
                    #[unsafe(link_section = $elf)]
                    static OWN: $crate::linked::Slot<$T> = $crate::linked::Slot::EMPTY;
                    // (Declared as bytes: only their addresses are taken.)
                    unsafe extern "C" {
                        #[link_name = ::core::concat!("__start_", $elf)]
                        static START: u8;
                        #[link_name = ::core::concat!("__stop_", $elf)]
                        static STOP: u8;
                    }
                    return ::core::option::Option::Some((
                        &raw const START as *const $crate::linked::Slot<$T>,
                        &raw const STOP as *const $crate::linked::Slot<$T>,
                    ));
                }
                #[cfg(target_vendor = "apple")]
                {
                    #[used]
                    #[unsafe(link_section = ::core::concat!("__DATA,", $macho, ",regular,no_dead_strip"))]
                    static OWN: $crate::linked::Slot<$T> = $crate::linked::Slot::EMPTY;
                    unsafe extern "C" {
                        // (`\x01`: the name as written, without the leading underscore Mach-O symbols get.)
                        #[link_name = ::core::concat!("\x01section$start$__DATA$", $macho)]
                        static START: u8;
                        #[link_name = ::core::concat!("\x01section$end$__DATA$", $macho)]
                        static STOP: u8;
                    }
                    return ::core::option::Option::Some((
                        &raw const START as *const $crate::linked::Slot<$T>,
                        &raw const STOP as *const $crate::linked::Slot<$T>,
                    ));
                }
                #[cfg(windows)]
                {
                    // (No slot of the registry's own: the markers are the bounds, there in any program.)
                    #[used]
                    #[unsafe(link_section = ::core::concat!($pe, "$a"))]
                    static START: [$crate::linked::Slot<$T>; 0] = [];
                    #[used]
                    #[unsafe(link_section = ::core::concat!($pe, "$z"))]
                    static STOP: [$crate::linked::Slot<$T>; 0] = [];
                    return ::core::option::Option::Some((START.as_ptr(), STOP.as_ptr()));
                }
                ::core::option::Option::None
            }

            /// The section's entries, as the linker laid them out (crate by crate, as it read their objects).
            pub fn entries() -> ::std::vec::Vec<&'static $T> {
                if let ::core::option::Option::Some((start, stop)) = bounds() {
                    // SAFETY: the bounds of the section, which holds only this registry's slots (and padding).
                    return unsafe { $crate::linked::entries_between::<$T>(start, stop) };
                }
                #[cfg(all(target_family = "wasm", target_os = "unknown"))]
                {
                    let prefix: &str = $wasm;
                    // SAFETY: the exports of this prefix are this registry's slots.
                    return unsafe { $crate::linked::exported_entries::<$T>(prefix) };
                }
                ::std::vec::Vec::new()
            }

            /// The section as the linker laid it out, for a test's log: its bounds' addresses and how many slots are
            /// between them (the registry's own and a linker's padding counted); zeros where it has no bounds.
            pub fn layout() -> (usize, usize, usize) {
                match bounds() {
                    ::core::option::Option::Some((start, stop)) => {
                        $crate::linked::layout_of::<$T>(start as usize, stop as usize)
                    }
                    ::core::option::Option::None => (0, 0, 0),
                }
            }
        }
    };
}

/// A linked section's bounds and how many slots are between them: `(start, stop, slots)` (what the `layout` of
/// [`linked_section!`](crate::linked_section) gives).
#[doc(hidden)]
pub fn layout_of<T: 'static>(start: usize, stop: usize) -> (usize, usize, usize) {
    (start, stop, stop.saturating_sub(start) / std::mem::size_of::<Slot<T>>().max(1))
}
