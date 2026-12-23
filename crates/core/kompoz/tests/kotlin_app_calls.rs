//! (stage 20) More of what an app's Kotlin met (Konrul's): the functions and values of KompozR's packages that the
//! prelude doesn't bring into scope (window's `Dialog` and `Popup`, …) called by their names alone or imported by
//! their module paths, composables with trailing lambdas, defaulted parameters named or left out, generic ones;
//! `!!`, `?.` and `?:` on smart-cast values; a `MutableState` returned as a `State`; a receiver function called on a
//! value; a data class holding a `Copy` enum; a coroutine launched in a callback's lambda (the clipboard watch's),
//! coroutine builders nested in other lambdas and `launch { }` with no receiver in a builder's block; `?.` chains
//! through a member lending its value (`clipMetadata()`).

#![allow(non_snake_case, non_upper_case_globals)]
// (Kotlin's warnings — a redundant `!!`, a `?:` on a non-null value — are deprecation notes rustc shows: these tests
// write them on purpose)
#![allow(deprecated)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use std::cell::RefCell;
use std::rc::Rc;

/// The app's call (Konrul's `IncomingCall`), a Rust type the Kotlin files take.
#[derive(Clone, Debug, PartialEq)]
pub struct IncomingCall {
    pub caller: String,
}

/// The app's model: the call coming in, if one is.
#[derive(Clone, Debug, PartialEq)]
pub struct CallApp {
    pub call: Option<IncomingCall>,
}

impl CallApp {
    pub fn incoming_call(&self) -> Option<IncomingCall> {
        self.call.clone()
    }
    pub fn dismiss_call(&self) {}
}

impl IncomingCall {
    pub fn caller(&self) -> String {
        self.caller.clone()
    }
}

kompoz! {
    @Kompozable
    fun IncomingCallCard(app: CallApp, c: IncomingCall) {
        Text("arayan: ${c.caller()}")
    }

    // (window's Dialog, outside the prelude: a trailing lambda, a named argument, the defaulted `properties` left out;
    // `c!!` on the smart-cast value)
    @Kompozable
    fun Calls(app: CallApp) {
        val c = app.incomingCall()
        if (c != null) {
            Dialog(onDismissRequest = { app.dismissCall() }) { IncomingCallCard(app, c!!) }
        }
    }

    // (the defaulted parameters named: DialogProperties' own named too; Popup)
    @Kompozable
    fun Windows(show: Boolean) {
        if (show) {
            Dialog(onDismissRequest = {}, properties = DialogProperties(dismissOnBackPress = false)) { Text("iletişim") }
            Popup(onDismissRequest = {}, properties = PopupProperties(focusable = false)) { Text("açılır") }
        }
    }

    // (a generic composable taking a trailing lambda; values; a plain function; a defaulted one of foundation; one of
    // material3's module `testing`)
    @Kompozable
    fun Queries() {
        val wide = derivedMediaQuery { true }
        Text("geniş: ${wide.value}")
        Text("inceleme: ${LocalInspectionMode.current}")
    }
    fun plainText(): String = MIMETYPE_TEXT_PLAIN
    fun rtl(): Boolean = isRtlLanguage("ar")
    fun zoom(): Float = DefaultMagnifierZoom
    fun prefetch() = LazyListPrefetchStrategy(nestedPrefetchItemCount = 3)
    fun defaultPrefetch() = LazyListPrefetchStrategy()
    fun noToday() = setTodayForTests(null)

    // (`!!`, `?.` and `?:` on smart-cast values: after `if (x != null)`, after `if (x == null) return`, in a `when`'s
    // branches, in `let`)
    fun inIf(x: String?): Int {
        if (x != null) {
            val a = x?.length ?: 1
            val b = x ?: "z"
            return a + b.length + x!!.length
        }
        return 0
    }
    fun afterReturn(x: String?): Int {
        if (x == null) return 0
        val a = x?.length ?: 1
        val b = x ?: "z"
        return a + b.length + x!!.length + x.length
    }
    fun inWhenSubject(x: String?): Int = when (x) {
        null -> 0
        else -> x!!.length + (x?.length ?: 0) + x.length
    }
    fun inWhenCondition(x: String?): Int = when {
        x != null -> x!!.length + (x?.length ?: 0)
        else -> 0
    }
    fun inLet(x: String?): Int = x?.let { v -> v!!.length + (v?.length ?: 0) } ?: 0
    fun inLetIt(x: String?): Int = x?.let { it!!.length } ?: 0

    // (a MutableState returned where the result is a State: Kotlin's subtype)
    fun counter(): State<Int> {
        return mutableStateOf(1)
    }
    fun counterBody(): State<Int> = mutableStateOf(2)

    // (a receiver function called on a value, both ways)
    class Box2(var n: Int)
    fun runOn(c: Box2, f: Box2.() -> Int): Int = c.f()
    fun runWith(c: Box2, f: Box2.() -> Int): Int = f(c)
    fun bump(c: Box2): Int = runOn(c) { n += 1; n } + runWith(c) { n * 10 }

    // (a data class of a Copy enum: no `.clone()` of it, which clippy refuses)
    data class Move(val direction: FocusDirection, val label: String)
    fun moved(m: Move): FocusDirection {
        val d = m.direction
        val again = m.copy(label = "yine")
        return if (again.direction == d) d else FocusDirection.Next
    }
    // (a nullable one smart-cast: narrowed without a clone)
    fun orNext(d: FocusDirection?): FocusDirection {
        if (d == null) return FocusDirection.Next
        return d!!
    }
    fun orUp(d: FocusDirection?): FocusDirection = if (d != null) d else FocusDirection.Up
    fun orDown(d: FocusDirection?): FocusDirection = when (d) {
        null -> FocusDirection.Down
        else -> d
    }

    // (a `?.` chain through a member lending its value — `clipMetadata()`'s `&ClipMetadata`, `getItemAt`'s
    // `Option<&ClipItem>` —: owned where it outlives what lends it; a `?:` default, `?.let`, an owned and a `Copy`
    // value, a function's result)
    fun sensitive(entry: ClipEntry?): Boolean = entry?.clipMetadata()?.isSensitive() ?: false
    fun metadata(entry: ClipEntry?): ClipMetadata? = entry?.clipMetadata()
    fun sensitiveLet(entry: ClipEntry?): Boolean = entry?.clipMetadata()?.let { it.isSensitive() } ?: false
    fun metadataLet(entry: ClipEntry?): ClipMetadata? = entry?.let { it.clipMetadata() }
    fun ownMetadata(entry: ClipEntry): ClipMetadata = entry.clipMetadata()
    fun returnedMetadata(entry: ClipEntry): ClipMetadata {
        val m = entry.clipMetadata()
        return m
    }
    fun firstText(entry: ClipEntry?): String = entry?.getItemAt(0)?.text() ?: "-"
    fun count(entry: ClipEntry?): Int = entry?.itemCount() ?: 0
    fun plain(entry: ClipEntry?): String = entry?.readPlainText() ?: ""
    fun sensitiveIf(entry: ClipEntry?): Boolean = if (entry != null) entry.clipMetadata().isSensitive() else false
}

