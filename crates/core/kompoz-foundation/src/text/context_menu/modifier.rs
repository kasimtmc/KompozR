//! What a text context menu holds and when it shows (Compose's text.contextmenu.modifier and gestures): the
//! modifiers adding components to the menus of the texts inside them and filtering them, a right click showing the
//! dropdown, and the handler showing a touch selection's toolbar.

use super::builder::{ComponentFilter, TextContextMenuBuilderScope};
use super::provider::{
    LocalTextContextMenuDropdownProvider, LocalTextContextMenuToolbarProvider, ObservedCell,
    TextContextMenuDataProvider,
};
use super::{TextContextMenuComponent, TextContextMenuData};
use crate::gestures::{AwaitPointerEventScopeGestures as _, PointerInputScopeGestures as _};
use kompoz_coroutines::{CoroutineStart, Job};
use kompoz_graphics::{Offset, Rect, Size};
use kompoz_runtime::{DerivedState, derived_state_of_with_policy};
use kompoz_runtime::{named, named_args, never_equal_policy};
use kompoz_ui::context_menu::{LocalPlatformContextMenu, PlatformContextMenu};
use kompoz_ui::input::{PointerInputScope, SuspendingPointerInputModifierNode};
use kompoz_ui::layout::{GlobalPositionAwareModifierNode, LayoutCoordinates};
use kompoz_ui::modifier::{DelegatedNode, TraversableNode};
use kompoz_ui::strings::{LocalStrings, Strings};
use kompoz_ui::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

type Builder = Rc<dyn Fn(&mut TextContextMenuBuilderScope)>;

/// The text context menu modifiers (Compose's text.contextmenu.modifier).
#[named(trait TextContextMenuModifiers)]
impl Modifier {
    /// Adds `builder` to what the text context menus inside this element run when shown (Compose's
    /// `Modifier.appendTextContextMenuComponents`): the builders of the hierarchy run from the innermost out, each
    /// adding [`item`](TextContextMenuBuilderScope::item)s and
    /// [`separator`](TextContextMenuBuilderScope::separator)s; then every
    /// [`filter_text_context_menu_components`](TextContextMenuModifiers::filter_text_context_menu_components) of
    /// the hierarchy filters them. `builder` reads state as it is when the menu shows (and as it changes while it
    /// is shown).
    fn append_text_context_menu_components(
        self,
        builder: impl Fn(&mut TextContextMenuBuilderScope) + 'static,
    ) -> Modifier {
        self.then_element(AddComponentsElement { builder: Rc::new(builder) })
    }

    /// Adds `filter` to what the text context menus inside this element run when shown (Compose's
    /// `Modifier.filterTextContextMenuComponents`): an item every filter of the hierarchy passes shows (separators
    /// always pass, and aren't given to it); filters run after every builder, in no order to depend on.
    fn filter_text_context_menu_components(
        self,
        filter: impl Fn(&TextContextMenuComponent) -> bool + 'static,
    ) -> Modifier {
        self.then_element(FilterComponentsElement { filter: Rc::new(filter) })
    }
}

/// What the menus find the builders and filters by.
static TextContextMenuDataTraverseKey: &str = "dev.kompozr.foundation.text.contextmenu.TextContextMenuData";

struct AddComponentsElement {
    builder: Builder,
}

impl PartialEq for AddComponentsElement {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.builder, &other.builder)
    }
}

impl ModifierNodeElement for AddComponentsElement {
    type Node = AddComponentsNode;
    fn create(&self) -> AddComponentsNode {
        AddComponentsNode { builder: self.builder.clone() }
    }
    fn update(&self, node: &mut AddComponentsNode) {
        node.builder = self.builder.clone();
    }
    fn name(&self) -> &'static str {
        "addTextContextMenuDataComponents"
    }
}

/// The node of `append_text_context_menu_components` (Compose's AddTextContextMenuDataComponentsNode).
struct AddComponentsNode {
    builder: Builder,
}

impl ModifierNode for AddComponentsNode {
    node_capabilities!(traversable);
}

impl TraversableNode for AddComponentsNode {
    fn traverse_key(&self) -> &dyn Any {
        &TextContextMenuDataTraverseKey
    }
}

struct FilterComponentsElement {
    filter: ComponentFilter,
}

impl PartialEq for FilterComponentsElement {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.filter, &other.filter)
    }
}

