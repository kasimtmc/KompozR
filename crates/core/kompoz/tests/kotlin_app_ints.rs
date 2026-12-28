//! (stage 20) Rust's integers through Kotlin (what Konrul met: a `u64` read from a Rust struct and given back to a
//! Rust method came back cut to its low bits). Each of Rust's integer types keeps every bit from Rust to Kotlin and
//! back — a `u64` (Kotlin's `ULong`), an `i64` (`Long`), a `u32` (`UInt`), a `usize` (the API's `Int`) — through
//! properties, method arguments, results, locals, lambdas and `?.`; where a value of one meets another type that
//! doesn't hold all of its values (a `usize` given where Kotlin's `Int` is), it is checked: Kotlin's
//! `ArithmeticException`, never a value cut silently.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use std::cell::RefCell;
use std::panic::AssertUnwindSafe;
use std::rc::Rc;

/// A prompt of the app's (Konrul's `Prompt`), its ids of several integer types.
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
#[kotlin(set)]
pub struct Prompt {
    pub request_id: u64,
    pub offset: i64,
    pub color: u32,
    pub count: usize,
    pub small: u8,
}

impl Default for Prompt {
    fn default() -> Self {
        Prompt { request_id: (1 << 62) | 1, offset: -5_000_000_000, color: 0xFF00_00FF, count: 7, small: 200 }
    }
}

/// What the app was given back, each value as it came.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Got {
    pub ids: Vec<u64>,
    pub offsets: Vec<i64>,
    pub colors: Vec<u32>,
    pub counts: Vec<usize>,
    pub smalls: Vec<u8>,
}

/// The app's model (Konrul's `App`): the prompt showing, and what Kotlin gave back.
#[derive(Clone, Debug, Default)]
pub struct IntApp {
    pub prompt: Option<Prompt>,
    pub got: Rc<RefCell<Got>>,
}

impl IntApp {
    pub fn prompt(&self) -> Option<Prompt> {
        self.prompt.clone()
    }
    pub fn respond(&self, request_id: u64, accept: bool) {
        if accept {
            self.got.borrow_mut().ids.push(request_id);
        }
    }
    pub fn move_by(&self, offset: i64) {
        self.got.borrow_mut().offsets.push(offset);
    }
    pub fn paint(&self, color: u32) {
        self.got.borrow_mut().colors.push(color);
    }
    pub fn show(&self, count: usize) {
        self.got.borrow_mut().counts.push(count);
    }
    pub fn tint(&self, small: u8) {
        self.got.borrow_mut().smalls.push(small);
    }
    pub fn maybe_respond(&self, request_id: Option<u64>) {
        if let Some(id) = request_id {
            self.got.borrow_mut().ids.push(id);
        }
    }
    /// A colour as the app keeps it: ARGB in a `Long` (Konrul's `file_kind_argb`), beyond an `Int`.
    pub fn argb(&self) -> i64 {
        0xFF75_7575
    }
    /// A method's result, not a property.
    pub fn last_id(&self) -> u64 {
        self.prompt.as_ref().map_or(0, |p| p.request_id)
    }
    /// Calls `f` with the prompt's id: a Rust lambda's parameter.
    pub fn with_id(&self, f: impl Fn(u64)) {
        f(self.last_id())
    }
    /// A Rust lambda's result.
    pub fn id_from(&self, f: impl Fn() -> u64) -> u64 {
        f()
    }
}

