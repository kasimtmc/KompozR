//! The tests' helpers: the state's cell, Turkish texts, finding nodes and texts, gestures, keys, settling,
//! a platform keeping the haptic feedbacks.

use super::*;

pub(crate) type StateCell = Rc<RefCell<Option<Rc<dyn TimePickerState>>>>;

pub(crate) fn state_cell() -> StateCell {
    Rc::new(RefCell::new(None))
}

pub(crate) fn state_of(cell: &StateCell) -> Rc<dyn TimePickerState> {
    cell.borrow().clone().expect("the picker's state")
}

/// `content` in Turkish (the texts of a Turkish platform: `LocalStrings`).
#[kompozable]
pub(crate) fn Turkish(content: impl Fn() + 'static) {
    KompozitionLocalProvider(&[LocalStrings.provides(Strings::turkish())], content);
}

pub(crate) fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

pub(crate) fn described(rule: &KompozTestRule, description: &str) -> Rect {
    rule.on_node_with_content_description(description).get_unclipped_bounds_in_root()
}

pub(crate) fn text_bounds(rule: &KompozTestRule, text: &str) -> Rect {
    rule.on_node_with_text(text).get_unclipped_bounds_in_root()
}

pub(crate) fn exists_described(rule: &KompozTestRule, description: &str) -> bool {
    rule.on_node_with_content_description(description).exists()
}

/// A dial number, by its description alone (an hour or minute box is described by what it picks and its value).
pub(crate) fn dial<'a>(rule: &'a KompozTestRule, description: &str) -> kompoz_test::SemanticsNodeInteraction<'a> {
    rule.on_node(kompoz_test::SemanticsMatcher::expect_value(
        SemanticsProperties::ContentDescription,
        vec![description.to_string()],
    ))
}

pub(crate) fn exists_dial(rule: &KompozTestRule, description: &str) -> bool {
    dial(rule, description).exists()
}

/// Whether the texts drawn hold `text` (spaces and line breaks aside).
pub(crate) fn drawn_has(rule: &KompozTestRule, text: &str) -> bool {
    drawn(rule).replace(' ', "").contains(&text.replace(' ', ""))
}

/// Whether a node shows `text` (a time input's hidden field shows its box's text too: any of them).
pub(crate) fn exists_text(rule: &KompozTestRule, text: &str) -> bool {
    !rule.on_all_nodes_with_text(text).is_empty()
}

/// The texts drawn, a line a text: joined by spaces.
pub(crate) fn drawn(rule: &KompozTestRule) -> String {
    rule.drawn_texts().join(" ")
}

/// A swipe (`rule.swipe(from, to, frames)`): a move each frame, up at once.
pub(crate) fn swipe(rule: &KompozTestRule, from: Offset, to: Offset, frames: i32) {
    let h = rule.host();
    h.pointer_down(from, -1, 0, PointerType::Touch);
    for i in 1..=frames {
        rule.advance_frame();
        let t = i as f32 / frames as f32;
        h.pointer_move(from + (to - from) * t, -1, 0);
    }
    h.pointer_up(to, -1, 0);
    rule.advance_frame();
}

pub(crate) fn tap(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
    rule.advance_frame();
    rule.host().pointer_up(p, -1, 0);
    rule.wait_for_idle();
}

pub(crate) fn key(rule: &KompozTestRule, key: Key) {
    rule.host().key_down(key, KeyModifiers::None);
    rule.host().key_up(key, KeyModifiers::None);
    rule.wait_for_idle();
}

pub(crate) fn type_text(rule: &KompozTestRule, text: &str) {
    rule.host().text_input(text);
    rule.wait_for_idle();
}

/// Lets the dial's animations and the auto switch's delay end.
pub(crate) fn settle(rule: &KompozTestRule) {
    rule.advance_time_by(1000);
    rule.wait_for_idle();
}

/// A platform keeping the haptic feedbacks asked for.
#[derive(Default)]
pub(crate) struct HapticPlatform {
    pub(crate) feedbacks: RefCell<Vec<HapticFeedbackType>>,
}

impl PlatformCallbacks for HapticPlatform {
    fn haptic_feedback(&self, kind: HapticFeedbackType) {
        self.feedbacks.borrow_mut().push(kind);
    }
}
