//! [`SmoothScaling`]: the container a smoothly scaling UI lives in — the policy its values follow
//! ([`LocalSmoothScaling`]), a lookahead scope for its reflows, the input it is used with, the window's least size
//! from what its content needs, its content scrolling where the window is still smaller than that.

use crate::policy::{SmoothScalingDefaults, SmoothScalingPolicy, TargetInput};
use kompoz_foundation::gestures::{Orientation, remember_scrollable_state};
use kompoz_foundation::prelude::ScrollableModifiers;
use kompoz_graphics::{Dp, IntSize};
use kompoz_runtime::{
    DisposableEffect, KompozitionLocal, KompozitionLocalProvider, MutableState, SideEffect, kompozable,
    mutable_state_of, named_args, on_dispose, remember,
};
use kompoz_ui::input::{PointerEvent, PointerEventPass, PointerInputModifierNode, PointerType};
use kompoz_ui::layout::{
    LookaheadScope, Measurable, MeasurePolicy, MeasureResult, MeasureScope, layout_into, with_content_needs,
};
use kompoz_ui::platform::{LocalDensity, LocalPlatform, LocalWindowInfo, PlatformHandle, WindowInfo};
use kompoz_ui::{Constraints, Modifier, ModifierNode, ModifierNodeElement, node_capabilities};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

// ---------------------------------------------------------------------------------------------------------------
// The window's size, as values read it

/// The window's size in dp, read through its states (what reads it is told as it changes).
#[derive(Clone, PartialEq)]
pub(crate) struct WindowSizeDp {
    info: WindowInfo,
    density: f32,
}

impl WindowSizeDp {
    pub(crate) fn width(&self) -> f32 {
        self.info.container_size().width as f32 / self.density
    }
    pub(crate) fn height(&self) -> f32 {
        self.info.container_size().height as f32 / self.density
    }
}

/// The window's size in dp, read where it is asked (not here: a handle on its states).
#[kompozable]
pub(crate) fn window_size_dp() -> WindowSizeDp {
    let density = LocalDensity.current().density;
    WindowSizeDp { info: LocalWindowInfo.current(), density: if density > 0.0 { density } else { 1.0 } }
}

// ---------------------------------------------------------------------------------------------------------------
// What the values under a SmoothScaling read

/// What the layouts and values under a [`SmoothScaling`] read of it ([`LocalSmoothScaling`]): its policy, the
/// window's width, the input it is used with, the lookahead scope its reflows animate in. One per `SmoothScaling`,
/// equal only to itself.
#[derive(Clone)]
pub struct SmoothScalingInfo(Rc<Inner>);

struct Inner {
    policy: MutableState<SmoothScalingPolicy>,
    window: WindowSizeDp,
    /// The last pointer's type seen under it (none before any).
    pointer: MutableState<Option<PointerType>>,
    lookahead: RefCell<Option<Rc<dyn LookaheadScope>>>,
    /// The room it was last given (its size where that is unbounded), px: what a reflow tells a layout's own jump
    /// from the window's change by.
    container: Cell<IntSize>,
}

impl PartialEq for SmoothScalingInfo {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for SmoothScalingInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SmoothScalingInfo").field("policy", &self.0.policy.peek()).finish()
    }
}

impl SmoothScalingInfo {
    fn new(policy: SmoothScalingPolicy, window: WindowSizeDp) -> SmoothScalingInfo {
        SmoothScalingInfo(Rc::new(Inner {
            policy: mutable_state_of(policy),
            window,
            pointer: mutable_state_of(None),
            lookahead: RefCell::new(None),
            container: Cell::new(IntSize::Zero),
        }))
    }

    /// Its policy.
    pub fn policy(&self) -> SmoothScalingPolicy {
        self.0.policy.get()
    }

    /// The window's width, dp (what its fluid values follow).
    pub fn width(&self) -> f32 {
        self.0.window.width()
    }

    /// The window's height, dp.
    pub fn height(&self) -> f32 {
        self.0.window.height()
    }