kompoz! {
    // (Konrul's: the property given to the method from a button's onClick)
    @Kompozable
    fun PromptButtons(app: IntApp) {
        val p = app.prompt()
        if (p != null) {
            val prompt = p
            TextButton(onClick = { app.respond(prompt.requestId, true) }) { Text("kabul") }
            Text("istek ${prompt.requestId}")
        }
    }

    // (each property given back as it is, through a local, through a typed local)
    fun direct(app: IntApp, p: Prompt) {
        app.respond(p.requestId, true)
        app.moveBy(p.offset)
        app.paint(p.color)
        app.show(p.count)
        app.tint(p.small)
    }
    fun throughLocals(app: IntApp, p: Prompt) {
        val id = p.requestId
        val typed: ULong = p.requestId
        val offset: Long = p.offset
        val color: UInt = p.color
        app.respond(id, true)
        app.respond(typed, true)
        app.moveBy(offset)
        app.paint(color)
    }

    // (in lambdas: a Kotlin one called, one of a declared type, a Rust one's parameter and result)
    fun throughLambdas(app: IntApp, p: Prompt) {
        val onClick = { app.respond(p.requestId, true) }
        onClick()
        val typed: (ULong) -> Unit = { app.respond(it, true) }
        typed(p.requestId)
        app.withId { id -> app.respond(id, true) }
        app.respond(app.idFrom { p.requestId }, true)
    }

    // (`?.` chains: the property of a nullable prompt, given back, a nullable parameter, `?:`)
    fun throughSafeCalls(app: IntApp) {
        app.prompt()?.let { app.respond(it.requestId, true) }
        app.maybeRespond(app.prompt()?.requestId)
        app.respond(app.prompt()?.requestId ?: 0uL, true)
        app.show(app.prompt()?.count ?: 0)
    }
    fun safeId(app: IntApp): ULong? = app.prompt()?.requestId
    fun safeCount(app: IntApp): Int = app.prompt()?.count ?: -1
    fun safeLastId(app: IntApp?): ULong = app?.lastId() ?: 0uL

    // (results of the properties' types and of wider ones; a method's result)
    fun idOf(p: Prompt): ULong = p.requestId
    fun offsetOf(p: Prompt): Long = p.offset
    fun colorOf(p: Prompt): UInt = p.color
    fun colorWide(p: Prompt): Long = p.color
    fun smallWide(p: Prompt): Int = p.small
    fun lastId(app: IntApp): ULong = app.lastId()

    // (a `usize` where Kotlin's `Int` is: checked; an `Int` given to a `usize` or a `u8` parameter: checked)
    fun countAsInt(p: Prompt): Int = p.count
    fun countPlus(p: Prompt, n: Int): Int = p.count + n
    fun showInt(app: IntApp, n: Int) = app.show(n)
    fun tintInt(app: IntApp, n: Int) = app.tint(n)

    // (arithmetic and comparisons of each type; a literal of the other's type; Kotlin's explicit conversions cut)
    fun nextId(p: Prompt): ULong = p.requestId + 1uL
    fun nextIdLiteral(p: Prompt): ULong = p.requestId + 1
    fun beforeEmpty(p: Prompt): Int = p.count - 8
    fun isWide(p: Prompt): Boolean = p.requestId > 0xFFFF_FFFFu
    fun moreThan(p: Prompt, n: Int): Boolean = p.count > n
    fun sameColor(p: Prompt, c: Long): Boolean = p.color == c
    fun lowBits(p: Prompt): Int = p.requestId.toInt()
    fun asLong(p: Prompt): Long = p.requestId.toLong()
    fun top(x: Long): Long = x ushr 60
    fun tintExplicit(app: IntApp, n: Int) = app.tint(n.toUByte())
    fun unsigned(n: Int): ULong = n.toULong()
    fun unsignedOfFloat(x: Float): UInt = x.toUInt()
    fun total(p: Prompt): Long {
        var sum = 0L
        sum += p.color
        sum += p.count
        return sum
    }

    // (an overload of the argument's own integer type: `Color(Long)`, `Color(Int)`, `Color(ULong)`, a `UInt`'s)
    fun colorOfResult(app: IntApp): Color = Color(app.argb())
    fun colorOfLocal(app: IntApp): Color {
        val argb = app.argb()
        val typed: Long = argb
        return if (argb == typed) Color(typed) else Color(argb)
    }
    fun colorOfLiteral(): Color = Color(0xFF757575)
    fun colorOfLongLiteral(): Color = Color(0x757575L)
    fun colorOfInt(argb: Int): Color = Color(argb)
    fun colorOfIntLiteral(): Color = Color(0x757575)
    fun colorOfPacked(value: ULong): Color = Color(value)
    fun colorOfUnsigned(p: Prompt): Color = Color(p.color)
    fun colorInLambda(app: IntApp): Color {
        val tone = { Color(app.argb()) }
        return tone()
    }

    // (written back: a setter, `copy`, a constructor, of every bit)
    fun withId(p: Prompt, id: ULong): Prompt {
        val c = p
        c.requestId = id
        return c
    }
    fun copied(p: Prompt): Prompt = p.copy(requestId = p.requestId - 1uL, offset = p.offset * 2)
    fun built(): Prompt = Prompt(0xFFFF_FFFF_FFFF_FFFFuL, -1L, 0xFFFF_FFFFu, 3, 255u)
}

