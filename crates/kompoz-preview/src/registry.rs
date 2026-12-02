//! The previews of the program, gathered by the linker: each `#[preview]` puts a [`Slot`] (a reference to its
//! [`PreviewEntry`]) into one section of the program, and [`entries`] reads that section back as an array between its
//! bounds. No constructor runs before `main` and nothing is registered at run time: what the linker laid out is the
//! list, whichever crates of the program its previews are in (a crate the program links; one it only names in its
//! `Cargo.toml` and never uses isn't linked, as any unused crate).
//!
//! Each object format names the bounds its own way:
//! - **ELF** (Linux, Android, the BSDs): a section whose name is a C identifier, `kompoz_previews`, gets
//!   `__start_kompoz_previews` and `__stop_kompoz_previews` from the linker (GNU ld, gold, lld, mold). The slots are
//!   `#[used]`: rustc marks them retained (`SHF_GNU_RETAIN`), so `--gc-sections` keeps them.
//! - **Mach-O** (macOS, iOS): the section `__DATA,__kompozprev` (`no_dead_strip`: the linker keeps it whole), its
//!   bounds `section$start$__DATA$__kompozprev` and `section$end$…`, which ld64 defines for any section.
//! - **PE** (Windows): COFF sections named `.kpzprev$<x>` are merged into `.kpzprev`, sorted by what follows the `$`
//!   (as the C runtime's own `.CRT$XCA`…`.CRT$XCZ` initializers are): the start marker is the empty array in
//!   `.kpzprev$a`, the slots are in `.kpzprev$m`, the end marker in `.kpzprev$z`. With MSVC's link.exe and lld
//!   a static in a section named by `link_section` is in no COMDAT (LLVM makes one only for a global that has a
//!   comdat, which rustc gives no plain static), so `/OPT:REF` — which drops unreferenced COMDATs only — and
//!   `/OPT:ICF` — which folds COMDATs only: the two empty markers can't become one — leave every object's
//!   `.kpzprev$m` whole; `#[used]` brings a crate's object into the link even when nothing else of it is used
//!   (rustc's link names each `#[used]` static of the rlibs it links). GNU ld's `--gc-sections` drops any section
//!   nothing refers to, so on `windows-gnu` each slot also has a pointer in `.CRT$XCU` — a section the MinGW
//!   linker script always keeps — to a function that only names the slot (keeping it alive; the C runtime calls it
//!   before `main`, and it does nothing). A linker may pad
//!   between the parts with zeros: a slot is an `Option`, a zero is `None`, skipped.
//! - **wasm** has no sections a module can read itself (`#[link_section]` makes a custom section, outside the
//!   memory). The explicit fallback: each slot is exported by a name starting `kompoz_preview$` (a wasm global
//!   holding the slot's address); the page's glue lists the module's exports of that prefix and hands the addresses
//!   back ([`kompoz_web::exported_addresses`]). The page reads them as data: no Rust runs inside its call.
//!
//! On ELF and Mach-O the registry has a slot of its own (`None`) in the section, so that it is there, and the
//! linker's bounds defined, in a program without previews (PE's bounds are the markers themselves).

use crate::PreviewEntry;

