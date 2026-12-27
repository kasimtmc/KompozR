//! (stage 18) Kotlin's lambda forms in a `#[kompozable]` body — what a parameter taking a lambda is given without
//! `||` or `move` — and state variables (`let mut count = remember(mutable_state_of(0))`, Kotlin's `var count by
//! remember { mutableStateOf(0) }`): each rule, and that what was written before keeps its meaning.

#![allow(non_snake_case)]

mod common;

use common::*;
use kompoz_runtime::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

thread_local! {
    /// The buttons' clicks, by the order they were composed in.
    static CLICKS: RefCell<Vec<Rc<dyn Fn()>>> = RefCell::new(Vec::new());
    static CHANGES: RefCell<Vec<Rc<dyn Fn(i32)>>> = RefCell::new(Vec::new());
}

fn click(n: usize) {
    let f = CLICKS.with(|c| c.borrow()[n].clone());
    f();
}

fn change(n: usize, v: i32) {
    let f = CHANGES.with(|c| c.borrow()[n].clone());
    f(v);
}

fn reset() {
    CLICKS.with(|c| c.borrow_mut().clear());
    CHANGES.with(|c| c.borrow_mut().clear());
}

/// A button: its click kept to be called by the test, its content composed.
#[kompozable]
fn Button(on_click: impl Fn() + 'static, content: impl Fn()) {
    let f: Rc<dyn Fn()> = Rc::new(on_click);
    CLICKS.with(|c| c.borrow_mut().push(f));
    Column("button", content);
}

/// A field: its change kept to be called by the test.
#[kompozable]
fn Field(value: i32, on_change: impl Fn(i32) + 'static) {
    let f: Rc<dyn Fn(i32)> = Rc::new(on_change);
    CHANGES.with(|c| c.borrow_mut().push(f));
    Text(format!("field {value}"));
}

/// A lambda of two parameters.
#[kompozable]
fn Pair(on_pair: impl Fn(i32, i32) + 'static) {
    on_pair(1, 2);
}

/// A plain function computing a value lazily: its calculation is given in Kotlin's form.
#[named]
fn lazily(#[default(1)] times: i32, make: impl FnOnce() -> i32) -> i32 {
    make() * times
}

struct Counter {
    seen: Cell<i32>,
}

#[named]
impl Counter {
    /// A method taking a lambda of one parameter.
    fn each(&self, #[default(3)] n: i32, f: impl Fn(i32)) {
        for i in 0..n {
            f(i);
        }
        self.seen.set(self.seen.get() + n);
    }
}

/// A handler made by a call: given as it is (a call is its value).
fn handler(state: MutableState<i32>) -> impl Fn() + 'static {
    move || state.set(state.get() + 10)
}

// ---- Braces, assignments, closures, paths, calls ----------------------------------------------------------------

#[kompozable]
fn Braces() {
    let count = remember(mutable_state_of(0));
    // `{ … }` is the lambda's body, named or positional (the last one, Kotlin's trailing lambda).
    Column(
        "named",
        content = {
            Text(format!("count {}", count.get()));
        },
    );
    Column("trailing", {
        Text("a");
        Text("b")
    });
    // an assignment is a lambda's body: `count` here is a handle, so a local of the closure is set
    Button(on_click = { count.set(count.get() + 1) }, content = { Text("+1") });
    // a block giving a closure is a lambda as it is (what was written before)
    Button(
        on_click = {
            let c = count.clone();
            move || c.set(c.get() + 100)
        },
        content = { Text("+100") },
    );
    // a call is its value: the handler it makes
    Button(on_click = handler(count.clone()), content = { Text("+10") });
    // a closure, `move` or not, as written
    Button(on_click = move || count.set(0), content = || Text("reset"));
}

fn braces_are_a_lambdas_body() {
    reset();
    let rule = Rule::new(Braces);
    assert_eq!(
        rule.names(),
        [
            "named", "count 0", "trailing", "a", "b", "button", "+1", "button", "+100", "button", "+10", "button",
            "reset"
        ]
    );
    click(0);
    rule.wait_for_idle();
    assert!(rule.has("count 1"));
    click(1);
    rule.wait_for_idle();
    assert!(rule.has("count 101"));
    click(2);
    rule.wait_for_idle();
    assert!(rule.has("count 111"));
    click(3);
    rule.wait_for_idle();
    assert!(rule.has("count 0"));
}

