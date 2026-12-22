//! (stage 17 K12) Kotlin-syntax gaps closed: types named as Rust's prelude names (`interface Sized`, `class Ok`,
//! `typealias Result`: `Kt` and the name in Rust, the module's own Rust keeping the prelude's — kt/k12_names.kt); an
//! extension's body reaching its receiver's members without `this.` (a `String`'s `length`, a list's `size`, a nullable
//! one's `isNullOrEmpty()`, the file's other extensions), extensions of a supertype on a subtype's values; Kotlin's
//! covariance of its own types (`List<Dog>` as `List<Animal>`, sets, maps' values, pairs, nullable ones, flows,
//! function types — kt/k12_variance.kt); a collection literal's type from where it goes (kt/k12_expected.kt).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use std::rc::Rc;

kompoz_file!("tests/kt/k12_names.kt");

mod variance {
    use kompoz::prelude::*;
    kompoz_file!("tests/kt/k12_variance.kt");
}

mod expected {
    use kompoz::prelude::*;
    kompoz_file!("tests/kt/k12_expected.kt");
}

/// Rust's own code in the module of `interface Sized`, `class Ok`, `typealias Result = …`: the prelude's as ever.
fn prelude_len<T: ?Sized + AsRef<str>>(t: &T) -> usize {
    t.as_ref().len()
}

fn prelude_result(ok: bool) -> Result<i32, String> {
    if ok { Ok(1) } else { Err("no".into()) }
}

fn types_named_as_the_prelude_s() {
    assert_eq!(prelude(), "3 6 a:3 9 12 mail 2 9 4 Result(ok=true) 5 3 2 B 1 Eq(n=2) true 1 2 true 3 8");
    // (Rust names them `Kt…`; the module's own `?Sized`, `Ok`, `Err`, `Option`, `Default` are the prelude's)
    let s: Rc<dyn KtSized> = Rc::new(Box2(4));
    assert_eq!((s.size(), s.twice(), KtOk(5).v(), KtDefault(6).v(), KtSync::__kz_object().n()), (4, 8, 5, 6, 1));
    assert_eq!(KtResult(false), KtResult(false));
    assert_eq!(KtOption::A.to_string(), "A");
    let total: KtFrom = total(vec![1, 2, 3]);
    assert_eq!(total, 6);
    assert_eq!((prelude_len("abc"), prelude_result(true), prelude_result(false)), (3, Ok(1), Err("no".to_string())));
    let none: Option<i32> = None;
    assert_eq!((none, <i32 as Default>::default(), Some(2)), (None, 0, Some(2)));
}

fn the_receiver_s_members_without_this() {
    assert_eq!(extensions(), "4 3 ABa ab!4 8 ABab! 2 2 [2, 3] 5 [] 1 0 true false none some 5 6 8");
}

fn an_open_class_s_extensions() {
    assert_eq!(opens(), "12 6 126 12 6 12 22");
}

fn covariance_of_kotlin_s_types() {
    assert_eq!(
        variance::covariance(),
        "rex:woof,fido:woof rex:woof,fido:woof rex:woof,fido:woof purr tom 1 x rex,fido 2 2 made p1 4 2 m:woof dm \
         fed? 1"
    );
    // (a flow of dogs as a flow of animals: its values mapped as they come)
    let d = kompoz::coroutines::Dispatcher::new();
    let scope = kompoz::coroutines::CoroutineScope::new(&d);
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let s = seen.clone();
    let flow: Flow<Rc<dyn variance::AnimalOpen>> = variance::animal_flow();
    flow.on_each(move |a| s.borrow_mut().push(a.sound())).launch_in(&scope);
    d.run_ready();
    assert_eq!(*seen.borrow(), ["woof", "woof"]);
}

fn a_literal_s_type_from_where_it_goes() {
    assert_eq!(
        expected::expected(true),
        "a,b 3 a,b m,c 0 x x two l a,b 2 2 2 woof,moo i,j p,q 2 woof,moo q a,b purr t,lick p d x,y"
    );
    assert_eq!(
        expected::expected(false),
        "a,b 3 a,b m,c 0 y y,z two l a,b 2 2 2 woof,moo i,j p,q 2 woof,moo q a,b purr t,lick p c "
    );
}

fn main() {
    common::run(&[
        ("types_named_as_the_prelude_s", types_named_as_the_prelude_s),
        ("the_receiver_s_members_without_this", the_receiver_s_members_without_this),
        ("an_open_class_s_extensions", an_open_class_s_extensions),
        ("covariance_of_kotlin_s_types", covariance_of_kotlin_s_types),
        ("a_literal_s_type_from_where_it_goes", a_literal_s_type_from_where_it_goes),
    ]);
}