/// A preview's place in the section: a reference to its entry (`None`: the registry's own, or a linker's padding).
#[repr(transparent)]
pub struct Slot(Option<&'static PreviewEntry>);

impl Slot {
    /// The slot of `entry` (what `#[preview]` puts into the section).
    pub const fn new(entry: &'static PreviewEntry) -> Slot {
        Slot(Some(entry))
    }

    /// The registry's own empty slot (ELF's and Mach-O's section: PE's bounds are markers, the web has none).
    #[cfg(not(any(windows, target_family = "wasm")))]
    const EMPTY: Slot = Slot(None);
}

// SAFETY: a slot is a shared reference to an entry that is only read (`PreviewEntry` is `Sync`), never written.
unsafe impl Sync for Slot {}

/// Places a preview's slot into the previews' section of the target's object format (what `#[preview]` expands to,
/// under the crate's own cfgs: the target is the program's). `$export`: the slot's export name on the web (unique in
/// the program).
#[doc(hidden)]
#[macro_export]
macro_rules! __preview_slot {
    ($entry:expr, $export:literal) => {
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
                unsafe(link_section = "kompoz_previews")
            )]
            #[cfg_attr(target_vendor = "apple", unsafe(link_section = "__DATA,__kompozprev,regular,no_dead_strip"))]
            #[cfg_attr(windows, unsafe(link_section = ".kpzprev$m"))]
            #[cfg_attr(target_family = "wasm", unsafe(export_name = $export))]
            static SLOT: $crate::__private::Slot = $crate::__private::Slot::new($entry);

            // (GNU ld's `--gc-sections` on Windows: kept through `.CRT$XCU`, see the registry's docs.)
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

// ---- The registry's own slot, and the bounds ----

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
mod bounds {
    use super::Slot;

    #[used]
    #[unsafe(link_section = "kompoz_previews")]
    static OWN: Slot = Slot::EMPTY;

    // (Declared as bytes: only their addresses are taken.)
    unsafe extern "C" {
        #[link_name = "__start_kompoz_previews"]
        static START: u8;
        #[link_name = "__stop_kompoz_previews"]
        static STOP: u8;
    }

    pub(super) fn section() -> (*const Slot, *const Slot) {
        (&raw const START as *const Slot, &raw const STOP as *const Slot)
    }
}

#[cfg(target_vendor = "apple")]
mod bounds {
    use super::Slot;

    #[used]
    #[unsafe(link_section = "__DATA,__kompozprev,regular,no_dead_strip")]
    static OWN: Slot = Slot::EMPTY;

    unsafe extern "C" {
        // (`\x01`: the name as written, without the leading underscore Mach-O symbols get.)
        #[link_name = "\x01section$start$__DATA$__kompozprev"]
        static START: u8;
        #[link_name = "\x01section$end$__DATA$__kompozprev"]
        static STOP: u8;
    }

    pub(super) fn section() -> (*const Slot, *const Slot) {
        (&raw const START as *const Slot, &raw const STOP as *const Slot)
    }
}

#[cfg(windows)]
mod bounds {
    use super::Slot;

    #[used]
    #[unsafe(link_section = ".kpzprev$a")]
    static START: [Slot; 0] = [];

    // (No slot of the registry's own: the markers are the bounds, there in any program.)

    #[used]
    #[unsafe(link_section = ".kpzprev$z")]
    static STOP: [Slot; 0] = [];

    pub(super) fn section() -> (*const Slot, *const Slot) {
        (START.as_ptr(), STOP.as_ptr())
    }
}

/// The section's slots, as the linker laid them out.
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
    target_vendor = "apple",
    windows,
))]
fn slots() -> &'static [Slot] {
    let (start, stop) = bounds::section();
    let bytes = (stop as usize).saturating_sub(start as usize);
    let count = bytes / std::mem::size_of::<Slot>();
    // SAFETY: the linker put only slots (and zero padding, a `None`) between the bounds: `count` of them from
    // `start`, aligned as a slot is (each part of the section is), alive for the whole program.
    unsafe { std::slice::from_raw_parts(start, count) }
}

/// The section as the linker laid it out, for a test's log: its bounds' addresses and how many slots are between
/// them (the registry's own and a linker's padding counted).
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
    target_vendor = "apple",
    windows,
))]
pub fn layout() -> (usize, usize, usize) {
    let (start, stop) = bounds::section();
    (start as usize, stop as usize, slots().len())
}

/// The entries of the program's `#[preview]`s, in the order the linker laid them out (crate by crate, as it read
/// their objects): [`previews`](crate::previews) sorts them.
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
    target_vendor = "apple",
    windows,
))]
pub fn entries() -> Vec<&'static PreviewEntry> {
    slots().iter().filter_map(|s| s.0).collect()
}

/// The web's: the slots exported by name, their addresses from the page's glue.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub fn entries() -> Vec<&'static PreviewEntry> {
    kompoz_web::exported_addresses("kompoz_preview$")
        .into_iter()
        .filter(|&address| address != 0)
        // SAFETY: each export of that prefix is a `Slot` static of a `#[preview]` (its global holds the static's
        // address in the memory), alive for the whole program.
        .filter_map(|address| unsafe { (*(address as usize as *const Slot)).0 })
        .collect()
}

/// A target without one of those formats (WASI, …): no previews are gathered.
#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly",
    target_os = "illumos",
    target_os = "solaris",
    target_os = "fuchsia",
    target_vendor = "apple",
    windows,
    all(target_family = "wasm", target_os = "unknown"),
)))]
pub fn entries() -> Vec<&'static PreviewEntry> {
    Vec::new()
}
