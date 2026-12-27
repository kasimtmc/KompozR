//! Material Expressive's FAB menu, as Compose's FloatingActionButtonMenu.kt: a [`ToggleFloatingActionButton`] (a FAB
//! growing round and turning primary as it is checked, its icon following by
//! [`ToggleFloatingActionButtonModifiers::animate_icon`]) opening a [`FloatingActionButtonMenu`] — a column of
//! [`FloatingActionButtonMenuItem`](FloatingActionButtonMenuScope::FloatingActionButtonMenuItem) pills above it, shown
//! one after the other from the button up, each widening and fading in — and [`ToggleFloatingActionButtonDefaults`]
//! (the button's colors and sizes as functions of the checked progress).
//!
//! Compose's scopes are interfaces (the item an extension function of the menu's); here structs whose composables
//! are methods. The Kotlin syntax calls `FloatingActionButtonMenuItem(…)` inside the menu's lambda on its implicit
//! receiver, and reads `checkedProgress` inside a toggleable FAB's (a lambda kept past it — a graphics layer's block —
//! holding a clone of the scope).
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/FloatingActionButtonMenu.kt` (Copyright 2024 The
//! Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use crate::color_scheme::content_color_for;
use crate::interactive_component_size::LocalMinimumInteractiveComponentSize;
use crate::material_theme::MaterialTheme;
use crate::ripples::ripple;
use crate::surface::ClickableSurface;
use crate::text::LocalTextStyle;
use crate::tokens::{
    FabBaselineTokens, FabLargeTokens, FabMediumTokens, FabMenuBaselineTokens, FabPrimaryContainerTokens,
    MotionSchemeKeyTokens,
};
use kompoz_animation::{
    Animatable, AnimationVector1D, FiniteAnimationSpec, VectorConverter, animate_float_as_state, spring,
};
use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope};
use kompoz_foundation::layout::Arrangement;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{
    BlendMode, Color, ColorFilter, Constraints, CornerRadius, Density, Dp, GenericShape, Path, PathDirection,
    RoundRect, Shape, Size, lerp_color, lerp_dp,
};
use kompoz_runtime::{
    KompozitionLocalProvider, MutableState, kompozable, kompozable_block, mutable_confined_state_of,
    mutable_float_state_of, mutable_int_state_of, mutable_state_of, named, named_args, remember, remember_keyed,
    remember_updated_state, without_read_observation,
};
use kompoz_ui::focus::FocusRequester;
use kompoz_ui::input::{Key, KeyEvent, KeyEventType};
use kompoz_ui::layout::{
    HorizontalRuler, Layout, LayoutModifierNode, Measurable, MeasureResult, MeasureScope, ParentDataModifierNode,
    measure_policy,
};
use kompoz_ui::platform::LocalDensity;
use kompoz_ui::semantics::{SemanticsConfiguration, SemanticsModifierNode};
use kompoz_ui::{
    Alignment, HorizontalAlignment, Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

// ---- The menu --------------------------------------------------------------------------------------------------

/// A FAB menu (Compose's `FloatingActionButtonMenu`): `button` (typically a [`ToggleFloatingActionButton`] checked
/// while `expanded`) 16 dp above its bottom, and above it `content` (in a [`FloatingActionButtonMenuScope`]:
/// typically [`FloatingActionButtonMenuItem`](FloatingActionButtonMenuScope::FloatingActionButtonMenuItem)s) in a
/// column 4 dp apart, 8 dp above the button, each line placed by `horizontal_alignment` (at the end by default), as
/// the button is. The items are composed once the menu has first expanded (1.6: none before); as it expands they show
/// one after the other from the button up (closing, from the top down), each widening and fading in; the column
/// scrolls when it is taller than there is room for, and is a traversal group coming before the button. With
/// `modifier`, 16 dp in at the sides. Tab (Shift not held), Down or the keypad's Down from the button while expanded
/// moves the focus to the first item.
#[kompozable]
pub fn FloatingActionButtonMenu(
    expanded: bool,
    button: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(Alignment::End)] horizontal_alignment: HorizontalAlignment,
    content: impl Fn(&FloatingActionButtonMenuScope) + 'static,
) {
    let button_height = remember(|| mutable_int_state_of(0));
    let focus_requester = remember(FocusRequester::new);
    let current_expanded = remember_updated_state!(expanded);
    let compose_items = remember(|| mutable_state_of(false));
    if expanded {
        compose_items.set(true);
    }

    let column_height = button_height.clone();
    let column_alignment = horizontal_alignment.clone();
    let content: Rc<dyn Fn(&FloatingActionButtonMenuScope)> = Rc::new(content);
    let button: Rc<dyn Fn()> = Rc::new(button);
    let measured_height = button_height.clone();
    let placed_alignment = horizontal_alignment;
    Layout(
        modifier = named_args!(modifier.padding_hv(horizontal = FabMenuPaddingHorizontal)),
        content = move || {
            let (expanded_now, composing) = (current_expanded.clone(), compose_items.clone());
            FloatingActionButtonMenuItemColumn(
                Modifier.focus_requester(&focus_requester),
                Rc::new(move || expanded_now.get()),
                Rc::new(move || composing.get()),
                column_alignment.clone(),
                {
                    let height = column_height.clone();
                    Rc::new(move || height.get())
                },
                content.clone(),
            );

            let focus_requester = focus_requester.clone();
            let button = button.clone();
            let current_expanded = current_expanded.clone();
            Box(
                modifier = Modifier.on_key_event(move |it: &KeyEvent| {
                    // For keyboard a11y, the focus order should go from the fab menu button to the
                    // first item at the top.
                    if current_expanded.get()
                        && it.r#type == KeyEventType::KeyDown
                        && ((it.key == Key::Tab && !it.is_shift_pressed())
                            || it.key == Key::DirectionDown
                            || it.key == Key::NumPadDirectionDown)
                    {
                        focus_requester.request_focus();
                        return true;
                    }
                    false
                }),
                content = move || button(),
            );
        },
        measure_policy = measure_policy(move |scope, measurables, constraints| {
            let button_padding_bottom = scope.round_to_px(FabMenuButtonPaddingBottom);
            let button_placeable = measurables.get(1).map(|measurable| {
                let placeable = measurable.measure(constraints);
                measured_height.set(placeable.height());
                placeable
            });
            let menu_items_placeable = measurables[0].measure(constraints);

            let suggested_width = button_placeable.as_ref().map_or(0, |b| b.width()).max(menu_items_placeable.width());
            let suggested_height = button_placeable
                .as_ref()
                .map_or(0, |b| b.height() + button_padding_bottom)
                .max(menu_items_placeable.height());

            let width = suggested_width.min(constraints.max_width);
            let height = suggested_height.min(constraints.max_height);

            let horizontal_alignment = placed_alignment.clone();
            let layout_direction = scope.layout_direction();
            scope.layout(width, height, move |p| {
                let menu_items_x = horizontal_alignment.align(menu_items_placeable.width(), width, layout_direction);
                p.place(&menu_items_placeable, menu_items_x, 0);

                if let Some(button_placeable) = &button_placeable {
                    let button_x = horizontal_alignment.align(button_placeable.width(), width, layout_direction);
                    let button_y = height - button_placeable.height() - button_padding_bottom;
                    p.place(button_placeable, button_x, button_y);
                }
            })
        }),
    );
}

/// The menu's items (Compose's private `FloatingActionButtonMenuItemColumn`): a column of them — composed once
/// `compose_items` says so —, as many shown from the bottom as the scope's stagger animation (an `Int` along the slow
/// effects spec, a spring's settling at 1) counts towards all of them while `expanded`, none otherwise — each told
/// by [`menu_item_ruler`] how far up the shown ones reach. Room is kept below for the button (`button_height`). Gone
/// (0 tall) once no item is visible; scrolling where taller than the room it is given (the room read by a layout
/// before the scroll, which makes it unbounded).
#[kompozable]
fn FloatingActionButtonMenuItemColumn(
    modifier: Modifier,
    expanded: Rc<dyn Fn() -> bool>,
    compose_items: Rc<dyn Fn() -> bool>,
    horizontal_alignment: HorizontalAlignment,
    button_height: Rc<dyn Fn() -> i32>,
    content: Rc<dyn Fn(&FloatingActionButtonMenuScope)>,
) {
    let alignment = horizontal_alignment.clone();
    let scope = remember(move || FloatingActionButtonMenuScope::new(alignment));
    scope.inner.horizontal_alignment.set(horizontal_alignment.clone());
    let coroutine_scope = remember_coroutine_scope();
    // TODO Load the motionScheme tokens from the component tokens file
    let slow_effects: Arc<dyn FiniteAnimationSpec<i32>> = MotionSchemeKeyTokens::SlowEffects.value();
    let spring_parameters = MaterialTheme::motion_scheme().specs().slow_effects().spring_parameters();
    let stagger_anim_spec = remember_keyed(SpecKey(slow_effects.clone()), move || match spring_parameters {
        // Apply a small visibilityThreshold to the provided SpringSpec to avoid a delay in the
        // appearance of the last item when the list is populated.
        Some((damping_ratio, stiffness)) => Arc::new(spring(damping_ratio, stiffness, Some(1))),
        None => slow_effects,
    });

    let scrolled = if scope.inner.items_need_vertical_scroll.get() {
        let constraints_scope = scope.clone();
        let scroll_state = remember_scroll_state();
        named_args!(
            Modifier
                .layout(move |measure_scope, measurable, constraints| {
                    // Use a layout modifier before the verticalScroll to get the original
                    // constraints from the parent, since verticalScroll will cause the constraints
                    // max height to be infinity.
                    constraints_scope.inner.original_constraints_max_height.set(constraints.max_height);
                    let placeable = measurable.measure(constraints);
                    constraints_scope.inner.original_constraints_max_height.set(Constraints::Infinity);
                    measure_scope.layout(placeable.width(), placeable.height(), move |p| p.place(&placeable, 0, 0))
                })
                .vertical_scroll(&scroll_state, enabled = expanded())
        )
    } else {
        Modifier
    };
    let content_scope = scope.clone();
    Layout(
        modifier = modifier
            .clip_to_bounds()
            .semantics(|s: &mut SemanticsConfiguration| {
                s.set_is_traversal_group(true);
                s.set_traversal_index(-0.9);
            })
            .then(scrolled),
        content = move || {
            if compose_items() {
                content(&content_scope);
            }
        },
        measure_policy = measure_policy(move |measure_scope, measurables, constraints| {
            let item_count = measurables.len() as i32;
            let target = if expanded() { item_count } else { 0 };
            let visible_count = FloatingActionButtonMenuScopeImpl::update_target(
                &scope.inner,
                target,
                &coroutine_scope,
                stagger_anim_spec.clone(),
            );

            let placeables: Vec<_> = measurables.iter().map(|measurable| measurable.measure(constraints)).collect();
            let width = placeables.iter().map(|p| p.width()).max().unwrap_or(0);

            let vertical_spacing = measure_scope.round_to_px(FabMenuItemSpacingVertical);
            let vertical_spacing_height =
                if !placeables.is_empty() { vertical_spacing * (placeables.len() as i32 - 1) } else { 0 };
            let current_button_height = button_height();
            let bottom_padding = if current_button_height > 0 {
                current_button_height
                    + measure_scope.round_to_px(FabMenuButtonPaddingBottom)
                    + measure_scope.round_to_px(FabMenuPaddingBottom)
            } else {
                0
            };
            let height = placeables.iter().map(|p| p.height()).sum::<i32>() + vertical_spacing_height + bottom_padding;
            let mut visible_height = bottom_padding as f32;
            if visible_count > 0 {
                for (index, placeable) in placeables.iter().enumerate() {
                    if index as i32 >= item_count - visible_count {
                        visible_height += placeable.height() as f32;
                        if index < placeables.len() - 1 {
                            visible_height += vertical_spacing as f32;
                        }
                    }
                }
            }

            let final_height = if placeables.iter().any(is_visible) { height } else { 0 };
            let room = scope.inner.original_constraints_max_height.get().min(constraints.max_height);
            scope.inner.items_need_vertical_scroll.set(final_height > room);

            let horizontal_alignment = horizontal_alignment.clone();
            let ruler_value = height as f32 - visible_height;
            let layout_direction = measure_scope.layout_direction();
            measure_scope.layout_with_rulers(
                width,
                final_height,
                move |r| r.provides(menu_item_ruler(), ruler_value),
                move |p| {
                    let mut y = 0;
                    let count = placeables.len();
                    for (index, placeable) in placeables.iter().enumerate() {
                        let x = horizontal_alignment.align(placeable.width(), width, layout_direction);
                        p.place(placeable, x, y);
                        y += placeable.height();
                        if index < count - 1 {
                            y += vertical_spacing;
                        }
                    }
                },
            )
        }),
    );
}

/// An animation spec as a key, by its instance (Kotlin's `remember(slowEffects)`: the theme's spec objects).
struct SpecKey(Arc<dyn FiniteAnimationSpec<i32>>);

impl PartialEq for SpecKey {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The scope of a [`FloatingActionButtonMenu`]'s content (Compose's interface `FloatingActionButtonMenuScope`, made
/// by its private `FloatingActionButtonMenuScopeImpl`, one remembered per menu since 1.6): where its items are made,
/// aligned as the menu says (a state: its items follow a new alignment without being made again).
#[derive(Clone)]
pub struct FloatingActionButtonMenuScope {
    inner: Rc<FloatingActionButtonMenuScopeImpl>,
}

/// Compose's private `FloatingActionButtonMenuScopeImpl`: the alignment, whether the column scrolls, the room it was
/// given, and the stagger animation of the items shown.
struct FloatingActionButtonMenuScopeImpl {
    horizontal_alignment: MutableState<HorizontalAlignment>,
    items_need_vertical_scroll: MutableState<bool>,
    original_constraints_max_height: Cell<i32>,
    visible_count: MutableState<i32>,
    target_item_count: Cell<i32>,
    stagger_anim: RefCell<Option<Animatable<i32, AnimationVector1D>>>,
}

impl FloatingActionButtonMenuScope {
    fn new(horizontal_alignment: HorizontalAlignment) -> FloatingActionButtonMenuScope {
        FloatingActionButtonMenuScope {
            inner: Rc::new(FloatingActionButtonMenuScopeImpl {
                horizontal_alignment: mutable_confined_state_of(horizontal_alignment),
                items_need_vertical_scroll: mutable_state_of(false),
                original_constraints_max_height: Cell::new(Constraints::Infinity),
                visible_count: mutable_int_state_of(0),
                target_item_count: Cell::new(-1),
                stagger_anim: RefCell::new(None),
            }),
        }
    }
}

impl FloatingActionButtonMenuScopeImpl {
    /// Whether the items are composed before the column has been measured (Compose's `isInitiallyVisible`): they
    /// show at once, unanimated.
    fn is_initially_visible(&self) -> bool {
        self.target_item_count.get() < 0
    }

    /// The count of items shown, `target` the count to show (Compose's `updateTarget`): taken at once the first
    /// time, else animated to along `animation_spec` as it changes.
    fn update_target(
        &self,
        target: i32,
        coroutine_scope: &CoroutineScope,
        animation_spec: Arc<dyn FiniteAnimationSpec<i32>>,
    ) -> i32 {
        if self.target_item_count.get() < 0 {
            self.target_item_count.set(target);
            self.visible_count.set(target);
        } else if self.target_item_count.get() != target {
            self.target_item_count.set(target);
            let anim = self
                .stagger_anim
                .borrow_mut()
                .get_or_insert_with(|| Animatable((self.visible_count.peek(), i32::VectorConverter)))
                .clone();
            let visible_count = self.visible_count.clone();
            coroutine_scope.launch(async move {
                named_args!(anim.animate_to(
                    target,
                    animation_spec = animation_spec,
                    block = Some(Box::new(move |a: &Animatable<i32, AnimationVector1D>| visible_count.set(a.value()))),
                ))
                .await;
            });
        }
        self.visible_count.get()
    }
}

impl std::fmt::Debug for FloatingActionButtonMenuScope {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("FloatingActionButtonMenuScope")
            .field("horizontal_alignment", &self.inner.horizontal_alignment.peek())
            .finish()
    }
}

#[named]
impl FloatingActionButtonMenuScope {
    /// How the menu's items are aligned (Compose's `horizontalAlignment`).
    pub fn horizontal_alignment(&self) -> HorizontalAlignment {
        self.inner.horizontal_alignment.get()
    }

    /// A FAB menu item (Compose's `FloatingActionButtonMenuScope.FloatingActionButtonMenuItem`): a pill — a
    /// clickable [`Surface`](crate::Surface) of `container_color` (the scheme's primary container by default), its
    /// content in `content_color` (None is Kotlin's default, `contentColorFor(container_color)`) — 56 dp tall and at
    /// least as wide, 24 dp in at the sides, `icon` then `text` (title medium) 8 dp apart; `on_click` called when it is
    /// clicked. As the menu shows it (its place reached by the shown ones) it widens from nothing (from where the
    /// menu aligns it) along the fast spatial spec and fades in along the fast effects one, closing the other way (an
    /// item composed before the menu was first measured starts shown); invisible, it isn't placed and tells
    /// accessibility nothing. Keeps no 48 dp of room (its pill is 56). Composable.
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub fn FloatingActionButtonMenuItem(
        &self,
        on_click: impl Fn() + 'static,
        text: impl Fn() + 'static,
        icon: impl Fn() + 'static,
        #[default(Modifier)] modifier: Modifier,
        #[default(MaterialTheme::color_scheme().primary_container)] container_color: Color,
        #[default(None)] content_color: Option<Color>,
    ) {
        kompozable_block!({
            let content_color = content_color.unwrap_or_else(|| content_color_for(container_color));
            let initially_visible = self.inner.is_initially_visible();
            let width_progress = remember(move || mutable_float_state_of(if initially_visible { 1.0 } else { 0.0 }));
            FloatingActionButtonMenuItemImpl(
                self.inner.horizontal_alignment.clone(),
                width_progress,
                Rc::new(on_click),
                Rc::new(text),
                Rc::new(icon),
                modifier,
                container_color,
                content_color,
            );
        });
    }
}

/// The body of [`FloatingActionButtonMenuScope::FloatingActionButtonMenuItem`] (a composable of its own: restartable
/// as Compose's).
#[kompozable]
#[allow(clippy::too_many_arguments)]
fn FloatingActionButtonMenuItemImpl(
    horizontal_alignment: MutableState<HorizontalAlignment>,
    width_progress: MutableState<f32>,
    on_click: Rc<dyn Fn()>,
    text: Rc<dyn Fn()>,
    icon: Rc<dyn Fn()>,
    modifier: Modifier,
    container_color: Color,
    content_color: Color,
) {
    // TODO Load the motionScheme tokens from the component tokens file
    let width_spring: Arc<dyn FiniteAnimationSpec<f32>> = MotionSchemeKeyTokens::FastSpatial.value();
    let alpha_spring: Arc<dyn FiniteAnimationSpec<f32>> = MotionSchemeKeyTokens::FastEffects.value();

    // Disable min interactive component size because it interferes with the item expand
    // animation and we know we are meeting the size requirements below.
    KompozitionLocalProvider(&[LocalMinimumInteractiveComponentSize.provides(Dp(0.0))], move || {
        let (text, icon) = (text.clone(), icon.clone());
        let horizontal_alignment = horizontal_alignment.clone();
        let content_width_progress = width_progress.clone();
        let on_click = on_click.clone();
        ClickableSurface(
            move || on_click(),
            modifier = modifier.clone().then_element(MenuItemAnimationElement {
                width_progress: width_progress.clone(),
                width_spring: width_spring.clone(),
                alpha_spring: alpha_spring.clone(),
            }),
            shape = FabMenuBaselineTokens::ListItemContainerShape.value(),
            color = container_color,
            content_color = Some(content_color),
            content = move || {
                let (width_progress, horizontal_alignment) =
                    (content_width_progress.clone(), horizontal_alignment.clone());
                let (text, icon) = (text.clone(), icon.clone());
                Row(
                    modifier = Modifier
                        .layout(move |scope, measurable, constraints| {
                            let placeable = measurable.measure(constraints);
                            let width = (placeable.width() as f32 * width_progress.get().max(0.0)).round() as i32;
                            let horizontal_alignment = horizontal_alignment.get();
                            let layout_direction = scope.layout_direction();
                            scope.layout(width, placeable.height(), move |p| {
                                let x = horizontal_alignment.align(placeable.width(), width, layout_direction);
                                p.place_with_layer(&placeable, x, 0, 0.0, |_| {});
                            })
                        })
                        .size_in_with(FabMenuItemMinWidth, FabMenuItemHeight, Dp::Unspecified, Dp::Unspecified)
                        .padding_sides_with(
                            FabMenuItemContentPaddingStart,
                            Dp(0.0),
                            FabMenuItemContentPaddingEnd,
                            Dp(0.0),
                        ),
                    vertical_alignment = Alignment::CenterVertically,
                    horizontal_arrangement = Arrangement::spaced_by_aligned(
                        FabMenuItemContentSpacingHorizontal,
                        Alignment::CenterHorizontally,
                    ),
                    content = move || {
                        icon();
                        let text = text.clone();
                        KompozitionLocalProvider(
                            &[LocalTextStyle.provides(MaterialTheme::typography().title_medium.clone())],
                            move || text(),
                        );
                    },
                );
            },
        );
    });
}

kompoz_runtime::tls::thread_local! {
    /// Compose's private `MenuItemRuler`: how far down from the column's top the shown items start (a ruler holds a
    /// reference counted value, so one per thread here; the UI is one thread).
    static MENU_ITEM_RULER: HorizontalRuler = HorizontalRuler::named("MenuItemRuler");
}

/// [`MENU_ITEM_RULER`].
fn menu_item_ruler() -> HorizontalRuler {
    MENU_ITEM_RULER.with(HorizontalRuler::clone)
}

// ---- The toggleable FAB ----------------------------------------------------------------------------------------

/// A toggleable FAB (Compose's Expressive `ToggleFloatingActionButton`), for a [`FloatingActionButtonMenu`]: as
/// `checked` changes, its checked progress goes from 0 to 1 (or back) along the fast spatial spec, and its container
/// — of `container_size` (56 dp, 56 checked, by default), drawn in `container_color` and rounded by
/// `container_corner_radius` (16 dp, round checked), each of the progress — follows, raised 6 dp, aligned by
/// `content_alignment` in the room of its unchecked size (shrinking to its top end by default). `content` (in a
/// [`ToggleFloatingActionButtonScope`], whose `checked_progress` it reads; typically an [`Icon`](crate::Icon) turning
/// from Add to Close at half way, with [`animate_icon`](ToggleFloatingActionButtonModifiers::animate_icon)) is
/// centered in it. A click calls `on_checked_change` with the other state; a checkbox to accessibility, rippling to
/// the corners of its unchecked size.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn ToggleFloatingActionButton(
    checked: bool,
    on_checked_change: impl Fn(bool) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(ToggleFloatingActionButtonDefaults.container_color())] container_color: Rc<dyn Fn(f32) -> Color>,
    #[default(Alignment::TopEnd)] content_alignment: Alignment,
    #[default(ToggleFloatingActionButtonDefaults.container_size())] container_size: Rc<dyn Fn(f32) -> Dp>,
    #[default(ToggleFloatingActionButtonDefaults.container_corner_radius())] container_corner_radius: Rc<
        dyn Fn(f32) -> Dp,
    >,
    content: impl Fn(&ToggleFloatingActionButtonScope) + 'static,
) {
    let checked_progress = animate_float_as_state(
        if checked { 1.0 } else { 0.0 },
        // TODO Load the motionScheme tokens from the component tokens file
        animation_spec = MotionSchemeKeyTokens::FastSpatial.value(),
    );
    // (Compose's `{ checkedProgress.value }`, the same lambda each composition as Compose remembers it)
    let progress = remember(move || Rc::new(move || checked_progress.value()) as Rc<dyn Fn() -> f32>);
    ToggleFloatingActionButtonWithProgress(
        checked,
        Rc::new(on_checked_change),
        progress,
        modifier,
        container_color,
        content_alignment,
        container_size,
        container_corner_radius,
        Rc::new(content),
    );
}

/// [`ToggleFloatingActionButton`] driven by `checked_progress` (Compose's private overload taking `checkedProgress:
/// () -> Float`).
#[kompozable]
#[allow(clippy::too_many_arguments)]
fn ToggleFloatingActionButtonWithProgress(
    checked: bool,
    on_checked_change: Rc<dyn Fn(bool)>,
    checked_progress: Rc<dyn Fn() -> f32>,
    modifier: Modifier,
    container_color: Rc<dyn Fn(f32) -> Color>,
    content_alignment: Alignment,
    container_size: Rc<dyn Fn(f32) -> Dp>,
    container_corner_radius: Rc<dyn Fn(f32) -> Dp>,
    content: Rc<dyn Fn(&ToggleFloatingActionButtonScope)>,
) {
    let initial_size = {
        let container_size = container_size.clone();
        remember_keyed(ByAddress(container_size.clone()), move || container_size(0.0))
    };
    Box(
        modifier = Modifier.size(initial_size),
        content_alignment = content_alignment,
        content = move || {
            let density = LocalDensity.current();
            let fab_ripple_radius = remember_keyed((initial_size, density), move || {
                let fab_size_half = density.to_px(initial_size) / 2.0;
                density.to_dp(fab_size_half.hypot(fab_size_half))
            });
            // The ripple's focus ring (1.6: the button's own shape, Compose's remembered `GenericShape` reading the
            // radius of the progress as its outline is made). KompozR's shapes are `Send + Sync` and the progress
            // the UI thread's: the radius is kept in pixels where the layer block — run again as the progress
            // moves — writes it, and the shape reads it.
            let (focus_ring_radius, focus_ring_shape) = remember_keyed(
                (density, ByAddress(checked_progress.clone()), ByAddress(container_corner_radius.clone())),
                || {
                    let radius = Arc::new(AtomicU32::new(0.0f32.to_bits()));
                    let read = radius.clone();
                    let shape = Arc::new(GenericShape(move |path: &mut Path, size: Size, _| {
                        let radius = f32::from_bits(read.load(Ordering::Relaxed));
                        path.add_round_rect(
                            &RoundRect::from_rect_radius(size.to_rect(), CornerRadius::new(radius, radius)),
                            PathDirection::CounterClockwise,
                        );
                    })) as Arc<dyn Shape>;
                    (radius, shape)
                },
            );
            let layer_focus_ring_radius = focus_ring_radius.clone();
            let (layer_progress, layer_radius) = (checked_progress.clone(), container_corner_radius.clone());
            let (draw_progress, draw_radius, draw_color) =
                (checked_progress.clone(), container_corner_radius.clone(), container_color.clone());
            let (size_progress, size) = (checked_progress.clone(), container_size.clone());
            let on_checked_change = on_checked_change.clone();
            let scope_progress = checked_progress.clone();
            let content = content.clone();
            Box(
                modifier = modifier
                    .clone()
                    .graphics_layer_block(move |layer| {
                        layer.shadow_elevation = density.to_px(FabShadowElevation);
                        // (Compose's remembered `GenericShape { … }` reads the radius as its outline is made; KompozR's
                        // shapes are `Send + Sync` and the progress is the UI thread's, so the radius is read here —
                        // this block runs again as it changes — and the shape made of it, the same rounded rect)
                        let radius = density.to_px(layer_radius(layer_progress()));
                        layer_focus_ring_radius.store(radius.to_bits(), Ordering::Relaxed);
                        layer.shape = Arc::new(GenericShape(move |path: &mut Path, size: Size, _| {
                            path.add_round_rect(
                                &RoundRect::from_rect_radius(size.to_rect(), CornerRadius::new(radius, radius)),
                                PathDirection::CounterClockwise,
                            );
                        }));
                        layer.clip = true;
                    })
                    .draw_behind(move |d| {
                        let radius = d.to_px(draw_radius(draw_progress()));
                        named_args!(d.draw_round_rect(
                            draw_color(draw_progress()),
                            corner_radius = CornerRadius::new(radius, radius),
                        ));
                    })
                    .toggleable_indication_with(
                        checked,
                        None,
                        Some(named_args!(ripple(
                            radius = fab_ripple_radius,
                            focus_ring_shape = Some(focus_ring_shape)
                        ))),
                        true,
                        None,
                        move |on| on_checked_change(on),
                    )
                    .layout(move |scope, measurable, constraints| {
                        let placeable = measurable.measure(constraints);
                        let size_px = scope.round_to_px(size(size_progress()));
                        scope.layout(size_px, size_px, move |p| {
                            p.place(&placeable, (size_px - placeable.width()) / 2, (size_px - placeable.height()) / 2);
                        })
                    }),
                content = move || {
                    let progress = scope_progress.clone();
                    let scope = remember_keyed(ByAddress(progress.clone()), move || ToggleFloatingActionButtonScope {
                        checked_progress: progress,
                    });
                    content(&scope);
                },
            );
        },
    );
}

