//! The chip fields themselves: [`ChipTextField`], [`OutlinedChipTextField`], [`BasicChipTextField`] and a chip's
//! [`CloseButton`] (the C++ Kompoz's chip_text_field.cpp).

use crate::{Chip, ChipFieldFocus, ChipImpl, ChipStyle, ChipTextFieldState, default_chip_style};
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::KeyboardActionScope;
use kompoz_graphics::{CircleShape, Dp, Shape, SolidColor};
use kompoz_material_icons_core::Icons;
use kompoz_material3::{
    LocalTextStyle, MaterialTheme, OutlinedTextField, OutlinedTextFieldDefaults, Text, TextField, TextFieldColors,
    TextFieldDefaults, TextFieldInnerDecorator, TextFieldLabel, TextFieldLabelPosition, TextFieldSlot, VectorIcon,
};
use kompoz_runtime::{SideEffect, key, kompozable, kompozable_block, remember, remember_updated_state};
use kompoz_text::TextStyle;
use kompoz_ui::focus::FocusState;
use kompoz_ui::input::{Key, KeyEventType};
use kompoz_ui::layout::{GraphicsLayerScope, Measurable, MeasureScope, measure_policy};
use kompoz_ui::platform::{ImeAction, LocalDensity};
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::text::remember_text_measurer;
use kompoz_ui::{Alignment, Constraints, Layout, Modifier};
use std::rc::Rc;
use std::sync::Arc;

/// The text typed after the chips goes on their last line if this much is left of it.
#[allow(non_upper_case_globals)]
const MinTextWidth: Dp = Dp(64.0);

/// A chip's button that removes it (dokar3's `CloseButton(state, chip)`): a small ×, said as
/// [`Strings`](kompoz_ui::strings::Strings)' `remove`. A chip's trailing icon by default.
///
/// Kotlin: `CloseButton(state: ChipTextFieldState<T>, chip: T)`
#[kompozable]
pub fn CloseButton<T: Chip + Clone + 'static>(state: ChipTextFieldState<T>, chip: T) {
    ChipCloseButton(Rc::new(move || state.remove_chip(&chip)), true);
}

