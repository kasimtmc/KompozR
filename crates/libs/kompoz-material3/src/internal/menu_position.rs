//! Where a menu goes, as Compose's internal MenuPosition.kt: its horizontal and vertical positions worked out on
//! their own ([`MenuPosition`]), against its anchor ([`AnchorAlignmentOffsetPosition`]) or the window
//! ([`WindowAlignmentMarginPosition`]), and the dropdown menu's position provider
//! ([`DropdownMenuPositionProvider`]), which tries the candidates of a [`MenuAnchorPosition`] in turn until one
//! fits, the last one kept within the window's margins.
//!
//! In 1.6 the positions carry neither the menu's offset nor the window's margins any more: the provider adds the
//! offset to every candidate and keeps the last one within the margins itself, so that a
//! [`MenuAnchorPosition::Custom`]'s candidates are treated as the built-in ones.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/internal/MenuPosition.kt` (Copyright 2023 The Android
//! Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use crate::menu::{DropdownMenuPopupPositionProvider, MenuPositionScope};
use crate::menu::{MenuAnchorPosition, MenuHorizontalMargin, MenuVerticalMargin, calculate_transform_origin};
use kompoz_graphics::{Density, DpOffset, IntOffset, IntRect, IntSize, LayoutDirection};
use kompoz_runtime::{MutableState, mutable_state_of};
use kompoz_ui::alignment::{AbsoluteAlignment, Alignment};
use kompoz_ui::layout::TransformOrigin;
use kompoz_ui::window::PopupPositionProvider;
use std::rc::Rc;

/// A menu's positions within a window (Compose's internal `object MenuPosition`): what a [`PopupPositionProvider`]
/// works out, each way on its own.
pub(crate) struct MenuPosition;

/// Works out a menu's y in the window from its anchor's bounds, the window's size and its height (Compose's
/// internal `fun interface MenuPosition.Vertical`).
pub(crate) trait MenuPositionVertical {
    fn position(&self, anchor_bounds: IntRect, window_size: IntSize, menu_height: i32) -> i32;
}

/// Works out a menu's x in the window from its anchor's bounds, the window's size, its width and the layout
/// direction (Compose's internal `fun interface MenuPosition.Horizontal`).
pub(crate) trait MenuPositionHorizontal {
    fn position(
        &self,
        anchor_bounds: IntRect,
        window_size: IntSize,
        menu_width: i32,
        layout_direction: LayoutDirection,
    ) -> i32;
}

impl MenuPosition {
    /// The menu's start at its anchor's start (Compose's `startToAnchorStart`).
    pub(crate) fn start_to_anchor_start() -> Rc<dyn MenuPositionHorizontal> {
        Rc::new(AnchorAlignmentOffsetPosition::Horizontal::new(Alignment::Start, Alignment::Start))
    }

    /// The menu's start at its anchor's end: beside it, after it (Compose's `startToAnchorEnd`).
    pub(crate) fn start_to_anchor_end() -> Rc<dyn MenuPositionHorizontal> {
        Rc::new(AnchorAlignmentOffsetPosition::Horizontal::new(Alignment::Start, Alignment::End))
    }

    /// The menu's end at its anchor's end (Compose's `endToAnchorEnd`).
    pub(crate) fn end_to_anchor_end() -> Rc<dyn MenuPositionHorizontal> {
        Rc::new(AnchorAlignmentOffsetPosition::Horizontal::new(Alignment::End, Alignment::End))
    }

    /// The menu's end at its anchor's start: beside it, before it (Compose's `endToAnchorStart`).
    pub(crate) fn end_to_anchor_start() -> Rc<dyn MenuPositionHorizontal> {
        Rc::new(AnchorAlignmentOffsetPosition::Horizontal::new(Alignment::End, Alignment::Start))
    }

    /// The menu's left at the window's left (Compose's `leftToWindowLeft`).
    pub(crate) fn left_to_window_left() -> Rc<dyn MenuPositionHorizontal> {
        Rc::new(WindowAlignmentMarginPosition::Horizontal::new(AbsoluteAlignment::Left))
    }

    /// The menu's right at the window's right (Compose's `rightToWindowRight`).
    pub(crate) fn right_to_window_right() -> Rc<dyn MenuPositionHorizontal> {
        Rc::new(WindowAlignmentMarginPosition::Horizontal::new(AbsoluteAlignment::Right))
    }

    /// The menu's top at its anchor's bottom (Compose's `topToAnchorBottom`).
    pub(crate) fn top_to_anchor_bottom() -> Rc<dyn MenuPositionVertical> {
        Rc::new(AnchorAlignmentOffsetPosition::Vertical::new(Alignment::Top, Alignment::Bottom))
    }

