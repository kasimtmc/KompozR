//! (stage 17 P1) Kotlin's smart casts in a `when` without a subject (kt/when_casts.kt): `x is T ->`, `x != null ->`, and
//! the branches after `x == null ->` and `x !is T ->`; a condition that reads what it casts.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::media_engine::DynamicRange;
use kompoz::prelude::*;

kompoz_file!("tests/kt/when_casts.kt");

fn a_when_without_a_subject_smart_casts() {
    assert_eq!(numbers().to_vec(), [6, 100, 9, 0, 2, 5, -1]);
    assert_eq!(texts(), "none empty long 3 long 4 AB other big small 1 b - round -");
    assert_eq!(light(DynamicRange::DolbyVision { profile: 8, compatibility_id: 1 }), "Dolby Vision 8");
    assert_eq!([light(DynamicRange::Hlg), light(DynamicRange::Sdr)], ["HLG", "other"]);
}

fn a_condition_reads_what_it_casts() {
    assert_eq!([longer(Some("abc".into()), 2), longer(Some("abc".into()), 3), longer(None, 0)], [true, false, false]);
}

fn main() {
    common::run(&[
        ("a_when_without_a_subject_smart_casts", a_when_without_a_subject_smart_casts),
        ("a_condition_reads_what_it_casts", a_condition_reads_what_it_casts),
    ]);
}
