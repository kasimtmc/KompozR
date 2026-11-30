//! A text field that turns what is typed into chips (tags, recipients, topics), as dokar3's ChipTextField gives it
//! (Compose Multiplatform's best known; its Material 3 module) — Compose has none; the C++ Kompoz's port (stage 16
//! C1):
//!
//! ```text
//! val state = rememberChipTextFieldState<Chip>()
//! ChipTextField(state = state, onSubmit = { text -> Chip(text) }, label = { Text("Etiketler") })
//!
//! class AvatarChip(text: String, val avatarUrl: String) : Chip(text)
//! val people = rememberChipTextFieldState<AvatarChip>()
//! OutlinedChipTextField(state = people, value = value, onValueChange = { value = it },
//!                       onSubmit = { AvatarChip(it, urlOf(it)) }, chipLeadingIcon = { chip -> Avatar(chip) })
//! ```
//!
//! Enter (Done) gives `on_submit` what was typed (nothing typed: nothing); the chip it returns is added and the text
//! cleared (none returned: nothing added). Backspace in the empty text removes the last chip. A chip's text is edited
//! where it is (unless `read_only_chips`): tapped, it takes the keyboard; emptied, Backspace removes it; Enter goes on
//! to the next chip or the text. Each chip ends with a button that removes it (`chip_trailing_icon`: [`CloseButton`]
//! by default) and may start with an icon of its own (`chip_leading_icon`). The chips wrap over lines before the
//! text, in a [`TextField`](kompoz_material3::TextField)'s or an
//! [`OutlinedTextField`](kompoz_material3::OutlinedTextField)'s frame (label, placeholder, icons, colors, shape —
//! the chips held where its text goes: its `inner_decorator`), or in none ([`BasicChipTextField`], its
//! `decoration_box` around them).
//!
//! A chip is a type implementing [`Chip`] (Kotlin's `open class Chip(text: String)`, a class of one's own deriving
//! from it: `class AvatarChip(text: String, val url: String) : Chip(text)`), holding the [`ChipImpl`] its
//! [`Chip()`](fn@Chip) constructor makes; a plain chip is a [`ChipImpl`] itself.

#![allow(non_snake_case, clippy::too_many_arguments)]

mod field;

pub use field::{BasicChipTextField, ChipTextField, CloseButton, OutlinedChipTextField};

use kompoz_graphics::{Color, CornerSize, Dp, RoundedCornerShape, Shape};
use kompoz_material3::MaterialTheme;
use kompoz_runtime::{
    MutableState, kompozable, named, named_args, never_equal_policy, remember, structural_equality_policy,
};
use kompoz_ui::focus::FocusRequester;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

// ---- Chip ----------------------------------------------------------------------------------------------------------

struct ChipData {
    text: MutableState<String>,
    focus: FocusRequester,
}

/// A chip's own part (what Kotlin's `Chip` class holds): its text (observable, edited where it is) and its identity,
/// which copies share. A plain chip is one itself.
#[derive(Clone)]
pub struct ChipImpl {
    data: Rc<ChipData>,
}

impl ChipImpl {
    /// A chip of `text` (Kotlin's `Chip(text)` as a super constructor's call).
    pub fn new(text: impl Into<String>) -> ChipImpl {
        ChipImpl {
            data: Rc::new(ChipData {
                text: MutableState::new_confined(text.into(), structural_equality_policy()),
                focus: FocusRequester::new(),
            }),
        }
    }

    /// Whether `other` is this chip (or a copy of it).
    pub fn ptr_eq(&self, other: &ChipImpl) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

impl PartialEq for ChipImpl {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other)
    }
}

/// Kotlin's `toString()` of a plain chip: its class's default (`Chip@1b6d3586`), as dokar3's `Chip` has no own.
impl kompoz_runtime::kt::KtToString for ChipImpl {
    fn kt_write(&self, out: &mut String) {
        out.push_str(&kompoz_runtime::kt::default_to_string("Chip", Rc::as_ptr(&self.data) as *const ()));
    }
}

impl fmt::Debug for ChipImpl {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Chip({})", self.data.text.peek())
    }
}

/// A chip (dokar3's `open class Chip(text: String)`): its text, observable, edited where it is. A class of one's own
/// derives from it by holding the [`ChipImpl`] its constructor makes (Kotlin's `class TagChip(text: String, val
/// tint: Color) : Chip(text)` in the Kotlin syntax is such a type).
///
/// Kotlin: `open class Chip`
pub trait Chip: kompoz_runtime::kt::KtClassOf {
    /// The chip's own part.
    fn chip_impl(&self) -> &ChipImpl;

    /// Its text (Kotlin's `text`).
    fn text(&self) -> String {
        self.chip_impl().data.text.get()
    }

    /// Sets its text (Kotlin's `text = …`).
    fn set_text(&self, text: String) {
        self.chip_impl().data.text.set(text)
    }
}

impl Chip for ChipImpl {
    fn chip_impl(&self) -> &ChipImpl {
        self
    }
}