/// A shared value compared by its address (Kotlin's `remember(lambda)`: the same lambda instance).
struct ByAddress<T: ?Sized>(Rc<T>);

impl<T: ?Sized> PartialEq for ByAddress<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The scope of a [`ToggleFloatingActionButton`]'s content (Compose's Expressive interface
/// `ToggleFloatingActionButtonScope`): its checked progress. Cloned, it reads the same progress (what a lambda kept
/// past the content captures).
#[derive(Clone)]
pub struct ToggleFloatingActionButtonScope {
    checked_progress: Rc<dyn Fn() -> f32>,
}

impl ToggleFloatingActionButtonScope {
    /// How far checked the button is, 0 to 1 as it animates (Compose's `checkedProgress`; a state read).
    pub fn checked_progress(&self) -> f32 {
        (self.checked_progress)()
    }
}

impl std::fmt::Debug for ToggleFloatingActionButtonScope {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("ToggleFloatingActionButtonScope").field("checked_progress", &self.checked_progress()).finish()
    }
}

// ---- Defaults --------------------------------------------------------------------------------------------------

/// The toggleable FAB's defaults (Compose's Expressive `ToggleFloatingActionButtonDefaults`): its colors and sizes
/// as functions of the checked progress (0 to 1), from the unchecked FAB's (of the three sizes) to the checked round
/// close button's. Methods of the value (`ToggleFloatingActionButtonDefaults.container_size()`); Compose's
/// `Modifier.animateIcon` is [`ToggleFloatingActionButtonModifiers::animate_icon`].
///
/// Kotlin's overloads `containerSize()` / `containerSize(initialSize, finalSize)` (and the corner radius's and the icon
/// size's) are [`container_size`](Self::container_size) / [`container_size_of`](Self::container_size_of) here.
#[derive(Clone, Copy, Debug)]
pub struct ToggleFloatingActionButtonDefaults;

