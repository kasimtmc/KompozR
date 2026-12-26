//! Broadcast receivers as Compose code has them, over a backend of the test's: a receiver registered while the screen
//! is resumed (`LifecycleResumeEffect`) and unregistered as it pauses or leaves the composition, an ordered
//! broadcast answered synchronously from the app's state (the selection as it is when the broadcast comes), and the
//! results passed along as Android passes them (priority, abort, permissions, exported flags).

#![allow(non_snake_case)]

use kompoz_broadcast::*;
use kompoz_lifecycle::{
    Activity, BundleGetters, BundleSetters, LifecycleResumeEffect, LifecycleResumePauseEffectScope, LifecycleState,
    bundle_of,
};
use kompoz_runtime::kt::{KtObject, MutableList};
use kompoz_runtime::*;
use kompoz_test::{KompozTestRule, Text};
use kompoz_ui::configuration::{Context, LocalContext};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

const FLUNG: &str = "com.plyg.airlink.action.FLUNG";
const PERMISSION: &str = "com.plyg.permission.AIRLINK_API";
const URIS: &str = "com.plyg.airlink.extra.URIS";

/// A fake set as the process's backend for the test, unset after.
fn fake() -> Arc<FakeBroadcasts> {
    let fake = FakeBroadcasts::new();
    set_broadcast_receivers_backend(Some(fake.clone()));
    fake
}

/// What `f` panics with (its message), the panic hook quiet meanwhile; none if it doesn't.
fn thrown<R>(f: impl FnOnce() -> R) -> Option<String> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    std::panic::set_hook(hook);
    let e = result.err()?;
    Some(
        e.downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default(),
    )
}

/// Raf's answer to Konrul's fling, as Compose code writes it: while resumed, a receiver of `FLUNG` (its permission,
/// exported) answering `RESULT_OK` and the selected files' URIs.
#[kompozable]
fn FlingAnswer(selected: Vec<String>) {
    let context = LocalContext.current();
    let current = remember_updated_state!(selected);
    LifecycleResumeEffect(
        context.clone(),
        effects = move |scope: &LifecycleResumePauseEffectScope| {
            let current = current.clone();
            let receiver = BroadcastReceiver::from_fn(move |r: &BroadcastReceiver, _: &Context, _: &Intent| {
                r.set_result_code(Activity::RESULT_OK);
                let uris: Rc<dyn KtObject> = Rc::new(MutableList::from_vec(current.get()));
                r.set_result_extras(Some(bundle_of(vec![(URIS.to_string(), Some(uris))])));
            });
            ContextCompat::register_receiver_with_permission(
                &context,
                &receiver,
                &IntentFilter::with_action(FLUNG),
                Some(PERMISSION),
                None,
                ContextCompat::RECEIVER_EXPORTED,
            );
            let context = context.clone();
            scope.on_pause_or_dispose(move |_| context.unregister_receiver(&receiver))
        },
    );
}

fn fling(fake: &FakeBroadcasts, permissions: &[&str]) -> BroadcastResult {
    fake.send_ordered_broadcast(&Intent::with_action(Some(FLUNG)), permissions, 0, None, None)
}

fn uris(result: &BroadcastResult) -> Option<Vec<String>> {
    result.extras.as_ref().and_then(|e| e.get_string_array_list(URIS))
}

fn a_receiver_is_registered_while_the_screen_is_resumed() {
    let fake = fake();
    let shown = mutable_state_of(true);
    let s = shown.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        Text("Raf");
        if s.get() {
            FlingAnswer(vec!["file:///sdcard/a.txt".to_string()]);
        }
    }));
    rule.wait_for_idle();
    let registered = fake.registered();
    assert_eq!(registered.len(), 1, "{registered:?}");
    assert_eq!(registered[0].filter.actions, [FLUNG]);
    assert_eq!(registered[0].broadcast_permission.as_deref(), Some(PERMISSION));
    assert_eq!(registered[0].flags, ContextCompat::RECEIVER_EXPORTED);
    // Paused (another app on screen): unregistered at once; resumed: registered again.
    rule.set_lifecycle_state(LifecycleState::Started);
    assert!(fake.registered().is_empty());
    assert_eq!(fling(&fake, &[PERMISSION]), BroadcastResult::default());
    rule.set_lifecycle_state(LifecycleState::Resumed);
    assert_eq!(fake.registered().len(), 1);
    // Leaving the composition while resumed: unregistered.
    shown.set(false);
    rule.wait_for_idle();
    assert!(fake.registered().is_empty());
    set_broadcast_receivers_backend(None);
}