/// A plain chip of `text` (Kotlin's `Chip(text)`).
pub fn Chip(text: impl Into<String>) -> ChipImpl {
    ChipImpl::new(text)
}

// ---- ChipTextFieldState --------------------------------------------------------------------------------------------

/// What a chip field's state holds whatever its chips' type: which has the keyboard.
pub(crate) struct ChipFieldFocus {
    pub(crate) focused_chip: MutableState<i32>,
    pub(crate) text_field_focused: MutableState<bool>,
    pub(crate) text_field: FocusRequester,
}

struct StateData<T> {
    chips: MutableState<Vec<T>>,
    focus: Rc<ChipFieldFocus>,
}

/// The chips of a chip field (dokar3's `ChipTextFieldState<T>`): observable, changed from code too; which one has the
/// keyboard, moved from code. Equal only to itself (a clone of it).
pub struct ChipTextFieldState<T> {
    data: Rc<StateData<T>>,
}

impl<T> Clone for ChipTextFieldState<T> {
    fn clone(&self) -> Self {
        ChipTextFieldState { data: self.data.clone() }
    }
}

impl<T> PartialEq for ChipTextFieldState<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

impl<T: Chip + Clone + 'static> ChipTextFieldState<T> {
    /// A state of `chips` (dokar3's constructor).
    ///
    /// Kotlin: `ChipTextFieldState(chips: List<T> = emptyList())`
    pub fn new(chips: Vec<T>) -> ChipTextFieldState<T> {
        ChipTextFieldState {
            data: Rc::new(StateData {
                chips: MutableState::new_confined(chips, never_equal_policy()),
                focus: Rc::new(ChipFieldFocus {
                    focused_chip: MutableState::new_confined(-1, structural_equality_policy()),
                    text_field_focused: MutableState::new_confined(false, structural_equality_policy()),
                    text_field: FocusRequester::new(),
                }),
            }),
        }
    }

    /// Its chips (Kotlin's `chips`), observable.
    pub fn chips(&self) -> Vec<T> {
        self.data.chips.get()
    }

    /// Sets its chips (Kotlin's `chips = …`).
    pub fn set_chips(&self, chips: Vec<T>) {
        self.data.chips.set(chips);
    }

    /// Adds `chip` at the end (dokar3's `addChip`).
    pub fn add_chip(&self, chip: T) {
        let mut now = self.data.chips.peek();
        now.push(chip);
        self.data.chips.set(now);
    }

    /// Removes `chip` (dokar3's `removeChip`: by identity).
    pub fn remove_chip(&self, chip: &T) {
        let mut now = self.data.chips.peek();
        now.retain(|c| !c.chip_impl().ptr_eq(chip.chip_impl()));
        self.data.chips.set(now);
    }

    /// The chip that has the keyboard, -1 if none (Kotlin's `focusedChipIndex`), observable.
    pub fn focused_chip_index(&self) -> i32 {
        self.data.focus.focused_chip.get()
    }

    /// Whether the text after the chips has the keyboard (Kotlin's `isTextFieldFocused`), observable.
    pub fn is_text_field_focused(&self) -> bool {
        self.data.focus.text_field_focused.get()
    }

    /// Gives the chip at `index` the keyboard (dokar3's `focusChip`).
    pub fn focus_chip(&self, index: i32) {
        if let Some(c) = self.data.chips.peek().get(index.max(0) as usize).filter(|_| index >= 0) {
            c.chip_impl().data.focus.request_focus();
        }
    }

    /// Takes the keyboard from the chip at `index` (dokar3's `clearChipFocus`).
    pub fn clear_chip_focus(&self, index: i32) {
        if let Some(c) = self.data.chips.peek().get(index.max(0) as usize).filter(|_| index >= 0) {
            c.chip_impl().data.focus.free_focus();
        }
    }

    /// Gives the text after the chips the keyboard (dokar3's `focusTextField`).
    pub fn focus_text_field(&self) {
        self.data.focus.text_field.request_focus();
    }

    /// Takes the keyboard from the text (dokar3's `clearTextFieldFocus`).
    pub fn clear_text_field_focus(&self) {
        self.data.focus.text_field.free_focus();
    }
}

/// A chip field's state, kept across compositions, its chips the ones given at first (dokar3's
/// `rememberChipTextFieldState`).
///
/// Kotlin: `rememberChipTextFieldState(chips: List<T> = emptyList()): ChipTextFieldState<T>`
#[kompozable]
pub fn remember_chip_text_field_state<T: Chip + Clone + 'static>(
    #[default(Vec::new())] chips: Vec<T>,
) -> ChipTextFieldState<T> {
    remember(move || ChipTextFieldState::new(chips))
}

// ---- ChipStyle -----------------------------------------------------------------------------------------------------

