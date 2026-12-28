//! [`SmoothScaling`]: the container a smoothly scaling UI lives in — the policy its values follow
//! ([`LocalSmoothScaling`]), a lookahead scope for its reflows, the input it is used with, the window's least size
//! from what its content needs, its content scrolling where the window is still smaller than that.

use crate::policy::{SmoothScalingDefaults, SmoothScalingPolicy, TargetInput};
use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope, with_frame_nanos};
use kompoz_foundation::gestures::{Orientation, remember_scrollable_state};
use kompoz_foundation::prelude::ScrollableModifiers;
use kompoz_graphics::{Dp, DpSize, IntOffset, IntSize};
use kompoz_material3_adaptive_navigation_suite::{LocalNavigationSuiteFormTransition, NavigationSuiteFormTransition};
use kompoz_runtime::{
    DisposableEffect, KompozitionLocal, KompozitionLocalProvider, MutableState, SideEffect, kompozable,
    mutable_state_of, named_args, on_dispose, remember, remember_keyed,
};
use kompoz_ui::input::{PointerEvent, PointerEventPass, PointerInputModifierNode, PointerType};
use kompoz_ui::layout::{
    LocalShownArea, LookaheadScope, Measurable, MeasurePolicy, MeasureResult, MeasureScope, ShownArea, ShownAreaRef,
    after_layout, layout_into, with_content_needs, with_unwrapped_labels,
};
use kompoz_ui::platform::{LocalDensity, LocalPlatform, LocalWindowInfo, PlatformHandle, WindowInfo};
use kompoz_ui::{Constraints, Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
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
    /// The window's size in dp, as last composed (its density followed).
    window: RefCell<WindowSizeDp>,
    /// The last pointer's type seen under it (none before any).
    pointer: MutableState<Option<PointerType>>,
    lookahead: RefCell<Option<Rc<dyn LookaheadScope>>>,
    /// The room it was last given (its size where that is unbounded), px: what a reflow tells a layout's own jump
    /// from the window's change by.
    container: Cell<IntSize>,
    /// Its layout's node, while attached.
    node: RefCell<Option<NodeHandle>>,
    /// The least width its content needs beside its navigation component (dp; none before it is worked out): what
    /// `smooth_navigation_suite_type` gives a rail only where it fits beside.
    content_width: MutableState<Option<f32>>,
    /// The room its navigation's narrowest form takes (start, bottom; dp), as its navigation says
    /// (`set_narrowest_navigation`): a navigation suite scaffold under it answers its least size for that form.
    narrowest_navigation: Cell<Option<(f32, f32)>>,
    /// The window's least size it found (dp), as last told to the platform.
    minimum: MutableState<Option<DpSize>>,
    /// Telling the least size waits for the layout pass to end.
    reading: Cell<bool>,
    /// What it tells, the latest measure's: the needs, the chrome around it (px) and the density.
    to_read: Cell<Option<(Needs, IntSize, f32)>>,
    /// Whether its least size was read once since it was attached.
    read_once: Cell<bool>,
    /// What runs its deferred work (a content's change worked out once it has settled).
    scope: RefCell<Option<CoroutineScope>>,
    /// Whether a working out of its needs waits (the content changed at the same constraints).
    deferred: Cell<bool>,
    /// Whether its next measure works its needs out at once (its first read, a form settled, the wait over).
    force: Cell<bool>,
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
            window: RefCell::new(window),
            pointer: mutable_state_of(None),
            lookahead: RefCell::new(None),
            container: Cell::new(IntSize::Zero),
            node: RefCell::new(None),
            content_width: mutable_state_of(None),
            narrowest_navigation: Cell::new(None),
            minimum: mutable_state_of(None),
            reading: Cell::new(false),
            to_read: Cell::new(None),
            read_once: Cell::new(false),
            scope: RefCell::new(None),
            deferred: Cell::new(false),
            force: Cell::new(false),
        }))
    }

    /// Its policy.
    pub fn policy(&self) -> SmoothScalingPolicy {
        self.0.policy.get()
    }

    /// The window's width, dp (what its fluid values follow).
    pub fn width(&self) -> f32 {
        self.0.window.borrow().width()
    }

    /// The window's height, dp.
    pub fn height(&self) -> f32 {
        self.0.window.borrow().height()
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

    /// The window's least size it found from its content (dp; none before its first layout, or where its policy's
    /// `window_min_size` isn't `FromContent`): the size at which no label under it wraps and nothing is cut (what
    /// scrolls needing nothing along the way it scrolls) — what a desktop window can't be made smaller than. It
    /// follows the content shown, down as well as up. Read as a state.
    pub fn minimum_size(&self) -> Option<DpSize> {
        self.0.minimum.get()
    }

    /// The least width its content needs beside its navigation component, dp (none before its first layout): what a
    /// navigation that changes form (`smooth_navigation_suite_type`) shows a rail beside only where it fits. Read as a
    /// state.
    pub fn content_width(&self) -> Option<f32> {
        self.0.content_width.get()
    }

    /// Its navigation component changes form with the window (a bar, a rail…), the narrowest of them taking `start` of
    /// the width at the window's start and `bottom` of the height along its bottom: the window's least size is worked
    /// out for that form, wherever the component is now (a rail on a wide window becomes a bar as it narrows) — a
    /// `NavigationSuiteScaffold` under it answers its least size for that form (its content's with that room), and
    /// what is beside the scaffold is compared with that. What `smooth_navigation_suite_type` tells; an app's own
    /// adaptive navigation answers its min intrinsic size for its narrowest form itself.
    pub fn set_narrowest_navigation(&self, start: Dp, bottom: Dp) {
        self.0.narrowest_navigation.set(Some((start.0.max(0.0), bottom.0.max(0.0))));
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
    // (the density followed: the window moved to a screen of another scale; what reads its size in dp is keyed by it)
    if *info.0.window.borrow() != window {
        *info.0.window.borrow_mut() = window;
    }
    let owner = remember(|| NEXT_OWNER.fetch_add(1, Ordering::Relaxed));
    {
        let scope = remember_coroutine_scope();
        if info.0.scope.borrow().is_none() {
            *info.0.scope.borrow_mut() = Some(scope);
        }
    }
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
    // (what of its content the window shows, as it overflows: the bars that belong to the window keep to it)
    let shown: Rc<FallbackShown> = {
        let scroll = scroll.clone();
        remember(move || Rc::new(FallbackShown { size: Cell::new(IntSize::new(i32::MAX / 2, i32::MAX / 2)), scroll }))
    };
    let measure = MeasureState {
        info: info.clone(),
        platform,
        window: window_info,
        owner,
        scroll: scroll.clone(),
        needs,
        from_content: Cell::new(false),
        shown: shown.clone(),
    };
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
    // (a navigation suite's change of form settled: its least size read again)
    let settled: Rc<dyn Fn()> = {
        let info = info.clone();
        remember_keyed(info.clone(), move || {
            let info = info.clone();
            Rc::new(move || {
                if let Some(node) = info.0.node.borrow().as_ref() {
                    info.0.force.set(true);
                    node.invalidate_measurement();
                }
            }) as Rc<dyn Fn()>
        })
    };
    // (the room its navigation's narrowest form takes, read as a navigation suite scaffold is asked its least size)
    let narrowest: Rc<dyn Fn() -> Option<(Dp, Dp)>> = {
        let info = info.clone();
        remember_keyed(info.clone(), move || {
            let info = info.clone();
            Rc::new(move || info.0.narrowest_navigation.get().map(|(start, bottom)| (Dp(start), Dp(bottom))))
                as Rc<dyn Fn() -> Option<(Dp, Dp)>>
        })
    };
    KompozitionLocalProvider(
        &[
            LocalSmoothScaling.provides(Some(provided)),
            LocalNavigationSuiteFormTransition.provides_unequal(Some(NavigationSuiteFormTransition {
                settled: settled.clone(),
                narrowest: narrowest.clone(),
            })),
            LocalShownArea.provides(Some(ShownAreaRef(shown as Rc<dyn ShownArea>))),
        ],
        move || {
            let (info, content) = (info.clone(), content.clone());
            layout_into(modifier.clone(), measure.clone(), false, move || {
                // (the reflows glide in a lookahead scope; without them — the policy's `reflow = false` — there is
                // none: what it holds is measured once, as without a SmoothScaling)
                if info.policy().reflow {
                    let info = info.clone();
                    let content = content.clone();
                    LookaheadScope(move |scope: &Rc<dyn LookaheadScope>| {
                        *info.0.lookahead.borrow_mut() = Some(scope.clone());
                        content();
                    });
                } else {
                    *info.0.lookahead.borrow_mut() = None;
                    content();
                }
            });
        },
    );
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

/// What of its content the container shows (`kompoz_ui::layout::ShownArea`): its room (set as it measures, before
/// its content) at the fallback's scroll offsets.
struct FallbackShown {
    size: Cell<IntSize>,
    scroll: FallbackScroll,
}

impl ShownArea for FallbackShown {
    fn size(&self) -> IntSize {
        self.size.get()
    }
    fn offset(&self) -> IntOffset {
        IntOffset::new(self.scroll.x.shown.get().round() as i32, self.scroll.y.shown.get().round() as i32)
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
    needs: Rc<Cell<Option<(Needs, Constraints)>>>,
    /// Whether the window's least size it last told was its content's (else the app's own, or none).
    from_content: Cell<bool>,
    /// What of its content the window shows.
    shown: Rc<FallbackShown>,
}

/// How long a content's change settles before its needs are worked out again (ns of frame time): its least size
/// follows it at most five times a second.
#[allow(non_upper_case_globals)]
const NeedsCooldown: i64 = 200_000_000;

/// What a content needs (px).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Needs {
    /// At least, its words allowed to wrap (Compose's min intrinsic size, leniently): what it is laid out at, at the
    /// least, scrolling where the window is smaller.
    least: IntSize,
    /// Its width with its labels whole (no text of at most a readable line wrapped or cut, no row overflowing):
    /// the window's least width.
    whole_width: i32,
}

impl MeasurePolicy for MeasureState {
    fn measure(
        &self,
        scope: &MeasureScope,
        measurables: &[&dyn Measurable],
        constraints: Constraints,
    ) -> MeasureResult {
        let policy = self.info.0.policy.peek();
        let (Needs { least: needs, whole_width }, fresh) =
            self.needs_now(measurables, constraints, policy.max_line_length);
        // Laid out at least at what it needs: it overflows (and scrolls) where the window is smaller.
        let over_x = constraints.has_bounded_width() && needs.width > constraints.max_width;
        let over_y = constraints.has_bounded_height() && needs.height > constraints.max_height;
        let child = Constraints::new(
            if over_x { needs.width } else { constraints.min_width },
            if over_x { needs.width } else { constraints.max_width },
            if over_y { needs.height } else { constraints.min_height },
            if over_y { needs.height } else { constraints.max_height },
        );
        // (the room shown, told before the content is measured: what keeps to it is laid out at most as large)
        let unbounded = i32::MAX / 2;
        self.shown.size.set(IntSize::new(
            if constraints.has_bounded_width() { constraints.max_width } else { unbounded },
            if constraints.has_bounded_height() { constraints.max_height } else { unbounded },
        ));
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
        // scaffold's bars), or the app's own; none where the policy says. From the content, it is told once the layout
        // pass has ended (the content's width with it, which its navigation reads).
        let window = self.window.container_size();
        let chrome = IntSize::new(
            if constraints.has_bounded_width() { (window.width - constraints.max_width).max(0) } else { 0 },
            if constraints.has_bounded_height() { (window.height - constraints.max_height).max(0) } else { 0 },
        );
        if !policy.window_min_size.is_from_content() {
            self.from_content.set(false);
        }
        if let Some(fixed) = policy.window_min_size.fixed_size() {
            let report = IntSize::new(scope.round_to_px(fixed.width), scope.round_to_px(fixed.height));
            self.tell(Some(report), scope.density().density);
        } else if policy.window_min_size.is_from_content() {
            // (needs kept while a change settles: the tree is read again with them, once worked out)
            if fresh || !self.from_content.replace(true) {
                self.read_after_layout(Needs { least: needs, whole_width }, chrome, scope.density().density);
            }
        } else {
            self.tell(None, scope.density().density);
        }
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
    /// What the content needs (px): at least, its min intrinsic width, then its min intrinsic height at the width it
    /// is laid out at, asked as a content's needs (`with_content_needs`: subcomposing layouts by their composed
    /// children, scrollers needing nothing along their axis); whole, its min intrinsic width with its labels kept
    /// whole (`with_unwrapped_labels`: a text of at most `line_length` characters on one line). Worked out again as
    /// the content changes (whatever the window's size), as the window gets smaller, and while it overflows; a window
    /// growing past what it needed keeps the last answer while its content doesn't change (fluid values grow slower
    /// than the window).
    fn needs_now(&self, measurables: &[&dyn Measurable], constraints: Constraints, line_length: i32) -> (Needs, bool) {
        let force = self.info.0.force.replace(false);
        if let Some((needs, before)) = self.needs.get()
            && !force
        {
            // Measured again at the same constraints, or at larger ones it fits in (a window growing past what it
            // needed: fluid values grow slower than the window): its needs stand unless its content changed (a node
            // whose intrinsics they were asked asked to be measured again: an animation, a lazy list scrolling, a
            // screen shown) — worked out once that has settled, at most once in a cooldown, not at every frame of it
            // (each would ask the whole content's intrinsics). (A window grown to them — by the window manager, to
            // the least size they gave — follows its content down again: it isn't held at what it needed once.)
            let grew = constraints.max_width >= before.max_width && constraints.max_height >= before.max_height;
            let fits = needs.least.width <= constraints.max_width && needs.least.height <= constraints.max_height;
            if constraints == before || (grew && fits) {
                let node = self.layout_node();
                let changed = node.as_ref().is_some_and(|n| n.take_intrinsics_invalidated());
                if !changed || self.defer() {
                    // (what they were worked out from is still what they say: a node in it asking to be measured
                    // again still tells the container, which measuring it cleared)
                    if let Some(node) = node {
                        node.keep_intrinsics_usage();
                    }
                    return (needs, false);
                }
            }
        }
        let height_for_width =
            if constraints.has_bounded_height() { constraints.max_height } else { Constraints::Infinity };
        // (a size no window has — a layout answering with what an unbounded side gave it — is no need)
        let sane = |v: i32| if (0..1 << 23).contains(&v) { v } else { 0 };
        let least = with_content_needs(|| {
            let width = sane(measurables.iter().map(|m| m.min_intrinsic_width(height_for_width)).max().unwrap_or(0));
            let laid_out_width = if constraints.has_bounded_width() { constraints.max_width.max(width) } else { width };
            let height = sane(measurables.iter().map(|m| m.min_intrinsic_height(laid_out_width)).max().unwrap_or(0));
            IntSize::new(width.max(0), height.max(0))
        });
        let whole_width = with_unwrapped_labels(line_length.max(1) as u32, || {
            sane(measurables.iter().map(|m| m.min_intrinsic_width(height_for_width)).max().unwrap_or(0))
        });
        let mut needs = Needs { least, whole_width: whole_width.max(least.width) };
        // Laid out at what it needed (the window smaller), content that answers by the size it was given (what
        // composes by its constraints, a subcomposing layout's children asked as a box's) would need more each
        // time it is measured again, and never settle: at the same constraints, what it needed then holds.
        if let Some((before, at)) = self.needs.get()
            && at == constraints
        {
            if before.least.width > constraints.max_width && needs.least.width > before.least.width {
                needs.least.width = before.least.width;
                needs.whole_width = before.whole_width.max(needs.least.width);
            }
            if before.least.height > constraints.max_height && needs.least.height > before.least.height {
                needs.least.height = before.least.height;
            }
        }
        self.needs.set(Some((needs, constraints)));
        // (what asking changed is no change of the content's)
        if let Some(node) = self.layout_node() {
            node.take_intrinsics_invalidated();
        }
        (needs, true)
    }

    /// Its layout node, while attached.
    fn layout_node(&self) -> Option<Rc<kompoz_ui::node::LayoutNode>> {
        self.info.0.node.borrow().as_ref().and_then(NodeHandle::cx).and_then(|cx| cx.layout_node())
    }

    /// Its needs worked out again once the content's change has settled: after [`NeedsCooldown`] of frames, the
    /// container measured again (at once). Whether it waits (without a scope it doesn't).
    fn defer(&self) -> bool {
        let info = &self.info.0;
        if info.deferred.get() {
            return true;
        }
        let Some(scope) = info.scope.borrow().clone() else { return false };
        info.deferred.set(true);
        let info = self.info.clone();
        named_args!(scope.launch(async move {
            let start = with_frame_nanos(|t| t).await;
            while with_frame_nanos(|t| t).await - start < NeedsCooldown {}
            info.0.deferred.set(false);
            info.0.force.set(true);
            if let Some(node) = info.0.node.borrow().as_ref() {
                node.invalidate_measurement();
            }
        }));
        true
    }

    /// The platform told the window's least size (px; none: no least size of the content's), and the info the
    /// minimum (dp), as they change.
    fn tell(&self, report: Option<IntSize>, density: f32) {
        tell(&self.info, &self.platform, self.owner, report, density);
    }

    /// Once the layout pass has ended: the window's least size from `needs`, with what is around it in the window
    /// (`chrome`), px — told to the platform — and the content's width told to its navigation.
    fn read_after_layout(&self, needs: Needs, chrome: IntSize, density: f32) {
        let Some(node) = self.info.0.node.borrow().as_ref().and_then(NodeHandle::cx).and_then(|cx| cx.layout_node())
        else {
            self.tell(
                Some(IntSize::new(needs.whole_width + chrome.width, needs.least.height + chrome.height)),
                density,
            );
            return;
        };
        // (a read already waiting reads with these, the latest)
        self.info.0.to_read.set(Some((needs, chrome, density)));
        if self.info.0.reading.replace(true) {
            return;
        }
        let (info, platform, owner) = (self.info.clone(), self.platform.clone(), self.owner);
        let weak = Rc::downgrade(&node);
        after_layout(&node, move || {
            info.0.reading.set(false);
            // (gone meanwhile: it took its request back as it left)
            if weak.upgrade().is_none() || info.0.node.borrow().is_none() {
                return;
            }
            let Some((needs, chrome, density)) = info.0.to_read.get() else { return };
            // (the content's own width, its navigation's narrowest form's room taken away: what a rail is shown
            // beside)
            let start = info.0.narrowest_navigation.get().map_or(0.0, |(start, _)| start);
            let content_width = needs.whole_width as f32 / density - start;
            if info.0.content_width.peek().is_none_or(|w| (w - content_width).abs() >= 0.5) {
                info.0.content_width.set(Some(content_width));
            }
            let report = IntSize::new(needs.whole_width + chrome.width, needs.least.height + chrome.height);
            tell(&info, &platform, owner, Some(report), density);
            // (its first answer was asked before a subcomposing layout in it had composed its children: asked once
            // more, now that they are)
            if !info.0.read_once.replace(true)
                && let Some(handle) = info.0.node.borrow().as_ref()
            {
                info.0.force.set(true);
                handle.invalidate_measurement();
            }
        });
    }
}

/// The platform told `owner`'s least size of the window (px), and the info the minimum (dp), as they change.
fn tell(info: &SmoothScalingInfo, platform: &PlatformHandle, owner: u64, report: Option<IntSize>, density: f32) {
    platform.get().set_content_min_size(owner, report);
    let minimum = report.map(|r| DpSize::new(Dp(r.width as f32 / density), Dp(r.height as f32 / density)));
    if info.0.minimum.peek() != minimum {
        info.0.minimum.set(minimum);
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

    fn on_attach(&mut self, cx: &NodeCx) {
        *self.info.0.node.borrow_mut() = Some(cx.handle());
    }

    fn on_detach(&mut self, _: &NodeCx) {
        *self.info.0.node.borrow_mut() = None;
        self.info.0.read_once.set(false);
    }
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