fn an_ordered_broadcast_is_answered_from_the_state_as_it_is_then() {
    let fake = fake();
    let selection = mutable_state_of(vec!["file:///sdcard/a.txt".to_string()]);
    let s = selection.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || FlingAnswer(s.get())));
    rule.wait_for_idle();
    let answer = fling(&fake, &[PERMISSION]);
    assert_eq!(answer.code, Activity::RESULT_OK);
    assert_eq!(uris(&answer), Some(vec!["file:///sdcard/a.txt".to_string()]));
    // The selection changes: the same receiver (registered once) answers with the new one.
    selection.set(vec!["file:///sdcard/b.png".to_string(), "file:///sdcard/c.mp4".to_string()]);
    rule.wait_for_idle();
    assert_eq!(fake.registered().len(), 1);
    assert_eq!(uris(&fling(&fake, &[PERMISSION])).map(|u| u.len()), Some(2));
    // An empty selection: an empty list (Konrul's "nothing to send").
    selection.set(Vec::new());
    rule.wait_for_idle();
    assert_eq!(uris(&fling(&fake, &[PERMISSION])), Some(Vec::new()));
    // A sender without the permission doesn't reach it: its own result comes back.
    assert_eq!(fling(&fake, &[]), BroadcastResult::default());
    drop(rule);
    set_broadcast_receivers_backend(None);
}

/// Registers `receiver` for `filter` on a context of the test's (as an effect would), exported.
fn register(receiver: &BroadcastReceiver, filter: &IntentFilter) {
    ContextCompat::register_receiver(&LocalContext.default_value(), receiver, filter, ContextCompat::RECEIVER_EXPORTED);
}

fn results_pass_from_receiver_to_receiver_as_androids_do() {
    let fake = fake();
    let log = Rc::new(RefCell::new(Vec::<String>::new()));
    let filter = |priority: i32| {
        let f = IntentFilter::with_action("x");
        f.set_priority(priority);
        f
    };
    let (l1, l2, l3) = (log.clone(), log.clone(), log.clone());
    // (the lowest first: priority decides)
    let low = BroadcastReceiver::from_fn(move |r: &BroadcastReceiver, _: &Context, _: &Intent| {
        l1.borrow_mut().push(format!("low {} {:?}", r.result_code(), r.result_data()));
        let extras = r.get_result_extras(true).expect("made");
        l1.borrow_mut().push(format!("low sees {}", extras.get_int("n")));
        r.set_result(5, Some("low".into()), Some(extras));
    });
    let high = BroadcastReceiver::from_fn(move |r: &BroadcastReceiver, _: &Context, i: &Intent| {
        assert!(r.is_ordered_broadcast() && !r.is_initial_sticky_broadcast());
        l2.borrow_mut().push(format!("high {} {}", r.result_code(), i.get_string_extra("who").unwrap_or_default()));
        r.set_result_code(2);
        r.get_result_extras(true).expect("made").put_int("n", 7);
    });
    let mid = BroadcastReceiver::from_fn(move |r: &BroadcastReceiver, _: &Context, _: &Intent| {
        l3.borrow_mut().push(format!("mid {}", r.result_code()));
    });
    register(&low, &filter(-10));
    register(&high, &filter(10));
    register(&mid, &filter(0));
    let intent = Intent::with_action(Some("x")).put_string_extra("who", Some("konrul".into()));
    let result = fake.send_ordered_broadcast(&intent, &[], 1, Some("start".into()), None);
    assert_eq!(*log.borrow(), ["high 1 konrul", "mid 2", "low 2 Some(\"start\")", "low sees 7"].map(String::from));
    assert_eq!((result.code, result.data.as_deref(), result.extras.map(|e| e.get_int("n"))), (5, Some("low"), Some(7)));
    // Aborted by the highest: no one after it.
    log.borrow_mut().clear();
    let ctx = LocalContext.default_value();
    ctx.unregister_receiver(&high);
    let aborting = BroadcastReceiver::from_fn(|r: &BroadcastReceiver, _: &Context, _: &Intent| {
        r.set_result_code(9);
        r.abort_broadcast();
        assert!(r.get_abort_broadcast());
    });
    register(&aborting, &filter(100));
    let result = fake.send_ordered_broadcast(&intent, &[], 0, None, None);
    assert!(log.borrow().is_empty());
    assert_eq!((result.code, result.aborted), (9, true));
    // A plain broadcast: every receiver gets it, its result goes nowhere.
    assert_eq!(fake.send_broadcast(&intent, &[]), 3);
    for r in [&low, &mid, &aborting] {
        ctx.unregister_receiver(r);
    }
    assert!(fake.registered().is_empty());
    set_broadcast_receivers_backend(None);
}

