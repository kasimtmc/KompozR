//! (stage 17 K10) Kotlin K7, V1, K8 and K9 left as KompozR's errors or wrote another way (kt/k10_gaps.kt,
//! kt/k10_media.kt), run as Kotlin runs it: a data class of an open class whose properties its `init` blocks give
//! their values; a nullable compared with a value, the value used after (in another lambda too); the API's enums'
//! text (their entries' names: `joinToString()`, a list's and a map's text, `toString()`), the media player's
//! `RepeatMode` by the file's import beside the animations'; a function of the calling Rust module, not a sibling
//! module's private one; `==` of objects of different classes through their base (the left one's `equals`); objects
//! of an open class in sets and as maps' keys (their classes' `hashCode()` and `equals`).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;

kompoz_file!("tests/kt/k10_gaps.kt");

// (another module's private function of the name the Kotlin calls: Rust's code here doesn't see it by its name, nor
// does the Kotlin — the file's own `twice` is called)
mod sibling {
    #[allow(dead_code)]
    fn twice(text: &str) -> String {
        format!("sibling {text}")
    }
}

// (a module of its own: the file's imports make its `RepeatMode` the player's, as Kotlin's do)
mod media {
    use kompoz::prelude::*;
    kompoz::kompoz_file!("tests/kt/k10_media.kt");
}

fn data_class_of_an_open_class() {
    assert_eq!(cells(), "c3 2 6 tagged c c3 c5 0 10 true Cell(v=3, w=2)");
}

fn nullable_compared_with_a_value() {
    let tracks = vec![track("a", "A"), track("b", "B")];
    assert_eq!(chosen(Some(track("a", "A")), tracks.clone()), "[*A, B] [b] true a A/A, A/B");
    assert_eq!(chosen(None, tracks), "[A, B] [a, b] false a A/A, A/B");
}

fn track(src: &str, label: &str) -> Track {
    Track(src, label)
}

fn enums_written_by_their_names() {
    assert_eq!(enum_texts(), "Center, End [Center, End] Reverse [Reverse] {RESUMED=1} Email|Number");
    assert_eq!(media::mode_names(), "OFF, ALL, ONE ONE [OFF, ALL, ONE] {EXACT=1, CLOSEST_SYNC=2} [off, all, one]");
}

fn the_calling_modules_functions() {
    assert_eq!(twiced("ab"), "abab");
}

fn equality_through_a_base() {
    assert_eq!(cross_equality(), "true true true true false true false true true true true false true false");
}

fn open_class_objects_hashed() {
    assert_eq!(hashed_animals(), "3 2 1 1 2 2 2 2 2 1 1 true false true");
    // (Rust's own sets and maps of them: the objects' classes' `hashCode()` and `equals`)
    let animals: std::collections::HashSet<std::rc::Rc<dyn AnimalOpen>> = [
        std::rc::Rc::new(Dog("x")) as std::rc::Rc<dyn AnimalOpen>,
        std::rc::Rc::new(Animal("x")),
        std::rc::Rc::new(Dog("yy")),
    ]
    .into_iter()
    .collect();
    assert_eq!(animals.len(), 2);
    let ages: std::collections::HashMap<std::rc::Rc<dyn AnimalOpen>, i32> =
        [(std::rc::Rc::new(Animal("k")) as std::rc::Rc<dyn AnimalOpen>, 3)].into_iter().collect();
    assert_eq!(ages.get(&(std::rc::Rc::new(Dog("k")) as std::rc::Rc<dyn AnimalOpen>)), Some(&3));
}

fn main() {
    common::run(&[
        ("data_class_of_an_open_class", data_class_of_an_open_class),
        ("nullable_compared_with_a_value", nullable_compared_with_a_value),
        ("enums_written_by_their_names", enums_written_by_their_names),
        ("the_calling_modules_functions", the_calling_modules_functions),
        ("equality_through_a_base", equality_through_a_base),
        ("open_class_objects_hashed", open_class_objects_hashed),
    ]);
}