#[kompozable]
fn ChipCloseButton(remove: Rc<dyn Fn()>, enabled: bool) {
    let description = LocalStrings.current().remove.clone();
    Box(
        modifier = Modifier.size(Dp(24.0)).clip(CircleShape).clickable(enabled = enabled, on_click = move || remove()),
        content_alignment = Alignment::Center,
        content =
            move || VectorIcon(Icons::Filled::Close(), Some(description.clone()), modifier = Modifier.size(Dp(16.0))),
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Basic,
    Filled,
    Outlined,
}

/// What a chip field draws and does, whatever its chips' type (their typed parts reached by index).
#[derive(Clone)]
struct Options {
    focus: Rc<ChipFieldFocus>,
    chips: Vec<ChipImpl>,
    remove_at: Rc<dyn Fn(usize)>,
    /// on_submit: true, a chip was added.
    submit: Rc<dyn Fn(String) -> bool>,
    chip_leading_icon: Option<Rc<dyn Fn(usize)>>,
    /// None: the CloseButton.
    chip_trailing_icon: Option<Rc<dyn Fn(usize)>>,
    on_chip_click: Option<Rc<dyn Fn(usize)>>,
    on_chip_long_click: Option<Rc<dyn Fn(usize)>>,
    enabled: bool,
    read_only: bool,
    read_only_chips: bool,
    chip_vertical_spacing: Dp,
    chip_horizontal_spacing: Dp,
    chip_style: Option<ChipStyle>,
    content_padding: Option<PaddingValues>,
    inner_modifier: Modifier,
    decoration_box: Option<Rc<dyn Fn(&dyn Fn())>>,
    is_error: bool,
    keyboard_options: KeyboardOptions,
    text_style: TextStyle,
    label: Option<TextFieldLabel>,
    placeholder: Option<TextFieldSlot>,
    leading_icon: Option<TextFieldSlot>,
    trailing_icon: Option<TextFieldSlot>,
    interaction_source: Option<MutableInteractionSource>,
    shape: Option<Arc<dyn Shape>>,
    colors: Option<TextFieldColors>,
}

/// One chip: its text (edited where it is, unless read-only), its icons, its border.
#[kompozable]
fn ChipView(o: Options, i: usize, chip: ChipImpl, style: ChipStyle) {
    let index = i as i32;
    let focus = o.focus.clone();
    let focused = focus.focused_chip.get() == index;
    let enabled = o.enabled;
    let pick = |d: kompoz_graphics::Color, f, u| {
        if !enabled {
            d
        } else if focused {
            f
        } else {
            u
        }
    };
    let border = pick(style.disabled_border_color, style.focused_border_color, style.unfocused_border_color);
    let background =
        pick(style.disabled_background_color, style.focused_background_color, style.unfocused_background_color);
    let text_color = pick(style.disabled_text_color, style.focused_text_color, style.unfocused_text_color);
    let width = if !enabled {
        style.disabled_border_width
    } else if focused {
        style.focused_border_width
    } else {
        style.unfocused_border_width
    };
    let shape = style.shape.clone();
    let mut m = Modifier
        .height_in(min = Dp(32.0))
        .border(width, border, shape.clone())
        .background(background, shape.clone())
        .graphics_layer_block({
            let shape = shape.clone();
            move |l: &mut GraphicsLayerScope| {
                l.shape = shape.clone();
                l.clip = true;
            }
        });
    if o.on_chip_click.is_some() || o.on_chip_long_click.is_some() {
        let (click, long) = (o.on_chip_click.clone(), o.on_chip_long_click.clone());
        let on_long: Option<Rc<dyn Fn()>> = long.map(|l| Rc::new(move || l(i)) as Rc<dyn Fn()>);
        m = m.combined_clickable(
            enabled = enabled,
            on_long_click = on_long,
            on_click = move || {
                if let Some(c) = &click {
                    c(i)
                }
            },
        );
    }
    let has_trailing = true;
    let start = if o.chip_leading_icon.is_some() { Dp(4.0) } else { Dp(8.0) };
    let end = if has_trailing { Dp(4.0) } else { Dp(8.0) };
    let look = MaterialTheme::typography().body_medium.merge(&TextStyle { color: text_color, ..TextStyle::Default });
    let measurer = remember_text_measurer();
    let density = LocalDensity.current();
    Row(
        modifier = m.padding_sides(start = start, end = end),
        vertical_alignment = Alignment::CenterVertically,
        content = move || {
            if let Some(icon) = &o.chip_leading_icon {
                let icon = icon.clone();
                Box(modifier = Modifier.padding_sides(end = Dp(4.0)), content = move || icon(i));
            }
            let label = chip.data.text.get();
            if o.read_only_chips || !enabled {
                Text(label.clone(), style = look.clone());
            } else {
                // Edited where it is: as wide as its text and the caret.
                let shown = if label.is_empty() { " ".to_string() } else { label.clone() };
                let px = measurer.measure(shown, look.clone()).size().width as f32 + 2.0;
                let w = Dp((px / density.density).ceil());
                let (data, focus, chips, remove) =
                    (chip.data.clone(), o.focus.clone(), o.chips.clone(), o.remove_at.clone());
                let (next_chips, next_focus) = (o.chips.clone(), o.focus.clone());
                let (focus_changed, typed) = (o.focus.clone(), chip.data.clone());
                BasicTextFieldString(
                    label.clone(),
                    move |v: String| typed.text.set(v),
                    modifier = Modifier
                        .width(w)
                        .focus_requester(&data.focus)
                        .on_focus_changed(move |s: FocusState| {
                            if s.has_focus() {
                                // (its text inside has it)
                                focus_changed.focused_chip.set(index);
                            } else if focus_changed.focused_chip.peek() == index {
                                focus_changed.focused_chip.set(-1);
                            }
                        })
                        .on_preview_key_event(move |e| {
                            // Emptied: Backspace removes it, the keyboard going to the one before (or the text).
                            if e.r#type != KeyEventType::KeyDown
                                || e.key != Key::Backspace
                                || !data.text.peek().is_empty()
                            {
                                return false;
                            }
                            if i > 0 {
                                chips[i - 1].data.focus.request_focus();
                            } else {
                                focus.text_field.request_focus();
                            }
                            remove(i);
                            true
                        }),
                    single_line = true,
                    text_style = look.clone(),
                    cursor_brush = SolidColor(style.cursor_color),
                    keyboard_options = KeyboardOptions { ime_action: ImeAction::Done, ..KeyboardOptions::Default },
                    // (on to the next chip, or the text)
                    keyboard_actions = KeyboardActions {
                        on_done: Some(Rc::new(move |_: &dyn KeyboardActionScope| {
                            if let Some(next) = next_chips.get(i + 1) {
                                next.data.focus.request_focus();
                            } else {
                                next_focus.text_field.request_focus();
                            }
                        })),
                        ..KeyboardActions::Default
                    },
                );
            }
            match &o.chip_trailing_icon {
                Some(icon) => icon(i),
                None => {
                    let remove = o.remove_at.clone();
                    ChipCloseButton(Rc::new(move || remove(i)), enabled && !o.read_only);
                }
            }
        },
    );
}

/// The chips, and the text field last: the chips along lines (wrapping), the text on the last one's line if there is
/// room for it, else a line of its own, as wide as what is left.
#[track_caller]
fn ChipsArea(o: Options, style: ChipStyle, inner_text_field: &dyn Fn(), padding: PaddingValues) {
    chips_area(o, style, inner_text_field, padding);
}

#[track_caller]
fn chips_area(o: Options, style: ChipStyle, inner_text_field: &dyn Fn(), padding: PaddingValues) {
    kompozable_block!({
        let (horizontal, vertical) = (o.chip_horizontal_spacing, o.chip_vertical_spacing);
        let chips = o.chips.clone();
        Layout(
            modifier = Modifier.padding_values(padding).then(o.inner_modifier.clone()),
            content = || {
                for (i, chip) in chips.iter().enumerate() {
                    let (o, chip, style) = (o.clone(), chip.clone(), style.clone());
                    key(&(Rc::as_ptr(&chip.data) as usize), move || ChipView(o, i, chip, style));
                }
                Box(content = || inner_text_field());
            },
            measure_policy =
                measure_policy(move |scope: &MeasureScope, children: &[&dyn Measurable], c: Constraints| {
                    let (h, v) = (scope.round_to_px(horizontal), scope.round_to_px(vertical));
                    let min_text = scope.round_to_px(MinTextWidth);
                    let max_width = if c.has_bounded_width() {
                        c.max_width
                    } else if kompoz_ui::layout::asking_content_needs() {
                        // (stage 19: asked what a content needs — a window's least size — its chips wrap: its
                        // widest chip, or what is typed's least room)
                        children.iter().map(|m| m.min_intrinsic_width(Constraints::Infinity)).fold(min_text, i32::max)
                    } else {
                        scope.round_to_px(Dp(480.0))
                    };
                    let mut items = Vec::new();
                    let mut line_heights = vec![0];
                    let mut x = 0;
                    for (i, child) in children.iter().enumerate() {
                        let text = i + 1 == children.len();
                        let p = if text {
                            let mut left = max_width - x;
                            if x > 0 && left < min_text {
                                line_heights.push(0);
                                x = 0;
                                left = max_width;
                            }
                            child.measure(Constraints::new(left.max(0), left.max(0), 0, Constraints::Infinity))
                        } else {
                            let p = child.measure(Constraints::new(0, max_width, 0, Constraints::Infinity));
                            if x > 0 && x + p.width() > max_width {
                                line_heights.push(0);
                                x = 0;
                            }
                            p
                        };
                        let line = line_heights.len() - 1;
                        line_heights[line] = line_heights[line].max(p.height());
                        let w = p.width();
                        items.push((p, x, line));
                        x += w + h;
                    }
                    let mut tops = vec![0; line_heights.len()];
                    let mut height = 0;
                    for (l, lh) in line_heights.iter().enumerate() {
                        tops[l] = height;
                        height += lh + if l + 1 < line_heights.len() { v } else { 0 };
                    }
                    let width = max_width.clamp(c.min_width, c.max_width);
                    let height = height.clamp(c.min_height, c.max_height);
                    scope.layout(width, height, move |p| {
                        // (each centered in its line)
                        for (placeable, x, line) in &items {
                            p.place(placeable, *x, tops[*line] + (line_heights[*line] - placeable.height()) / 2);
                        }
                    })
                }),
        );
    });
}

/// The field around the chips, whatever its kind: what is typed, kept or the caller's.
#[kompozable]
fn ChipField(
    kind: Kind,
    value: Option<String>,
    on_value_change: Option<Rc<dyn Fn(String)>>,
    modifier: Modifier,
    o: Options,
) {
    let field = remember(|| TextFieldState::new(""));
    // The caller's text (value, on_value_change) shown as it is; each edit told.
    if let Some(v) = &value {
        let (field, v) = (field.clone(), v.clone());
        SideEffect(move || {
            if field.text() != v {
                field.set_text_and_place_cursor_at_end(&v);
            }
        });
    }
    let changed = remember_updated_state!(on_value_change.clone());
    let told = changed.clone();
    let input = InputTransformation.by_value(move |_current, proposed| {
        if let Some(tell) = told.value() {
            tell(proposed.clone());
        }
        proposed
    });
    let style = o.chip_style.clone().unwrap_or_else(default_chip_style);
    // Enter (Done): what was typed becomes a chip, if on_submit makes one; the text is cleared. (The field's text as
    // last edited: an input method's commit and its Enter may come in one frame.)
    let (typed, submit, cleared) = (field.clone(), o.submit.clone(), changed.clone());
    let on_keyboard_action: Rc<dyn KeyboardActionHandler> = Rc::new(move |_: &dyn Fn()| {
        let text = typed.text();
        if text.is_empty() {
            return;
        }
        if submit(text) {
            typed.set_text_and_place_cursor_at_end("");
            if let Some(tell) = cleared.value() {
                tell(String::new());
            }
        }
    });
    // The field itself (not a chip's text inside it) focused: its state's text field focused; Backspace with nothing
    // typed removes the last chip. (On the field's own modifier: a key goes down to the focused field through it.)
    let (focused, keys, requester) = (o.focus.clone(), o.focus.clone(), o.focus.clone());
    let (count, remove_last, empty) = (o.chips.len(), o.remove_at.clone(), field.clone());
    let modifier = modifier
        .focus_requester(&requester.text_field)
        .on_focus_changed(move |s: FocusState| focused.text_field_focused.set(s.is_focused()))
        .on_preview_key_event(move |e| {
            if e.r#type != KeyEventType::KeyDown || e.key != Key::Backspace || count == 0 {
                return false;
            }
            if !keys.text_field_focused.peek() || !empty.text().is_empty() {
                return false;
            }
            remove_last(count - 1);
            true
        });
    let has_chips = !o.chips.is_empty();
    // (the label up and the placeholder gone over the chips: each frame's own position, always minimized)
    let label_position = if kind == Kind::Outlined {
        TextFieldLabelPosition::cutout(has_chips, Alignment::Start, Alignment::Start)
    } else {
        TextFieldLabelPosition::inside(has_chips, Alignment::Start, Alignment::Start)
    };
    let placeholder = if has_chips { None } else { o.placeholder.clone() };
    let keyboard_options = KeyboardOptions { ime_action: ImeAction::Done, ..o.keyboard_options.clone() };
    let (area_o, area_style) = (o.clone(), style.clone());
    let given = o.content_padding.clone();
    let area: Rc<dyn Fn(&dyn Fn(), PaddingValues)> = Rc::new(move |inner: &dyn Fn(), padding: PaddingValues| {
        ChipsArea(area_o.clone(), area_style.clone(), inner, padding);
    });
    if kind == Kind::Basic {
        let (area, box_) = (area.clone(), o.decoration_box.clone());
        let padding = given.unwrap_or(PaddingValues::Zero);
        let decorator: Rc<dyn TextFieldDecorator> = Rc::new(move |inner: &dyn Fn()| {
            let pad = padding.clone();
            let shown = || area(inner, pad.clone());
            match &box_ {
                Some(b) => b(&shown),
                None => shown(),
            }
        });
        BasicTextField(
            field.clone(),
            modifier = modifier,
            enabled = o.enabled,
            read_only = o.read_only,
            text_style = o.text_style.clone(),
            input_transformation = Some(input),
            keyboard_options = keyboard_options,
            on_keyboard_action = Some(on_keyboard_action),
            line_limits = TextFieldLineLimits::SingleLine,
            interaction_source = o.interaction_source.clone(),
            decorator = Some(decorator),
        );
        return;
    }
    // In a Material frame: the chips where its text goes (its own padding around them, or the one given).
    let inner: TextFieldInnerDecorator = {
        let area = area.clone();
        Rc::new(move |inner_text_field: &dyn Fn()| area(inner_text_field, PaddingValues::Zero))
    };
    if kind == Kind::Outlined {
        OutlinedTextField(
            field.clone(),
            modifier = modifier,
            enabled = o.enabled,
            read_only = o.read_only,
            text_style = o.text_style.clone(),
            label_position = label_position,
            label = o.label.clone(),
            placeholder = placeholder,
            leading_icon = o.leading_icon.clone(),
            trailing_icon = o.trailing_icon.clone(),
            is_error = o.is_error,
            input_transformation = Some(input),
            keyboard_options = keyboard_options,
            on_keyboard_action = Some(on_keyboard_action),
            line_limits = TextFieldLineLimits::SingleLine,
            shape = o.shape.clone().unwrap_or_else(OutlinedTextFieldDefaults::shape),
            colors = o.colors.unwrap_or_else(|| OutlinedTextFieldDefaults.colors()),
            content_padding = given,
            interaction_source = o.interaction_source.clone(),
            inner_decorator = Some(inner),
        );
    } else {
        TextField(
            field.clone(),
            modifier = modifier,
            enabled = o.enabled,
            read_only = o.read_only,
            text_style = o.text_style.clone(),
            label_position = label_position,
            label = o.label.clone(),
            placeholder = placeholder,
            leading_icon = o.leading_icon.clone(),
            trailing_icon = o.trailing_icon.clone(),
            is_error = o.is_error,
            input_transformation = Some(input),
            keyboard_options = keyboard_options,
            on_keyboard_action = Some(on_keyboard_action),
            line_limits = TextFieldLineLimits::SingleLine,
            shape = o.shape.clone().unwrap_or_else(TextFieldDefaults::shape),
            colors = o.colors.unwrap_or_else(|| TextFieldDefaults.colors()),
            content_padding = given,
            interaction_source = o.interaction_source.clone(),
            inner_decorator = Some(inner),
        );
    }
}

