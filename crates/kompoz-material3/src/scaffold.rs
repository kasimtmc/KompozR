//! Material's scaffold, as Compose's Scaffold.kt: a screen's basic layout ([`Scaffold`]) — a top bar, a bottom
//! bar, a floating action button (where [`FabPosition`] says), a snackbar host and the content between the bars,
//! given the padding they leave (and the window insets they don't take) —, and its defaults
//! ([`ScaffoldDefaults`]).
//!
//! As Compose's, the content's padding is one value made once, whose sides are read from a state the layout sets
//! as it measures, before it composes the content: what lays out by it (a padding modifier, a lazy list's content
//! padding) follows the bars without the content composing again; what reads it while composing composes again.

use crate::internal::mutable_window_insets::MutableWindowInsets;
use crate::internal::system_bars_default_insets::system_bars_for_visual_components;
use crate::material_theme::MaterialTheme;
use crate::surface::Surface;
use kompoz_foundation::layout::{CustomPaddingValues, WindowInsets};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, Dp, IntOffset, IntSize, LayoutDirection};
use kompoz_runtime::{
    Memoized, MutableState, kompozable, mutable_confined_state_of, named_args, remember, remember_keyed,
};
use kompoz_ui::layout::{LocalShownArea, Placeable, ShownArea, SubcomposeLayout, keep_in_shown_area, shown_room};
use kompoz_ui::{Constraints, Measurable, Modifier};
use std::fmt;
use std::rc::Rc;

/// [Material Design layout](https://m3.material.io/foundations/layout/understanding-layout/): the screen's basic
/// layout (Compose's `Scaffold`), putting Material's components together so they work together — `top_bar`
/// (typically a `TopAppBar`) at the top, `bottom_bar` (typically a `NavigationBar`) at the bottom,
/// `floating_action_button` at `floating_action_button_position` above the bottom bar (or over it:
/// [`FabPosition::EndOverlay`]), 16 dp from the edges, `snackbar_host` (typically a [`SnackbarHost`]: show a
/// snackbar with [`SnackbarHostState::show_snackbar`]) centered above them, and `content` filling the scaffold
/// under the bars, given the padding to apply to its root (with `consume_window_insets`) so the bars don't cover it.
/// (With a vertical scroll, apply the padding to the scrolled child, not the scroll.)
///
/// The scaffold is a [`Surface`] of `container_color` (the scheme's background; `Color::Transparent` for none) and
/// `content_color` (None: the container's content color, Compose's `contentColorFor(containerColor)`).
/// `content_window_insets` (Compose's default [`ScaffoldDefaults::content_window_insets`]) are what the content's
/// padding keeps clear of: at the top and the bottom only where there is no top / bottom bar (the bars take care of
/// the insets), and without what layouts around the scaffold already consumed. The snackbar host and the floating
/// action button keep clear of the insets at the bottom and the sides.
///
/// [`SnackbarHost`]: crate::SnackbarHost
/// [`SnackbarHostState::show_snackbar`]: crate::SnackbarHostState::show_snackbar
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn Scaffold(
    #[default(Modifier)] modifier: Modifier,
    #[default(|| {})] top_bar: impl Fn() + 'static,
    #[default(|| {})] bottom_bar: impl Fn() + 'static,
    #[default(|| {})] snackbar_host: impl Fn() + 'static,
    #[default(|| {})] floating_action_button: impl Fn() + 'static,
    #[default(FabPosition::End)] floating_action_button_position: FabPosition,
    #[default(MaterialTheme::color_scheme().background)] container_color: Color,
    #[default(None)] content_color: Option<Color>,
    #[default(ScaffoldDefaults.content_window_insets())] content_window_insets: WindowInsets,
    content: impl Fn(PaddingValues) + 'static,
) {
    let safe_insets = {
        let insets = content_window_insets.clone();
        remember_keyed(content_window_insets.clone(), move || MutableWindowInsets::new(insets))
    };
    let consumed_insets = safe_insets.clone();
    Surface(
        modifier = modifier.on_consumed_window_insets_changed(move |consumed_window_insets| {
            // Exclude currently consumed window insets from user provided contentWindowInsets
            consumed_insets.set_insets(content_window_insets.exclude(consumed_window_insets));
        }),
        color = container_color,
        content_color = content_color,
        content = || {
            ScaffoldLayout(
                fab_position = floating_action_button_position,
                top_bar = top_bar,
                bottom_bar = bottom_bar,
                content = content,
                snackbar = snackbar_host,
                content_window_insets = safe_insets.as_window_insets(),
                fab = floating_action_button,
            );
        },
    );
}

