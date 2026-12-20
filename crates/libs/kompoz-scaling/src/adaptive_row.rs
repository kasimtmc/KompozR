//! `AdaptiveRow`: a row that never loses an item when it runs out of room — it wraps, scrolls, folds what doesn't fit
//! into a menu, or hides what matters least first, as its developer chooses ([`Overflow`]); its items glide to their
//! new places when it reflows.

use crate::policy::SmoothScalingPolicy;
use crate::reflow::Motion;
use crate::scaling::LocalSmoothScaling;
use crate::targets::priority_of;
use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope};
use kompoz_foundation::layout::{Arrangement, Box, HorizontalArrangement, VerticalArrangement};
use kompoz_foundation::prelude::ScrollModifiers;
use kompoz_foundation::scroll::remember_scroll_state;
use kompoz_graphics::{Dp, IntSize, Offset};
use kompoz_material_icons_core::Icons;
use kompoz_material3::{DropdownMenu, IconButton, VectorIcon};
use kompoz_runtime::{MutableState, kompozable, mutable_state_of, named_args, remember};
use kompoz_ui::layout::{
    IntrinsicMeasurable, IntrinsicMeasureScope, Measurable, MeasurePolicy, MeasureResult, MeasureScope, Placeable,
    layout_into,
};
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Constraints, Modifier, VerticalAlignment};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// What an [`AdaptiveRow`] does with the items that don't fit in its width (KompozR's own).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Overflow {
    /// On to the next line, as many lines as they need (a flow row).
    #[default]
    Wrap,
    /// One line, scrolled sideways.
    Scroll,
    /// One line; what doesn't fit — the items of lowest [`overflow_priority`](crate::TargetModifiers::overflow_priority)
    /// first, the last of equal ones first — goes into a menu its last item opens (a ⋮ button unless given).
    Menu,
    /// One line; what doesn't fit is left out, the items of lowest priority first.
    HideByPriority,
}

/// The lines of a row wrapping items `widths` wide (px) with `spacing` between them in `max` px: each line as many as
/// fit, one at least.
///
/// Kotlin: `wrapLines(widths: List<Int>, spacing: Int, max: Int): List<IntRange>`
pub fn wrap_lines(widths: &[i32], spacing: i32, max: i32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let (mut start, mut used) = (0, 0);
    for (i, w) in widths.iter().enumerate() {
        if i > start && used + spacing + w > max {
            lines.push(start..i);
            start = i;
            used = *w;
        } else {
            used = if i == start { *w } else { used + spacing + w };
        }
    }
    if start < widths.len() {
        lines.push(start..widths.len());
    }
    lines
}

/// Which items one line `max` px wide leaves out (true: left out): none if all fit with `spacing` between them;
/// otherwise the items of lowest `priorities` first, the last of equal ones first, until the rest fit — with room for
/// an `indicator` that wide after them (a menu's button, there once anything is left out).
///
/// Kotlin: `itemsToHide(widths: List<Int>, priorities: List<Int>, spacing: Int, max: Int, indicator: Int?): List<Boolean>`
pub fn items_to_hide(widths: &[i32], priorities: &[i32], spacing: i32, max: i32, indicator: Option<i32>) -> Vec<bool> {
    let n = widths.len();
    let mut hidden = vec![false; n];
    let width_of = |hidden: &[bool]| {
        let shown: Vec<i32> = (0..n).filter(|i| !hidden[*i]).map(|i| widths[i]).collect();
        let row = shown.iter().sum::<i32>() + spacing * (shown.len() as i32 - 1).max(0);
        match indicator {
            Some(w) if hidden.iter().any(|h| *h) => row + w + if shown.is_empty() { 0 } else { spacing },
            _ => row,
        }
    };
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| priorities.get(*a).cmp(&priorities.get(*b)).then(b.cmp(a)));
    for i in order {
        if width_of(&hidden) <= max {
            break;
        }
        hidden[i] = true;
    }
    hidden
}