/// How chips look (dokar3's `ChipStyle`): their shape, caret, border, text and background, focused, not focused and
/// disabled.
#[derive(Clone)]
pub struct ChipStyle {
    pub shape: Arc<dyn Shape>,
    pub cursor_color: Color,
    pub focused_border_width: Dp,
    pub unfocused_border_width: Dp,
    pub disabled_border_width: Dp,
    pub focused_border_color: Color,
    pub unfocused_border_color: Color,
    pub disabled_border_color: Color,
    pub focused_text_color: Color,
    pub unfocused_text_color: Color,
    pub disabled_text_color: Color,
    pub focused_background_color: Color,
    pub unfocused_background_color: Color,
    pub disabled_background_color: Color,
}

/// `color` at `alpha` (Kotlin's `color.copy(alpha = …)`).
pub(crate) fn with_alpha(color: Color, alpha: f32) -> Color {
    named_args!(color.copy(alpha = alpha))
}

/// dokar3's `ChipTextFieldDefaults`.
#[derive(Clone, Copy, Debug)]
pub struct ChipTextFieldDefaults;

#[named]
impl ChipTextFieldDefaults {
    /// The chips' style (dokar3's `ChipTextFieldDefaults.chipStyle(…)`): Material 3's by default — the theme's small
    /// shape, a primary caret, outline borders 1 dp wide, on-surface text, no background; a focused color given goes
    /// for the unfocused one too (and the disabled one at 38%), as dokar3's defaults do.
    ///
    /// Kotlin: `chipStyle(shape: Shape = MaterialTheme.shapes.small, cursorColor: Color = …, focusedBorderWidth: Dp = 1.dp, …): ChipStyle`
    #[track_caller]
    pub fn chip_style(
        &self,
        #[default(None)] shape: Option<Arc<dyn Shape>>,
        #[default(None)] cursor_color: Option<Color>,
        #[default(None)] focused_border_width: Option<Dp>,
        #[default(None)] unfocused_border_width: Option<Dp>,
        #[default(None)] disabled_border_width: Option<Dp>,
        #[default(None)] focused_border_color: Option<Color>,
        #[default(None)] unfocused_border_color: Option<Color>,
        #[default(None)] disabled_border_color: Option<Color>,
        #[default(None)] focused_text_color: Option<Color>,
        #[default(None)] unfocused_text_color: Option<Color>,
        #[default(None)] disabled_text_color: Option<Color>,
        #[default(None)] focused_background_color: Option<Color>,
        #[default(None)] unfocused_background_color: Option<Color>,
        #[default(None)] disabled_background_color: Option<Color>,
    ) -> ChipStyle {
        let mut s = default_chip_style();
        if let Some(v) = shape {
            s.shape = v;
        }
        if let Some(v) = cursor_color {
            s.cursor_color = v;
        }
        if let Some(v) = focused_border_width {
            s.focused_border_width = v;
        }
        if let Some(v) = unfocused_border_width {
            s.unfocused_border_width = v;
        }
        if let Some(v) = disabled_border_width {
            s.disabled_border_width = v;
        }
        if let Some(v) = focused_border_color {
            (s.focused_border_color, s.unfocused_border_color, s.disabled_border_color) = (v, v, with_alpha(v, 0.38));
        }
        if let Some(v) = unfocused_border_color {
            s.unfocused_border_color = v;
        }
        if let Some(v) = disabled_border_color {
            s.disabled_border_color = v;
        }
        if let Some(v) = focused_text_color {
            (s.focused_text_color, s.unfocused_text_color, s.disabled_text_color) = (v, v, with_alpha(v, 0.38));
        }
        if let Some(v) = unfocused_text_color {
            s.unfocused_text_color = v;
        }
        if let Some(v) = disabled_text_color {
            s.disabled_text_color = v;
        }
        if let Some(v) = focused_background_color {
            (s.focused_background_color, s.unfocused_background_color, s.disabled_background_color) = (v, v, v);
        }
        if let Some(v) = unfocused_background_color {
            s.unfocused_background_color = v;
        }
        if let Some(v) = disabled_background_color {
            s.disabled_background_color = v;
        }
        s
    }
}

/// Material 3's chip style: the theme's small shape, a primary caret, outline borders, on-surface text, no background.
pub(crate) fn default_chip_style() -> ChipStyle {
    let cs = MaterialTheme::color_scheme();
    ChipStyle {
        shape: Arc::new(RoundedCornerShape(CornerSize::dp(Dp(8.0)))),
        cursor_color: cs.primary,
        focused_border_width: Dp(1.0),
        unfocused_border_width: Dp(1.0),
        disabled_border_width: Dp(1.0),
        focused_border_color: cs.outline,
        unfocused_border_color: cs.outline,
        disabled_border_color: with_alpha(cs.outline, 0.38),
        focused_text_color: cs.on_surface,
        unfocused_text_color: cs.on_surface,
        disabled_text_color: with_alpha(cs.on_surface, 0.38),
        focused_background_color: Color::Transparent,
        unfocused_background_color: Color::Transparent,
        disabled_background_color: Color::Transparent,
    }
}

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        BasicChipTextField, Chip, ChipImpl, ChipStyle, ChipTextField, ChipTextFieldDefaults, ChipTextFieldState,
        CloseButton, OutlinedChipTextField, remember_chip_text_field_state,
    };
}