/// The content's padding (Compose's `object : PaddingValues` of ScaffoldLayout): its sides read from `holder`,
/// which the layout sets as it measures: Compose's `mutableStateOf(PaddingValues(0.dp))` it sets to
/// `PaddingValues(top, bottom, start, end)` (confined: a `PaddingValues` isn't `Send`).
struct ScaffoldContentPadding {
    holder: MutableState<PaddingValues>,
}

impl ScaffoldContentPadding {
    fn padding_holder(&self) -> PaddingValues {
        self.holder.get()
    }
}

impl CustomPaddingValues for ScaffoldContentPadding {
    fn calculate_left_padding(&self, layout_direction: LayoutDirection) -> Dp {
        self.padding_holder().calculate_left_padding(layout_direction)
    }

    fn calculate_top_padding(&self) -> Dp {
        self.padding_holder().calculate_top_padding()
    }

    fn calculate_right_padding(&self, layout_direction: LayoutDirection) -> Dp {
        self.padding_holder().calculate_right_padding(layout_direction)
    }

    fn calculate_bottom_padding(&self) -> Dp {
        self.padding_holder().calculate_bottom_padding()
    }
}

/// The scaffold's layout (Compose's private `ScaffoldLayout`): `top_bar` at the top, `content` (the main body,
/// given the padding the bars and `content_window_insets` leave) under everything, `snackbar` above the floating
/// action button `fab` (where `fab_position` says), above `bottom_bar` at the bottom; each slot's layouts drawn in
/// that order (their z indices). 1.6 measures what each slot emits as it is — no `Box` around a slot (alpha17's) —:
/// a slot emitting nothing has no size, a FAB emitting only empty layouts counts as none, several layouts in a
/// slot are placed together (the slot as tall and wide as its tallest and widest). The body is composed last, once
/// its padding is set.
#[kompozable]
fn ScaffoldLayout(
    fab_position: FabPosition,
    top_bar: impl Fn() + 'static,
    content: impl Fn(PaddingValues) + 'static,
    snackbar: impl Fn() + 'static,
    fab: impl Fn() + 'static,
    content_window_insets: WindowInsets,
    bottom_bar: impl Fn() + 'static,
) {
    // Create the backing value for the content padding
    // These values will be updated during measurement, but before subcomposing the body content
    // Remembering and updating a single PaddingValues avoids needing to recompose when the values
    // change
    let (padding_holder, content_padding) = remember(|| {
        let holder = mutable_confined_state_of(PaddingValues::all(Dp(0.0)));
        (holder.clone(), PaddingValues::custom(ScaffoldContentPadding { holder }))
    });

    // (Compose subcomposes each slot lambda as it is, composed again when it is another lambda: here each slot
    // kept by its identity — each closure parameter's identity is `__kz_id_<name>`, bound by `#[kompozable]` —.
    // Compose's body is a new lambda each measure, `{ content(contentPadding) }`, whose call then skips while
    // `content` and the padding object are the same; here it is kept while `content` is, which is the same.)
    let top_bar_content = slot_content(Memoized::new(top_bar, __kz_id_top_bar));
    let snackbar_content = slot_content(Memoized::new(snackbar, __kz_id_snackbar));
    // (stage 19, KompozR's own: the button floats over the content, anchored to the bottom — what a window's minimum
    // from `SmoothScaling` keeps clear of the content it shows whole; a box of the button's size, no node of its own
    // in the semantics)
    let fab_content: Rc<dyn Fn()> = Memoized::new(fab, __kz_id_fab).remember(|fab| {
        Rc::new(move || {
            let fab = fab.clone();
            Box(
                modifier = Modifier.content_role(kompoz_ui::layout::FixedContentRole::Floating),
                propagate_min_constraints = true,
                content = move || fab(),
            );
        }) as Rc<dyn Fn()>
    });
    let body_content: Rc<dyn Fn()> = Memoized::new(content, __kz_id_content)
        .remember(move |content| Rc::new(move || content(content_padding.clone())) as Rc<dyn Fn()>);
    let bottom_bar_content = slot_content(Memoized::new(bottom_bar, __kz_id_bottom_bar));
    // (stage 19, KompozR's own) Where a container shows only part of it (a SmoothScaling's content larger than the
    // window: `LocalShownArea`), the bars, the button and the snackbar keep to that part — laid out at most as wide,
    // placed in it as the content scrolls under them.
    let area: Option<Rc<dyn ShownArea>> = LocalShownArea.current().map(|a| a.0);
    SubcomposeLayout(
        measure_policy = move |scope, constraints| {
            let layout_width = constraints.max_width;
            let layout_height = constraints.max_height;
            let layout_direction = scope.layout_direction();
            let density = scope.density();

            let loose_constraints: Constraints = Constraints { min_width: 0, min_height: 0, ..constraints };
            let layout = IntSize::new(layout_width, layout_height);
            let room = shown_room(area.as_deref(), layout);
            // (what belongs to the window: no wider than the part of it shown)
            let shown_constraints =
                Constraints { max_width: room.width.min(loose_constraints.max_width), ..loose_constraints };

            // respect only bottom and horizontal for snackbar and fab
            let left_inset = content_window_insets.get_left(&density, layout_direction);
            let right_inset = content_window_insets.get_right(&density, layout_direction);
            let bottom_inset = content_window_insets.get_bottom(&density);

            let measure_all = |measurables: Vec<Rc<dyn Measurable>>, constraints: Constraints| -> Vec<Placeable> {
                measurables.iter().map(|it| it.measure(constraints)).collect()
            };
            // (Kotlin's `fastMaxBy { it.height }?.height` and `… { it.width }?.width`)
            let max_height = |placeables: &[Placeable]| placeables.iter().map(|it| it.height()).max();
            let max_width = |placeables: &[Placeable]| placeables.iter().map(|it| it.width()).max();

            let top_bar_placeables = measure_all(
                scope.subcompose_shared(ScaffoldLayoutContent::TopBar, top_bar_content.clone()),
                shown_constraints,
            );
            let top_bar_height = max_height(&top_bar_placeables).unwrap_or(0);

            let snackbar_placeables = measure_all(
                scope.subcompose_shared(ScaffoldLayoutContent::Snackbar, snackbar_content.clone()),
                shown_constraints.offset(-left_inset - right_inset, -bottom_inset),
            );
            let snackbar_height = max_height(&snackbar_placeables).unwrap_or(0);
            let snackbar_width = max_width(&snackbar_placeables).unwrap_or(0);

            // (Kotlin's `fastMapNotNull { measure(…).takeIf { it.height != 0 && it.width != 0 } }`)
            let fab_placeables: Vec<Placeable> = measure_all(
                scope.subcompose_shared(ScaffoldLayoutContent::Fab, fab_content.clone()),
                shown_constraints.offset(-left_inset - right_inset, -bottom_inset),
            )
            .into_iter()
            .filter(|it| it.height() != 0 && it.width() != 0)
            .collect();

            let fab_spacing = density.round_to_px(FabSpacing);
            let fab_placement = if !fab_placeables.is_empty() {
                let fab_width = max_width(&fab_placeables).unwrap_or(0);
                let fab_height = max_height(&fab_placeables).unwrap_or(0);
                // FAB distance from the left of the layout, taking into account LTR / RTL
                let fab_left_offset = match fab_position {
                    FabPosition::Start => {
                        if layout_direction == LayoutDirection::Ltr {
                            fab_spacing + left_inset
                        } else {
                            layout_width - fab_spacing - fab_width - right_inset
                        }
                    }
                    FabPosition::End | FabPosition::EndOverlay => {
                        if layout_direction == LayoutDirection::Ltr {
                            layout_width - fab_spacing - fab_width - right_inset
                        } else {
                            fab_spacing + left_inset
                        }
                    }
                    _ => (layout_width - fab_width + left_inset - right_inset) / 2,
                };

                Some(FabPlacement { left: fab_left_offset, width: fab_width, height: fab_height })
            } else {
                None
            };

            let bottom_bar_placeables = measure_all(
                scope.subcompose_shared(ScaffoldLayoutContent::BottomBar, bottom_bar_content.clone()),
                shown_constraints,
            );
            // (none where the bottom bar emits nothing: an empty layout it emits is a bar 0 px tall)
            let bottom_bar_height = max_height(&bottom_bar_placeables);

            let fab_offset_from_bottom = fab_placement.as_ref().map(|it| {
                match bottom_bar_height {
                    Some(bottom_bar_height) if fab_position != FabPosition::EndOverlay => {
                        // Total height is the bottom bar height + the FAB height + the padding
                        // between the FAB and bottom bar
                        bottom_bar_height + it.height + fab_spacing
                    }
                    _ => it.height + fab_spacing + content_window_insets.get_bottom(&density),
                }
            });

            let snackbar_offset_from_bottom = if snackbar_height != 0 {
                snackbar_height
                    + fab_offset_from_bottom
                        .or(bottom_bar_height)
                        .unwrap_or_else(|| content_window_insets.get_bottom(&density))
            } else {
                0
            };

            // Update the backing state for the content padding before subcomposing the body
            let insets = content_window_insets.as_padding_values_with(density);
            padding_holder.set(PaddingValues::new(
                insets.calculate_start_padding(layout_direction),
                if top_bar_placeables.is_empty() {
                    insets.calculate_top_padding()
                } else {
                    density.to_dp(top_bar_height as f32)
                },
                insets.calculate_end_padding(layout_direction),
                match bottom_bar_height {
                    Some(height) => density.to_dp(height as f32),
                    None => insets.calculate_bottom_padding(),
                },
            ));

            let body_content_placeables = measure_all(
                scope.subcompose_shared(ScaffoldLayoutContent::MainContent, body_content.clone()),
                loose_constraints,
            );

            let content_window_insets = content_window_insets.clone();
            let area = area.clone();
            scope.layout(layout_width, layout_height, move |p| {
                // (KompozR's own: the place it would have, kept in the part shown)
                let shown = |it: &Placeable, x: i32, y: i32| {
                    keep_in_shown_area(
                        area.as_deref(),
                        layout,
                        IntSize::new(it.width(), it.height()),
                        IntOffset::new(x, y),
                    )
                };
                // (each slot's z index orders their drawing: Compose 1.6's, the order alpha17 placed them in)
                for it in &top_bar_placeables {
                    let at = shown(it, 0, 0);
                    named_args!(p.place(it, at.x, at.y, z_index = TopBarZIndex));
                }
                for it in &body_content_placeables {
                    named_args!(p.place(it, 0, 0, z_index = ContentZIndex));
                }
                for it in &snackbar_placeables {
                    let at = shown(
                        it,
                        (layout_width - snackbar_width + content_window_insets.get_left(&density, layout_direction)
                            - content_window_insets.get_right(&density, layout_direction))
                            / 2,
                        layout_height - snackbar_offset_from_bottom,
                    );
                    named_args!(p.place(it, at.x, at.y, z_index = SnackbarZIndex));
                }
                // Explicitly not using placeRelative here as `leftOffset` already accounts for RTL
                if let (Some(placement), Some(fab_offset_from_bottom)) = (&fab_placement, fab_offset_from_bottom) {
                    for it in &fab_placeables {
                        let at = shown(it, placement.left, layout_height - fab_offset_from_bottom);
                        named_args!(p.place(it, at.x, at.y, z_index = FabZIndex));
                    }
                }
                // The bottom bar is always at the bottom of the layout
                for it in &bottom_bar_placeables {
                    let at = shown(it, 0, layout_height - bottom_bar_height.unwrap_or(0));
                    named_args!(p.place(it, at.x, at.y, z_index = BottomBarZIndex));
                }
            })
        },
    );
}