// (Konrul's clipboard watch, coroutine builders nested either way)
kompoz_file!("tests/kr/app_calls_coroutines.kr");

// (a file importing window's Dialog by its module path, as its Rust path is)
kompoz_file!("tests/kr/app_calls_dialog.kr");
// (a file importing ui's types by their module paths, the prelude's and those outside it)
kompoz_file!("tests/kr/app_calls_pointer.kr");

fn functions_outside_the_prelude() {
    let app = CallApp { call: Some(IncomingCall { caller: "Ayşe".into() }) };
    let rule = KompozTestRule::new(kompozable_lambda!(move || Calls(app.clone())));
    rule.on_node_with_text("arayan: Ayşe").assert_exists();
    let rule = KompozTestRule::new(kompozable_lambda!(|| Windows(true)));
    rule.on_node_with_text("iletişim").assert_exists();
    rule.on_node_with_text("açılır").assert_exists();
    let rule = KompozTestRule::new(kompozable_lambda!(|| Queries()));
    rule.on_node_with_text("geniş: true").assert_exists();
    rule.on_node_with_text("inceleme: false").assert_exists();
    let app = CallApp { call: Some(IncomingCall { caller: "Can".into() }) };
    let rule = KompozTestRule::new(kompozable_lambda!(move || ImportedCalls(app.clone())));
    rule.on_node_with_text("dosyadan: Can").assert_exists();
    let rule = KompozTestRule::new(kompozable_lambda!(|| Wheel()));
    rule.on_node_with_text("tekerlek: 0.0").assert_exists();
    assert!(toolbar_shown());
    drop(dim_node());
    assert_eq!(plain_text(), "text/plain");
    assert!(rtl());
    assert!(zoom() > 0.0);
    drop((prefetch(), default_prefetch()));
    no_today();
}

