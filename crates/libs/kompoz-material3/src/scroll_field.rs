//! Material's scroll field, as Compose's ScrollField.kt (new in material3 1.6.0-alpha01): a wheel of numbers
//! ([`ScrollField`]: a vertical pager going round, the option in its middle the selected one), its state
//! ([`ScrollFieldState`], [`remember_scroll_field_state`]), colors ([`ScrollFieldColors`]) and defaults
//! ([`ScrollFieldDefaults`]: its height, shape, colors and item). The time picker's scroll mode
//! ([`TimeScroll`](crate::TimeScroll)) is two of them.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/ScrollField.kt` (Copyright 2026 The Android Open
//! Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use crate::calendar_locale::{default_locale, to_local_string_min};
use crate::color_scheme::DisabledAlpha;
use crate::internal::shape_util::ClipShape;
use crate::material_theme::MaterialTheme;
use crate::ripples::ripple;
use crate::shapes::ShapeDefaults;
use crate::text::Text;
use kompoz_animation::{animate_color_as_state, animate_float_as_state};
use kompoz_coroutines::remember_coroutine_scope;
use kompoz_foundation::gestures::snapping::SnapPosition;
use kompoz_foundation::interaction::MutableInteractionSource;
use kompoz_foundation::pager::{PageSize, PagerState, VerticalPager, remember_pager_state};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, Dp, Shape};
use kompoz_runtime::{KotlinProperties, kompozable, kompozable_block, named, named_args, remember, remember_keyed};
use kompoz_text::lerp_text_style;
use kompoz_ui::input::{Key, KeyEvent, KeyEventType};
use kompoz_ui::semantics::ProgressBarRangeInfo;
use kompoz_ui::{Alignment, Modifier};
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;

/// The pages a scroll field's pager has (Compose's private `InfinitePageCount`): so many that it seems to go round
/// for ever, starting in their middle.
const InfinitePageCount: i32 = 100_000;

/// A scroll field's state (Compose's `ScrollFieldState`): its pager (which goes round its `item_count` options) —
/// which option is selected and scrolled to. Cheap to clone, the same state. Panics (Compose's `require`) for no
/// items.
#[derive(Clone)]
pub struct ScrollFieldState {
    pub(crate) pager_state: PagerState,
    item_count: i32,
}

impl ScrollFieldState {
    /// Kotlin: `ScrollFieldState(pagerState: PagerState, itemCount: Int)` (its constructor is Compose's internal)
    pub(crate) fn new(pager_state: PagerState, item_count: i32) -> ScrollFieldState {
        assert!(item_count > 0, "itemCount must be greater than 0");
        ScrollFieldState { pager_state, item_count }
    }

    /// How many options it goes round (Compose's `itemCount`).
    pub fn item_count(&self) -> i32 {
        self.item_count
    }

    /// The option in the middle (Compose's `selectedOption`): the current page's.
    pub fn selected_option(&self) -> i32 {
        if self.item_count > 0 { self.pager_state.current_page() % self.item_count } else { 0 }
    }

    /// Selects `value` (kept to the options) at the next layout, the nearest way round, without animating (Compose's
    /// `selectedOption =`).
    pub fn set_selected_option(&self, value: i32) {
        if self.item_count > 0 {
            self.pager_state.request_scroll_to_page(self.calculate_target_page(value.clamp(0, self.item_count - 1)));
        }
    }

    /// Scrolls to `option` (kept to the options) at once (Compose's `scrollToOption`).
    pub fn scroll_to_option(&self, option: i32) -> impl Future<Output = ()> + 'static {
        let target_page = self.calculate_target_page(option.clamp(0, self.item_count - 1));
        named_args!(self.pager_state.scroll_to_page(target_page))
    }

    /// Glides to `option` (kept to the options) (Compose's `animateScrollToOption`).
    pub fn animate_scroll_to_option(&self, option: i32) -> impl Future<Output = ()> + 'static {
        let target_page = self.calculate_target_page(option.clamp(0, self.item_count - 1));
        named_args!(self.pager_state.animate_scroll_to_page(target_page))
    }

    /// The page of `option` in the current round (Compose's private `calculateTargetPage`).
    fn calculate_target_page(&self, option: i32) -> i32 {
        let current_context_page = self.pager_state.current_page();
        let current_option = current_context_page % self.item_count;
        let diff = option - current_option;
        current_context_page + diff
    }

    /// The option it is going to (Compose's `targetOption`): the target page's.
    pub fn target_option(&self) -> i32 {
        if self.item_count > 0 { self.pager_state.target_page() % self.item_count } else { 0 }
    }

    /// Whether it is scrolling (Compose's `isScrollInProgress`).
    pub fn is_scroll_in_progress(&self) -> bool {
        self.pager_state.is_scroll_in_progress()
    }
}