    /// The input its targets are sized for: the policy's, or (`Auto`) the last pointer's under it — a finger's
    /// `Touch`, a mouse's or a pen's `Pointer` —, before any touch on Android and iOS, pointer elsewhere.
    pub fn input(&self) -> TargetInput {
        match self.0.policy.get().input {
            TargetInput::Auto => match self.0.pointer.get() {
                Some(PointerType::Touch) => TargetInput::Touch,
                Some(PointerType::Mouse | PointerType::Stylus | PointerType::Eraser) => TargetInput::Pointer,
                _ if cfg!(any(target_os = "android", target_os = "ios")) => TargetInput::Touch,
                _ => TargetInput::Pointer,
            },
            input => input,
        }
    }

    /// The least target size for its input: the policy's `touch_target` for a finger, `pointer_target` otherwise.
    pub fn min_target_size(&self) -> Dp {
        let policy = self.0.policy.get();
        if self.input() == TargetInput::Touch { policy.touch_target } else { policy.pointer_target }
    }

    /// The lookahead scope its content is laid out in (none before its first composition).
    pub fn lookahead_scope(&self) -> Option<Rc<dyn LookaheadScope>> {
        self.0.lookahead.borrow().clone()
    }

    /// The room it was last given, px.
    pub(crate) fn container_size(&self) -> IntSize {
        self.0.container.get()
    }
}

/// The [`SmoothScaling`] a layout is under (none outside one: [`fluid`](crate::fluid) then reads the window with the
/// standard policy).
pub static LocalSmoothScaling: KompozitionLocal<Option<SmoothScalingInfo>> = KompozitionLocal::new_static(|| None);

// ---------------------------------------------------------------------------------------------------------------
// SmoothScaling

/// Each SmoothScaling's number, its window-minimum requests' owner.
static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

/// The container of a UI that scales smoothly with its window (KompozR's own; Compose has none): under it
/// [`fluid`](crate::fluid) values follow the window's width within `policy`'s floors and ceilings,
/// [`current_smooth_window_size_class`](crate::current_smooth_window_size_class) changes with hysteresis, layouts
/// with [`smooth_reflow`](crate::ReflowModifiers::smooth_reflow) (and `AdaptiveRow`'s items) glide to their new
/// places when a reflow moves them, and targets keep the size of the input in use. It works out what its content needs
/// at least (its min intrinsic size, lazy lists and scrollers needing nothing along the way they scroll) and makes that,
/// with what is around it in the window, the window's least size where the platform has one (`policy`'s
/// `window_min_size`); where the window is still smaller (a system that sizes it, the web's page, a moment of a
/// drag), its content is laid out at what it needs and scrolls, so nothing is cut off. Several can nest: the inner
/// one's policy is its content's, the window's least size the largest any asks for.
///
/// Kotlin: `SmoothScaling(policy: SmoothScalingPolicy = SmoothScalingDefaults.standard(), modifier: Modifier = Modifier, content: @Kompozable () -> Unit)`
#[kompozable]
pub fn SmoothScaling(
    #[default(SmoothScalingDefaults::standard())] policy: SmoothScalingPolicy,
    #[default(Modifier)] modifier: Modifier,
    content: impl Fn() + 'static,
) {
    let window = window_size_dp();
    let window_info = LocalWindowInfo.current();
    let platform = LocalPlatform.current();
    let info = {
        let (policy, window) = (policy.clone(), window.clone());
        remember(move || SmoothScalingInfo::new(policy, window))
    };
    {
        let info = info.clone();
        SideEffect(move || {
            if info.0.policy.peek() != policy {
                info.0.policy.set(policy);
            }
        });
    }
    let owner = remember(|| NEXT_OWNER.fetch_add(1, Ordering::Relaxed));
    {
        let platform = platform.clone();
        DisposableEffect(owner, move || on_dispose(move || platform.get().set_content_min_size(owner, None)));
    }
    // The fallback's scroll offsets and their ranges (px), what its content overflows the window by.
    let scroll = remember(FallbackScroll::default);
    let horizontal = {
        let s = scroll.clone();
        remember_scrollable_state(move |delta| s.x.consume(delta))
    };
    let vertical = {
        let s = scroll.clone();
        remember_scrollable_state(move |delta| s.y.consume(delta))
    };
    let needs = remember(|| Rc::new(Cell::new(None)));
    let measure =
        MeasureState { info: info.clone(), platform, window: window_info, owner, scroll: scroll.clone(), needs };
    let provided = info.clone();
    let modifier = modifier
        .then_element(PointerTrackerElement { info: info.clone() })
        .then(named_args!(Modifier.scrollable(
            horizontal,
            Orientation::Horizontal,
            enabled = scroll.x.overflows(),
            reverse_direction = true
        )))
        .then(named_args!(Modifier.scrollable(
            vertical,
            Orientation::Vertical,
            enabled = scroll.y.overflows(),
            reverse_direction = true
        )))
        .clip_to_bounds();
    let content: Rc<dyn Fn()> = Rc::new(content);
    let measure: Rc<dyn MeasurePolicy> = Rc::new(measure);
    KompozitionLocalProvider(&[LocalSmoothScaling.provides(Some(provided))], move || {
        let (info, content) = (info.clone(), content.clone());
        layout_into(modifier.clone(), measure.clone(), false, move || {
            LookaheadScope(move |scope: &Rc<dyn LookaheadScope>| {
                *info.0.lookahead.borrow_mut() = Some(scope.clone());
                content();
            });
        });
    });
}

