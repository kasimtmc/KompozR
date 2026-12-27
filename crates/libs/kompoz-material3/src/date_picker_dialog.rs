//! A dialog for a date picker, as Compose's DatePickerDialog.kt with material3 1.6.0-alpha01's Android actual
//! (DatePickerDialog.android.kt): the Material order of its buttons (the dismiss button before the confirm one,
//! across), Tab moving between them in that order — the platform-neutral one of Compose's actuals (Compose for
//! desktop's skiko actual composes them the other way, which its flipped flow row shows confirm first).
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/DatePickerDialog.android.kt` (Copyright 2023 The
//! Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use std::rc::Rc;
use std::sync::Arc;

use kompoz_foundation::prelude::*;
use kompoz_graphics::{Dp, LayoutDirection, Shape};
use kompoz_runtime::{kompozable, named_args};
use kompoz_ui::focus::FocusDirection;
use kompoz_ui::input::KeyEvent;
use kompoz_ui::platform::{LocalFocusManager, LocalLayoutDirection};
use kompoz_ui::window::DialogProperties;
use kompoz_ui::{Alignment, Modifier};

use crate::alert_dialog::{AlertDialogFlowRow, BasicAlertDialog};
use crate::button::ButtonDefaults;
use crate::date_picker::{DatePickerColors, DatePickerDefaults};
use crate::interactive_component_size::LocalMinimumInteractiveComponentSize;
use crate::internal::keyboard_util::{is_shift_tab, is_tab};
use crate::internal::provide_content_color_text_style::ProvideContentColorTextStyle;
use crate::surface::Surface;
use crate::tokens::{DatePickerModalTokens, DialogTokens};

/// A dialog showing a date picker (Compose's `DatePickerDialog`; Android's actual): a [`BasicAlertDialog`] of a
/// surface exactly 360 dp wide and at most 568 dp tall in the picker's container color, `content` over the buttons
/// — `dismiss_button` (if any) then `confirm_button` across, at its end, in the dialog's action style (stacked, the
/// confirm button first). Tab goes from the content to the dismiss button, then the confirm button, as they show.
/// The content gives way to the buttons on a small screen. `on_dismiss_request` is called on back or a press
/// outside (not by the dismiss button).
///
/// Kotlin: `DatePickerDialog(onDismissRequest: () -> Unit, confirmButton: @Kompozable () -> Unit, modifier: Modifier = Modifier, dismissButton: @Kompozable (() -> Unit)? = null, shape: Shape = DatePickerDefaults.shape, tonalElevation: Dp = DatePickerDefaults.TonalElevation, colors: DatePickerColors = DatePickerDefaults.colors(), properties: DialogProperties = DialogProperties(usePlatformDefaultWidth = false), content: @Kompozable ColumnScope.() -> Unit)`
#[kompozable]
pub fn DatePickerDialog(
    on_dismiss_request: impl Fn() + 'static,
    confirm_button: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] dismiss_button: Option<Rc<dyn Fn()>>,
    #[default(DatePickerDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(DatePickerDefaults::TonalElevation)] tonal_elevation: Dp,
    #[default(DatePickerDefaults.colors())] colors: DatePickerColors,
    #[default(DialogProperties { use_platform_default_width: false, ..DialogProperties::default() })]
    properties: DialogProperties,
    content: impl Fn() + 'static,
) {
    let (confirm_button, content) = (Rc::new(confirm_button), Rc::new(content));
    BasicAlertDialog(
        on_dismiss_request = on_dismiss_request,
        modifier = named_args!(modifier.wrap_content_height()),
        properties = properties,
        content = move || {
            let (confirm_button, dismiss_button, content) =
                (confirm_button.clone(), dismiss_button.clone(), content.clone());
            Surface(
                modifier = named_args!(
                    Modifier
                        .required_width(DatePickerModalTokens::ContainerWidth)
                        .height_in(max = DatePickerModalTokens::ContainerHeight)
                ),
                shape = shape.clone(),
                color = colors.container_color,
                tonal_elevation = tonal_elevation,
                content = move || {
                    let (confirm_button, dismiss_button, content) =
                        (confirm_button.clone(), dismiss_button.clone(), content.clone());
                    Column(
                        vertical_arrangement = Arrangement::SpaceBetween,
                        content = move || {
                            let focus_manager = LocalFocusManager.current();
                            let is_rtl = LocalLayoutDirection.current() == LayoutDirection::Rtl;
                            // Wrap the content with a Box and Modifier.weight(1f) to ensure that any "confirm" and
                            // "dismiss" buttons are not pushed out of view when running on small screens, or when
                            // nesting a DateRangePicker. Fill is false to support collapsing the dialog's height
                            // when switching to input mode.
                            let content = content.clone();
                            Box(modifier = Modifier.weight_with(1.0, false), content = move || content());
                            // Buttons
                            let (confirm_button, dismiss_button) = (confirm_button.clone(), dismiss_button.clone());
                            Box(
                                modifier = Modifier.align(Alignment::End).padding_values(DialogButtonsPadding()),
                                content = move || {
                                    let (confirm_button, dismiss_button, focus_manager) =
                                        (confirm_button.clone(), dismiss_button.clone(), focus_manager.clone());
                                    ProvideContentColorTextStyle(
                                        DialogTokens::ActionLabelTextColor.value(),
                                        DialogTokens::ActionLabelTextFont.value(),
                                        move || {
                                            let interactive_size = LocalMinimumInteractiveComponentSize.current();
                                            let button_padding_from_mics = (if interactive_size.is_specified() {
                                                interactive_size
                                            } else {
                                                Dp(0.0)
                                            }) - ButtonDefaults::MinHeight();
                                            let cross_axis_spacing = Dp((DialogButtonsCrossAxisSpacing
                                                - button_padding_from_mics)
                                                .0
                                                .clamp(0.0, DialogButtonsCrossAxisSpacing.0));
                                            let (confirm_button, dismiss_button, focus_manager) =
                                                (confirm_button.clone(), dismiss_button.clone(), focus_manager.clone());
                                            AlertDialogFlowRow(
                                                DialogButtonsMainAxisSpacing,
                                                cross_axis_spacing,
                                                move || {
                                                    DialogButtons(
                                                        confirm_button.clone(),
                                                        dismiss_button.clone(),
                                                        focus_manager.clone(),
                                                        is_rtl,
                                                    );
                                                },
                                            );
                                        },
                                    );
                                },
                            );
                        },
                    );
                },
            );
        },
    );
}

/// The two buttons in their boxes (the body of Android's flow row): the confirm button first (the flipped flow row
/// shows it last across), each box moving Tab and Shift+Tab as the buttons show, the dismiss button before the
/// confirm one.
#[kompozable]
fn DialogButtons(
    confirm_button: Rc<dyn Fn()>,
    dismiss_button: Option<Rc<dyn Fn()>>,
    focus_manager: kompoz_ui::focus::FocusManager,
    is_rtl: bool,
) {
    // We need to change the focus order via tabbing since visually the dismiss button comes before the confirm
    // button.
    let has_dismiss = dismiss_button.is_some();
    let fm = focus_manager.clone();
    Box(
        modifier = Modifier.on_key_event(move |it: &KeyEvent| {
            if is_tab(it) {
                fm.move_focus(FocusDirection::Next);
                if has_dismiss {
                    // If focus landed on dismiss button, move focus forward again.
                    fm.move_focus(FocusDirection::Next);
                }
                return true;
            } else if is_shift_tab(it) {
                // If there's a dismiss button, move focus to it when going back from confirm button.
                if has_dismiss {
                    let to_dismiss = if is_rtl { FocusDirection::Right } else { FocusDirection::Left };
                    fm.move_focus(to_dismiss);
                    return true;
                }
            }
            false
        }),
        content = move || confirm_button(),
    );
    let fm = focus_manager;
    Box(
        modifier = Modifier.on_key_event(move |it: &KeyEvent| {
            let to_confirm = if is_rtl { FocusDirection::Left } else { FocusDirection::Right };
            if is_tab(it) {
                // Move to confirm button.
                let moved = fm.move_focus(to_confirm);
                if !moved {
                    // If didn't move, confirm button is not enabled, so move focus along.
                    fm.move_focus(FocusDirection::Next);
                }
                return true;
            } else if is_shift_tab(it) {
                // Move up from the confirm button to make sure we move back to last date of the month.
                fm.move_focus(to_confirm);
                fm.move_focus(FocusDirection::Previous);
                return true;
            }
            false
        }),
        content = move || {
            if let Some(dismiss_button) = &dismiss_button {
                dismiss_button();
            }
        },
    );
}

/// Compose's private `DialogButtonsPadding`: 8 dp below, 6 dp at the end.
fn DialogButtonsPadding() -> PaddingValues {
    PaddingValues::new(Dp(0.0), Dp(0.0), Dp(6.0), Dp(8.0))
}

const DialogButtonsMainAxisSpacing: Dp = Dp(8.0);
const DialogButtonsCrossAxisSpacing: Dp = Dp(8.0);