// ---- State variables ---------------------------------------------------------------------------------------------

#[kompozable]
fn Variables() {
    let mut count = remember(mutable_state_of(0));
    let mut name = remember(mutable_state_of(String::from("x")));
    let mut items = remember(mutable_state_of(vec![1, 2]));
    Text(format!("count {count}, name {name}, {} items", items.len()));
    // writes, in lambdas made of assignments
    Button(on_click = count += 1, content = { Text("inc") });
    Button(on_click = count -= 2, content = { Text("dec") });
    Button(on_click = { name = format!("{name}{count}") }, content = { Text("name") });
    Button(on_click = name += "!", content = { Text("bang") });
    Button(on_click = { items = items.iter().map(|i| i * 10).collect() }, content = { Text("items") });
    // the handle itself: `state!(count)`, changing a value in place through it
    Button(on_click = { state!(items).update(|v| v.push(7)) }, content = { Text("push") });
    let handle: MutableState<i32> = state!(count);
    Text(format!("handle {}", handle.get()));
    // `it`: a lambda's one parameter
    Field(count, on_change = { count = it * 2 });
    // a read in a condition, an index, a struct's shorthand field
    if count > 3 {
        Text("big");
    }
    let first = items[0];
    #[derive(Debug)]
    #[allow(dead_code)]
    struct Pair {
        count: i32,
    }
    Text(format!("first {first}, {:?}", Pair { count }));
}

fn state_variables_read_and_write_their_values() {
    reset();
    let rule = Rule::new(Variables);
    assert!(rule.has("count 0, name x, 2 items"), "{:?}", rule.names());
    assert!(rule.has("handle 0") && rule.has("field 0") && rule.has("first 1, Pair { count: 0 }"));
    click(0);
    click(0);
    rule.wait_for_idle();
    assert!(rule.has("count 2, name x, 2 items"), "{:?}", rule.names());
    click(1);
    rule.wait_for_idle();
    assert!(rule.has("count 0, name x, 2 items"));
    click(2);
    click(3);
    rule.wait_for_idle();
    assert!(rule.has("count 0, name x0!, 2 items"), "{:?}", rule.names());
    click(4);
    click(5);
    rule.wait_for_idle();
    assert!(rule.has("count 0, name x0!, 3 items") && rule.has("first 10, Pair { count: 0 }"), "{:?}", rule.names());
    change(0, 4);
    rule.wait_for_idle();
    assert!(rule.has("count 8, name x0!, 3 items") && rule.has("big") && rule.has("handle 8"), "{:?}", rule.names());
}

#[kompozable]
fn Shadowing() {
    let mut count = remember(mutable_state_of(1));
    {
        // a `let` of the same name hides it in its scope
        let count = 5;
        Text(format!("inner {count}"));
    }
    // a closure's parameter, an `if let`'s binding, a `for`'s pattern
    let twice = |count: i32| count * 2;
    Text(format!("twice {}", twice(count)));
    if let Some(count) = Some(7) {
        Text(format!("arm {count}"));
    }
    for count in 0..1 {
        Text(format!("loop {count}"));
    }
    Text(format!("outer {count}"));
    // a later `let` without `mut` hides it for what follows
    let count = count + 40;
    Text(format!("after {count}"));
    let _ = &mut count.clone();
}

fn a_binding_of_the_same_name_hides_a_state_variable() {
    reset();
    let rule = Rule::new(Shadowing);
    assert_eq!(rule.names(), ["inner 5", "twice 2", "arm 7", "loop 0", "outer 1", "after 41"]);
}

#[kompozable]
fn Kept() {
    // `let` without `mut`: the handle, as before
    let count = remember(mutable_state_of(3));
    let mut total = remember(mutable_int_state_of(0));
    let doubled = remember(derived_state_of(count.get() * 2));
    let mut tripled = remember(derived_state_of(count.get() * 3));
    Text(format!("{} {} {tripled} {total}", count.get(), doubled.get()));
    Button(on_click = { count.set(count.get() + 1) }, content = { Text("inc") });
    Button(on_click = total += count.get(), content = { Text("add") });
}