/// The room `constraints` give (`size` along an unbounded side).
pub(crate) fn available(constraints: Constraints, size: IntSize) -> IntSize {
    IntSize::new(
        if constraints.has_bounded_width() { constraints.max_width } else { size.width },
        if constraints.has_bounded_height() { constraints.max_height } else { size.height },
    )
}

/// One axis of the fallback's scrolling: its offset (a state: its placement reads it) and how far it can go.
struct Axis {
    offset: Cell<f32>,
    shown: MutableState<f32>,
    max: Cell<f32>,
    overflowing: MutableState<bool>,
}

impl Default for Axis {
    fn default() -> Self {
        Axis {
            offset: Cell::new(0.0),
            shown: mutable_state_of(0.0),
            max: Cell::new(0.0),
            overflowing: mutable_state_of(false),
        }
    }
}

impl Axis {
    /// A scroll's delta (px, forward positive) taken as far as the content overflows; what it took.
    fn consume(&self, delta: f32) -> f32 {
        let before = self.offset.get();
        let after = (before + delta).clamp(0.0, self.max.get().max(0.0));
        self.offset.set(after);
        self.shown.set(after);
        after - before
    }

    /// Its range as the content now overflows by `max` px (the offset kept in it).
    fn set_max(&self, max: f32) {
        self.max.set(max.max(0.0));
        let kept = self.offset.get().clamp(0.0, self.max.get());
        if kept != self.offset.get() {
            self.offset.set(kept);
            self.shown.set(kept);
        }
        let overflows = max > 0.0;
        if self.overflowing.peek() != overflows {
            self.overflowing.set(overflows);
        }
    }

    /// Whether it overflows (a state: the scrollable's `enabled` follows it).
    fn overflows(&self) -> bool {
        self.overflowing.get()
    }
}

#[derive(Default, Clone)]
struct FallbackScroll {
    x: Rc<Axis>,
    y: Rc<Axis>,
}

/// What the container's measure policy keeps between passes.
struct MeasureState {
    info: SmoothScalingInfo,
    platform: PlatformHandle,
    window: WindowInfo,
    owner: u64,
    scroll: FallbackScroll,
    /// What its content needed when last worked out (px) and the constraints it was then: worked out again as the
    /// content changes, as the window gets smaller, and while the content overflows.
    needs: Rc<Cell<Option<(IntSize, Constraints)>>>,
}