#[named]
impl ToggleFloatingActionButtonDefaults {
    /// The container's color: `initial_color` (the scheme's primary container) to `final_color` (its primary)
    /// (Compose's `containerColor`).
    ///
    /// Kotlin: `containerColor(initialColor: Color = MaterialTheme.colorScheme.primaryContainer, finalColor: Color = MaterialTheme.colorScheme.primary): (Float) -> Color`
    pub fn container_color(
        &self,
        #[default(MaterialTheme::color_scheme().primary_container)] initial_color: Color,
        #[default(MaterialTheme::color_scheme().primary)] final_color: Color,
    ) -> Rc<dyn Fn(f32) -> Color> {
        Rc::new(move |progress| lerp_color(initial_color, final_color, progress))
    }

    /// The container's size: `initial_size` to `final_size` (the close button's 56 dp) (Compose's
    /// `containerSize(initialSize, finalSize)`).
    ///
    /// Kotlin: `containerSize(initialSize: Dp, finalSize: Dp = FabFinalSize): (Float) -> Dp`
    pub fn container_size_of(
        &self,
        initial_size: Dp,
        #[default(FabFinalSize)] final_size: Dp,
    ) -> Rc<dyn Fn(f32) -> Dp> {
        Rc::new(move |progress| lerp_dp(initial_size, final_size, progress))
    }