/// The options of a field of `state`'s chips, its typed parts reached by index.
fn options<T: Chip + Clone + 'static>(
    state: &ChipTextFieldState<T>,
    on_submit: Rc<dyn Fn(String) -> Option<T>>,
    chip_leading_icon: Option<Rc<dyn Fn(T)>>,
    chip_trailing_icon: Option<Rc<dyn Fn(T)>>,
    on_chip_click: Option<Rc<dyn Fn(T)>>,
    on_chip_long_click: Option<Rc<dyn Fn(T)>>,
) -> (Vec<ChipImpl>, Rc<dyn Fn(usize)>, Rc<dyn Fn(String) -> bool>, [Option<Rc<dyn Fn(usize)>>; 4]) {
    let chips: Vec<ChipImpl> = state.chips().iter().map(|c| c.chip_impl().clone()).collect();
    let s = state.clone();
    let remove_at: Rc<dyn Fn(usize)> = Rc::new(move |i| {
        if let Some(c) = s.data.chips.peek().get(i) {
            s.remove_chip(c);
        }
    });
    let s = state.clone();
    let submit: Rc<dyn Fn(String) -> bool> = Rc::new(move |text| match on_submit(text) {
        Some(chip) => {
            s.add_chip(chip);
            true
        }
        None => false,
    });
    let by_index = |f: Option<Rc<dyn Fn(T)>>| {
        f.map(|f| {
            let s = state.clone();
            Rc::new(move |i: usize| {
                if let Some(c) = s.data.chips.peek().get(i) {
                    f(c.clone())
                }
            }) as Rc<dyn Fn(usize)>
        })
    };
    (
        chips,
        remove_at,
        submit,
        [
            by_index(chip_leading_icon),
            by_index(chip_trailing_icon),
            by_index(on_chip_click),
            by_index(on_chip_long_click),
        ],
    )
}