impl MeasurePolicy for MeasureState {
    fn measure(
        &self,
        scope: &MeasureScope,
        measurables: &[&dyn Measurable],
        constraints: Constraints,
    ) -> MeasureResult {
        let policy = self.info.0.policy.peek();
        let needs = self.needs_now(measurables, constraints);
        // Laid out at least at what it needs: it overflows (and scrolls) where the window is smaller.
        let over_x = constraints.has_bounded_width() && needs.width > constraints.max_width;
        let over_y = constraints.has_bounded_height() && needs.height > constraints.max_height;
        let child = Constraints::new(
            if over_x { needs.width } else { constraints.min_width },
            if over_x { needs.width } else { constraints.max_width },
            if over_y { needs.height } else { constraints.min_height },
            if over_y { needs.height } else { constraints.max_height },
        );
        let placeables: Vec<_> = measurables.iter().map(|m| m.measure(child)).collect();
        let content = IntSize::new(
            placeables.iter().map(|p| p.width()).max().unwrap_or(0),
            placeables.iter().map(|p| p.height()).max().unwrap_or(0),
        );
        let size = constraints.constrain_size(content);
        self.scroll.x.set_max((content.width - size.width) as f32);
        self.scroll.y.set_max((content.height - size.height) as f32);
        self.info.0.container.set(available(constraints, size));
        // The window's least size: what the content needs, with what is around it in the window (a title bar, a
        // scaffold's bars), or the app's own; none where the policy says.
        let report = if let Some(fixed) = policy.window_min_size.fixed_size() {
            Some(IntSize::new(scope.round_to_px(fixed.width), scope.round_to_px(fixed.height)))
        } else if policy.window_min_size.is_from_content() {
            let window = self.window.container_size();
            let chrome_w =
                if constraints.has_bounded_width() { (window.width - constraints.max_width).max(0) } else { 0 };
            let chrome_h =
                if constraints.has_bounded_height() { (window.height - constraints.max_height).max(0) } else { 0 };
            Some(IntSize::new(needs.width + chrome_w, needs.height + chrome_h))
        } else {
            None
        };
        self.platform.get().set_content_min_size(self.owner, report);
        let (x, y) = (self.scroll.x.clone(), self.scroll.y.clone());
        scope.layout(size.width, size.height, move |p| {
            let (dx, dy) = (x.shown.get().round() as i32, y.shown.get().round() as i32);
            for placeable in &placeables {
                p.place(placeable, -dx, -dy);
            }
        })
    }
}

impl MeasureState {
    /// What the content needs at least (px): its min intrinsic width, then its min intrinsic height at the width it
    /// is laid out at, asked as a content's needs (`with_content_needs`: subcomposing layouts by their composed
    /// children, scrollers needing nothing along their axis). Worked out again as the content changes (the same
    /// constraints as before: what remeasured it is its content), as the window gets smaller, and while it overflows;
    /// a window growing past what it needed keeps the last answer (fluid values grow slower than the window).
    fn needs_now(&self, measurables: &[&dyn Measurable], constraints: Constraints) -> IntSize {
        if let Some((needs, before)) = self.needs.get() {
            let grew = constraints.max_width >= before.max_width && constraints.max_height >= before.max_height;
            let fits = needs.width <= constraints.max_width && needs.height <= constraints.max_height;
            if grew && fits && constraints != before {
                return needs;
            }
        }
        let needs = with_content_needs(|| {
            let height_for_width =
                if constraints.has_bounded_height() { constraints.max_height } else { Constraints::Infinity };
            let width = measurables.iter().map(|m| m.min_intrinsic_width(height_for_width)).max().unwrap_or(0);
            let laid_out_width = if constraints.has_bounded_width() { constraints.max_width.max(width) } else { width };
            let height = measurables.iter().map(|m| m.min_intrinsic_height(laid_out_width)).max().unwrap_or(0);
            IntSize::new(width.max(0), height.max(0))
        });
        self.needs.set(Some((needs, constraints)));
        needs
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The input in use

/// What tells the container the last pointer's type (its first pass: before anything under it takes the event).
struct PointerTrackerElement {
    info: SmoothScalingInfo,
}

impl PartialEq for PointerTrackerElement {
    fn eq(&self, other: &Self) -> bool {
        self.info == other.info
    }
}

impl ModifierNodeElement for PointerTrackerElement {
    type Node = PointerTrackerNode;
    fn create(&self) -> PointerTrackerNode {
        PointerTrackerNode { info: self.info.clone() }
    }
    fn update(&self, node: &mut PointerTrackerNode) {
        node.info = self.info.clone();
    }
    fn name(&self) -> &'static str {
        "smoothScalingInput"
    }
}

struct PointerTrackerNode {
    info: SmoothScalingInfo,
}

impl ModifierNode for PointerTrackerNode {
    node_capabilities!(pointer_input);
}

impl PointerInputModifierNode for PointerTrackerNode {
    fn on_pointer_event(&mut self, event: &PointerEvent, pass: PointerEventPass, _bounds: IntSize) {
        if pass != PointerEventPass::Initial {
            return;
        }
        let Some(kind) = event.changes.first().map(|c| c.r#type).filter(|t| *t != PointerType::Unknown) else {
            return;
        };
        if self.info.0.pointer.peek() != Some(kind) {
            self.info.0.pointer.set(Some(kind));
        }
    }

    fn on_cancel_pointer_input(&mut self) {}

    fn share_pointer_input_with_siblings(&self) -> bool {
        true
    }
}