impl ModifierNodeElement for FilterComponentsElement {
    type Node = FilterComponentsNode;
    fn create(&self) -> FilterComponentsNode {
        FilterComponentsNode { filter: self.filter.clone() }
    }
    fn update(&self, node: &mut FilterComponentsNode) {
        node.filter = self.filter.clone();
    }
    fn name(&self) -> &'static str {
        "filterTextContextMenuDataComponents"
    }
}

/// The node of `filter_text_context_menu_components` (Compose's FilterTextContextMenuDataComponentsNode).
struct FilterComponentsNode {
    filter: ComponentFilter,
}

impl ModifierNode for FilterComponentsNode {
    node_capabilities!(traversable);
}

impl TraversableNode for FilterComponentsNode {
    fn traverse_key(&self) -> &dyn Any {
        &TextContextMenuDataTraverseKey
    }
}

/// A builder of the framework's items, labelled in the UI's language.
pub(crate) type LocalizedBuilder = Rc<dyn Fn(&mut TextContextMenuBuilderScope, &Strings)>;

/// Adds `builder` as `append_text_context_menu_components` does, given the UI's strings ([`LocalStrings`] where it
/// is) (Compose's internal desktop `Modifier.addTextContextMenuComponentsWithLocalization`).
pub(crate) fn add_text_context_menu_components_with_localization(
    modifier: Modifier,
    builder: impl Fn(&mut TextContextMenuBuilderScope, &Strings) + 'static,
) -> Modifier {
    modifier.then_element(AddLocalizedComponentsElement { builder: Rc::new(builder) })
}

struct AddLocalizedComponentsElement {
    builder: LocalizedBuilder,
}

impl PartialEq for AddLocalizedComponentsElement {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.builder, &other.builder)
    }
}

impl ModifierNodeElement for AddLocalizedComponentsElement {
    type Node = AddLocalizedComponentsNode;
    fn create(&self) -> AddLocalizedComponentsNode {
        AddLocalizedComponentsNode { builder: self.builder.clone() }
    }
    fn update(&self, node: &mut AddLocalizedComponentsNode) {
        node.builder = self.builder.clone();
    }
    fn name(&self) -> &'static str {
        "addTextContextMenuDataComponentsWithLocalization"
    }
}

/// The node of `add_text_context_menu_components_with_localization` (Compose's
/// AddTextContextMenuDataComponentsWithLocalizationNode).
struct AddLocalizedComponentsNode {
    builder: LocalizedBuilder,
}

impl ModifierNode for AddLocalizedComponentsNode {
    node_capabilities!(traversable);
}

impl TraversableNode for AddLocalizedComponentsNode {
    fn traverse_key(&self) -> &dyn Any {
        &TextContextMenuDataTraverseKey
    }
}

/// A builder of the items the platform offers, given its context menu (its text actions: Compose's builders given
/// the Android `Context`).
pub(crate) type PlatformBuilder = Rc<dyn Fn(&mut TextContextMenuBuilderScope, &Rc<PlatformContextMenu>)>;

/// Adds `builder` as `append_text_context_menu_components` does, given the platform's context menu
/// ([`LocalPlatformContextMenu`]'s where it is: Compose's internal `Modifier.addTextContextMenuComponentsWithContext`).
pub(crate) fn add_platform_text_context_menu_components(
    modifier: Modifier,
    builder: impl Fn(&mut TextContextMenuBuilderScope, &Rc<PlatformContextMenu>) + 'static,
) -> Modifier {
    modifier.then_element(AddPlatformComponentsElement { builder: Rc::new(builder) })
}

struct AddPlatformComponentsElement {
    builder: PlatformBuilder,
}

impl PartialEq for AddPlatformComponentsElement {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.builder, &other.builder)
    }
}

impl ModifierNodeElement for AddPlatformComponentsElement {
    type Node = AddPlatformComponentsNode;
    fn create(&self) -> AddPlatformComponentsNode {
        AddPlatformComponentsNode { builder: self.builder.clone() }
    }
    fn update(&self, node: &mut AddPlatformComponentsNode) {
        node.builder = self.builder.clone();
    }
    fn name(&self) -> &'static str {
        "addTextContextMenuDataComponentsWithContext"
    }
}

/// The node of `add_platform_text_context_menu_components` (Compose's
/// AddTextContextMenuDataComponentsWithContextNode).
struct AddPlatformComponentsNode {
    builder: PlatformBuilder,
}

impl ModifierNode for AddPlatformComponentsNode {
    node_capabilities!(traversable);
}