/// A filled text field turning what is typed into chips (dokar3's `ChipTextField`): see the [crate]'s docs. `value`
/// and `on_value_change` the text typed (the caller's; `None`: the field's own); `on_submit` makes a chip of it, or
/// none. The frame's parameters as [`TextField`]'s (`colors`, `shape` `None`: its defaults; `content_padding` the
/// chips' room, `None`: the field's own).
///
/// Kotlin: `ChipTextField(state: ChipTextFieldState<T>, onSubmit: (value: String) -> T?, modifier: Modifier = Modifier)`
#[kompozable]
pub fn ChipTextField<T: Chip + Clone + 'static>(
    state: ChipTextFieldState<T>,
    on_submit: impl Fn(String) -> Option<T> + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] value: Option<String>,
    #[default(None)] on_value_change: Option<Rc<dyn Fn(String)>>,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(None)] read_only_chips: Option<bool>,
    #[default(false)] is_error: bool,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(None)] chip_style: Option<ChipStyle>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(None)] label: Option<TextFieldLabel>,
    #[default(None)] placeholder: Option<TextFieldSlot>,
    #[default(None)] leading_icon: Option<TextFieldSlot>,
    #[default(None)] trailing_icon: Option<TextFieldSlot>,
    #[default(Dp(4.0))] chip_vertical_spacing: Dp,
    #[default(Dp(4.0))] chip_horizontal_spacing: Dp,
    #[default(None)] chip_leading_icon: Option<Rc<dyn Fn(T)>>,
    #[default(None)] chip_trailing_icon: Option<Rc<dyn Fn(T)>>,
    #[default(None)] on_chip_click: Option<Rc<dyn Fn(T)>>,
    #[default(None)] on_chip_long_click: Option<Rc<dyn Fn(T)>>,
    #[default(None)] colors: Option<TextFieldColors>,
    #[default(None)] shape: Option<Arc<dyn Shape>>,
    #[default(None)] content_padding: Option<PaddingValues>,
) {
    let (chips, remove_at, submit, [lead, trail, click, long]) =
        options(&state, Rc::new(on_submit), chip_leading_icon, chip_trailing_icon, on_chip_click, on_chip_long_click);
    let o = Options {
        focus: state.data.focus.clone(),
        chips,
        remove_at,
        submit,
        chip_leading_icon: lead,
        chip_trailing_icon: trail,
        on_chip_click: click,
        on_chip_long_click: long,
        enabled,
        read_only,
        read_only_chips: read_only_chips.unwrap_or(read_only),
        chip_vertical_spacing,
        chip_horizontal_spacing,
        chip_style,
        content_padding,
        inner_modifier: Modifier,
        decoration_box: None,
        is_error,
        keyboard_options,
        text_style,
        label,
        placeholder,
        leading_icon,
        trailing_icon,
        interaction_source,
        shape,
        colors,
    };
    ChipField(Kind::Filled, value, on_value_change, modifier, o);
}

