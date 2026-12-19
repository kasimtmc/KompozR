//! Why libraries are anchored (`anchored.rs`): the same program without `link_libraries!` — the fixture's crate a
//! dependency of it, but nothing of it used — doesn't link the crate (rustc leaves out a crate the program never
//! names), so its library isn't there. The explicit fallback (`library::add`) still is.

use kompoz_platform_sys::library::{self, Library};

fn main() {
    assert!(library::linked().is_empty(), "an unused crate's library isn't linked: {:?}", library::linked());
    library::add(Library::new("explicit"));
    let names: Vec<&str> = library::libraries().iter().map(|l| l.name()).collect();
    assert_eq!(names, ["explicit"], "the explicit fallback");
    println!("unanchored: passed");
}