    /// The FAB's container size: 56 dp to 56 (Compose's `containerSize()`).
    ///
    /// Kotlin: `containerSize(): (Float) -> Dp`
    pub fn container_size(&self) -> Rc<dyn Fn(f32) -> Dp> {
        DEFAULT_CONTAINER_SIZE.with(Rc::clone)
    }

    /// The medium FAB's container size: 80 dp to 56 (Compose's `containerSizeMedium`).
    pub fn container_size_medium(&self) -> Rc<dyn Fn(f32) -> Dp> {
        DEFAULT_CONTAINER_SIZE_MEDIUM.with(Rc::clone)
    }

    /// The large FAB's container size: 96 dp to 56 (Compose's `containerSizeLarge`).
    pub fn container_size_large(&self) -> Rc<dyn Fn(f32) -> Dp> {
        DEFAULT_CONTAINER_SIZE_LARGE.with(Rc::clone)
    }

    /// The container's corner radius: `initial_size` to `final_size` (28 dp, round) (Compose's
    /// `containerCornerRadius(initialSize, finalSize)`).
    ///
    /// Kotlin: `containerCornerRadius(initialSize: Dp, finalSize: Dp = FabFinalCornerRadius): (Float) -> Dp`
    pub fn container_corner_radius_of(
        &self,
        initial_size: Dp,
        #[default(FabFinalCornerRadius)] final_size: Dp,
    ) -> Rc<dyn Fn(f32) -> Dp> {
        Rc::new(move |progress| lerp_dp(initial_size, final_size, progress))
    }