/// An outlined text field turning what is typed into chips (dokar3's `OutlinedChipTextField`): [`ChipTextField`] in
/// [`OutlinedTextField`]'s frame.
///
/// Kotlin: `OutlinedChipTextField(state: ChipTextFieldState<T>, onSubmit: (value: String) -> T?, modifier: Modifier = Modifier)`
#[kompozable]
pub fn OutlinedChipTextField<T: Chip + Clone + 'static>(
    state: ChipTextFieldState<T>,
    on_submit: impl Fn(String) -> Option<T> + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] value: Option<String>,
    #[default(None)] on_value_change: Option<Rc<dyn Fn(String)>>,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(None)] read_only_chips: Option<bool>,
    #[default(false)] is_error: bool,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(None)] chip_style: Option<ChipStyle>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(None)] label: Option<TextFieldLabel>,
    #[default(None)] placeholder: Option<TextFieldSlot>,
    #[default(None)] leading_icon: Option<TextFieldSlot>,
    #[default(None)] trailing_icon: Option<TextFieldSlot>,
    #[default(Dp(4.0))] chip_vertical_spacing: Dp,
    #[default(Dp(4.0))] chip_horizontal_spacing: Dp,
    #[default(None)] chip_leading_icon: Option<Rc<dyn Fn(T)>>,
    #[default(None)] chip_trailing_icon: Option<Rc<dyn Fn(T)>>,
    #[default(None)] on_chip_click: Option<Rc<dyn Fn(T)>>,
    #[default(None)] on_chip_long_click: Option<Rc<dyn Fn(T)>>,
    #[default(None)] colors: Option<TextFieldColors>,
    #[default(None)] shape: Option<Arc<dyn Shape>>,
    #[default(None)] content_padding: Option<PaddingValues>,
) {
    let (chips, remove_at, submit, [lead, trail, click, long]) =
        options(&state, Rc::new(on_submit), chip_leading_icon, chip_trailing_icon, on_chip_click, on_chip_long_click);
    let o = Options {
        focus: state.data.focus.clone(),
        chips,
        remove_at,
        submit,
        chip_leading_icon: lead,
        chip_trailing_icon: trail,
        on_chip_click: click,
        on_chip_long_click: long,
        enabled,
        read_only,
        read_only_chips: read_only_chips.unwrap_or(read_only),
        chip_vertical_spacing,
        chip_horizontal_spacing,
        chip_style,
        content_padding,
        inner_modifier: Modifier,
        decoration_box: None,
        is_error,
        keyboard_options,
        text_style,
        label,
        placeholder,
        leading_icon,
        trailing_icon,
        interaction_source,
        shape,
        colors,
    };
    ChipField(Kind::Outlined, value, on_value_change, modifier, o);
}