/// A scroll field's state of `item_count` options at `index` (kept to them) at first, remembered and saved (Compose's
/// `rememberScrollFieldState`): its pager in the middle of its pages, on a page of `index`.
///
/// Kotlin: `rememberScrollFieldState(itemCount: Int, index: Int = 0): ScrollFieldState`
#[kompozable]
pub fn remember_scroll_field_state(item_count: i32, #[default(0)] index: i32) -> ScrollFieldState {
    let initial_page = remember_keyed((item_count, index), || {
        let coerced_index = if item_count > 0 { index.clamp(0, item_count - 1) } else { 0 };
        (InfinitePageCount / 2) - (InfinitePageCount / 2 % item_count) + coerced_index
    });
    let pager_state = remember_pager_state(initial_page, 0.0, || InfinitePageCount);
    remember_keyed((pager_state.clone(), item_count), move || ScrollFieldState::new(pager_state, item_count))
}

/// A Material scroll field (Compose's `ScrollField`): a wheel of `state`'s options, scrolled (flung to settle on one),
/// tapped (gliding there) or stepped with the up and down arrow keys while focused, the option in its middle the
/// selected one; in [`ScrollFieldDefaults`]' shape and `colors` (disabled where not `enabled`: then it takes no
/// input). Each option is drawn by `field` (its index, whether it is selected, whether the field is enabled; by
/// default [`ScrollFieldDefaults`]' [`Item`](ScrollFieldDefaults::Item)). To accessibility it is `content_description`
/// and a slider of the pages, its value said by `field_accessibility_description` of the target option (by default
/// the option written in the locale's digits); `interaction_source` takes its focus.
///
/// Kotlin: `ScrollField(state: ScrollFieldState, contentDescription: String?, modifier: Modifier = Modifier, enabled: Boolean = true, colors: ScrollFieldColors = ScrollFieldDefaults.colors(), fieldAccessibilityDescription: (index: Int) -> String = { index -> index.toLocalString() }, interactionSource: MutableInteractionSource? = null, field: @Kompozable (index: Int, selected: Boolean, enabled: Boolean) -> Unit = { … })`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn ScrollField(
    state: ScrollFieldState,
    content_description: Option<String>,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(ScrollFieldDefaults.colors())] colors: ScrollFieldColors,
    #[default(None)] field_accessibility_description: Option<Rc<dyn Fn(i32) -> String>>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(None)] field: Option<Rc<dyn Fn(i32, bool, bool)>>,
) {
    let locale = default_locale();
    let field_accessibility_description = field_accessibility_description
        .unwrap_or_else(|| Rc::new(move |index: i32| to_local_string_min(index, 1, &locale)));
    ScrollFieldImpl(
        state,
        content_description,
        modifier,
        enabled,
        colors,
        field_accessibility_description,
        ScrollFieldDefaults::ItemHeight,
        interaction_source,
        field,
    );
}

