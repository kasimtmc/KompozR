//! Retained values (Compose's runtime-retain): `retain`, the stores that keep what exits, `RetainObserver`'s
//! callbacks, the registry of stores per key and `RetainedEffect`.

#![allow(non_snake_case)]

mod common;

use common::*;
use kompoz_runtime::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u32> = const { Cell::new(0) };
}

fn log(event: String) {
    LOG.with(|l| l.borrow_mut().push(event));
}

fn take_log() -> Vec<String> {
    LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

fn next() -> u32 {
    NEXT.with(|n| {
        n.set(n.get() + 1);
        n.get()
    })
}

fn start() {
    take_log();
    NEXT.with(|n| n.set(0));
}

/// A retained value telling its callbacks, named and numbered.
struct Tracked {
    name: &'static str,
    id: u32,
}

impl Tracked {
    fn tag(&self) -> String {
        format!("{}#{}", self.name, self.id)
    }
}

impl RetainObserver for Tracked {
    fn on_retained(&self) {
        log(format!("{} retained", self.tag()));
    }
    fn on_entered_composition(&self) {
        log(format!("{} entered", self.tag()));
    }
    fn on_exited_composition(&self) {
        log(format!("{} exited", self.tag()));
    }
    fn on_retired(&self) {
        log(format!("{} retired", self.tag()));
    }
    fn on_unused(&self) {
        log(format!("{} unused", self.tag()));
    }
}

#[kompozable]
fn Retaining(name: &'static str) {
    let tracked = retain_observer(|| Tracked { name, id: next() });
    Text(tracked.tag());
}

#[kompozable]
fn RetainingKeyed(name: &'static str, key: i32) {
    let tracked = retain_observer_keyed(key, || Tracked { name, id: next() });
    Text(tracked.tag());
}

fn without_a_store_retain_is_remember_told_its_callbacks() {
    start();
    let shown = mutable_state_of(true);
    let s = shown.clone();
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            Retaining("a");
        }
    }));
    assert_eq!(take_log(), ["a#1 retained", "a#1 entered"]);
    assert!(rule.has("a#1"));
    // The forgetful store keeps nothing: what exits is retired at once.
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["a#1 exited", "a#1 retired"]);
    shown.set(true);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["a#2 retained", "a#2 entered"]);
    assert!(rule.has("a#2"));
}

fn a_managed_store_gives_back_what_its_content_retained_when_it_comes_back() {
    start();
    let store = Rc::new(ManagedRetainedValuesStore::new());
    let (shown, with_b) = (mutable_state_of(true), mutable_state_of(true));
    let (st, s, b) = (store.clone(), shown.clone(), with_b.clone());
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            let b = b.clone();
            LocalRetainedValuesStoreProvider(st.clone(), move || {
                Retaining("a");
                if b.get() {
                    Retaining("b");
                }
            });
        }
    }));
    assert_eq!(take_log(), ["a#1 retained", "a#1 entered", "b#2 retained", "b#2 entered"]);
    // Its content entered (at the end of the frame): it keeps nothing while it is composed.
    assert!(!store.is_retaining_exited_values());
    // The provider leaves with its content: what exits is kept, not retired (exited in the reverse order).
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["b#2 exited", "a#1 exited"]);
    assert!(store.is_retaining_exited_values());
    // Back: the same values, entering again (not retained again).
    shown.set(true);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["a#1 entered", "b#2 entered"]);
    assert!(rule.has("a#1") && rule.has("b#2"));
    // Back without b: b, kept and not asked for, is retired at the end of the frame its content came back in.
    shown.set(false);
    rule.wait_for_idle();
    take_log();
    with_b.set(false);
    shown.set(true);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["a#1 entered", "b#2 retired"]);
    // Disposed of: what exits from now on is retired.
    store.dispose();
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["a#1 exited", "a#1 retired"]);
}