/// A chip field with no frame of its own (dokar3's `BasicChipTextField`): the chips and the text in
/// `content_padding`, inside `inner_modifier`, `decoration_box` around them.
///
/// Kotlin: `BasicChipTextField(state: ChipTextFieldState<T>, onSubmit: (value: String) -> T?, modifier: Modifier = Modifier)`
#[kompozable]
pub fn BasicChipTextField<T: Chip + Clone + 'static>(
    state: ChipTextFieldState<T>,
    on_submit: impl Fn(String) -> Option<T> + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(Modifier)] inner_modifier: Modifier,
    #[default(None)] value: Option<String>,
    #[default(None)] on_value_change: Option<Rc<dyn Fn(String)>>,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(None)] read_only_chips: Option<bool>,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(TextStyle::Default)] text_style: TextStyle,
    #[default(None)] chip_style: Option<ChipStyle>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(Dp(4.0))] chip_vertical_spacing: Dp,
    #[default(Dp(4.0))] chip_horizontal_spacing: Dp,
    #[default(None)] chip_leading_icon: Option<Rc<dyn Fn(T)>>,
    #[default(None)] chip_trailing_icon: Option<Rc<dyn Fn(T)>>,
    #[default(None)] on_chip_click: Option<Rc<dyn Fn(T)>>,
    #[default(None)] on_chip_long_click: Option<Rc<dyn Fn(T)>>,
    #[default(None)] content_padding: Option<PaddingValues>,
    #[default(None)] decoration_box: Option<Rc<dyn Fn(&dyn Fn())>>,
) {
    let (chips, remove_at, submit, [lead, trail, click, long]) =
        options(&state, Rc::new(on_submit), chip_leading_icon, chip_trailing_icon, on_chip_click, on_chip_long_click);
    let o = Options {
        focus: state.data.focus.clone(),
        chips,
        remove_at,
        submit,
        chip_leading_icon: lead,
        chip_trailing_icon: trail,
        on_chip_click: click,
        on_chip_long_click: long,
        enabled,
        read_only,
        read_only_chips: read_only_chips.unwrap_or(read_only),
        chip_vertical_spacing,
        chip_horizontal_spacing,
        chip_style,
        content_padding,
        inner_modifier,
        decoration_box,
        is_error: false,
        keyboard_options,
        text_style,
        label: None,
        placeholder: None,
        leading_icon: None,
        trailing_icon: None,
        interaction_source,
        shape: None,
        colors: None,
    };
    ChipField(Kind::Basic, value, on_value_change, modifier, o);
}
