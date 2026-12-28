//! An app with a third party's library in Kotlin's syntax: `src/charts.kr` imports example-charts' names by the
//! library's own Kotlin package (`com.example.charts`, and `com.example.charts.axis` for its axis module), and
//! `src/badges.kr` means the library's `Badge` by its import where `charts.kr`'s bare `Badge` is Material 3's.

#![allow(non_snake_case)]

use kompoz::prelude::*;

kompoz_file!("src/charts.kr");

/// (a module of its own: its import makes its `Badge` the library's)
pub mod badges {
    use kompoz::prelude::*;

    kompoz_file!("src/badges.kr");
}