    /// The menu's top at its anchor's top (Compose's `topToAnchorTop`).
    pub(crate) fn top_to_anchor_top() -> Rc<dyn MenuPositionVertical> {
        Rc::new(AnchorAlignmentOffsetPosition::Vertical::new(Alignment::Top, Alignment::Top))
    }

    /// The menu's bottom at its anchor's top (Compose's `bottomToAnchorTop`).
    pub(crate) fn bottom_to_anchor_top() -> Rc<dyn MenuPositionVertical> {
        Rc::new(AnchorAlignmentOffsetPosition::Vertical::new(Alignment::Bottom, Alignment::Top))
    }

    /// The menu's bottom at its anchor's bottom (Compose's `bottomToAnchorBottom`).
    pub(crate) fn bottom_to_anchor_bottom() -> Rc<dyn MenuPositionVertical> {
        Rc::new(AnchorAlignmentOffsetPosition::Vertical::new(Alignment::Bottom, Alignment::Bottom))
    }

    /// The menu's middle at its anchor's top (Compose's `centerToAnchorTop`).
    pub(crate) fn center_to_anchor_top() -> Rc<dyn MenuPositionVertical> {
        Rc::new(AnchorAlignmentOffsetPosition::Vertical::new(Alignment::CenterVertically, Alignment::Top))
    }

    /// The menu's top at the window's top (Compose's `topToWindowTop`).
    pub(crate) fn top_to_window_top() -> Rc<dyn MenuPositionVertical> {
        Rc::new(WindowAlignmentMarginPosition::Vertical::new(Alignment::Top))
    }

    /// The menu's bottom at the window's bottom (Compose's `bottomToWindowBottom`).
    pub(crate) fn bottom_to_window_bottom() -> Rc<dyn MenuPositionVertical> {
        Rc::new(WindowAlignmentMarginPosition::Vertical::new(Alignment::Bottom))
    }

    /// Each candidate's x, in turn (Compose's internal `xValuesFromCandidates`).
    pub(crate) fn x_values_from_candidates(
        x_candidates: &[Rc<dyn MenuPositionHorizontal>],
        anchor_bounds: IntRect,
        window_size: IntSize,
        menu_width: i32,
        layout_direction: LayoutDirection,
    ) -> Vec<i32> {
        x_candidates
            .iter()
            .map(|candidate| candidate.position(anchor_bounds, window_size, menu_width, layout_direction))
            .collect()
    }

    /// Each candidate's y, in turn (Compose's internal `yValuesFromCandidates`).
    pub(crate) fn y_values_from_candidates(
        y_candidates: &[Rc<dyn MenuPositionVertical>],
        anchor_bounds: IntRect,
        window_size: IntSize,
        menu_height: i32,
    ) -> Vec<i32> {
        y_candidates.iter().map(|candidate| candidate.position(anchor_bounds, window_size, menu_height)).collect()
    }
}

/// Positions of a menu against its anchor (Compose's internal `object AnchorAlignmentOffsetPosition`).
pub(crate) mod AnchorAlignmentOffsetPosition {
    use super::{MenuPositionHorizontal, MenuPositionVertical};
    use kompoz_graphics::{IntRect, IntSize, LayoutDirection};
    use kompoz_ui::alignment::{HorizontalAlignment, VerticalAlignment};

    /// The menu's `menu_alignment` across lined up with its anchor's `anchor_alignment` (Compose's data class
    /// `Horizontal`).
    #[derive(Clone, PartialEq, Debug)]
    pub(crate) struct Horizontal {
        menu_alignment: HorizontalAlignment,
        anchor_alignment: HorizontalAlignment,
    }

    impl Horizontal {
        pub(crate) fn new(menu_alignment: HorizontalAlignment, anchor_alignment: HorizontalAlignment) -> Horizontal {
            Horizontal { menu_alignment, anchor_alignment }
        }
    }

    impl MenuPositionHorizontal for Horizontal {
        fn position(
            &self,
            anchor_bounds: IntRect,
            _window_size: IntSize,
            menu_width: i32,
            layout_direction: LayoutDirection,
        ) -> i32 {
            let anchor_alignment_offset = self.anchor_alignment.align(0, anchor_bounds.width(), layout_direction);
            let menu_alignment_offset = -self.menu_alignment.align(0, menu_width, layout_direction);
            anchor_bounds.left + anchor_alignment_offset + menu_alignment_offset
        }
    }