    /// The FAB's corner radius: 16 dp to 28 (Compose's `containerCornerRadius()`).
    ///
    /// Kotlin: `containerCornerRadius(): (Float) -> Dp`
    pub fn container_corner_radius(&self) -> Rc<dyn Fn(f32) -> Dp> {
        DEFAULT_CONTAINER_CORNER_RADIUS.with(Rc::clone)
    }

    /// The medium FAB's corner radius: 20 dp to 28 (Compose's `containerCornerRadiusMedium`).
    pub fn container_corner_radius_medium(&self) -> Rc<dyn Fn(f32) -> Dp> {
        DEFAULT_CONTAINER_CORNER_RADIUS_MEDIUM.with(Rc::clone)
    }

    /// The large FAB's corner radius: 28 dp to 28 (Compose's `containerCornerRadiusLarge`).
    pub fn container_corner_radius_large(&self) -> Rc<dyn Fn(f32) -> Dp> {
        DEFAULT_CONTAINER_CORNER_RADIUS_LARGE.with(Rc::clone)
    }

    /// The icon's color: `initial_color` (the scheme's on primary container) to `final_color` (its on primary)
    /// (Compose's `iconColor`).
    ///
    /// Kotlin: `iconColor(initialColor: Color = MaterialTheme.colorScheme.onPrimaryContainer, finalColor: Color = MaterialTheme.colorScheme.onPrimary): (Float) -> Color`
    pub fn icon_color(
        &self,
        #[default(MaterialTheme::color_scheme().on_primary_container)] initial_color: Color,
        #[default(MaterialTheme::color_scheme().on_primary)] final_color: Color,
    ) -> Rc<dyn Fn(f32) -> Color> {
        Rc::new(move |progress| lerp_color(initial_color, final_color, progress))
    }