/// A row of items that never loses one for lack of room (KompozR's own; Compose's `FlowRow` and an overflow menu in
/// one): `overflow` says what is done with what doesn't fit — [`Overflow::Wrap`] onto more lines, `Scroll` sideways,
/// `Menu` into a menu its ⋮ button (or `overflow_indicator`, the button's content) opens, `HideByPriority` left out —,
/// the items of lowest [`overflow_priority`](crate::TargetModifiers::overflow_priority) first. Items are placed by
/// `horizontal_arrangement` in each line and the lines by `vertical_arrangement`, aligned in a line by
/// `vertical_alignment`. When a change of width moves an item further than the row's own change (onto another line,
/// out of the menu), it glides there, as [`smooth_reflow`](crate::ReflowModifiers::smooth_reflow) under a
/// `SmoothScaling` says (its policy's `reflow`); elsewhere too, by the standard policy. The menu shows the items it
/// holds composed again in it (their own state: keep it in the app's state). Its least width — what a
/// `SmoothScaling` makes the window's least — is its widest item wrapping, nothing scrolling, the button alone with a
/// menu, and its widest item of the highest priority hiding.
///
/// Kotlin: `AdaptiveRow(modifier: Modifier = Modifier, overflow: Overflow = Overflow.Wrap, horizontalArrangement: Arrangement.Horizontal = Arrangement.spacedBy(8.dp), verticalArrangement: Arrangement.Vertical = Arrangement.spacedBy(8.dp), verticalAlignment: Alignment.Vertical = Alignment.CenterVertically, overflowIndicator: (@Kompozable () -> Unit)? = null, content: @Kompozable () -> Unit)`
#[kompozable]
pub fn AdaptiveRow(
    #[default(Modifier)] modifier: Modifier,
    #[default(Overflow::Wrap)] overflow: Overflow,
    #[default(Arrangement::spaced_by(Dp(8.0)))] horizontal_arrangement: HorizontalArrangement,
    #[default(Arrangement::spaced_by(Dp(8.0)))] vertical_arrangement: VerticalArrangement,
    #[default(Alignment::CenterVertically)] vertical_alignment: VerticalAlignment,
    #[default(None)] overflow_indicator: Option<Rc<dyn Fn()>>,
    content: impl Fn() + 'static,
) {
    let info = LocalSmoothScaling.current();
    let policy = info.as_ref().map_or_else(SmoothScalingPolicy::default, |i| i.policy());
    let coroutine_scope = remember_coroutine_scope();
    let state = remember(|| Rc::new(RowState::default()));
    let scroll = remember_scroll_state(0);
    let content: Rc<dyn Fn()> = Rc::new(content);
    let measure_policy: Rc<dyn MeasurePolicy> = Rc::new(AdaptiveRowPolicy {
        overflow,
        horizontal_arrangement,
        vertical_arrangement,
        vertical_alignment,
        policy,
        state: state.clone(),
        coroutine_scope,
    });
    let modifier = if overflow == Overflow::Scroll { modifier.horizontal_scroll(&scroll) } else { modifier };
    layout_into(modifier, measure_policy, false, move || {
        content();
        if overflow == Overflow::Menu {
            OverflowMenu(state.clone(), overflow_indicator.clone(), content.clone());
        }
    });
}

/// What an `AdaptiveRow` keeps between passes: which items are in the menu, whether it is open, its items' motions.
struct RowState {
    hidden: MutableState<Vec<bool>>,
    expanded: MutableState<bool>,
    motions: RefCell<Vec<Rc<Motion>>>,
}

impl Default for RowState {
    fn default() -> Self {
        RowState {
            hidden: mutable_state_of(Vec::new()),
            expanded: mutable_state_of(false),
            motions: RefCell::default(),
        }
    }
}

/// The menu's button (last in the row) and the menu, holding the items left out of it.
#[kompozable]
fn OverflowMenu(state: Rc<RowState>, indicator: Option<Rc<dyn Fn()>>, content: Rc<dyn Fn()>) {
    let description = LocalStrings.current().more_options.clone();
    Box(Modifier, Alignment::TopStart, false, move || {
        let toggle = state.clone();
        let indicator = indicator.clone();
        let description = description.clone();
        IconButton(
            move || toggle.expanded.set(!toggle.expanded.get()),
            move || match &indicator {
                Some(indicator) => indicator(),
                None => VectorIcon(Icons::Filled::MoreVert(), Some(description.clone())),
            },
        );
        let dismiss = state.clone();
        let menu = state.clone();
        let content = content.clone();
        named_args!(DropdownMenu(
            expanded = state.expanded.get(),
            on_dismiss_request = move || dismiss.expanded.set(false),
            content = move || {
                let menu = menu.clone();
                let measure_policy: Rc<dyn MeasurePolicy> = Rc::new(MenuPolicy { state: menu });
                layout_into(Modifier, measure_policy, false, || (content)());
            }
        ));
    });
}