    /// The menu's `menu_alignment` down lined up with its anchor's `anchor_alignment` (Compose's data class
    /// `Vertical`).
    #[derive(Clone, PartialEq, Debug)]
    pub(crate) struct Vertical {
        menu_alignment: VerticalAlignment,
        anchor_alignment: VerticalAlignment,
    }

    impl Vertical {
        pub(crate) fn new(menu_alignment: VerticalAlignment, anchor_alignment: VerticalAlignment) -> Vertical {
            Vertical { menu_alignment, anchor_alignment }
        }
    }

    impl MenuPositionVertical for Vertical {
        fn position(&self, anchor_bounds: IntRect, _window_size: IntSize, menu_height: i32) -> i32 {
            let anchor_alignment_offset = self.anchor_alignment.align(0, anchor_bounds.height());
            let menu_alignment_offset = -self.menu_alignment.align(0, menu_height);
            anchor_bounds.top + anchor_alignment_offset + menu_alignment_offset
        }
    }
}

/// Positions of a menu in the window (Compose's internal `object WindowAlignmentMarginPosition`; 1.6 left the
/// margins, its name's, to the position provider).
pub(crate) mod WindowAlignmentMarginPosition {
    use super::{MenuPositionHorizontal, MenuPositionVertical};
    use kompoz_graphics::{IntRect, IntSize, LayoutDirection};
    use kompoz_ui::alignment::{HorizontalAlignment, VerticalAlignment};

    /// The menu aligned across the window by `alignment` (Compose's data class `Horizontal`).
    #[derive(Clone, PartialEq, Debug)]
    pub(crate) struct Horizontal {
        alignment: HorizontalAlignment,
    }

    impl Horizontal {
        pub(crate) fn new(alignment: HorizontalAlignment) -> Horizontal {
            Horizontal { alignment }
        }
    }

    impl MenuPositionHorizontal for Horizontal {
        fn position(
            &self,
            _anchor_bounds: IntRect,
            window_size: IntSize,
            menu_width: i32,
            layout_direction: LayoutDirection,
        ) -> i32 {
            self.alignment.align(menu_width, window_size.width, layout_direction)
        }
    }

    /// The menu aligned down the window by `alignment` (Compose's data class `Vertical`).
    #[derive(Clone, PartialEq, Debug)]
    pub(crate) struct Vertical {
        alignment: VerticalAlignment,
    }

    impl Vertical {
        pub(crate) fn new(alignment: VerticalAlignment) -> Vertical {
            Vertical { alignment }
        }
    }

    impl MenuPositionVertical for Vertical {
        fn position(&self, _anchor_bounds: IntRect, window_size: IntSize, menu_height: i32) -> i32 {
            self.alignment.align(menu_height, window_size.height)
        }
    }
}

/// Kotlin's `Int.coerceIn`: an empty range throws.
pub(crate) fn coerce_in(value: i32, minimum_value: i32, maximum_value: i32) -> i32 {
    if minimum_value > maximum_value {
        kompoz_runtime::kt::panic_kt(
            "IllegalArgumentException",
            &format!(
                "Cannot coerce value to an empty range: maximum {maximum_value} is less than minimum \
                 {minimum_value}."
            ),
        );
    }
    value.clamp(minimum_value, maximum_value)
}

/// What a dropdown menu's position provider tells of the position it worked out: the anchor's bounds and the
/// menu's (Compose's `onPositionCalculated`).
pub(crate) type OnPositionCalculated = Rc<dyn Fn(IntRect, IntRect)>;

/// Where a Material dropdown menu goes (Compose's internal data class `DropdownMenuPositionProvider`): the first of
/// `dropdown_menu_anchor_position`'s candidates across and down (each moved by `content_offset`, mirrored right to
/// left across) that keeps it within the margins, else the last one kept within them — centered where the menu
/// is too big for them. It keeps where the menu scales from as a state
/// ([`transform_origin`](DropdownMenuPopupPositionProvider::transform_origin)) and tells `on_position_calculated`
/// the bounds it worked out.
#[derive(Clone)]
pub(crate) struct DropdownMenuPositionProvider {
    pub(crate) content_offset: DpOffset,
    pub(crate) density: Density,
    pub(crate) dropdown_menu_anchor_position: MenuAnchorPosition,
    pub(crate) vertical_margin: i32,
    pub(crate) horizontal_margin: i32,
    pub(crate) on_position_calculated: OnPositionCalculated,
    transform_origin: MutableState<TransformOrigin>,
}

