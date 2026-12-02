// What `#[preview]` refuses: a parameter Compose's @Preview hasn't, a multipreview given arguments, a generic
// function, a method; a parameter without a default (rustc's: the function isn't content); a Kotlin @Preview's
// argument that isn't a constant; what `#[preview_parameter]` refuses.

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
    @Kompozable
    fun NotConstant() {}
}

// (stage 17) `#[preview_parameter]`: one per function (Compose's), Compose's arguments, a provider; a Kotlin
// `@PreviewParameter`'s `limit` a constant.

#[derive(Default)]
struct Steps;

impl PreviewParameterProvider<i32> for Steps {
    fn values(&self) -> Vec<i32> {
        vec![1, 2]
    }
}

#[preview]
#[kompozable]
fn TwoProviders(#[preview_parameter(Steps)] a: i32, #[preview_parameter(Steps)] b: i32) {
    Text(format!("{a}{b}"));
}

#[preview]
fn Misnamed(#[preview_parameter(Steps, limt = 2)] a: i32) {
    let _ = a;
}

#[preview]
fn NoProvider(#[preview_parameter()] a: i32) {
    let _ = a;
}

kompoz! {
    val most = 2

    @Preview
    @Kompozable
    fun NotConstantLimit(@PreviewParameter(Steps::class, limit = most) step: Int) {}
}

fn main() {}