const BIG: u64 = (1 << 62) | 1;

fn the_reported_button() {
    let app = IntApp { prompt: Some(Prompt::default()), ..Default::default() };
    let got = app.got.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || PromptButtons(app.clone())));
    rule.on_node_with_text(&format!("istek {BIG}")).assert_exists();
    rule.on_node_with_text("kabul").perform_click();
    rule.wait_for_idle();
    assert_eq!(got.borrow().ids, [BIG]);
}

fn properties_given_back() {
    for p in [
        Prompt::default(),
        Prompt { request_id: u64::MAX, offset: i64::MIN, color: u32::MAX, count: usize::MAX, small: u8::MAX },
    ] {
        let app = IntApp::default();
        direct(app.clone(), p.clone());
        through_locals(app.clone(), p.clone());
        let got = app.got.borrow();
        assert_eq!(got.ids, [p.request_id; 3]);
        assert_eq!(got.offsets, [p.offset; 2]);
        assert_eq!(got.colors, [p.color; 2]);
        assert_eq!(got.counts, [p.count]);
        assert_eq!(got.smalls, [p.small]);
    }
}

fn lambdas_and_safe_calls() {
    for id in [BIG, u64::MAX] {
        let p = Prompt { request_id: id, ..Prompt::default() };
        let app = IntApp { prompt: Some(p.clone()), ..Default::default() };
        through_lambdas(app.clone(), p.clone());
        through_safe_calls(app.clone());
        assert_eq!(app.got.borrow().ids, [id; 7]);
        assert_eq!(app.got.borrow().counts, [p.count]);
        assert_eq!(safe_id(app.clone()), Some(id));
        assert_eq!(safe_count(app.clone()), 7);
    }
    let none = IntApp::default();
    through_safe_calls(none.clone());
    assert_eq!(none.got.borrow().ids, [0]);
    assert_eq!(none.got.borrow().counts, [0]);
    assert_eq!(safe_id(none.clone()), None);
    assert_eq!(safe_count(none.clone()), -1);
    assert_eq!(safe_last_id(None), 0);
    let max = IntApp { prompt: Some(Prompt { request_id: u64::MAX, ..Prompt::default() }), ..Default::default() };
    assert_eq!(safe_last_id(Some(max)), u64::MAX);
}

fn results() {
    let p = Prompt::default();
    assert_eq!(id_of(p.clone()), BIG);
    assert_eq!(offset_of(p.clone()), -5_000_000_000);
    assert_eq!(color_of(p.clone()), 0xFF00_00FF);
    assert_eq!(color_wide(p.clone()), 0xFF00_00FF);
    assert_eq!(small_wide(p.clone()), 200);
    let app = IntApp { prompt: Some(Prompt { request_id: u64::MAX, ..p }), ..Default::default() };
    assert_eq!(last_id(app), u64::MAX);
}