/// The menu's items: the ones left out of the row, one under the other.
struct MenuPolicy {
    state: Rc<RowState>,
}

impl MeasurePolicy for MenuPolicy {
    fn measure(
        &self,
        scope: &MeasureScope,
        measurables: &[&dyn Measurable],
        constraints: Constraints,
    ) -> MeasureResult {
        let hidden = self.state.hidden.get();
        let child = Constraints::new(0, constraints.max_width, 0, Constraints::Infinity);
        let placeables: Vec<(usize, Placeable)> = measurables
            .iter()
            .enumerate()
            .filter(|(i, _)| hidden.get(*i).copied().unwrap_or(false))
            .map(|(i, m)| (i, m.measure(child)))
            .collect();
        let width = constraints.constrain_width(placeables.iter().map(|(_, p)| p.width()).max().unwrap_or(0));
        let height = constraints.constrain_height(placeables.iter().map(|(_, p)| p.height()).sum());
        scope.layout(width, height, move |p| {
            let mut y = 0;
            for (_, placeable) in &placeables {
                p.place(placeable, 0, y);
                y += placeable.height();
            }
        })
    }
}

struct AdaptiveRowPolicy {
    overflow: Overflow,
    horizontal_arrangement: HorizontalArrangement,
    vertical_arrangement: VerticalArrangement,
    vertical_alignment: VerticalAlignment,
    policy: SmoothScalingPolicy,
    state: Rc<RowState>,
    coroutine_scope: CoroutineScope,
}

impl AdaptiveRowPolicy {
    /// How many of `count` children are items (a menu's button is the last).
    fn items(&self, count: usize) -> usize {
        if self.overflow == Overflow::Menu { count.saturating_sub(1) } else { count }
    }

    fn spacing(&self, scope: &IntrinsicMeasureScope) -> (i32, i32) {
        (
            scope.round_to_px(self.horizontal_arrangement.spacing()),
            scope.round_to_px(self.vertical_arrangement.spacing()),
        )
    }

    /// The motion of item `i`.
    fn motion(&self, i: usize) -> Rc<Motion> {
        let mut motions = self.state.motions.borrow_mut();
        while motions.len() <= i {
            motions.push(Rc::new(Motion::default()));
        }
        motions[i].clone()
    }
}