/// A slot's content kept by its identity (Compose subcomposes the slot lambda itself): made again when the slot is
/// another lambda. `slot` comes with its identity as a memoized closure (a restartable composable's
/// `__kz_id_<name>`, what `#[kompozable]` binds beside a closure parameter).
#[track_caller]
fn slot_content(slot: Memoized<impl Fn() + Clone + 'static>) -> Rc<dyn Fn()> {
    slot.remember(|slot| Rc::new(slot) as Rc<dyn Fn()>)
}

/// The scaffold's defaults (Compose's `object ScaffoldDefaults`): its composables are methods of the value, as
/// Kotlin reads them (`ScaffoldDefaults.content_window_insets()`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ScaffoldDefaults;

impl ScaffoldDefaults {
    /// The insets the scaffold's content slot is given and consumes by default (Compose's `contentWindowInsets`):
    /// the system bars' (Compose's internal `WindowInsets.systemBarsForVisualComponents`).
    #[track_caller]
    pub fn content_window_insets(&self) -> WindowInsets {
        system_bars_for_visual_components()
    }
}

/// Where a [`Scaffold`]'s floating action button goes (Compose's value class `FabPosition`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FabPosition(i32);

impl FabPosition {
    /// At the bottom of the screen at the start, above the bottom bar (a `NavigationBar`), if there is one.
    pub const Start: FabPosition = FabPosition(0);
    /// At the bottom of the screen in the center, above the bottom bar, if there is one.
    pub const Center: FabPosition = FabPosition(1);
    /// At the bottom of the screen at the end, above the bottom bar, if there is one.
    pub const End: FabPosition = FabPosition(2);
    /// At the bottom of the screen at the end, over the bottom bar, if there is one.
    pub const EndOverlay: FabPosition = FabPosition(3);
}