/// The scroll field (Compose's internal `ScrollFieldImpl`): as [`ScrollField`], its options `item_height` apart (the
/// time picker's side column takes taller ones); no `field`: [`ScrollFieldDefaults`]' item in `colors`.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub(crate) fn ScrollFieldImpl(
    state: ScrollFieldState,
    content_description: Option<String>,
    modifier: Modifier,
    enabled: bool,
    colors: ScrollFieldColors,
    field_accessibility_description: Rc<dyn Fn(i32) -> String>,
    item_height: Dp,
    interaction_source: Option<MutableInteractionSource>,
    field: Option<Rc<dyn Fn(i32, bool, bool)>>,
) {
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    let scope = remember_coroutine_scope();
    let field: Rc<dyn Fn(i32, bool, bool)> = field.unwrap_or_else(|| {
        Rc::new(move |index: i32, selected: bool, enabled: bool| {
            named_args!(ScrollFieldDefaults.Item(index, selected, enabled = enabled, colors = colors));
        })
    });
    let shape = ScrollFieldDefaults.shape();

    let key_state = state.clone();
    let key_scope = scope.clone();
    let semantics_state = state.clone();
    let semantics_scope = scope.clone();
    let pager_state = state.pager_state.clone();
    VerticalPager(
        pager_state,
        user_scroll_enabled = enabled,
        modifier = modifier
            .clip(ClipShape(shape.clone()))
            .indication(
                interaction_source.clone(),
                Some(named_args!(ripple(focus_ring_shape = Some(ScrollFieldDefaults.shape())))),
            )
            .background(if enabled { colors.container_color } else { colors.disabled_container_color }, shape)
            .on_key_event(move |event: &KeyEvent| {
                if event.r#type != KeyEventType::KeyDown {
                    return false;
                }
                let direction = match event.key {
                    Key::DirectionDown => 1,
                    Key::DirectionUp => -1,
                    _ => return false,
                };
                let next_page = key_state.pager_state.target_page() + direction;
                let pager_state = key_state.pager_state.clone();
                key_scope.launch(async move { named_args!(pager_state.animate_scroll_to_page(next_page)).await });
                true
            })
            .focusable(enabled, Some(interaction_source.clone()))
            .clear_and_set_semantics(move |s| {
                if let Some(content_description) = &content_description {
                    s.set_content_description(content_description.clone());
                }
                s.set_state_description(field_accessibility_description(semantics_state.target_option()));
                s.set_progress_bar_range_info(ProgressBarRangeInfo::new(
                    semantics_state.pager_state.target_page() as f32,
                    0.0..=(InfinitePageCount - 1) as f32,
                    InfinitePageCount - 2,
                ));
                let (state, scope) = (semantics_state.clone(), semantics_scope.clone());
                s.set_progress(None, move |target_value: f32| {
                    let target_page = target_value.round() as i32;
                    if target_page != state.pager_state.target_page() {
                        let pager_state = state.pager_state.clone();
                        scope.launch(async move { named_args!(pager_state.animate_scroll_to_page(target_page)).await });
                        true
                    } else {
                        false
                    }
                });
            }),
        page_size = PageSize::Fixed(item_height),
        horizontal_alignment = Alignment::CenterHorizontally,
        snap_position = SnapPosition::Center,
        page_content = move |page: i32| {
            let index = page % state.item_count;
            let is_selected = state.pager_state.current_page() == page;
            let (click_state, click_scope, field) = (state.clone(), scope.clone(), field.clone());
            Box(
                modifier = Modifier
                    .fill_max_height()
                    .focus_properties(|p| p.can_focus = false)
                    .clickable_indication(
                        None,
                        None,
                        enabled = enabled,
                        on_click = move || {
                            let state = click_state.clone();
                            click_scope.launch(async move { state.animate_scroll_to_option(index).await });
                        },
                    )
                    .semantics(move |s| s.set_selected(is_selected))
                    // Must be the last modifier. It lets content taller than the slot, like the larger selected
                    // text, stay centered and overlap the neighbors instead of being clipped. The modifiers above
                    // still use the slot height, so the click area and semantics bounds stay one slot tall.
                    .wrap_content_height_with(Alignment::CenterVertically, true),
                content_alignment = Alignment::Center,
                content = move || field(index, is_selected, enabled),
            );
        },
    );
}

/// The colors of a scroll field (Compose's `ScrollFieldColors`): its container, its options' text and the selected
/// one's, each enabled and disabled. Made by [`ScrollFieldDefaults`]' `colors`. Equal where all are.
#[derive(Clone, Copy, Debug, PartialEq, KotlinProperties)]
pub struct ScrollFieldColors {
    pub container_color: Color,
    pub content_color: Color,
    pub selected_content_color: Color,
    pub disabled_container_color: Color,
    pub disabled_content_color: Color,
    pub disabled_selected_content_color: Color,
}

impl ScrollFieldColors {
    /// Kotlin: `ScrollFieldColors(containerColor: Color, contentColor: Color, selectedContentColor: Color, disabledContainerColor: Color, disabledContentColor: Color, disabledSelectedContentColor: Color)`
    pub fn new(
        container_color: Color,
        content_color: Color,
        selected_content_color: Color,
        disabled_container_color: Color,
        disabled_content_color: Color,
        disabled_selected_content_color: Color,
    ) -> ScrollFieldColors {
        ScrollFieldColors {
            container_color,
            content_color,
            selected_content_color,
            disabled_container_color,
            disabled_content_color,
            disabled_selected_content_color,
        }
    }
}

#[named]
impl ScrollFieldColors {
    /// The same colors with those given (specified ones) replaced (Compose's `copy`).
    pub fn copy(
        &self,
        #[default(self.container_color)] container_color: Color,
        #[default(self.content_color)] content_color: Color,
        #[default(self.selected_content_color)] selected_content_color: Color,
        #[default(self.disabled_container_color)] disabled_container_color: Color,
        #[default(self.disabled_content_color)] disabled_content_color: Color,
        #[default(self.disabled_selected_content_color)] disabled_selected_content_color: Color,
    ) -> ScrollFieldColors {
        ScrollFieldColors::new(
            container_color.take_or_else(|| self.container_color),
            content_color.take_or_else(|| self.content_color),
            selected_content_color.take_or_else(|| self.selected_content_color),
            disabled_container_color.take_or_else(|| self.disabled_container_color),
            disabled_content_color.take_or_else(|| self.disabled_content_color),
            disabled_selected_content_color.take_or_else(|| self.disabled_selected_content_color),
        )
    }
}