impl MeasurePolicy for AdaptiveRowPolicy {
    fn measure(
        &self,
        scope: &MeasureScope,
        measurables: &[&dyn Measurable],
        constraints: Constraints,
    ) -> MeasureResult {
        let n = self.items(measurables.len());
        let density = scope.density();
        let layout_direction = scope.layout_direction();
        let (h_space, v_space) = (scope.round_to_px(self.horizontal_arrangement.spacing()), {
            scope.round_to_px(self.vertical_arrangement.spacing())
        });
        let max_width = constraints.max_width;
        let item_constraints = if self.overflow == Overflow::Scroll {
            Constraints::new(0, Constraints::Infinity, 0, constraints.max_height)
        } else {
            Constraints::new(0, max_width, 0, constraints.max_height)
        };
        let placeables: Vec<Placeable> = measurables[..n].iter().map(|m| m.measure(item_constraints)).collect();
        let widths: Vec<i32> = placeables.iter().map(|p| p.width()).collect();
        let indicator = (self.overflow == Overflow::Menu)
            .then(|| measurables.get(n).map(|m| m.measure(Constraints::new(0, max_width, 0, constraints.max_height))))
            .flatten();
        // Which are left out, and the lines the rest make.
        let hidden = match self.overflow {
            Overflow::Menu | Overflow::HideByPriority if constraints.has_bounded_width() => {
                let priorities: Vec<i32> = measurables[..n].iter().map(|m| priority_of(m.parent_data())).collect();
                items_to_hide(&widths, &priorities, h_space, max_width, indicator.as_ref().map(|p| p.width()))
            }
            _ => vec![false; n],
        };
        if self.overflow == Overflow::Menu && self.state.hidden.peek() != hidden {
            self.state.hidden.set(hidden.clone());
            if !hidden.iter().any(|h| *h) && self.state.expanded.peek() {
                self.state.expanded.set(false);
            }
        }
        let shown: Vec<usize> = (0..n).filter(|i| !hidden[*i]).collect();
        let lines: Vec<Vec<usize>> = if self.overflow == Overflow::Wrap && constraints.has_bounded_width() {
            let shown_widths: Vec<i32> = shown.iter().map(|i| widths[*i]).collect();
            wrap_lines(&shown_widths, h_space, max_width).into_iter().map(|r| shown[r].to_vec()).collect()
        } else {
            vec![shown.clone()]
        };
        let show_indicator = indicator.is_some() && hidden.iter().any(|h| *h);
        // Sizes: each line's width (the menu's button in the last), the row's.
        let line_width = |line: &[usize], with_indicator: bool| {
            let mut sizes: Vec<i32> = line.iter().map(|i| widths[*i]).collect();
            if with_indicator && let Some(p) = &indicator {
                sizes.push(p.width());
            }
            sizes.iter().sum::<i32>() + h_space * (sizes.len() as i32 - 1).max(0)
        };
        let last = lines.len().saturating_sub(1);
        let content_width =
            lines.iter().enumerate().map(|(l, line)| line_width(line, show_indicator && l == last)).max().unwrap_or(0);
        let width = constraints.constrain_width(content_width);
        let line_heights: Vec<i32> = lines
            .iter()
            .enumerate()
            .map(|(l, line)| {
                let items = line.iter().map(|i| placeables[*i].height()).max().unwrap_or(0);
                let button = if show_indicator && l == last { indicator.as_ref().map_or(0, |p| p.height()) } else { 0 };
                items.max(button)
            })
            .collect();
        let content_height = line_heights.iter().sum::<i32>() + v_space * (line_heights.len() as i32 - 1).max(0);
        let height = constraints.constrain_height(content_height);
        let mut line_tops = vec![0; line_heights.len()];
        self.vertical_arrangement.arrange(&density, content_height.max(height), &line_heights, &mut line_tops);
        // Where each goes.
        let mut targets: Vec<(usize, i32, i32)> = Vec::new();
        let mut indicator_at = None;
        for (l, line) in lines.iter().enumerate() {
            let mut sizes: Vec<i32> = line.iter().map(|i| widths[*i]).collect();
            let with_indicator = show_indicator && l == last;
            if with_indicator && let Some(p) = &indicator {
                sizes.push(p.width());
            }
            let mut xs = vec![0; sizes.len()];
            self.horizontal_arrangement.arrange(&density, width, &sizes, layout_direction, &mut xs);
            for (k, i) in line.iter().enumerate() {
                let y = line_tops[l] + self.vertical_alignment.align(placeables[*i].height(), line_heights[l]);
                targets.push((*i, xs[k], y));
            }
            if with_indicator && let Some(p) = &indicator {
                indicator_at = Some((
                    xs[sizes.len() - 1],
                    line_tops[l] + self.vertical_alignment.align(p.height(), line_heights[l]),
                ));
            }
        }
        let motions: Vec<Rc<Motion>> = targets.iter().map(|(i, _, _)| self.motion(*i)).collect();
        let (policy, coroutine_scope) = (self.policy.clone(), self.coroutine_scope.clone());
        // (the room it is given: its own size changes as it wraps)
        let size = crate::scaling::available(constraints, IntSize::new(width, height));
        let density_px = density.density;
        scope.layout(width, height, move |p| {
            for ((i, x, y), motion) in targets.iter().zip(&motions) {
                let target = Offset::new(*x as f32, *y as f32);
                motion.retarget(&policy, &coroutine_scope, target, size, density_px);
                let at = motion.shown().unwrap_or(target);
                p.place(&placeables[*i], at.x.round() as i32, at.y.round() as i32);
            }
            if let (Some(button), Some((x, y))) = (&indicator, indicator_at) {
                p.place(button, x, y);
            }
        })
    }

    fn min_intrinsic_width(
        &self,
        _scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        height: i32,
    ) -> i32 {
        let n = self.items(measurables.len());
        let items = &measurables[..n];
        match self.overflow {
            Overflow::Wrap => items.iter().map(|m| m.min_intrinsic_width(height)).max().unwrap_or(0),
            Overflow::Scroll => {
                let spacing = _scope.round_to_px(self.horizontal_arrangement.spacing());
                items.iter().map(|m| m.min_intrinsic_width(height)).sum::<i32>() + spacing * (n as i32 - 1).max(0)
            }
            Overflow::Menu => measurables.get(n).map_or(0, |m| m.min_intrinsic_width(height)),
            Overflow::HideByPriority => {
                let top = items.iter().map(|m| priority_of(m.parent_data())).max();
                items
                    .iter()
                    .filter(|m| Some(priority_of(m.parent_data())) == top)
                    .map(|m| m.min_intrinsic_width(height))
                    .max()
                    .unwrap_or(0)
            }
        }
    }