fn androids_rules_are_kept() {
    let fake = fake();
    let ctx = LocalContext.default_value();
    let r = BroadcastReceiver::from_fn(|_: &BroadcastReceiver, _: &Context, _: &Intent| {});
    // A result outside onReceive: Android's IllegalStateException; getters give nothing.
    assert!(thrown(|| r.set_result_code(1)).is_some_and(|e| e.contains("Call while result is not pending")));
    assert_eq!((r.result_code(), r.result_data(), r.get_result_extras(true)), (0, None, None));
    // Unregistering a receiver not registered: IllegalArgumentException.
    assert!(thrown(|| ctx.unregister_receiver(&r)).is_some_and(|e| e.contains("Receiver not registered")));
    // ContextCompat's exported flag: one of the two, not both.
    let f = IntentFilter::with_action("y");
    assert!(thrown(|| ContextCompat::register_receiver(&ctx, &r, &f, 0)).is_some_and(|e| e.contains("is required")));
    let both = ContextCompat::RECEIVER_EXPORTED | ContextCompat::RECEIVER_NOT_EXPORTED;
    assert!(thrown(|| ContextCompat::register_receiver(&ctx, &r, &f, both)).is_some_and(|e| e.contains("both")));
    assert!(!is_receiver_registered(&r));
    // Not exported: another app's broadcast doesn't reach it.
    ContextCompat::register_receiver(&ctx, &r, &f, ContextCompat::RECEIVER_NOT_EXPORTED);
    assert!(is_receiver_registered(&r));
    assert_eq!(fake.send_broadcast(&Intent::with_action(Some("y")), &[]), 0);
    // Registered again for another filter: both reach it, one unregistration ends both.
    ctx.register_receiver(&r, &IntentFilter::with_action("z"), ContextCompat::RECEIVER_EXPORTED);
    assert_eq!(fake.registered().len(), 2);
    assert_eq!(fake.send_broadcast(&Intent::with_action(Some("z")), &[]), 1);
    ctx.unregister_receiver(&r);
    assert!(fake.registered().is_empty() && !is_receiver_registered(&r));
    // A handler of the main looper is the UI thread's, as none is.
    let h = Handler::new(Looper::get_main_looper());
    ctx.register_receiver_with_permission(&r, &f, None, Some(&h), ContextCompat::RECEIVER_EXPORTED);
    ctx.unregister_receiver(&r);
    set_broadcast_receivers_backend(None);
}

fn a_receiver_unregistered_in_its_own_on_receive_gets_nothing_more() {
    let fake = fake();
    let count = Rc::new(RefCell::new(0));
    let c = count.clone();
    let r = BroadcastReceiver::from_fn(move |me: &BroadcastReceiver, ctx: &Context, _: &Intent| {
        *c.borrow_mut() += 1;
        ctx.unregister_receiver(me);
    });
    register(&r, &IntentFilter::with_action("once"));
    let once = Intent::with_action(Some("once"));
    assert_eq!(fake.send_broadcast(&once, &[]), 1);
    assert_eq!(fake.send_broadcast(&once, &[]), 0);
    assert_eq!(*count.borrow(), 1);
    set_broadcast_receivers_backend(None);
}

fn filters_match_as_androids_do() {
    let f = IntentFilter::with_action("android.intent.action.MEDIA_MOUNTED");
    f.add_data_scheme("file");
    let mounted = Intent::with_action(Some("android.intent.action.MEDIA_MOUNTED"));
    assert!(!f.matches(&mounted)); // (no data: the filter names a scheme)
    mounted.set_data_string(Some("file:///storage/1234".into()));
    assert!(f.matches(&mounted));
    mounted.add_category("c");
    assert!(!f.matches(&mounted)); // (a category the filter hasn't)
    f.add_category("c");
    assert!(f.matches(&mounted));
    assert!(!f.matches(&Intent::with_action(Some("other"))));
    assert!(!f.matches(&Intent::new()));
    assert_eq!(
        (f.count_actions(), f.get_action(0).as_str(), f.count_data_schemes()),
        (1, "android.intent.action.MEDIA_MOUNTED", 1)
    );
    assert!(thrown(|| f.get_action(3)).is_some_and(|e| e.contains("IndexOutOfBoundsException")));
    assert_eq!(mounted.scheme().as_deref(), Some("file"));
    assert_eq!(
        mounted.to_string(),
        "Intent { act=android.intent.action.MEDIA_MOUNTED cat=[c] dat=file:///storage/1234 }"
    );
    // An intent's extras: Android's getters, their defaults where an extra isn't there.
    let i = Intent::with_action(Some("x"));
    let extras = kompoz_lifecycle::Bundle::new();
    extras.put_int("n", 3);
    extras.put_boolean("b", true);
    i.put_extras(&extras);
    assert_eq!((i.get_int_extra("n", -1), i.get_int_extra("m", -1), i.get_boolean_extra("b", false)), (3, -1, true));
    assert!(i.has_extra("n") && !i.has_extra("m") && i.extras().is_some());
    assert_eq!(Intent::new().get_string_array_list_extra("x"), None);
}

kompoz_test::tests!(
    a_receiver_is_registered_while_the_screen_is_resumed,
    an_ordered_broadcast_is_answered_from_the_state_as_it_is_then,
    results_pass_from_receiver_to_receiver_as_androids_do,
    androids_rules_are_kept,
    a_receiver_unregistered_in_its_own_on_receive_gets_nothing_more,
    filters_match_as_androids_do,
);
