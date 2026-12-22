//! The previews of the program, gathered by the linker: each `#[preview]` puts a [`Slot`] (a reference to its
//! [`PreviewEntry`]) into one section of the program, and [`entries`] reads that section back as an array between its
//! bounds. No constructor runs before `main` and nothing is registered at run time: what the linker laid out is the
//! list, whichever crates of the program its previews are in (a crate the program links; one it only names in its
//! `Cargo.toml` and never uses isn't linked, as any unused crate).
//!
//! The section is a linked registry of kompoz-platform-sys's ([`kompoz_platform_sys::linked`], the KompozR
//! libraries' registry is another), which says how each object format lays it out and bounds it: **ELF**
//! (`kompoz_previews`, `__start_`/`__stop_` bounds), **Mach-O** (`__DATA,__kompozprev`), **PE** (`.kpzprev$a`…`$z`,
//! a `.CRT$XCU` keeper on windows-gnu), and the **web**'s exports (`kompoz_preview$…`, read through the page's glue).

use crate::PreviewEntry;

/// A preview's place in the section: a reference to its entry (`None`: the registry's own, or a linker's padding).
pub type Slot = kompoz_platform_sys::linked::Slot<PreviewEntry>;

/// Places a preview's slot into the previews' section of the target's object format (what `#[preview]` expands to,
/// under the crate's own cfgs: the target is the program's). `$export`: the slot's export name on the web (unique in
/// the program).
#[doc(hidden)]
#[macro_export]
macro_rules! __preview_slot {
    ($entry:expr, $export:literal) => {
        $crate::__private::sys::linked_slot!(
            elf = "kompoz_previews",
            macho = "__kompozprev",
            pe = ".kpzprev",
            export = $export,
            $crate::PreviewEntry = $entry
        );
    };
}

kompoz_platform_sys::linked_section!(
    /// The previews' section.
    mod section: PreviewEntry;
    elf = "kompoz_previews", macho = "__kompozprev", pe = ".kpzprev", wasm = "kompoz_preview$"
);

/// The section as the linker laid it out, for a test's log: its bounds' addresses and how many slots are between
/// them (the registry's own and a linker's padding counted).
pub fn layout() -> (usize, usize, usize) {
    section::layout()
}

/// The entries of the program's `#[preview]`s, in the order the linker laid them out (crate by crate, as it read
/// their objects): [`previews`](crate::previews) sorts them.
pub fn entries() -> Vec<&'static PreviewEntry> {
    section::entries()
}