    fn max_intrinsic_width(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        height: i32,
    ) -> i32 {
        let n = self.items(measurables.len());
        let (spacing, _) = self.spacing(scope);
        measurables[..n].iter().map(|m| m.max_intrinsic_width(height)).sum::<i32>() + spacing * (n as i32 - 1).max(0)
    }

    fn min_intrinsic_height(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        width: i32,
    ) -> i32 {
        self.intrinsic_height(scope, measurables, width, |m, w| m.min_intrinsic_height(w))
    }

    fn max_intrinsic_height(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        width: i32,
    ) -> i32 {
        self.intrinsic_height(scope, measurables, width, |m, w| m.max_intrinsic_height(w))
    }
}

impl AdaptiveRowPolicy {
    /// Its height at `width`: wrapping, its lines' (laid out at the items' max intrinsic widths); otherwise its one
    /// line's.
    fn intrinsic_height(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        width: i32,
        height_of: impl Fn(&dyn IntrinsicMeasurable, i32) -> i32,
    ) -> i32 {
        let n = self.items(measurables.len());
        let (h_space, v_space) = self.spacing(scope);
        let items = &measurables[..n];
        let button = measurables.get(n).filter(|_| self.overflow == Overflow::Menu).map_or(0, |m| height_of(*m, width));
        if self.overflow != Overflow::Wrap || width == Constraints::Infinity {
            let line = items.iter().map(|m| height_of(*m, Constraints::Infinity)).max().unwrap_or(0);
            return line.max(button);
        }
        let widths: Vec<i32> = items.iter().map(|m| m.max_intrinsic_width(Constraints::Infinity).min(width)).collect();
        let lines = wrap_lines(&widths, h_space, width);
        let heights: Vec<i32> =
            lines.iter().map(|r| r.clone().map(|i| height_of(items[i], widths[i])).max().unwrap_or(0)).collect();
        heights.iter().sum::<i32>() + v_space * (heights.len() as i32 - 1).max(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_take_what_fits() {
        assert_eq!(wrap_lines(&[40, 40, 40], 10, 200), vec![0..3]);
        assert_eq!(wrap_lines(&[40, 40, 40], 10, 90), vec![0..2, 2..3]);
        assert_eq!(wrap_lines(&[40, 40, 40], 10, 89), vec![0..1, 1..2, 2..3]);
        // (one too wide for any line: alone on its own)
        assert_eq!(wrap_lines(&[300, 40], 10, 100), vec![0..1, 1..2]);
        assert!(wrap_lines(&[], 10, 100).is_empty());
    }

    #[test]
    fn the_lowest_priority_goes_first() {
        let widths = [50, 50, 50, 50];
        // (all fit: 4·50 + 3·10)
        assert_eq!(items_to_hide(&widths, &[0, 0, 0, 0], 10, 230, None), vec![false; 4]);
        // (equal priorities: from the end)
        assert_eq!(items_to_hide(&widths, &[0, 0, 0, 0], 10, 229, None), vec![false, false, false, true]);
        // (the lowest first, wherever it is)
        assert_eq!(items_to_hide(&widths, &[2, -1, 0, 1], 10, 229, None), vec![false, true, false, false]);
        assert_eq!(items_to_hide(&widths, &[2, -1, 0, 1], 10, 110, None), vec![false, true, true, false]);
        // (nothing fits)
        assert_eq!(items_to_hide(&widths, &[0, 0, 0, 0], 10, 10, None), vec![true; 4]);
    }

    #[test]
    fn a_menu_s_button_takes_its_room() {
        let widths = [50, 50, 50, 50];
        // Without the button, three fit in 170; with a 40 wide one after them, two do (50+10+50+10+40 = 160).
        assert_eq!(items_to_hide(&widths, &[0; 4], 10, 170, None), vec![false, false, false, true]);
        assert_eq!(items_to_hide(&widths, &[0; 4], 10, 170, Some(40)), vec![false, false, true, true]);
        // (all in the menu: the button alone)
        assert_eq!(items_to_hide(&widths, &[0; 4], 10, 45, Some(40)), vec![true; 4]);
    }
}