impl TraversableNode for AddPlatformComponentsNode {
    fn traverse_key(&self) -> &dyn Any {
        &TextContextMenuDataTraverseKey
    }
}

/// The menu the builders and filters above `cx` make (Compose's `collectTextContextMenuData`).
pub(crate) fn collect_text_context_menu_data(cx: &NodeCx) -> TextContextMenuData {
    let mut builders: Vec<Builder> = Vec::new();
    let mut filters: Vec<ComponentFilter> = Vec::new();
    cx.traverse_ancestors(&TextContextMenuDataTraverseKey, &mut |node| {
        if let Some(builder) = node.with(|n: &mut AddComponentsNode| n.builder.clone()) {
            builders.push(builder);
        } else if let Some(builder) = node.with(|n: &mut AddLocalizedComponentsNode| n.builder.clone()) {
            let strings = node.current_value_of(&LocalStrings);
            builders.push(Rc::new(move |scope: &mut TextContextMenuBuilderScope| builder(scope, &strings)));
        } else if let Some(builder) = node.with(|n: &mut AddPlatformComponentsNode| n.builder.clone()) {
            let menu = node.current_value_of(&LocalPlatformContextMenu);
            builders.push(Rc::new(move |scope: &mut TextContextMenuBuilderScope| builder(scope, &menu)));
        } else if let Some(filter) = node.with(|n: &mut FilterComponentsNode| n.filter.clone()) {
            filters.push(filter);
        } else {
            panic!(
                "TextContextMenuDataNode.TraverseKey key must only be attached to instances of TextContextMenuDataNode."
            );
        }
        true
    });
    let mut scope = TextContextMenuBuilderScope::new();
    for filter in filters {
        scope.add_filter(filter);
    }
    for builder in builders {
        builder(&mut scope);
    }
    scope.build()
}

/// The menu of the builders and filters above `handle`'s node, nothing once it is detached.
fn collect_from(handle: &NodeHandle) -> TextContextMenuData {
    match handle.cx() {
        Some(cx) if cx.is_attached() => collect_text_context_menu_data(&cx),
        _ => TextContextMenuData::Empty,
    }
}

// ---- A right click shows the dropdown --------------------------------------------------------------------------

/// What runs before a right click's menu shows, given where the click was.
pub(crate) type OnPreShowContextMenu = Rc<dyn Fn(Offset) -> Pin<Box<dyn Future<Output = ()>>>>;

/// Shows the dropdown ([`LocalTextContextMenuDropdownProvider`]'s) on a right click (Compose's internal
/// `Modifier.showTextContextMenuOnSecondaryClick`): `on_pre_show_context_menu` runs first.
pub(crate) fn show_text_context_menu_on_secondary_click(
    modifier: Modifier,
    on_pre_show_context_menu: Option<OnPreShowContextMenu>,
) -> Modifier {
    modifier.then_element(GestureElement { on_pre_show_context_menu })
}

struct GestureElement {
    on_pre_show_context_menu: Option<OnPreShowContextMenu>,
}

