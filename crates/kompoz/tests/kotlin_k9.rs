//! (stage 17 K9) What a class inherits of `Any`'s members (kt/k9_inherited.kt), run as Kotlin runs it: an open
//! class's `toString()`, `equals()` and `hashCode()` overrides its subclasses' (a class of its own, one two levels
//! down, an object) wherever their objects are seen — called, in a template, through a generic `T`, through the
//! base's type, in a list's text, a set, a map's keys —, a subclass's own override (calling `super`'s) theirs; a
//! class overriding only `hashCode()` printed as Kotlin's `Any.toString()` prints it, its hash code in hex; an
//! object held as `Any` (its text, hash and `equals`, `is` its open class).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;

kompoz_file!("tests/kt/k9_inherited.kt");

fn inherited_to_string() {
    assert_eq!(
        inherited_text(),
        "karabaş karabaş karabaş kara kara [karabaş, b] karabaş! hound p hound q hound h rex rex u"
    );
}

fn inherited_equals() {
    assert_eq!(inherited_equality(), "true false true true true 2 1 true true");
}

fn inherited_hash_code() {
    assert_eq!(inherited_hashes(), "4 3 2 1 102 102 3 255 Door@ff Keyed@1a");
}

fn held_as_any() {
    assert_eq!(seen_as_any(), "any any 3 true true any [l, 3]");
}

fn main() {
    common::run(&[
        ("inherited_to_string", inherited_to_string),
        ("inherited_equals", inherited_equals),
        ("inherited_hash_code", inherited_hash_code),
        ("held_as_any", held_as_any),
    ]);
}