    /// The icon's size: `initial_size` to `final_size` (20 dp) (Compose's `iconSize(initialSize, finalSize)`).
    ///
    /// Kotlin: `iconSize(initialSize: Dp, finalSize: Dp = FabFinalIconSize): (Float) -> Dp`
    pub fn icon_size_of(&self, initial_size: Dp, #[default(FabFinalIconSize)] final_size: Dp) -> Rc<dyn Fn(f32) -> Dp> {
        Rc::new(move |progress| lerp_dp(initial_size, final_size, progress))
    }

    /// The FAB's icon size: 24 dp to 20 (Compose's `iconSize()`).
    ///
    /// Kotlin: `iconSize(): (Float) -> Dp`
    pub fn icon_size(&self) -> Rc<dyn Fn(f32) -> Dp> {
        DEFAULT_ICON_SIZE.with(Rc::clone)
    }

    /// The medium FAB's icon size: 28 dp to 20 (Compose's `iconSizeMedium`).
    pub fn icon_size_medium(&self) -> Rc<dyn Fn(f32) -> Dp> {
        DEFAULT_ICON_SIZE_MEDIUM.with(Rc::clone)
    }

    /// The large FAB's icon size: 36 dp to 20 (Compose's `iconSizeLarge`).
    pub fn icon_size_large(&self) -> Rc<dyn Fn(f32) -> Dp> {
        DEFAULT_ICON_SIZE_LARGE.with(Rc::clone)
    }
}

kompoz_runtime::tls::thread_local! {
    // The defaults' lambdas, one each (1.6's private `DefaultContainerSize`, … vals): the same instance each call, so
    // a toggleable FAB remembering what it computes of them (keyed by the lambda) keeps it.
    static DEFAULT_CONTAINER_SIZE: Rc<dyn Fn(f32) -> Dp> = Rc::new(|progress| lerp_dp(FabInitialSize, FabFinalSize, progress));
    static DEFAULT_CONTAINER_SIZE_MEDIUM: Rc<dyn Fn(f32) -> Dp> = Rc::new(|progress| lerp_dp(FabMediumInitialSize, FabFinalSize, progress));
    static DEFAULT_CONTAINER_SIZE_LARGE: Rc<dyn Fn(f32) -> Dp> = Rc::new(|progress| lerp_dp(FabLargeInitialSize, FabFinalSize, progress));
    static DEFAULT_CONTAINER_CORNER_RADIUS: Rc<dyn Fn(f32) -> Dp> = Rc::new(|progress| lerp_dp(FabInitialCornerRadius, FabFinalCornerRadius, progress));
    static DEFAULT_CONTAINER_CORNER_RADIUS_MEDIUM: Rc<dyn Fn(f32) -> Dp> = Rc::new(|progress| lerp_dp(FabMediumInitialCornerRadius, FabFinalCornerRadius, progress));
    static DEFAULT_CONTAINER_CORNER_RADIUS_LARGE: Rc<dyn Fn(f32) -> Dp> = Rc::new(|progress| lerp_dp(FabLargeInitialCornerRadius, FabFinalCornerRadius, progress));
    static DEFAULT_ICON_SIZE: Rc<dyn Fn(f32) -> Dp> = Rc::new(|progress| lerp_dp(FabInitialIconSize, FabFinalIconSize, progress));
    static DEFAULT_ICON_SIZE_MEDIUM: Rc<dyn Fn(f32) -> Dp> = Rc::new(|progress| lerp_dp(FabMediumInitialIconSize, FabFinalIconSize, progress));
    static DEFAULT_ICON_SIZE_LARGE: Rc<dyn Fn(f32) -> Dp> = Rc::new(|progress| lerp_dp(FabLargeInitialIconSize, FabFinalIconSize, progress));
}