impl PartialEq for GestureElement {
    fn eq(&self, other: &Self) -> bool {
        match (&self.on_pre_show_context_menu, &other.on_pre_show_context_menu) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl ModifierNodeElement for GestureElement {
    type Node = GestureNode;
    fn create(&self) -> GestureNode {
        GestureNode {
            shared: Rc::new(GestureShared {
                on_pre_show_context_menu: RefCell::new(self.on_pre_show_context_menu.clone()),
                local_coordinates: ObservedCell::new(None),
                handle: RefCell::new(None),
            }),
            pointer_input: None,
        }
    }
    fn update(&self, node: &mut GestureNode) {
        *node.shared.on_pre_show_context_menu.borrow_mut() = self.on_pre_show_context_menu.clone();
    }
    fn name(&self) -> &'static str {
        "TextContextMenuGestures"
    }
}

/// What the gesture node's pointer input and data providers share.
struct GestureShared {
    on_pre_show_context_menu: RefCell<Option<OnPreShowContextMenu>>,
    local_coordinates: Rc<ObservedCell<Option<LayoutCoordinates>>>,
    handle: RefCell<Option<NodeHandle>>,
}

impl GestureShared {
    /// Shows the dropdown for a click at `local_click_offset` (Compose's `tryShowContextMenu`).
    fn try_show_context_menu(self: &Rc<Self>, local_click_offset: Offset) {
        let Some(handle) = self.handle.borrow().clone() else { return };
        let Some(cx) = handle.cx().filter(|cx| cx.is_attached()) else { return };
        let Some(provider) = cx.current_value_of(&LocalTextContextMenuDropdownProvider) else { return };
        let data_provider: Rc<dyn TextContextMenuDataProvider> =
            Rc::new(ClickDataProvider { shared: self.clone(), local_click_offset });
        let pre_show = self.on_pre_show_context_menu.borrow().clone();
        named_args!(cx.coroutine_scope().launch(start = CoroutineStart::DEFAULT, async move {
            if let Some(pre_show) = pre_show {
                pre_show(local_click_offset).await;
            }
            provider.show_text_context_menu(data_provider).await;
        }));
    }
}

/// The node of `show_text_context_menu_on_secondary_click` (Compose's TextContextMenuGestureNode).
struct GestureNode {
    shared: Rc<GestureShared>,
    pointer_input: Option<DelegatedNode<SuspendingPointerInputModifierNode>>,
}

impl ModifierNode for GestureNode {
    fn on_attach(&mut self, cx: &NodeCx) {
        *self.shared.handle.borrow_mut() = Some(cx.handle());
        if self.pointer_input.is_none() {
            let shared = Rc::downgrade(&self.shared);
            self.pointer_input = Some(cx.delegate(SuspendingPointerInputModifierNode::new(move |scope| {
                let shared = shared.clone();
                async move {
                    on_right_click_down(scope, move |position| {
                        if let Some(shared) = shared.upgrade() {
                            shared.try_show_context_menu(position);
                        }
                    })
                    .await
                }
            })));
        }
    }

    fn on_detach(&mut self, _cx: &NodeCx) {
        *self.shared.handle.borrow_mut() = None;
    }

    node_capabilities!(global_position_aware);
}

impl GlobalPositionAwareModifierNode for GestureNode {
    fn on_globally_positioned(&mut self, coordinates: &LayoutCoordinates) {
        self.shared.local_coordinates.set(Some(coordinates.clone()));
    }
}

/// A right click's menu data (Compose's ClickTextContextMenuDataProvider): at the click, the menu of the builders
/// and filters above.
struct ClickDataProvider {
    shared: Rc<GestureShared>,
    local_click_offset: Offset,
}

impl TextContextMenuDataProvider for ClickDataProvider {
    fn position(&self, destination_coordinates: &LayoutCoordinates) -> Offset {
        let local =
            self.shared.local_coordinates.get().expect("Tried to open context menu before the anchor was placed.");
        // (in another tree, a dialog's say: through the screen, as Compose's)
        if !local.is_attached() {
            return Offset::Zero;
        }
        destination_coordinates.screen_to_local(local.local_to_screen(self.local_click_offset))
    }

    fn content_bounds(&self, destination_coordinates: &LayoutCoordinates) -> Rect {
        Rect::from_offset_size(self.position(destination_coordinates), Size::Zero)
    }

    fn data(&self) -> TextContextMenuData {
        match self.shared.handle.borrow().as_ref() {
            Some(handle) => collect_from(handle),
            None => TextContextMenuData::Empty,
        }
    }
}

/// Calls `on_down` with where each right click went down, the press consumed (Compose's `onRightClickDown`).
async fn on_right_click_down(scope: PointerInputScope, on_down: impl Fn(Offset) + 'static) {
    let on_down = Rc::new(on_down);
    scope
        .await_each_gesture(move |s| {
            let on_down = on_down.clone();
            async move {
                let down = loop {
                    let event = s.await_pointer_event().await;
                    if event.buttons.is_secondary_pressed() && event.changes.iter().all(|c| c.changed_to_down()) {
                        break event.changes[0].clone();
                    }
                };
                down.consume();
                on_down(down.position);
                if let Some(up) = s.wait_for_up_or_cancellation().await {
                    up.consume();
                }
            }
        })
        .await
}

// ---- The toolbar handler ---------------------------------------------------------------------------------------

/// What shows and hides the toolbar of a [`text_context_menu_toolbar_handler`] (Compose's internal
/// ToolbarRequester and ToolbarRequesterImpl).
#[derive(Default)]
pub(crate) struct ToolbarRequester {
    node: RefCell<Option<Rc<ToolbarHandlerShared>>>,
    initialized: Cell<bool>,
}

impl ToolbarRequester {
    pub(crate) fn new() -> Rc<ToolbarRequester> {
        Rc::new(ToolbarRequester::default())
    }

