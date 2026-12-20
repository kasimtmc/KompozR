//! (stage 19) Kotlin's `vararg` and the app's own Rust functions (this file is the crate whose `pub` functions the
//! Kotlin below sees, as an app crate's): a Rust function whose doc line ``Kotlin: `name(…, vararg p: T)` `` declares
//! a vararg (taking a `Vec` or a slice; an `Any?` one a `Vec<Option<Rc<dyn KtObject>>>`), called with several
//! arguments, none, a spread, and a Kotlin function's own vararg forwarded to it (`*args`) or to a Rust function
//! taking a list; the doc line's Kotlin names and defaults too.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::runtime::kt::KtObject;
use std::rc::Rc;

/// The parts joined by the separator.
///
/// Kotlin: `joinWith(separator: String = "-", vararg parts: String): String`
pub fn join_with(sep: &str, words: Vec<String>) -> String {
    words.join(sep)
}

/// The numbers added up (a slice).
///
/// Kotlin: `total(vararg values: Int): Int`
pub fn total(values: &[i32]) -> i32 {
    values.iter().sum()
}

/// Each argument as Kotlin's `toString()` writes it, `null` for none, in brackets.
///
/// Kotlin: `describe(label: String, vararg args: Any?): String`
pub fn describe(label: &str, args: Vec<Option<Rc<dyn KtObject>>>) -> String {
    let each: Vec<String> =
        args.iter().map(|a| a.as_ref().map_or_else(|| "null".to_string(), |o| o.to_string())).collect();
    format!("{label}[{}]", each.join(", "))
}

/// A list's length and its first element (no vararg: what a Kotlin vararg given as itself is).
pub fn first_of(values: Vec<String>) -> String {
    format!("{} {}", values.len(), values.first().cloned().unwrap_or_default())
}

kompoz! {
    fun direct(): String =
        joinWith(", ", "a", "b", "c") + " " + joinWith(separator = "+", "x") + " " + joinWith() + "|" +
            joinWith(parts = arrayOf("p", "q")) + " " + total(1, 2, 3) + " " + total()

    fun forwarded(vararg words: String): String = joinWith("/", *words)

    fun forwardedWithMore(vararg words: String): String = joinWith("/", "start", *words, "end")

    fun summed(vararg values: Int): Int = total(*values) + total(10, *values)

    fun described(vararg args: Any?): String = describe("fwd", *args)

    fun describedDirect(): String = describe("direct", 1, "iki", null, 2.5, true)

    fun asList(vararg words: String): String = firstOf(words.toList())
}

fn a_rust_vararg_takes_several_arguments() {
    assert_eq!(direct(), "a, b, c x |p-q 6 0");
}

fn a_kotlin_vararg_is_forwarded_to_a_rust_vararg() {
    assert_eq!(forwarded(vec!["a".into(), "b".into()]), "a/b");
    assert_eq!(forwarded(Vec::new()), "");
    assert_eq!(forwarded_with_more(vec!["m".into()]), "start/m/end");
    assert_eq!(summed(vec![1, 2]), 16);
}

fn an_any_vararg_takes_values_of_every_type_and_null() {
    assert_eq!(described_direct(), "direct[1, iki, null, 2.5, true]");
}

fn a_kotlin_any_vararg_is_forwarded() {
    let one: Rc<dyn KtObject> = Rc::new(1);
    let text: Rc<dyn KtObject> = Rc::new("iki".to_string());
    assert_eq!(described(vec![Some(one), None, Some(text)]), "fwd[1, null, iki]");
}

fn a_kotlin_vararg_given_as_a_list() {
    assert_eq!(as_list(vec!["z".into(), "y".into()]), "2 z");
}

tests!(
    a_rust_vararg_takes_several_arguments,
    a_kotlin_vararg_is_forwarded_to_a_rust_vararg,
    an_any_vararg_takes_values_of_every_type_and_null,
    a_kotlin_any_vararg_is_forwarded,
    a_kotlin_vararg_given_as_a_list,
);