fn disposing_of_a_store_retires_what_it_keeps_and_disabling_it_keeps_nothing() {
    start();
    let store = Rc::new(ManagedRetainedValuesStore::new());
    let shown = mutable_state_of(true);
    let (st, s) = (store.clone(), shown.clone());
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            LocalRetainedValuesStoreProvider(st.clone(), || Retaining("a"));
        }
    }));
    shown.set(false);
    rule.wait_for_idle();
    take_log();
    store.dispose();
    assert_eq!(take_log(), ["a#1 retired"]);
    assert!(!store.is_retaining_exited_values());
    // A disposed store can't retain again; installed, it is a forgetful one.
    let enable = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| store.enable_retaining_exited_values()));
    assert!(enable.is_err());
    shown.set(true);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["a#2 retained", "a#2 entered"]);

    // Disabled: what exits is retired, as by the forgetful store; enabled again, kept again.
    start();
    let store = Rc::new(ManagedRetainedValuesStore::new());
    let shown = mutable_state_of(true);
    let (st, s) = (store.clone(), shown.clone());
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            LocalRetainedValuesStoreProvider(st.clone(), || Retaining("b"));
        }
    }));
    take_log();
    store.disable_retaining_exited_values();
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["b#1 exited", "b#1 retired"]);
    store.enable_retaining_exited_values();
    shown.set(true);
    rule.wait_for_idle();
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["b#2 retained", "b#2 entered", "b#2 exited"]);
}

fn keys_that_change_make_the_value_again() {
    start();
    let store = Rc::new(ManagedRetainedValuesStore::new());
    let (shown, key) = (mutable_state_of(true), mutable_state_of(1));
    let (st, s, k) = (store.clone(), shown.clone(), key.clone());
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            let k = k.clone();
            LocalRetainedValuesStoreProvider(st.clone(), move || RetainingKeyed("k", k.get()));
        }
    }));
    assert_eq!(take_log(), ["k#1 retained", "k#1 entered"]);
    // While its content is composed, the store keeps nothing: the old value is retired.
    key.set(2);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["k#1 exited", "k#1 retired", "k#2 retained", "k#2 entered"]);
    // Away and back with other keys: the kept value isn't given back, and is retired.
    shown.set(false);
    rule.wait_for_idle();
    take_log();
    key.set(3);
    shown.set(true);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["k#3 retained", "k#3 entered", "k#2 retired"]);
    // A plain value is given back by equal keys only.
    start();
    let store = Rc::new(ManagedRetainedValuesStore::new());
    let (shown, key) = (mutable_state_of(true), mutable_state_of("x"));
    let (st, s, k) = (store.clone(), shown.clone(), key.clone());
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            let k = k.clone();
            LocalRetainedValuesStoreProvider(st.clone(), move || {
                let n: u32 = retain_keyed(k.get(), next);
                Text(format!("n={n}"));
            });
        }
    }));
    assert!(rule.has("n=1"));
    shown.set(false);
    rule.wait_for_idle();
    shown.set(true);
    rule.wait_for_idle();
    assert!(rule.has("n=1"));
    shown.set(false);
    rule.wait_for_idle();
    key.set("y");
    shown.set(true);
    rule.wait_for_idle();
    assert!(rule.has("n=2"));
}

fn values_of_a_type_retained_at_one_place_come_back_in_their_order() {
    // Two retains in one function have the same place (its composite key) and type: kept in the order they exit
    // (the reverse of the composition's), given back last first, each call gets its own value back.
    start();
    let store = Rc::new(ManagedRetainedValuesStore::new());
    let shown = mutable_state_of(true);
    let (st, s) = (store.clone(), shown.clone());
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            LocalRetainedValuesStoreProvider(st.clone(), || {
                let first: u32 = retain(next);
                let second: u32 = retain(next);
                let name: String = retain(|| "text".to_string());
                Text(format!("{first},{second},{name}"));
            });
        }
    }));
    assert!(rule.has("1,2,text"));
    shown.set(false);
    rule.wait_for_idle();
    shown.set(true);
    rule.wait_for_idle();
    assert!(rule.has("1,2,text"));
}

fn a_registry_keeps_a_store_per_key() {
    start();
    let registry = Rc::new(RetainedValuesStoreRegistry::new());
    let page = mutable_state_of(0);
    let (r, p) = (registry.clone(), page.clone());
    let rule = Rule::new(kompozable_lambda!(move || {
        match p.get() {
            0 => r.LocalRetainedValuesStoreProvider("first", || Retaining("first")),
            1 => r.LocalRetainedValuesStoreProvider("second", || Retaining("second")),
            _ => {}
        }
    }));
    assert_eq!(take_log(), ["first#1 retained", "first#1 entered"]);
    page.set(1);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["first#1 exited", "second#2 retained", "second#2 entered"]);
    page.set(0);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["second#2 exited", "first#1 entered"]);
    assert!(rule.has("first#1"));
    // A key cleared: its store disposed of, what it kept retired; back, made anew.
    registry.clear_child("second");
    assert_eq!(take_log(), ["second#2 retired"]);
    page.set(1);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["first#1 exited", "second#3 retained", "second#3 entered"]);
    // Disposed of: everything kept retired, what is composed retired as it exits; no store is given any more.
    registry.dispose();
    assert_eq!(take_log(), ["first#1 retired"]);
    page.set(2);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["second#3 exited", "second#3 retired"]);
    let after = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        page.set(0);
        rule.wait_for_idle();
    }));
    assert!(after.is_err());
}