impl DropdownMenuPositionProvider {
    /// Compose's constructor, all its parameters given.
    pub(crate) fn new(
        content_offset: DpOffset,
        density: Density,
        dropdown_menu_anchor_position: MenuAnchorPosition,
        vertical_margin: i32,
        horizontal_margin: i32,
        on_position_calculated: OnPositionCalculated,
    ) -> DropdownMenuPositionProvider {
        DropdownMenuPositionProvider {
            content_offset,
            density,
            dropdown_menu_anchor_position,
            vertical_margin,
            horizontal_margin,
            on_position_calculated,
            transform_origin: mutable_state_of(TransformOrigin::Center),
        }
    }

    /// Compose's defaults: the margins [`MenuVerticalMargin`] and [`MenuHorizontalMargin`] in `density`, nothing told
    /// of the position.
    pub(crate) fn of(
        content_offset: DpOffset,
        density: Density,
        dropdown_menu_anchor_position: MenuAnchorPosition,
    ) -> DropdownMenuPositionProvider {
        let vertical_margin = density.round_to_px(MenuVerticalMargin);
        let horizontal_margin = density.round_to_px(MenuHorizontalMargin);
        DropdownMenuPositionProvider::new(
            content_offset,
            density,
            dropdown_menu_anchor_position,
            vertical_margin,
            horizontal_margin,
            Rc::new(|_, _| {}),
        )
    }

    /// Compose's private `positioningLogic`.
    fn positioning_logic(
        &self,
        x_candidates: &[i32],
        y_candidates: &[i32],
        anchor_bounds: IntRect,
        window_size: IntSize,
        popup_content_size: IntSize,
        layout_direction: LayoutDirection,
    ) -> IntOffset {
        let content_offset_x = self.density.round_to_px(self.content_offset.x)
            * if layout_direction == LayoutDirection::Ltr { 1 } else { -1 };
        let content_offset_y = self.density.round_to_px(self.content_offset.y);

        let mut x = 0;
        for (index, candidate) in x_candidates.iter().enumerate() {
            let x_candidate = candidate + content_offset_x;
            if x_candidate >= self.horizontal_margin
                && x_candidate + popup_content_size.width <= window_size.width - self.horizontal_margin
            {
                x = x_candidate;
                break;
            }
            if index == x_candidates.len() - 1 {
                x = if popup_content_size.width >= window_size.width - 2 * self.horizontal_margin {
                    Alignment::CenterHorizontally.align(popup_content_size.width, window_size.width, layout_direction)
                } else {
                    coerce_in(
                        x_candidate,
                        self.horizontal_margin,
                        window_size.width - self.horizontal_margin - popup_content_size.width,
                    )
                };
                break;
            }
        }

        let mut y = 0;
        for (index, candidate) in y_candidates.iter().enumerate() {
            let y_candidate = candidate + content_offset_y;
            if y_candidate >= self.vertical_margin
                && y_candidate + popup_content_size.height <= window_size.height - self.vertical_margin
            {
                y = y_candidate;
                break;
            }
            if index == y_candidates.len() - 1 {
                y = if popup_content_size.height >= window_size.height - 2 * self.vertical_margin {
                    Alignment::CenterVertically.align(popup_content_size.height, window_size.height)
                } else {
                    coerce_in(
                        y_candidate,
                        self.vertical_margin,
                        window_size.height - self.vertical_margin - popup_content_size.height,
                    )
                };
                break;
            }
        }

        let menu_offset = IntOffset::new(x, y);
        let menu_bounds = IntRect::from_offset_size(menu_offset, popup_content_size);
        self.transform_origin.set(calculate_transform_origin(anchor_bounds, menu_bounds));
        (self.on_position_calculated)(anchor_bounds, menu_bounds);
        menu_offset
    }
}

/// Compose's data class equality: of its constructor's properties (the callback by its instance; the transform
/// origin, a body property, not).
impl PartialEq for DropdownMenuPositionProvider {
    fn eq(&self, other: &Self) -> bool {
        self.content_offset == other.content_offset
            && self.density == other.density
            && self.dropdown_menu_anchor_position == other.dropdown_menu_anchor_position
            && self.vertical_margin == other.vertical_margin
            && self.horizontal_margin == other.horizontal_margin
            && Rc::ptr_eq(&self.on_position_calculated, &other.on_position_calculated)
    }
}