/// The toggleable FAB's icon modifier (Compose's `ToggleFloatingActionButtonDefaults.Modifier.animateIcon`, a member
/// extension of the object, which Kotlin imports to call as `Modifier.animateIcon(…)`; an extension trait of
/// [`Modifier`] here).
#[named(trait ToggleFloatingActionButtonModifiers)]
impl Modifier {
    /// Sizes what it modifies to `size` (24 dp to 20 by default) and tints it `color` (on primary container to on
    /// primary), each of `checked_progress` (Compose's `animateIcon`): measured at exactly that size, drawn through a
    /// layer with a tint color filter. Reads the progress as it measures and draws (no composition as it moves).
    /// Composable (its defaults read the theme).
    #[track_caller]
    fn animate_icon(
        self,
        checked_progress: Rc<dyn Fn() -> f32>,
        #[default(ToggleFloatingActionButtonDefaults.icon_color())] color: Rc<dyn Fn(f32) -> Color>,
        #[default(ToggleFloatingActionButtonDefaults.icon_size())] size: Rc<dyn Fn(f32) -> Dp>,
    ) -> Modifier {
        let measured_progress = checked_progress.clone();
        self.layout(move |scope, measurable, _| {
            let size_px = scope.round_to_px(size(measured_progress()));
            let placeable = measurable.measure(Constraints::fixed(size_px, size_px));
            scope.layout(size_px, size_px, move |p| p.place(&placeable, 0, 0))
        })
        .draw_with_cache(move |cache| {
            let layer = cache.obtain_graphics_layer();
            cache.record(&layer, |c| c.draw_content());
            layer.set_color_filter(Some(ColorFilter::tint(color(checked_progress()), BlendMode::SrcIn)));

            cache.on_draw_with_content(move |c| c.draw_layer(&layer))
        })
    }
}

// ---- Item animation --------------------------------------------------------------------------------------------

/// Compose's private data class `MenuItemAnimationElement`: equal while its width progress (by instance) and specs
/// are the same.
struct MenuItemAnimationElement {
    width_progress: MutableState<f32>,
    width_spring: Arc<dyn FiniteAnimationSpec<f32>>,
    alpha_spring: Arc<dyn FiniteAnimationSpec<f32>>,
}

impl PartialEq for MenuItemAnimationElement {
    fn eq(&self, other: &Self) -> bool {
        self.width_progress == other.width_progress
            && Arc::ptr_eq(&self.width_spring, &other.width_spring)
            && Arc::ptr_eq(&self.alpha_spring, &other.alpha_spring)
    }
}

impl ModifierNodeElement for MenuItemAnimationElement {
    type Node = MenuItemAnimationNode;

    fn create(&self) -> MenuItemAnimationNode {
        MenuItemAnimationNode::new(self.width_progress.clone(), self.width_spring.clone(), self.alpha_spring.clone())
    }

    fn update(&self, node: &mut MenuItemAnimationNode) {
        let animation = &node.animation;
        if *animation.width_progress.borrow() != self.width_progress {
            *animation.width_progress.borrow_mut() = self.width_progress.clone();
            animation.reset();
            if let Some(handle) = animation.handle.borrow().as_ref() {
                handle.invalidate_placement();
            }
        }
        *animation.width_spring.borrow_mut() = self.width_spring.clone();
        *animation.alpha_spring.borrow_mut() = self.alpha_spring.clone();
    }

    fn name(&self) -> &'static str {
        "menuItemAnimation"
    }
}

/// Compose's private `MenuItemAnimationNode` (1.6's, replacing the item's layout lambda and its `itemVisible`
/// node): as it is placed, the menu's ruler says whether the item is shown; the first time its width progress and
/// alpha are set to that at once, after that each animated to it (along the width and alpha specs, on the node's
/// coroutine scope, an animation dropped by a reset no longer writing). Placed through a layer of its alpha while
/// visible, not placed while invisible; its parent data is its visibility (the column's `isVisible`), and an
/// invisible item's semantics are cleared (read again as it turns).
struct MenuItemAnimationNode {
    animation: Rc<MenuItemAnimation>,
}

/// What the node's placement (run after its measure returns) and its element's update share.
struct MenuItemAnimation {
    width_progress: RefCell<MutableState<f32>>,
    width_spring: RefCell<Arc<dyn FiniteAnimationSpec<f32>>>,
    alpha_spring: RefCell<Arc<dyn FiniteAnimationSpec<f32>>>,
    item_alpha: MutableState<f32>,
    is_visible: MutableState<bool>,
    target: Cell<f32>,
    width_anim: RefCell<Option<Animatable<f32, AnimationVector1D>>>,
    alpha_anim: RefCell<Option<Animatable<f32, AnimationVector1D>>>,
    handle: RefCell<Option<NodeHandle>>,
}

impl MenuItemAnimationNode {
    fn new(
        width_progress: MutableState<f32>,
        width_spring: Arc<dyn FiniteAnimationSpec<f32>>,
        alpha_spring: Arc<dyn FiniteAnimationSpec<f32>>,
    ) -> MenuItemAnimationNode {
        let item_alpha = without_read_observation(|| width_progress.get());
        MenuItemAnimationNode {
            animation: Rc::new(MenuItemAnimation {
                width_progress: RefCell::new(width_progress),
                width_spring: RefCell::new(width_spring),
                alpha_spring: RefCell::new(alpha_spring),
                item_alpha: mutable_float_state_of(item_alpha),
                is_visible: mutable_state_of(item_alpha != 0.0),
                target: Cell::new(f32::NAN),
                width_anim: RefCell::new(None),
                alpha_anim: RefCell::new(None),
                handle: RefCell::new(None),
            }),
        }
    }
}

impl MenuItemAnimation {
    /// The item's alpha, and whether it is visible, its semantics read again as that turns (Compose's private
    /// `updateAlpha`).
    fn update_alpha(&self, value: f32) {
        self.item_alpha.set(value);
        let visible = value != 0.0;
        if self.is_visible.peek() != visible {
            self.is_visible.set(visible);
            if let Some(handle) = self.handle.borrow().as_ref().filter(|h| h.is_attached()) {
                handle.invalidate_semantics();
            }
        }
    }