fn a_handle_without_mut_stays_a_handle() {
    reset();
    let rule = Rule::new(Kept);
    assert!(rule.has("3 6 9 0"), "{:?}", rule.names());
    click(0);
    rule.wait_for_idle();
    click(1);
    rule.wait_for_idle();
    assert!(rule.has("4 8 12 4"), "{:?}", rule.names());
}

// ---- Calculations, `it`, methods ---------------------------------------------------------------------------------

#[kompozable]
fn Calculations() {
    let base = 20;
    // a free function's calculation takes the expression (computed when it runs, here at once)
    let a = lazily(base + 1);
    let b = lazily(times = 2, make = base + 1);
    let c = lazily(
        make = {
            let x = base;
            x * 3
        },
    );
    let s = remember(String::from("kept"));
    let counter = Counter { seen: Cell::new(0) };
    let sum = Cell::new(0);
    // a method's lambda of one parameter in braces: `it`
    counter.each({ sum.set(sum.get() + it) });
    // (through the builder a closure captures clones, as one written `||` there does: this `Cell` isn't shared,
    // the sum stays 3)
    counter.each(n = 5, f = { sum.set(sum.get() + it) });
    // (a lambda of two parameters names them; it captures a clone of the `Rc`, as Kotlin's lambdas share)
    let seen = Rc::new(RefCell::new(Vec::new()));
    Pair(on_pair = |x, y| seen.borrow_mut().push((x, y)));
    Text(format!("{a} {b} {c} {s} {} {} {:?}", sum.get(), counter.seen.get(), seen.borrow()));
    // std's methods of a lambda's name (kompoz-coroutines' `map`, a dev-dependency: the index of what the crate
    // depends on) take braces too: `it`
    let squares: Vec<i32> = (1..4).map({ it * it }).collect();
    Text(format!("{squares:?}"));
}

fn calculations_and_it() {
    reset();
    let rule = Rule::new(Calculations);
    assert_eq!(rule.names(), ["21 42 60 kept 3 8 [(1, 2)]", "[1, 4, 9]"]);
}

// ---- A method's overloads by its receiver's type; captures of `if let Some(x) = x` ---------------------------------

struct Ones;
struct Twos;

#[named]
impl Ones {
    /// `step` of a lambda of no parameter here…
    fn step(&self, #[default(1)] times: i32, f: impl Fn()) {
        for _ in 0..times {
            f();
        }
    }
}

#[named]
impl Twos {
    /// …and of one there: a call of `step` on a receiver of an unknown type gets no braces' sugar.
    fn step(&self, #[default(1)] times: i32, f: impl Fn(i32)) {
        for _ in 0..times {
            f(2);
        }
    }
}

#[kompozable]
fn Receivers() {
    let total = Rc::new(Cell::new(0));
    // (a binding's written type, a closure's parameter's: that type's overload)
    let twos: Twos = Twos;
    twos.step(times = 2, f = { total.set(total.get() + it) });
    let on_ones = |ones: &Ones| ones.step(f = { total.set(total.get() + 10) });
    on_ones(&Ones);
    // (`if let Some(label) = label` reads the outer `label`: the lambda captures a clone of it, so it is still here
    // after)
    let label = Some("hi".to_string());
    let mut shown = remember(mutable_state_of(String::new()));
    Button(
        on_click = {
            if let Some(label) = &label {
                shown = label.clone();
            }
        },
        content = { Text(format!("shown {shown}")) },
    );
    Text(format!("{} {label:?}", total.get()));
}

fn receivers_pick_their_overloads_and_if_let_captures() {
    reset();
    let rule = Rule::new(Receivers);
    assert_eq!(rule.names(), ["button", "shown ", "14 Some(\"hi\")"]);
    click(0);
    rule.wait_for_idle();
    assert_eq!(rule.names(), ["button", "shown hi", "14 Some(\"hi\")"]);
}

tests!(
    braces_are_a_lambdas_body,
    state_variables_read_and_write_their_values,
    a_binding_of_the_same_name_hides_a_state_variable,
    a_handle_without_mut_stays_a_handle,
    calculations_and_it,
    receivers_pick_their_overloads_and_if_let_captures,
);