impl PopupPositionProvider for DropdownMenuPositionProvider {
    fn calculate_position(
        &self,
        anchor_bounds: IntRect,
        window_size: IntSize,
        layout_direction: LayoutDirection,
        popup_content_size: IntSize,
    ) -> IntOffset {
        let scope = MenuPositionScope { anchor_bounds, window_size, menu_size: popup_content_size, layout_direction };
        let x_candidates = self.dropdown_menu_anchor_position.x_candidates(&scope);
        let y_candidates = self.dropdown_menu_anchor_position.y_candidates(&scope);
        self.positioning_logic(
            &x_candidates,
            &y_candidates,
            anchor_bounds,
            window_size,
            popup_content_size,
            layout_direction,
        )
    }
}

impl DropdownMenuPopupPositionProvider for DropdownMenuPositionProvider {
    fn transform_origin(&self) -> TransformOrigin {
        self.transform_origin.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_graphics::Dp;

    fn provider(position: MenuAnchorPosition, offset: DpOffset) -> DropdownMenuPositionProvider {
        DropdownMenuPositionProvider::new(
            offset,
            Density { density: 1.0, font_scale: 1.0 },
            position,
            48,
            8,
            Rc::new(|_, _| {}),
        )
    }

    const LTR: LayoutDirection = LayoutDirection::Ltr;
    const WINDOW: IntSize = IntSize { width: 400, height: 800 };

    #[test]
    fn below_tries_under_the_anchor_then_above_then_its_middle_then_the_window() {
        let p = provider(MenuAnchorPosition::Below, DpOffset::new(Dp(0.0), Dp(0.0)));
        let anchor = IntRect::new(100, 100, 200, 140);
        assert_eq!(p.calculate_position(anchor, WINDOW, LTR, IntSize::new(112, 200)), IntOffset::new(100, 140));
        // Scaling from its top, across from the middle of where it overlaps the anchor (100 to 200 of 100 to 212).
        let origin = p.transform_origin();
        assert!((origin.pivot_fraction_x - 50.0 / 112.0).abs() < 1e-6 && origin.pivot_fraction_y == 0.0, "{origin:?}");
        // Too wide for the start: its end at the anchor's end; too wide for both: against the nearer side.
        assert_eq!(p.calculate_position(anchor, WINDOW, LTR, IntSize::new(300, 200)).x, 8);
        let right = IntRect::new(300, 100, 390, 140);
        assert_eq!(p.calculate_position(right, WINDOW, LTR, IntSize::new(150, 200)).x, 240);
        // No room under: above.
        let low = IntRect::new(100, 600, 200, 640);
        assert_eq!(p.calculate_position(low, WINDOW, LTR, IntSize::new(112, 300)).y, 300);
        // Too tall for the margins: centered.
        assert_eq!(p.calculate_position(low, WINDOW, LTR, IntSize::new(112, 720)).y, 40);
    }

    #[test]
    fn the_offset_moves_every_candidate_and_is_mirrored_right_to_left() {
        let p = provider(MenuAnchorPosition::Below, DpOffset::new(Dp(10.0), Dp(5.0)));
        let anchor = IntRect::new(100, 100, 200, 140);
        assert_eq!(p.calculate_position(anchor, WINDOW, LTR, IntSize::new(112, 200)), IntOffset::new(110, 145));
        // Right to left: its start (right) at the anchor's right, moved 10 to the left.
        let rtl = p.calculate_position(anchor, WINDOW, LayoutDirection::Rtl, IntSize::new(112, 200));
        assert_eq!(rtl, IntOffset::new(200 - 112 - 10, 145));
    }

    #[test]
    fn above_end_and_custom_positions() {
        let anchor = IntRect::new(100, 300, 200, 340);
        let above = provider(MenuAnchorPosition::Above, DpOffset::Zero);
        assert_eq!(above.calculate_position(anchor, WINDOW, LTR, IntSize::new(112, 200)), IntOffset::new(100, 100));
        assert_eq!(above.transform_origin().pivot_fraction_y, 1.0);
        let end = provider(MenuAnchorPosition::End, DpOffset::Zero);
        assert_eq!(end.calculate_position(anchor, WINDOW, LTR, IntSize::new(112, 200)), IntOffset::new(200, 300));
        let start = provider(MenuAnchorPosition::Start, DpOffset::Zero);
        // (no room before the anchor: after it)
        assert_eq!(start.calculate_position(anchor, WINDOW, LTR, IntSize::new(112, 200)).x, 200);
        let custom = provider(
            MenuAnchorPosition::Custom(|s: &MenuPositionScope| vec![s.anchor_bounds.left + 1], |_| vec![60]),
            DpOffset::Zero,
        );
        assert_eq!(custom.calculate_position(anchor, WINDOW, LTR, IntSize::new(112, 200)), IntOffset::new(101, 60));
    }
}