fn an_overload_of_the_arguments_own_integer_type() {
    let app = IntApp::default();
    let grey = Color::from_argb(0xFF75_7575);
    assert_eq!(color_of_result(app.clone()), grey);
    assert_eq!(color_of_local(app.clone()), grey);
    assert_eq!(color_of_literal(), grey);
    assert_eq!(color_in_lambda(app), grey);
    assert_eq!(color_of_long_literal(), Color::from_argb(0x0075_7575));
    assert_eq!(color_of_int_literal(), Color::from_argb(0x0075_7575));
    assert_eq!(color_of_int(0xFF75_7575_u32 as i32), grey);
    assert_eq!(color_of_int(-1), Color::White);
    assert_eq!(color_of_packed(Color::Red.value()), Color::Red);
    assert_eq!(color_of_unsigned(Prompt::default()), Color::from_argb(0xFF00_00FF));
}

fn narrowing_is_checked() {
    let p = Prompt::default();
    assert_eq!(count_as_int(p.clone()), 7);
    assert_eq!(count_plus(p.clone(), -10), -3);
    let huge = Prompt { count: usize::MAX, ..p.clone() };
    let thrown = common::thrown(|| count_as_int(huge.clone())).expect("a usize beyond Int's range throws");
    assert!(thrown.contains("ArithmeticException"), "{thrown}");
    assert!(common::thrown(|| count_plus(huge.clone(), 0)).is_some());
    let app = IntApp::default();
    show_int(app.clone(), 5);
    tint_int(app.clone(), 255);
    assert_eq!(app.got.borrow().counts, [5]);
    assert_eq!(app.got.borrow().smalls, [255]);
    assert!(common::thrown(AssertUnwindSafe(|| show_int(app.clone(), -1))).is_some());
    assert!(common::thrown(AssertUnwindSafe(|| tint_int(app.clone(), 256))).is_some());
    assert_eq!(app.got.borrow().counts, [5]);
    assert_eq!(app.got.borrow().smalls, [255]);
}

fn arithmetic_and_comparisons() {
    let p = Prompt::default();
    assert_eq!(next_id(p.clone()), BIG + 1);
    assert_eq!(next_id_literal(p.clone()), BIG + 1);
    assert_eq!(before_empty(p.clone()), -1);
    assert!(is_wide(p.clone()));
    assert!(!is_wide(Prompt { request_id: 5, ..p.clone() }));
    assert!(more_than(p.clone(), -1));
    assert!(!more_than(p.clone(), 7));
    assert!(more_than(Prompt { count: usize::MAX, ..p.clone() }, i32::MAX));
    assert!(same_color(p.clone(), 0xFF00_00FF));
    assert!(!same_color(p.clone(), -16776961));
    assert_eq!(low_bits(p.clone()), 1);
    assert_eq!(as_long(Prompt { request_id: u64::MAX, ..p.clone() }), -1);
    assert_eq!(top(-1), 0xF);
    let app = IntApp::default();
    tint_explicit(app.clone(), 256 + 7);
    assert_eq!(app.got.borrow().smalls, [7]);
    assert_eq!(unsigned(-1), u64::MAX);
    assert_eq!((unsigned_of_float(-2.5), unsigned_of_float(3.9)), (0, 3));
    assert_eq!(total(p.clone()), 0xFF00_00FF + 7);
}

fn written_back() {
    let p = Prompt::default();
    assert_eq!(with_id(p.clone(), u64::MAX).request_id, u64::MAX);
    let c = copied(p.clone());
    assert_eq!((c.request_id, c.offset), (BIG - 1, -10_000_000_000));
    assert_eq!(built(), Prompt { request_id: u64::MAX, offset: -1, color: u32::MAX, count: 3, small: 255 });
}

tests!(
    the_reported_button,
    properties_given_back,
    lambdas_and_safe_calls,
    results,
    an_overload_of_the_arguments_own_integer_type,
    narrowing_is_checked,
    arithmetic_and_comparisons,
    written_back
);
