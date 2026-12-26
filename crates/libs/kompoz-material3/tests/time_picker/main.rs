//! Material's time pickers as Compose's material3 (1.6.0-alpha01) has them, with Compose for desktop's actuals:
//! the time picker tests, Compose's behaviour (the state and what is typed, 12-
//! and 24-hour clocks, the input's validity and errors, the colors, the layouts for the window, the dial's keys,
//! semantics and descriptions, the texts of the platform's language, the dialog and its defaults), and the M15
//! samples of TimePickerSamples.kt.
//!
//! The pickers take their texts from the platform's language: the tests that write Turkish texts provide Turkish
//! (`LocalStrings`), whose texts they assert. The tests assert M15's behaviour and values.
//!
//! One test binary, its tests by topic in the modules below (the clock dial, the inputs, the state, the colors and
//! the language, the dialog, the samples), their helpers in `helpers`.

#![allow(non_snake_case, non_upper_case_globals)]

#[path = "../../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

mod clock_dial;
mod colors_and_language;
mod dialog;
mod helpers;
mod input;
mod samples;
mod state;

use clock_dial::*;
use colors_and_language::*;
use dialog::*;
use helpers::*;
// (the pickers' own, over `common`'s of the same names: the dial's animations and the auto switch's delay settled)
use helpers::{key, settle};
use input::*;
use samples::*;
use state::*;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material_icons_extended::Icons;
use kompoz_material3::prelude::*;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::{Key, KeyModifiers, PointerType};
use kompoz_ui::platform::{HapticFeedbackType, PlatformCallbacks};
use kompoz_ui::semantics::{Role, SemanticsProperties};
use kompoz_ui::strings::{LocalStrings, Strings};
use kompoz_ui::{Alignment, Modifier};
use std::cell::RefCell;
use std::rc::Rc;

tests!(
    time_picker_dial_picks_hours_then_minutes,
    time_picker_lays_out_side_by_side_in_landscape,
    time_picker_twelve_hour_clock,
    time_input_types_hours_and_minutes,
    time_picker_dialog_switches_modes_and_confirms,
    time_picker_states_hold_the_time_and_what_is_typed,
    time_picker_states_take_the_locales_clock_and_are_saved,
    time_picker_colors_come_from_the_scheme_and_copy_what_is_given,
    time_picker_layout_and_dial_size_follow_the_window,
    time_picker_parts_tell_accessibility_what_they_are,
    dial_numbers_take_keys_out_of_touch_mode,
    time_input_on_a_twelve_hour_clock_moves_on_and_flags_errors,
    time_pickers_follow_the_platforms_language_live,
    time_picker_dialog_lays_out_and_has_its_defaults,
    time_picker_sample,
    time_input_sample,
    time_picker_switchable_sample,
    time_picker_states_save_the_selection_and_hold_twelve_hour_halves,
    time_picker_vibrant_defaults_and_shapes,
    time_scroll_follows_and_sets_the_time,
    vibrant_time_picker_dialog_and_scroll_mode,
    scroll_field_goes_round_its_options,
);