    /// Shows the toolbar (Compose's `show`: its handler must have been placed once).
    pub(crate) fn show(&self) {
        assert!(self.initialized.get(), "ToolbarRequester is not initialized.");
        let node = self.node.borrow().clone();
        if let Some(node) = node {
            node.show();
        }
    }

    /// Hides it.
    pub(crate) fn hide(&self) {
        let node = self.node.borrow().clone();
        if let Some(node) = node {
            node.hide();
        }
    }
}

/// What runs before the toolbar shows, and after it hides.
pub(crate) type ToolbarCallback = Rc<dyn Fn() -> Pin<Box<dyn Future<Output = ()>>>>;
/// The bounds the toolbar goes around, in the coordinates given (none: the last ones).
pub(crate) type ComputeContentBounds = Rc<dyn Fn(&LayoutCoordinates) -> Option<Rect>>;

/// Lets `requester` show and hide the toolbar ([`LocalTextContextMenuToolbarProvider`]'s) of the builders and
/// filters above this point (Compose's internal `Modifier.textContextMenuToolbarHandler`): `on_show` runs before
/// it shows, `on_hide` once it hid; `compute_content_bounds` says where it goes.
pub(crate) fn text_context_menu_toolbar_handler(
    modifier: Modifier,
    requester: Rc<ToolbarRequester>,
    on_show: Option<ToolbarCallback>,
    on_hide: Option<ToolbarCallback>,
    compute_content_bounds: ComputeContentBounds,
) -> Modifier {
    modifier.then_element(ToolbarHandlerElement { requester, on_show, on_hide, compute_content_bounds })
}

struct ToolbarHandlerElement {
    requester: Rc<ToolbarRequester>,
    on_show: Option<ToolbarCallback>,
    on_hide: Option<ToolbarCallback>,
    compute_content_bounds: ComputeContentBounds,
}

impl PartialEq for ToolbarHandlerElement {
    fn eq(&self, other: &Self) -> bool {
        fn same<T: ?Sized>(a: &Option<Rc<T>>, b: &Option<Rc<T>>) -> bool {
            match (a, b) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        }
        Rc::ptr_eq(&self.requester, &other.requester)
            && same(&self.on_show, &other.on_show)
            && same(&self.on_hide, &other.on_hide)
            && Rc::ptr_eq(&self.compute_content_bounds, &other.compute_content_bounds)
    }
}

impl ModifierNodeElement for ToolbarHandlerElement {
    type Node = ToolbarHandlerNode;
    fn create(&self) -> ToolbarHandlerNode {
        let shared = Rc::new_cyclic(|this| ToolbarHandlerShared {
            this: this.clone(),
            requester: RefCell::new(self.requester.clone()),
            on_show: RefCell::new(self.on_show.clone()),
            on_hide: RefCell::new(self.on_hide.clone()),
            compute_content_bounds: RefCell::new(self.compute_content_bounds.clone()),
            handle: RefCell::new(None),
            job: RefCell::new(None),
            derived_data: RefCell::new(None),
            previous_content_bounds: Cell::new(Rect::Zero),
        });
        ToolbarHandlerNode { shared }
    }
    fn update(&self, node: &mut ToolbarHandlerNode) {
        let s = &node.shared;
        let old = s.requester.replace(self.requester.clone());
        old.node.borrow_mut().take();
        *self.requester.node.borrow_mut() = Some(s.clone());
        if s.handle.borrow().is_some() {
            self.requester.initialized.set(true);
        }
        *s.on_show.borrow_mut() = self.on_show.clone();
        *s.on_hide.borrow_mut() = self.on_hide.clone();
        *s.compute_content_bounds.borrow_mut() = self.compute_content_bounds.clone();
    }
    fn name(&self) -> &'static str {
        "textContextMenuToolbarHandler"
    }
}

/// The node of `text_context_menu_toolbar_handler` (Compose's TextContextMenuToolbarHandlerNode).
struct ToolbarHandlerNode {
    shared: Rc<ToolbarHandlerShared>,
}

/// The handler's state, the toolbar's data provider.
pub(crate) struct ToolbarHandlerShared {
    this: std::rc::Weak<ToolbarHandlerShared>,
    requester: RefCell<Rc<ToolbarRequester>>,
    on_show: RefCell<Option<ToolbarCallback>>,
    on_hide: RefCell<Option<ToolbarCallback>>,
    compute_content_bounds: RefCell<ComputeContentBounds>,
    handle: RefCell<Option<NodeHandle>>,
    job: RefCell<Option<Job>>,
    derived_data: RefCell<Option<DerivedState<Rc<TextContextMenuData>>>>,
    previous_content_bounds: Cell<Rect>,
}

