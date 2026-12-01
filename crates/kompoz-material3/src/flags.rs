//! Material's feature flags, as Compose's ComposeMaterial3Flags.kt: behaviour fixes and features an app turns on or
//! off for the whole process (at its start, before composing), each at Compose's default.

use std::sync::atomic::{AtomicBool, Ordering};

static CHECKBOX_STYLING_FIX: AtomicBool = AtomicBool::new(false);
static SNACKBAR_STYLING_FIX: AtomicBool = AtomicBool::new(false);
static PRECISION_POINTER_COMPONENT_SIZING: AtomicBool = AtomicBool::new(false);
static ANCHORED_DRAGGABLE_STRICT_OFFSET_CHECK: AtomicBool = AtomicBool::new(true);
static ANCHORED_DRAGGABLE_INVALIDATION_FIX: AtomicBool = AtomicBool::new(true);
static BOTTOM_SHEET_PARTIALLY_EXPANDED_DETERMINISTIC: AtomicBool = AtomicBool::new(true);
static EXPRESSIVE_LIST_ITEM_HEIGHT_BASED_ON_TEXT_LINES_FIX: AtomicBool = AtomicBool::new(true);
static MODAL_BOTTOM_SHEET_STATE_RESTORATION_FIX: AtomicBool = AtomicBool::new(true);
static TAB_INDICATOR_OFFSET_NODE: AtomicBool = AtomicBool::new(true);
static UPDATED_TIMEPICKER_TOGGLE: AtomicBool = AtomicBool::new(true);

/// Material's process-wide flags (Compose's `object ComposeMaterial3Flags`): read
/// `ComposeMaterial3Flags::is_checkbox_styling_fix_enabled()`, set with `set_is_checkbox_styling_fix_enabled(true)`
/// (Kotlin: `ComposeMaterial3Flags.isCheckboxStylingFixEnabled = true`).
pub struct ComposeMaterial3Flags;

impl ComposeMaterial3Flags {
    /// The checkbox's corrected stroke and checkmark styling (off by default).
    pub fn is_checkbox_styling_fix_enabled() -> bool {
        CHECKBOX_STYLING_FIX.load(Ordering::Relaxed)
    }
    pub fn set_is_checkbox_styling_fix_enabled(enabled: bool) {
        CHECKBOX_STYLING_FIX.store(enabled, Ordering::Relaxed);
    }

    /// The snackbar's corrected text styling (off by default).
    pub fn is_snackbar_styling_fix_enabled() -> bool {
        SNACKBAR_STYLING_FIX.load(Ordering::Relaxed)
    }
    pub fn set_is_snackbar_styling_fix_enabled(enabled: bool) {
        SNACKBAR_STYLING_FIX.store(enabled, Ordering::Relaxed);
    }

    /// Components taking smaller sizes for a mouse and keyboard (off by default; see
    /// Compose's internal `shouldUsePrecisionPointerComponentSizing`).
    pub fn is_precision_pointer_component_sizing_enabled() -> bool {
        PRECISION_POINTER_COMPONENT_SIZING.load(Ordering::Relaxed)
    }
    pub fn set_is_precision_pointer_component_sizing_enabled(enabled: bool) {
        PRECISION_POINTER_COMPONENT_SIZING.store(enabled, Ordering::Relaxed);
    }

    /// The anchored-draggable components' strict check of their offset before it is set (on by default).
    pub fn is_anchored_draggable_components_strict_offset_check_enabled() -> bool {
        ANCHORED_DRAGGABLE_STRICT_OFFSET_CHECK.load(Ordering::Relaxed)
    }
    pub fn set_is_anchored_draggable_components_strict_offset_check_enabled(enabled: bool) {
        ANCHORED_DRAGGABLE_STRICT_OFFSET_CHECK.store(enabled, Ordering::Relaxed);
    }

    /// The anchored-draggable components' invalidation fix (on by default).
    pub fn is_anchored_draggable_components_invalidation_fix_enabled() -> bool {
        ANCHORED_DRAGGABLE_INVALIDATION_FIX.load(Ordering::Relaxed)
    }
    pub fn set_is_anchored_draggable_components_invalidation_fix_enabled(enabled: bool) {
        ANCHORED_DRAGGABLE_INVALIDATION_FIX.store(enabled, Ordering::Relaxed);
    }

    // (1.6 removed `isAnchoredDraggableComponentsAnchorRecoveryEnabled`: the anchor recovery is always on)

    /// A bottom sheet's partially expanded state staying where its anchors put it, whatever order its measures come
    /// in (on by default; Compose 1.6's `isBottomSheetPartiallyExpandedDeterministicEnabled`).
    pub fn is_bottom_sheet_partially_expanded_deterministic_enabled() -> bool {
        BOTTOM_SHEET_PARTIALLY_EXPANDED_DETERMINISTIC.load(Ordering::Relaxed)
    }
    pub fn set_is_bottom_sheet_partially_expanded_deterministic_enabled(enabled: bool) {
        BOTTOM_SHEET_PARTIALLY_EXPANDED_DETERMINISTIC.store(enabled, Ordering::Relaxed);
    }

    /// An expressive list item's height following how many lines its texts take (on by default; Compose 1.6's
    /// `isExpressiveListItemHeightBasedOnTextLinesFixEnabled`).
    pub fn is_expressive_list_item_height_based_on_text_lines_fix_enabled() -> bool {
        EXPRESSIVE_LIST_ITEM_HEIGHT_BASED_ON_TEXT_LINES_FIX.load(Ordering::Relaxed)
    }
    pub fn set_is_expressive_list_item_height_based_on_text_lines_fix_enabled(enabled: bool) {
        EXPRESSIVE_LIST_ITEM_HEIGHT_BASED_ON_TEXT_LINES_FIX.store(enabled, Ordering::Relaxed);
    }

    /// A modal bottom sheet restoring its state correctly (on by default; Compose 1.6's
    /// `isModalBottomSheetStateRestorationFixEnabled`).
    pub fn is_modal_bottom_sheet_state_restoration_fix_enabled() -> bool {
        MODAL_BOTTOM_SHEET_STATE_RESTORATION_FIX.load(Ordering::Relaxed)
    }
    pub fn set_is_modal_bottom_sheet_state_restoration_fix_enabled(enabled: bool) {
        MODAL_BOTTOM_SHEET_STATE_RESTORATION_FIX.store(enabled, Ordering::Relaxed);
    }

    /// The deprecated `tabIndicatorOffset(TabPosition)` as a modifier node instead of composed animations (on by
    /// default; Compose 1.6's `isTabIndicatorOffsetNodeEnabled`).
    pub fn is_tab_indicator_offset_node_enabled() -> bool {
        TAB_INDICATOR_OFFSET_NODE.load(Ordering::Relaxed)
    }
    pub fn set_is_tab_indicator_offset_node_enabled(enabled: bool) {
        TAB_INDICATOR_OFFSET_NODE.store(enabled, Ordering::Relaxed);
    }

    /// The time pickers' updated AM/PM toggle (on by default): its selected half primary-container with
    /// on-primary-container text, its other half surface-container-lowest instead of transparent, and the smaller gap
    /// between the time fields and the toggle (Compose 1.6's `isUpdatedTimepickerToggleEnabled`).
    pub fn is_updated_timepicker_toggle_enabled() -> bool {
        UPDATED_TIMEPICKER_TOGGLE.load(Ordering::Relaxed)
    }
    pub fn set_is_updated_timepicker_toggle_enabled(enabled: bool) {
        UPDATED_TIMEPICKER_TOGGLE.store(enabled, Ordering::Relaxed);
    }
}