fn smart_cast_values() {
    assert_eq!(in_if(Some("abc".into())), 9);
    assert_eq!(in_if(None), 0);
    assert_eq!(after_return(Some("ab".into())), 8);
    assert_eq!(after_return(None), 0);
    assert_eq!(in_when_subject(Some("ab".into())), 6);
    assert_eq!(in_when_subject(None), 0);
    assert_eq!(in_when_condition(Some("ab".into())), 4);
    assert_eq!(in_let(Some("abc".into())), 6);
    assert_eq!(in_let(None), 0);
    assert_eq!(in_let_it(Some("abcd".into())), 4);
}

fn state_as_its_supertype() {
    assert_eq!(counter().value(), 1);
    assert_eq!(counter_body().value(), 2);
}

fn receiver_functions_on_values() {
    let b = Box2(1);
    assert_eq!(bump(b.clone()), 2 + 20);
    assert_eq!(b.n(), 2);
}

fn copy_enum_fields() {
    use kompoz::ui::focus::FocusDirection;
    assert_eq!(moved(Move(FocusDirection::Up, "a")), FocusDirection::Up);
    assert_eq!(or_next(None), FocusDirection::Next);
    assert_eq!(or_next(Some(FocusDirection::Left)), FocusDirection::Left);
    assert_eq!(or_up(None), FocusDirection::Up);
    assert_eq!(or_up(Some(FocusDirection::Left)), FocusDirection::Left);
    assert_eq!(or_down(None), FocusDirection::Down);
    assert_eq!(or_down(Some(FocusDirection::Left)), FocusDirection::Left);
}

fn safe_calls_through_lent_values() {
    use kompoz_ui::clipboard::{ClipEntry, ClipMetadata};
    let text = ClipEntry::with_plain_text("parola");
    let meta = ClipMetadata::new(vec!["text/plain".into()]).with_sensitive(true);
    let secret = ClipEntry::with_metadata(text.items().to_vec(), meta.clone());
    assert!(sensitive(Some(secret.clone())));
    assert!(!sensitive(Some(text.clone())));
    assert!(!sensitive(None));
    assert_eq!(metadata(Some(secret.clone())), Some(meta.clone()));
    assert_eq!(metadata(None), None);
    assert!(sensitive_let(Some(secret.clone())));
    assert!(!sensitive_let(None));
    assert_eq!(metadata_let(Some(secret.clone())), Some(meta.clone()));
    assert_eq!(own_metadata(secret.clone()), meta);
    assert_eq!(returned_metadata(secret.clone()), meta);
    assert_eq!(first_text(Some(text.clone())), "parola");
    assert_eq!(first_text(None), "-");
    assert_eq!(count(Some(text.clone())), 1);
    assert_eq!(plain(Some(text.clone())), "parola");
    assert!(sensitive_if(Some(secret)));
    assert!(!sensitive_if(None));
}

fn coroutines_in_any_lambda() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let l = l.clone();
        ClipboardWatch(move |s: String| l.borrow_mut().push(s));
    }));
    rule.wait_for_idle();
    assert!(log.borrow().is_empty());
    // (a change of the clipboard: the callback logs at once, the coroutine it launched after the clipboard is read)
    kompoz_ui::clipboard_watch::primary_clip_changed();
    named_args!(rule.main_clock().advance_time_until(timeout_millis = 2_000, condition = || log.borrow().len() == 2));
    assert_eq!(log.borrow()[0], "sensitive false");
    assert!(log.borrow()[1].starts_with("read "), "{:?}", log.borrow());

    // (`launch { }`/`async { }` with no receiver in `LaunchedEffect`'s and `produceState`'s blocks: children of their
    // coroutines)
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let l = l.clone();
        Children(move |s: String| l.borrow_mut().push(s));
    }));
    named_args!(rule.main_clock().advance_time_until(timeout_millis = 2_000, condition = || log.borrow().len() == 5));
    assert_eq!(*log.borrow(), ["d5", "n4", "a", "b1", "b2"]);
    rule.on_node_with_text("üretilen: 7").assert_exists();
    // (a click's coroutine: `coroutineScope` and a `launch` in a `forEach` in it)
    rule.on_node_with_text("tıkla").perform_click();
    named_args!(rule.main_clock().advance_time_until(timeout_millis = 2_000, condition = || log.borrow().len() == 6));
    assert_eq!(log.borrow()[5], "click 3");
}

tests!(
    functions_outside_the_prelude,
    smart_cast_values,
    state_as_its_supertype,
    receiver_functions_on_values,
    copy_enum_fields,
    safe_calls_through_lent_values,
    coroutines_in_any_lambda
);
