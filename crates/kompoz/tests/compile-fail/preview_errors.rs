// What `#[preview]` refuses: a parameter Compose's @Preview hasn't, a multipreview given arguments, a generic
// function, a method; a parameter without a default (rustc's: the function isn't content); a Kotlin @Preview's
// argument that isn't a constant.

#![allow(non_snake_case)]

use kompoz::prelude::*;

#[preview(widht_dp = 100)]
#[kompozable]
fn Misspelled() {}

#[preview_light_dark(name = "x")]
#[kompozable]
fn Arguments() {}

#[preview]
fn Generic<T>() {}

struct Screen;

impl Screen {
    #[preview]
    fn method(&self) {}
}

#[preview]
#[kompozable]
fn Required(label: String) {
    Text(label);
}

kompoz! {
    val size = 100

    @Preview(widthDp = size)
    @Composable
    fun NotConstant() {}
}

fn main() {}