impl ToolbarHandlerShared {
    fn show(&self) {
        let Some(handle) = self.handle.borrow().clone() else { return };
        let Some(cx) = handle.cx().filter(|cx| cx.is_attached()) else { return };
        if self.job.borrow().as_ref().is_some_and(|job| job.is_active()) {
            return;
        }
        let Some(provider) = cx.current_value_of(&LocalTextContextMenuToolbarProvider) else { return };
        let Some(this) = self.this.upgrade() else { return };
        let (on_show, on_hide) = (self.on_show.borrow().clone(), self.on_hide.borrow().clone());
        let job = named_args!(cx.coroutine_scope().launch(start = CoroutineStart::UNDISPATCHED, async move {
            /// `on_hide` runs however the toolbar ends (Compose's `finally`), as a coroutine of its own.
            struct OnHide(Option<ToolbarCallback>, Option<kompoz_coroutines::CoroutineScope>);
            impl Drop for OnHide {
                fn drop(&mut self) {
                    if let (Some(on_hide), Some(scope)) = (self.0.take(), self.1.take()) {
                        scope.launch(on_hide());
                    }
                }
            }
            let _on_hide = OnHide(on_hide, handle.coroutine_scope());
            if let Some(on_show) = on_show {
                on_show().await;
            }
            provider.show_text_context_menu(this as Rc<dyn TextContextMenuDataProvider>).await;
        }));
        *self.job.borrow_mut() = Some(job);
    }

    fn hide(&self) {
        let job = self.job.borrow_mut().take();
        if let Some(job) = job {
            job.cancel();
        }
    }
}

impl TextContextMenuDataProvider for ToolbarHandlerShared {
    fn position(&self, destination_coordinates: &LayoutCoordinates) -> Offset {
        self.content_bounds(destination_coordinates).top_left()
    }

    fn content_bounds(&self, destination_coordinates: &LayoutCoordinates) -> Rect {
        if self.handle.borrow().is_none() {
            return self.previous_content_bounds.get();
        }
        let compute = self.compute_content_bounds.borrow().clone();
        let Some(bounds) = compute(destination_coordinates) else { return self.previous_content_bounds.get() };
        self.previous_content_bounds.set(bounds);
        bounds
    }

    fn data(&self) -> TextContextMenuData {
        let derived = self.derived_data.borrow().clone();
        match derived {
            Some(derived) => (*derived.get()).clone(),
            None => TextContextMenuData::Empty,
        }
    }
}

impl ModifierNode for ToolbarHandlerNode {
    fn on_attach(&mut self, cx: &NodeCx) {
        let s = &self.shared;
        *s.handle.borrow_mut() = Some(cx.handle());
        let requester = s.requester.borrow().clone();
        requester.initialized.set(true);
        *requester.node.borrow_mut() = Some(s.clone());
        let handle = cx.handle();
        // (Compose's `derivedStateOf { if (isAttached) collectTextContextMenuData() else Empty }`, without a policy:
        // its readers told at each new value)
        *s.derived_data.borrow_mut() =
            Some(derived_state_of_with_policy(never_equal_policy(), move || Rc::new(collect_from(&handle))));
    }

    fn on_detach(&mut self, _cx: &NodeCx) {
        let s = &self.shared;
        s.handle.borrow_mut().take();
        let requester = s.requester.borrow().clone();
        requester.node.borrow_mut().take();
    }
}

/// Translates `root_content_bounds`, in the root of `local_coordinates`, to `destination_coordinates` (Compose's
/// `translateRootToDestination`): through the screen (the destination may be in another tree, a dialog's).
pub(crate) fn translate_root_to_destination(
    root_content_bounds: Rect,
    local_coordinates: &LayoutCoordinates,
    destination_coordinates: &LayoutCoordinates,
) -> Rect {
    if !local_coordinates.is_attached() || !destination_coordinates.is_attached() {
        return Rect::Zero;
    }
    let root = local_coordinates.find_root_coordinates();
    let screen = root.local_to_screen(root_content_bounds.top_left());
    let position = destination_coordinates.screen_to_local(screen);
    Rect::from_offset_size(position, root_content_bounds.size())
}