fn a_retained_effect_lives_as_long_as_its_value() {
    start();
    let store = Rc::new(ManagedRetainedValuesStore::new());
    let (shown, key) = (mutable_state_of(true), mutable_state_of(1));
    let (st, s, k) = (store.clone(), shown.clone(), key.clone());
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            let k = k.clone();
            LocalRetainedValuesStoreProvider(st.clone(), move || {
                let k = k.get();
                RetainedEffect(k, move || {
                    log(format!("start {k}"));
                    on_retire(move || log(format!("retire {k}")))
                });
            });
        }
    }));
    assert_eq!(take_log(), ["start 1"]);
    // Away and back with its store retaining: neither retired nor started again.
    shown.set(false);
    rule.wait_for_idle();
    shown.set(true);
    rule.wait_for_idle();
    assert!(take_log().is_empty());
    // Its keys changed: the old one retired, a new one started.
    key.set(2);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["retire 1", "start 2"]);
    store.dispose();
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["retire 2"]);
}

fn values_follow_a_new_store_and_a_retained_store_is_disposed_of_with_it() {
    // The store changing under a value: the value is adopted by the new one, which keeps it when its content leaves.
    start();
    let (first, second) = (Rc::new(ManagedRetainedValuesStore::new()), Rc::new(ManagedRetainedValuesStore::new()));
    let (shown, use_second) = (mutable_state_of(true), mutable_state_of(false));
    let (f, sc, s, u) = (first.clone(), second.clone(), shown.clone(), use_second.clone());
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            let store: Rc<dyn RetainedValuesStore> = if u.get() { sc.clone() } else { f.clone() };
            LocalRetainedValuesStoreProvider(store, || Retaining("x"));
        }
    }));
    take_log();
    use_second.set(true);
    rule.wait_for_idle();
    assert!(take_log().is_empty());
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["x#1 exited"]);
    shown.set(true);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["x#1 entered"]);
    // The first keeps nothing; disposing of it retires nothing.
    first.dispose();
    assert!(take_log().is_empty());

    // A store retained under the forgetful one is disposed of when it is retired: what it kept is retired then.
    start();
    let shown = mutable_state_of(true);
    let s = shown.clone();
    let rule = Rule::new(kompozable_lambda!(move || {
        if s.get() {
            let store = retain_managed_retained_values_store();
            LocalRetainedValuesStoreProvider(store, || Retaining("inner"));
        }
    }));
    assert_eq!(take_log(), ["inner#1 retained", "inner#1 entered"]);
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(take_log(), ["inner#1 exited", "inner#1 retired"]);
}

fn a_value_of_a_composition_that_never_applied_is_unused() {
    start();
    let context: Rc<RefCell<Option<CompositionContext>>> = Rc::new(RefCell::new(None));
    let c = context.clone();
    let _rule = Rule::new(kompozable_lambda!(move || *c.borrow_mut() = Some(remember_kompozition_context())));
    let child = Composition::with_parent(Some(TestNode::new("slot")), context.borrow().as_ref().unwrap());
    let paused = child.set_pausable_content(kompozable_lambda!(|| Retaining("never")));
    assert!(paused.resume(|| false));
    assert!(take_log().is_empty());
    paused.cancel();
    child.dispose();
    assert_eq!(take_log(), ["never#1 unused"]);
}

tests!(
    without_a_store_retain_is_remember_told_its_callbacks,
    a_managed_store_gives_back_what_its_content_retained_when_it_comes_back,
    disposing_of_a_store_retires_what_it_keeps_and_disabling_it_keeps_nothing,
    keys_that_change_make_the_value_again,
    values_of_a_type_retained_at_one_place_come_back_in_their_order,
    a_registry_keeps_a_store_per_key,
    a_retained_effect_lives_as_long_as_its_value,
    values_follow_a_new_store_and_a_retained_store_is_disposed_of_with_it,
    a_value_of_a_composition_that_never_applied_is_unused,
);