/// Compose's toString (`FabPosition.End`).
impl fmt::Display for FabPosition {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match *self {
            FabPosition::Start => "FabPosition.Start",
            FabPosition::Center => "FabPosition.Center",
            FabPosition::End => "FabPosition.End",
            _ => "FabPosition.EndOverlay",
        })
    }
}

impl fmt::Debug for FabPosition {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Where a [`Scaffold`] places its floating action button (Compose's internal `FabPlacement`): its offset from the
/// left of the bottom bar (already right to left's), its width and its height.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FabPlacement {
    pub(crate) left: i32,
    // (read by nothing in M15, as in Compose: what read it in older material3s, LocalFabPlacement, is gone)
    #[allow(dead_code)]
    pub(crate) width: i32,
    pub(crate) height: i32,
}

/// The FAB's spacing above the bottom bar / the bottom of the scaffold (Compose's `FabSpacing`).
const FabSpacing: Dp = Dp(16.0);

// The slots' z indices (Compose 1.6's): the body under the top bar, under the snackbar, the bottom bar, the FAB.
const ContentZIndex: f32 = 0.0;
const TopBarZIndex: f32 = 1.0;
const SnackbarZIndex: f32 = 2.0;
const BottomBarZIndex: f32 = 3.0;
const FabZIndex: f32 = 4.0;

/// The scaffold's slots (Compose's `ScaffoldLayoutContent`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ScaffoldLayoutContent {
    TopBar,
    MainContent,
    Snackbar,
    Fab,
    BottomBar,
}
