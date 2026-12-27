//! Material's visual-only scrollbar, as Compose's `Scrollbar.kt` (new in material3 1.6): a thumb (and an optional
//! track) drawn over a scrolling component by what its [`ScrollIndicatorState`] says — at the end edge (the layout
//! direction's) of a vertical one, at the bottom of a horizontal one —, shown while it scrolls and fading out after
//! (or always shown); it can't be dragged ([`NonInteractiveScrollbarModifiers::non_interactive_scrollbar`],
//! [`NonInteractiveScrollbarDefaults`]).
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/Scrollbar.kt` (Copyright 2026 The Android Open Source
//! Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use crate::material_theme::MaterialTheme;
use kompoz_animation::{Animatable, AnimationVector1D, FiniteAnimationSpec, TweenSpec, tween};
use kompoz_coroutines::{BufferOverflow, Channel, Job, with_timeout_or_null};
use kompoz_foundation::gestures::{Orientation, ScrollIndicatorState};
use kompoz_graphics::{Color, CornerRadius, Dp, LayoutDirection, Offset, Size};
use kompoz_runtime::{named, named_args};
use kompoz_ui::draw::{ContentDrawScope, DrawModifierNode};
use kompoz_ui::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

// ---- the modifier ------------------------------------------------------------------------------------------------

/// Material's visual-only scrollbar (Compose's `Modifier.nonInteractiveScrollbar`).
#[named(trait NonInteractiveScrollbarModifiers)]
impl Modifier {
    /// A visual-only scrollbar of the scrolling component `state` tells of (Compose's composable
    /// `Modifier.nonInteractiveScrollbar`): it can't be dragged, it only shows where the component is scrolled to.
    /// Drawn after the content: at the end edge (by the layout direction) for a vertical `orientation`, at the bottom
    /// for a horizontal one, `thickness` thick, `cross_axis_track_inset` in from that edge and
    /// `main_axis_track_inset` from both ends; a thumb of `thumb_color` (and a track of `track_color`, none by
    /// default) only while the content is longer than the viewport — the thumb as long as the viewport's share of
    /// the content, at least `thumb_min_length` (no scrollbar where the track is shorter than that), at most
    /// `thumb_max_length_fraction` of the track. With `is_fade_enabled` it shows as the component scrolls and fades
    /// out over `fade_duration_millis` once it has been still `fade_delay_millis`; else it always shows. Put it
    /// before the modifier that scrolls (a `vertical_scroll`), so it doesn't scroll with the content.
    ///
    /// Compose's is a composable (its thumb color's default the theme's); here the default is read where the
    /// modifier is made, so it is made in composition as Compose's is.
    ///
    /// Panics (Kotlin's IllegalArgumentException) for a `thumb_max_length_fraction` outside 0..1.
    ///
    /// Kotlin: `nonInteractiveScrollbar(state: ScrollIndicatorState, orientation: Orientation, thumbColor: Color = NonInteractiveScrollbarDefaults.thumbColor, trackColor: Color = Color.Transparent, thickness: Dp = NonInteractiveScrollbarDefaults.Thickness, thumbMinLength: Dp = NonInteractiveScrollbarDefaults.ThumbMinLength, thumbMaxLengthFraction: Float = NonInteractiveScrollbarDefaults.ThumbMaxLengthFraction, isFadeEnabled: Boolean = true, fadeDurationMillis: Int = NonInteractiveScrollbarDefaults.ThumbFadeDurationMillis, fadeDelayMillis: Int = NonInteractiveScrollbarDefaults.ThumbFadeDelayMillis, mainAxisTrackInset: Dp = NonInteractiveScrollbarDefaults.MainAxisTrackInset, crossAxisTrackInset: Dp = NonInteractiveScrollbarDefaults.CrossAxisTrackInset): Modifier`
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    fn non_interactive_scrollbar(
        self,
        state: Rc<dyn ScrollIndicatorState>,
        orientation: Orientation,
        #[default(NonInteractiveScrollbarDefaults.thumb_color())] thumb_color: Color,
        #[default(Color::Transparent)] track_color: Color,
        #[default(NonInteractiveScrollbarDefaults::Thickness)] thickness: Dp,
        #[default(NonInteractiveScrollbarDefaults::ThumbMinLength)] thumb_min_length: Dp,
        #[default(NonInteractiveScrollbarDefaults::ThumbMaxLengthFraction)] thumb_max_length_fraction: f32,
        #[default(true)] is_fade_enabled: bool,
        #[default(NonInteractiveScrollbarDefaults::ThumbFadeDurationMillis)] fade_duration_millis: i32,
        #[default(NonInteractiveScrollbarDefaults::ThumbFadeDelayMillis)] fade_delay_millis: i32,
        #[default(NonInteractiveScrollbarDefaults::MainAxisTrackInset)] main_axis_track_inset: Dp,
        #[default(NonInteractiveScrollbarDefaults::CrossAxisTrackInset)] cross_axis_track_inset: Dp,
    ) -> Modifier {
        assert!((0.0..=1.0).contains(&thumb_max_length_fraction), "thumbMaxLengthFraction must be between 0f and 1f");
        self.then_element(NonInteractiveScrollbarElement {
            state,
            orientation,
            thumb_color,
            track_color,
            thickness,
            thumb_min_length,
            thumb_max_length_fraction,
            is_fade_enabled,
            fade_duration_millis,
            fade_delay_millis,
            main_axis_track_inset,
            cross_axis_track_inset,
        })
    }
}

// ---- NonInteractiveScrollbarDefaults -----------------------------------------------------------------------------

/// The default values of [`NonInteractiveScrollbarModifiers::non_interactive_scrollbar`] (Compose's object
/// `NonInteractiveScrollbarDefaults`): plain values are associated consts, the theme's thumb color a method.
#[derive(Clone, Copy, Debug)]
pub struct NonInteractiveScrollbarDefaults;

impl NonInteractiveScrollbarDefaults {
    /// The thumb's opacity: 70% (Compose's `ThumbOpacity`).
    pub const ThumbOpacity: f32 = 0.7;
    /// How long the fade out takes: 250 ms (Compose's `ThumbFadeDurationMillis`).
    pub const ThumbFadeDurationMillis: i32 = 250;
    /// How long the scrollbar waits, still, before it fades out: 400 ms (Compose's `ThumbFadeDelayMillis`).
    pub const ThumbFadeDelayMillis: i32 = 400;
    /// The scrollbar's thickness: 4 dp (Compose's `Thickness`).
    pub const Thickness: Dp = Dp(4.0);
    /// The thumb's least length: 24 dp (Compose's `ThumbMinLength`).
    pub const ThumbMinLength: Dp = Dp(24.0);
    /// The thumb's most length, of the track's: 90% (Compose's `ThumbMaxLengthFraction`).
    pub const ThumbMaxLengthFraction: f32 = 0.9;
    /// The track's inset from both ends: 2 dp (Compose's `MainAxisTrackInset`).
    pub const MainAxisTrackInset: Dp = Dp(2.0);
    /// The track's inset from the edge it is drawn at: none (Compose's `CrossAxisTrackInset`).
    pub const CrossAxisTrackInset: Dp = Dp(0.0);

    /// The thumb's color: the scheme's outline at [`ThumbOpacity`](Self::ThumbOpacity) (Compose's composable
    /// `thumbColor`).
    #[track_caller]
    pub fn thumb_color(&self) -> Color {
        named_args!(MaterialTheme::color_scheme().outline.copy(alpha = Self::ThumbOpacity))
    }
}

// ---- the element -------------------------------------------------------------------------------------------------

/// Compose's private `NonInteractiveScrollbarElement`: equal when all its values are (the state: the same
/// scrollable's, as `dyn ScrollIndicatorState`'s equality says).
#[derive(Clone)]
struct NonInteractiveScrollbarElement {
    state: Rc<dyn ScrollIndicatorState>,
    orientation: Orientation,
    thumb_color: Color,
    track_color: Color,
    thickness: Dp,
    thumb_min_length: Dp,
    thumb_max_length_fraction: f32,
    is_fade_enabled: bool,
    fade_duration_millis: i32,
    fade_delay_millis: i32,
    main_axis_track_inset: Dp,
    cross_axis_track_inset: Dp,
}

impl PartialEq for NonInteractiveScrollbarElement {
    fn eq(&self, other: &Self) -> bool {
        *self.state == *other.state
            && self.orientation == other.orientation
            && self.thumb_color == other.thumb_color
            && self.track_color == other.track_color
            && self.thickness == other.thickness
            && self.thumb_min_length == other.thumb_min_length
            && self.thumb_max_length_fraction == other.thumb_max_length_fraction
            && self.is_fade_enabled == other.is_fade_enabled
            && self.fade_duration_millis == other.fade_duration_millis
            && self.fade_delay_millis == other.fade_delay_millis
            && self.main_axis_track_inset == other.main_axis_track_inset
            && self.cross_axis_track_inset == other.cross_axis_track_inset
    }
}

impl ModifierNodeElement for NonInteractiveScrollbarElement {
    type Node = NonInteractiveScrollbarNode;

    fn create(&self) -> NonInteractiveScrollbarNode {
        NonInteractiveScrollbarNode::new(self.clone())
    }

    /// Compose's wrapper node drops its scrollbar node and delegates to a new one of the new values: here the
    /// node's state starts again as a new one's would (hidden while fading, no fade under way, its last offset the
    /// state's now, as its `onAttach`).
    fn update(&self, node: &mut NonInteractiveScrollbarNode) {
        node.stop_fading();
        let handle = node.handle.clone();
        *node = NonInteractiveScrollbarNode::new(self.clone());
        node.handle = handle;
        node.last_offset = node.params.state.scroll_offset();
    }

    fn name(&self) -> &'static str {
        "nonInteractiveScrollbar"
    }
}

// ---- the node ----------------------------------------------------------------------------------------------------

/// Draws the scrollbar after the content and runs its fade (Compose's private `NonInteractiveScrollbarNode` and the
/// internal `NonInteractiveScrollbarNodeWrapper` delegating to it).
struct NonInteractiveScrollbarNode {
    params: NonInteractiveScrollbarElement,
    /// (Compose's `fadeAnimationSpec`, a tween of the fade's duration)
    fade_animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
    alpha: Animatable<f32, AnimationVector1D>,
    cached_thickness_px: f32,
    cached_corner_radius: CornerRadius,
    last_offset: i32,
    fade_job: Option<Job>,
    scroll_events: Option<Channel<()>>,
    handle: Option<NodeHandle>,
}

impl NonInteractiveScrollbarNode {
    fn new(params: NonInteractiveScrollbarElement) -> NonInteractiveScrollbarNode {
        let fade_tween: TweenSpec<f32> = named_args!(tween(duration_millis = params.fade_duration_millis));
        let fade_animation_spec: Arc<dyn FiniteAnimationSpec<f32>> = Arc::new(fade_tween);
        let alpha = Animatable(if params.is_fade_enabled { 0.0f32 } else { 1.0 });
        NonInteractiveScrollbarNode {
            params,
            fade_animation_spec,
            alpha,
            cached_thickness_px: -1.0,
            cached_corner_radius: CornerRadius::Zero,
            last_offset: -1,
            fade_job: None,
            scroll_events: None,
            handle: None,
        }
    }

    /// Compose's `onDetach`: the fade stopped, its channel closed.
    fn stop_fading(&mut self) {
        if let Some(job) = self.fade_job.take() {
            job.cancel();
        }
        if let Some(events) = self.scroll_events.take() {
            events.close();
        }
    }

    /// A scroll seen as the scrollbar draws, with the fade on: it shows at once and stays while the scrolls come
    /// closer together than the fade's delay, then fades out (Compose's coroutine loop, one per active scroll
    /// session).
    fn on_scrolled(&mut self) {
        let events = self.scroll_events.get_or_insert_with(|| Channel::new(1, BufferOverflow::Suspend)).clone();
        let _ = events.try_send(());

        let running = self.fade_job.as_ref().is_some_and(Job::is_active);
        if self.alpha.target_value() == 0.0 || !running {
            if let Some(job) = self.fade_job.take() {
                job.cancel();
            }
            let Some(scope) = self.handle.as_ref().and_then(NodeHandle::coroutine_scope) else { return };
            let (alpha, spec) = (self.alpha.clone(), self.fade_animation_spec.clone());
            let delay = Duration::from_millis(self.params.fade_delay_millis.max(0) as u64);
            self.fade_job = Some(scope.launch(async move {
                alpha.snap_to(1.0).await;

                loop {
                    // Consume any pending events before starting the wait
                    let _ = events.try_receive();

                    // Suspend until a new scroll event comes in, OR the timeout is reached.
                    let receiving = events.clone();
                    let interrupted =
                        with_timeout_or_null(delay, move |_| async move { receiving.receive().await }).await;

                    match interrupted {
                        // Timeout completed without being interrupted by a scroll.
                        None => break,
                        // (the channel closed: the node is gone — Kotlin's receive throws, ending the coroutine)
                        Some(None) => return,
                        Some(Some(())) => {}
                    }
                }

                named_args!(alpha.animate_to(0.0, animation_spec = spec)).await;
            }));
        }
    }
}

impl ModifierNode for NonInteractiveScrollbarNode {
    node_capabilities!(draw);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
        // Baseline the initial offset on node re-attach
        self.last_offset = self.params.state.scroll_offset();
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.stop_fading();
    }
}

impl DrawModifierNode for NonInteractiveScrollbarNode {
    fn draw(&mut self, scope: &mut ContentDrawScope) {
        scope.draw_content();

        let state = self.params.state.clone();
        let content_size = state.content_size() as f32;
        let viewport_size = state.viewport_size() as f32;

        // Skip drawing the scrollbar if the content fits the viewport or sizes are invalid.
        // Also avoids reading scrollOffset when not needed, preventing redundant invalidations.
        if content_size <= viewport_size || viewport_size == 0.0 || content_size == 0.0 {
            return;
        }

        let current_offset = state.scroll_offset();
        if self.params.is_fade_enabled && current_offset != self.last_offset {
            self.last_offset = current_offset;
            self.on_scrolled();
        }

        let p = &self.params;
        let current_alpha = if p.is_fade_enabled { self.alpha.value() } else { 1.0 };
        let resolved_thumb_color = if current_alpha == 1.0 {
            p.thumb_color
        } else {
            named_args!(p.thumb_color.copy(alpha = p.thumb_color.alpha() * current_alpha))
        };
        let resolved_track_color = if current_alpha == 1.0 {
            p.track_color
        } else {
            named_args!(p.track_color.copy(alpha = p.track_color.alpha() * current_alpha))
        };

        let is_track_visible = resolved_track_color.alpha() > 0.0;
        let is_thumb_visible = resolved_thumb_color.alpha() > 0.0;

        if !is_track_visible && !is_thumb_visible {
            return;
        }

        // Calculate geometry
        let offset = current_offset as f32;
        let density = scope.density();
        let size = scope.size();

        let main_axis_track_inset_px = density.to_px(p.main_axis_track_inset);
        let cross_axis_track_inset_px = density.to_px(p.cross_axis_track_inset);

        let track_length_px = if p.orientation == Orientation::Vertical {
            size.height - 2.0 * main_axis_track_inset_px
        } else {
            size.width - 2.0 * main_axis_track_inset_px
        };

        let min_thumb_length_px = density.to_px(p.thumb_min_length);
        // Skip drawing if the track length is too small to accommodate the min thumb length.
        if track_length_px <= 0.0 || track_length_px < min_thumb_length_px {
            return;
        }

        let max_thumb_length_px = track_length_px * p.thumb_max_length_fraction;

        let thickness_px = density.to_px(p.thickness);
        let thumb_length_fraction = viewport_size / content_size;
        // (Kotlin's coerceIn, which throws for a most below the least: a thumb's most fraction too small for its least
        // length on this track)
        assert!(
            max_thumb_length_px >= min_thumb_length_px,
            "Cannot coerce value to an empty range: maximum {max_thumb_length_px} is less than minimum {min_thumb_length_px}."
        );
        let thumb_length_px = (track_length_px * thumb_length_fraction).clamp(min_thumb_length_px, max_thumb_length_px);

        let max_offset = content_size - viewport_size;
        let thumb_offset =
            if max_offset > 0.0 { (offset / max_offset) * (track_length_px - thumb_length_px) } else { 0.0 };

        if thickness_px != self.cached_thickness_px {
            self.cached_thickness_px = thickness_px;
            self.cached_corner_radius = CornerRadius::new(thickness_px / 2.0, thickness_px / 2.0);
        }
        let corner_radius = self.cached_corner_radius;

        // Draw track and thumb
        if p.orientation == Orientation::Vertical {
            let track_x = if scope.layout_direction() == LayoutDirection::Ltr {
                size.width - cross_axis_track_inset_px - thickness_px
            } else {
                cross_axis_track_inset_px
            };
            let thumb_y = main_axis_track_inset_px + thumb_offset;

            if is_track_visible {
                named_args!(scope.draw_round_rect(
                    resolved_track_color,
                    top_left = Offset::new(track_x, main_axis_track_inset_px),
                    size = Size::new(thickness_px, track_length_px),
                ));
            }

            if is_thumb_visible {
                named_args!(scope.draw_round_rect(
                    resolved_thumb_color,
                    top_left = Offset::new(track_x, thumb_y),
                    size = Size::new(thickness_px, thumb_length_px),
                    corner_radius = corner_radius,
                ));
            }
        } else {
            let track_y = size.height - cross_axis_track_inset_px - thickness_px;
            let thumb_x = if scope.layout_direction() == LayoutDirection::Ltr {
                main_axis_track_inset_px + thumb_offset
            } else {
                size.width - main_axis_track_inset_px - thumb_length_px - thumb_offset
            };

            if is_track_visible {
                named_args!(scope.draw_round_rect(
                    resolved_track_color,
                    top_left = Offset::new(main_axis_track_inset_px, track_y),
                    size = Size::new(track_length_px, thickness_px),
                ));
            }

            if is_thumb_visible {
                named_args!(scope.draw_round_rect(
                    resolved_thumb_color,
                    top_left = Offset::new(thumb_x, track_y),
                    size = Size::new(thumb_length_px, thickness_px),
                    corner_radius = corner_radius,
                ));
            }
        }
    }
}