/// The scroll fields' defaults (Compose's `ScrollFieldDefaults`): their height, the options' spacing, their shape,
/// colors and item. A unit value: `ScrollFieldDefaults.colors()`.
#[derive(Clone, Copy, Debug)]
pub struct ScrollFieldDefaults;

impl ScrollFieldDefaults {
    /// A scroll field's height (Compose's `ScrollFieldHeight`): 120 dp.
    pub const ScrollFieldHeight: Dp = Dp(120.0);

    /// The options' spacing (Compose's internal `ItemHeight`): 52 dp.
    pub(crate) const ItemHeight: Dp = Dp(52.0);

    /// The theme's default scroll field colors (Compose's internal `ColorScheme.defaultScrollFieldColors`, without
    /// its cache): the lowest surface container, outline-colored options, the selected one on-surface; disabled at
    /// 38%.
    #[track_caller]
    fn default_scroll_field_colors() -> ScrollFieldColors {
        let scheme = MaterialTheme::color_scheme();
        ScrollFieldColors::new(
            scheme.surface_container_lowest,
            scheme.outline,
            scheme.on_surface,
            named_args!(scheme.surface_container_lowest.copy(alpha = DisabledAlpha)),
            named_args!(scheme.on_surface.copy(alpha = DisabledAlpha)),
            named_args!(scheme.on_surface.copy(alpha = DisabledAlpha)),
        )
    }
}

#[named]
impl ScrollFieldDefaults {
    /// A scroll field's shape (Compose's composable `shape`): [`ShapeDefaults`]' large corners, 16 dp.
    #[track_caller]
    pub fn shape(&self) -> Arc<dyn Shape> {
        Arc::new(ShapeDefaults::Large())
    }

    /// A scroll field's colors (Compose's composable `colors()` and `colors(containerColor, …)`: one method, what
    /// isn't given — `Color::Unspecified` — the theme's).
    #[track_caller]
    pub fn colors(
        &self,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] content_color: Color,
        #[default(Color::Unspecified)] selected_content_color: Color,
        #[default(Color::Unspecified)] disabled_container_color: Color,
        #[default(Color::Unspecified)] disabled_content_color: Color,
        #[default(Color::Unspecified)] disabled_selected_content_color: Color,
    ) -> ScrollFieldColors {
        named_args!(ScrollFieldDefaults::default_scroll_field_colors().copy(
            container_color = container_color,
            content_color = content_color,
            selected_content_color = selected_content_color,
            disabled_container_color = disabled_container_color,
            disabled_content_color = disabled_content_color,
            disabled_selected_content_color = disabled_selected_content_color,
        ))
    }

    /// An option of a scroll field (Compose's composable `Item`): `index` in two of the locale's digits, its style
    /// going from the display medium style to the emphasized display large one and its color to `colors`' selected
    /// one (each enabled or not) as it becomes `selected`, along the theme's fast spatial motion.
    #[track_caller]
    pub fn Item(
        &self,
        index: i32,
        selected: bool,
        #[default(true)] enabled: bool,
        #[default(self.colors())] colors: ScrollFieldColors,
    ) {
        kompozable_block!({
            ScrollFieldItem(index, selected, enabled, colors);
        })
    }
}

/// The restartable body of [`ScrollFieldDefaults::Item`].
#[kompozable]
fn ScrollFieldItem(index: i32, selected: bool, enabled: bool, colors: ScrollFieldColors) {
    let target_color = match (enabled, selected) {
        (true, true) => colors.selected_content_color,
        (true, false) => colors.content_color,
        (false, true) => colors.disabled_selected_content_color,
        (false, false) => colors.disabled_content_color,
    };

    let selection_fraction = animate_float_as_state(
        if selected { 1.0 } else { 0.0 },
        animation_spec = MaterialTheme::motion_scheme().fast_spatial_spec::<f32>(),
    );
    let color = animate_color_as_state(
        target_color,
        animation_spec = MaterialTheme::motion_scheme().fast_spatial_spec::<Color>(),
    );

    let typography = MaterialTheme::typography();
    Text(
        to_local_string_min(index, 2, &default_locale()),
        style = lerp_text_style(
            &typography.display_medium,
            &typography.display_large_emphasized,
            selection_fraction.value().clamp(0.0, 1.0),
        ),
        color = color.value(),
    );
}