    /// Compose's `onReset`: the animations dropped, the target forgotten, the alpha the width progress's.
    fn reset(&self) {
        *self.width_anim.borrow_mut() = None;
        *self.alpha_anim.borrow_mut() = None;
        self.target.set(f32::NAN);
        let progress = without_read_observation(|| self.width_progress.borrow().get());
        self.update_alpha(progress);
    }

    /// The new target as the item is placed: taken at once the first time, else animated to.
    fn place(self: &Rc<Self>, new_target: f32) {
        let target = self.target.get();
        if target.is_nan() {
            self.target.set(new_target);
            self.width_progress.borrow().set(new_target);
            self.update_alpha(new_target);
        } else if target != new_target {
            self.target.set(new_target);
            let Some(scope) = self.handle.borrow().as_ref().and_then(|h| h.coroutine_scope()) else { return };

            let width_anim = self
                .width_anim
                .borrow_mut()
                .get_or_insert_with(|| Animatable((self.width_progress.borrow().peek(), f32::VectorConverter)))
                .clone();
            let (this, spec, anim) = (Rc::downgrade(self), self.width_spring.borrow().clone(), width_anim.clone());
            scope.launch(async move {
                named_args!(width_anim.animate_to(
                    new_target,
                    animation_spec = spec,
                    block = Some(Box::new(move |a: &Animatable<f32, AnimationVector1D>| {
                        // (only while it is the node's animation: a reset drops it)
                        if let Some(this) = this.upgrade()
                            && this.width_anim.borrow().as_ref() == Some(&anim)
                        {
                            this.width_progress.borrow().set(a.value());
                        }
                    })),
                ))
                .await;
            });

            let alpha_anim = self
                .alpha_anim
                .borrow_mut()
                .get_or_insert_with(|| Animatable((self.item_alpha.peek(), f32::VectorConverter)))
                .clone();
            let (this, spec, anim) = (Rc::downgrade(self), self.alpha_spring.borrow().clone(), alpha_anim.clone());
            scope.launch(async move {
                named_args!(alpha_anim.animate_to(
                    new_target,
                    animation_spec = spec,
                    block = Some(Box::new(move |a: &Animatable<f32, AnimationVector1D>| {
                        if let Some(this) = this.upgrade()
                            && this.alpha_anim.borrow().as_ref() == Some(&anim)
                        {
                            this.update_alpha(a.value());
                        }
                    })),
                ))
                .await;
            });
        }
    }
}

impl ModifierNode for MenuItemAnimationNode {
    node_capabilities!(layout, parent_data, semantics);

    fn on_attach(&mut self, cx: &NodeCx) {
        *self.animation.handle.borrow_mut() = Some(cx.handle());
    }

    fn on_reset(&mut self) {
        self.animation.reset();
    }
}

impl LayoutModifierNode for MenuItemAnimationNode {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        let placeable = measurable.measure(constraints);
        let animation = self.animation.clone();
        scope.layout(placeable.width(), placeable.height(), move |p| {
            let new_target = if p.current(menu_item_ruler(), f32::INFINITY) <= 0.0 { 1.0 } else { 0.0 };
            animation.place(new_target);
            if animation.is_visible.get() {
                let item_alpha = animation.item_alpha.clone();
                p.place_with_layer(&placeable, 0, 0, move |layer| layer.alpha = item_alpha.get());
            }
        })
    }
}

/// What the column reads of an item's parent data (Compose's parent data is the node itself: its `isVisible`).
struct MenuItemVisibility(MutableState<bool>);

impl ParentDataModifierNode for MenuItemAnimationNode {
    fn modify_parent_data(&mut self, _: &Density, _: Option<Box<dyn Any>>) -> Option<Box<dyn Any>> {
        Some(Box::new(MenuItemVisibility(self.animation.is_visible.clone())))
    }
}

impl SemanticsModifierNode for MenuItemAnimationNode {
    fn should_clear_descendant_semantics(&self) -> bool {
        !self.animation.is_visible.peek()
    }

    fn apply_semantics(&mut self, _: &mut SemanticsConfiguration) {}
}

/// Whether a measured item is visible (Compose's private `Placeable.isVisible`): not unless its parent data says so,
/// visible when it has none.
fn is_visible(placeable: &kompoz_ui::layout::Placeable) -> bool {
    let Some(data) = placeable.parent_data() else { return true };
    match data.downcast_ref::<MenuItemVisibility>() {
        Some(MenuItemVisibility(visible)) => visible.get(),
        None => true,
    }
}

// ---- Values ----------------------------------------------------------------------------------------------------

const FabInitialSize: Dp = FabBaselineTokens::ContainerHeight;
const FabInitialCornerRadius: Dp = Dp(16.0);
const FabInitialIconSize: Dp = FabBaselineTokens::IconSize;
const FabMediumInitialSize: Dp = FabMediumTokens::ContainerHeight;
const FabMediumInitialCornerRadius: Dp = Dp(20.0);
const FabMediumInitialIconSize: Dp = FabMediumTokens::IconSize;
const FabLargeInitialSize: Dp = FabLargeTokens::ContainerHeight;
const FabLargeInitialCornerRadius: Dp = Dp(28.0);
const FabLargeInitialIconSize: Dp = Dp(36.0); // TODO: FabLargeTokens.IconSize is incorrect
const FabFinalSize: Dp = FabMenuBaselineTokens::CloseButtonContainerHeight;
const FabFinalCornerRadius: Dp = Dp(FabFinalSize.0 / 2.0);
const FabFinalIconSize: Dp = FabMenuBaselineTokens::CloseButtonIconSize;
const FabShadowElevation: Dp = FabPrimaryContainerTokens::ContainerElevation;
const FabMenuPaddingHorizontal: Dp = Dp(16.0);
const FabMenuPaddingBottom: Dp = FabMenuBaselineTokens::CloseButtonBetweenSpace;
const FabMenuButtonPaddingBottom: Dp = Dp(16.0);
const FabMenuItemMinWidth: Dp = FabMenuBaselineTokens::ListItemContainerHeight;
const FabMenuItemHeight: Dp = FabMenuBaselineTokens::ListItemContainerHeight;
const FabMenuItemSpacingVertical: Dp = FabMenuBaselineTokens::ListItemBetweenSpace;
const FabMenuItemContentPaddingStart: Dp = FabMenuBaselineTokens::ListItemLeadingSpace;
const FabMenuItemContentPaddingEnd: Dp = FabMenuBaselineTokens::ListItemTrailingSpace;
const FabMenuItemContentSpacingHorizontal: Dp = FabMenuBaselineTokens::ListItemIconLabelSpace;
