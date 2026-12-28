//! How a text context menu shows (Compose's text.contextmenu.provider and its internal providers): the
//! [`TextContextMenuProvider`]s of [`LocalTextContextMenuDropdownProvider`] (a right click's menu) and
//! [`LocalTextContextMenuToolbarProvider`] (a touch selection's toolbar), the [`TextContextMenuDataProvider`] they
//! are given, and KompozR's defaults: the dropdown drawn as Compose for desktop's (the menu of
//! [`ContextMenuArea`](crate::context_menu::ContextMenuArea)s), the toolbar the platform's own (its floating
//! toolbar with every item where it shows the app's: [`PlatformContextMenu`]; else the host's [`TextToolbar`]).

use super::{LeadingIcon, TextContextMenuComponent, TextContextMenuData, TextContextMenuKey, TextContextMenuSession};
use crate::context_menu::{ContextMenuColors, DefaultOpenContextMenu, LightDefaultContextMenuRepresentation};
use crate::layout::{Box, SizeModifiers as _};
use kompoz_animation::MutatorMutex;
use kompoz_coroutines::Channel;
use kompoz_graphics::{Color, Dp, IntOffset, IntRect, IntSize, LayoutDirection, Offset, Rect, Size};
use kompoz_runtime::{
    DisposableEffect, KompozitionLocal, KompozitionLocalProvider, MutableState, key, kompozable_block,
    mutable_state_of_with_policy, never_equal_policy, on_dispose, remember, remember_keyed,
};
use kompoz_ui::Modifier;
use kompoz_ui::alignment::Alignment;
use kompoz_ui::context_menu::{LocalPlatformContextMenu, PlatformContextMenu, PlatformContextMenuStyle};
use kompoz_ui::draw::{DrawPainter, GraphicsLayer, Painter, remember_graphics_layer};
use kompoz_ui::layout::LayoutCoordinates;
use kompoz_ui::platform::{LocalTextToolbar, TextToolbar, TextToolbarAction};
use kompoz_ui::window::{MenuItem, MenuItemRole, PopupPositionProvider};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// What showing a text context menu waits on.
pub type ShowTextContextMenuFuture = Pin<Box<dyn Future<Output = ()>>>;

/// How a text context menu shows (Compose's TextContextMenuProvider): provide another to
/// [`LocalTextContextMenuDropdownProvider`] or [`LocalTextContextMenuToolbarProvider`] to show it differently;
/// [`append_text_context_menu_components`](super::TextContextMenuModifiers::append_text_context_menu_components) and
/// [`filter_text_context_menu_components`](super::TextContextMenuModifiers::filter_text_context_menu_components)
/// change what it holds.
pub trait TextContextMenuProvider: kompoz_runtime::kt::KtClassOf {
    /// Shows the menu `data_provider` describes (Compose's `showTextContextMenu`): the future completes once the menu
    /// is closed; dropped (its coroutine cancelled), it closes the menu.
    fn show_text_context_menu(&self, data_provider: Rc<dyn TextContextMenuDataProvider>) -> ShowTextContextMenuFuture;
}

/// What a text context menu shows and where (Compose's TextContextMenuDataProvider); every method reads state as
/// it is now (a menu shown reading them follows their changes).
pub trait TextContextMenuDataProvider: kompoz_runtime::kt::KtClassOf {
    /// The point to place the menu at, in `destination_coordinates` (Compose's `position`).
    fn position(&self, destination_coordinates: &LayoutCoordinates) -> Offset;
    /// The bounds to place the menu around, in `destination_coordinates` (Compose's `contentBounds`).
    fn content_bounds(&self, destination_coordinates: &LayoutCoordinates) -> Rect;
    /// Its components (Compose's `data`).
    fn data(&self) -> TextContextMenuData;
}

/// The provider of the text context menu dropdown: a right click's menu (Compose's
/// `LocalTextContextMenuDropdownProvider`); none provided: the selection containers and text fields show KompozR's
/// (Compose for desktop's look).
pub static LocalTextContextMenuDropdownProvider: KompozitionLocal<Option<Rc<dyn TextContextMenuProvider>>> =
    KompozitionLocal::new(|| None);

/// The provider of the text context menu toolbar: a touch selection's (Compose's
/// `LocalTextContextMenuToolbarProvider`); none provided: the selection containers and text fields show the
/// platform's own floating toolbar (the host's [`TextToolbar`]).
pub static LocalTextContextMenuToolbarProvider: KompozitionLocal<Option<Rc<dyn TextContextMenuProvider>>> =
    KompozitionLocal::new(|| None);

impl PartialEq for dyn TextContextMenuProvider {
    /// The same provider.
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self as *const Self as *const (), other as *const Self as *const ())
    }
}

/// A value whose readers in a snapshot observer (a composition, a snapshot flow) are told as it is set (Compose's
/// `mutableStateOf(…, neverEqualPolicy())` of a value a snapshot state can't hold: not `Send`).
pub(crate) struct ObservedCell<T> {
    value: RefCell<T>,
    changed: MutableState<()>,
}

impl<T: Clone> ObservedCell<T> {
    pub(crate) fn new(value: T) -> Rc<ObservedCell<T>> {
        Rc::new(ObservedCell {
            value: RefCell::new(value),
            changed: mutable_state_of_with_policy((), never_equal_policy()),
        })
    }
    /// Its value, the reader observing it.
    pub(crate) fn get(&self) -> T {
        self.changed.get();
        self.value.borrow().clone()
    }
    /// Its value, unobserved.
    pub(crate) fn peek(&self) -> T {
        self.value.borrow().clone()
    }
    pub(crate) fn set(&self, value: T) {
        *self.value.borrow_mut() = value;
        self.changed.set(());
    }
}

/// What a provider of [`provide_basic_text_context_menu`] shows its open menu with: the session, the data and the
/// anchor's coordinates.
pub(crate) type ContextMenuBlock =
    Rc<dyn Fn(Rc<dyn TextContextMenuSession>, Rc<dyn TextContextMenuDataProvider>, Rc<dyn Fn() -> LayoutCoordinates>)>;

/// The content with `provider_local` providing a provider showing `context_menu` (Compose's internal
/// `ProvideBasicTextContextMenu`): the content in a box where the menu shows, while it is open.
#[track_caller]
pub(crate) fn provide_basic_text_context_menu(
    modifier: Modifier,
    provider_local: &'static KompozitionLocal<Option<Rc<dyn TextContextMenuProvider>>>,
    context_menu: ContextMenuBlock,
    content: Rc<dyn Fn()>,
) {
    kompozable_block!({
        let layout_coordinates: Rc<ObservedCell<Option<LayoutCoordinates>>> = remember(|| ObservedCell::new(None));
        let provider = basic_text_context_menu_provider(context_menu.clone());
        let positioned = layout_coordinates.clone();
        let anchor = layout_coordinates.clone();
        let menu = provider.clone();
        KompozitionLocalProvider(
            &[provider_local.provides(Some(provider.clone() as Rc<dyn TextContextMenuProvider>))],
            move || {
                let (content, menu, anchor, positioned) =
                    (content.clone(), menu.clone(), anchor.clone(), positioned.clone());
                Box(
                    propagate_min_constraints = true,
                    modifier = modifier.clone().on_globally_positioned(move |c| positioned.set(Some(c.clone()))),
                    content = move || {
                        content();
                        let anchor = anchor.clone();
                        menu.context_menu(Rc::new(move || {
                            anchor.get().expect("Tried to open the context menu before the anchor was placed.")
                        }));
                    },
                );
            },
        );
    })
}

/// A provider showing `context_menu`, closed as it leaves the composition (Compose's internal
/// `basicTextContextMenuProvider`).
#[track_caller]
pub(crate) fn basic_text_context_menu_provider(context_menu: ContextMenuBlock) -> Rc<BasicTextContextMenuProvider> {
    kompozable_block!({
        let key = Rc::as_ptr(&context_menu) as *const () as usize;
        let provider = remember_keyed(key, || Rc::new(BasicTextContextMenuProvider::new(context_menu.clone())));
        let disposed = provider.clone();
        DisposableEffect(Rc::as_ptr(&provider) as usize, move || {
            let disposed = disposed.clone();
            on_dispose(move || disposed.cancel())
        });
        provider
    })
}

/// A provider whose open menu is drawn where its [`context_menu`](Self::context_menu) is composed (Compose's
/// internal BasicTextContextMenuProvider): one menu at a time, a new one closing the old.
pub(crate) struct BasicTextContextMenuProvider {
    context_menu_block: ContextMenuBlock,
    mutator_mutex: MutatorMutex,
    session: Rc<ObservedCell<Option<Rc<BasicSession>>>>,
}

impl BasicTextContextMenuProvider {
    fn new(context_menu_block: ContextMenuBlock) -> BasicTextContextMenuProvider {
        BasicTextContextMenuProvider {
            context_menu_block,
            mutator_mutex: MutatorMutex::new(),
            session: ObservedCell::new(None),
        }
    }

    /// The open menu, if any (Compose's composable `ContextMenu`).
    #[track_caller]
    pub(crate) fn context_menu(&self, anchor_layout_coordinates: Rc<dyn Fn() -> LayoutCoordinates>) {
        let Some(session) = self.session.get() else { return };
        let data_provider = session.data_provider.clone();
        (self.context_menu_block)(session as Rc<dyn TextContextMenuSession>, data_provider, anchor_layout_coordinates);
    }

    /// Closes the open menu (Compose's `cancel`).
    pub(crate) fn cancel(&self) {
        if let Some(session) = self.session.peek() {
            session.close();
        }
    }
}

impl TextContextMenuProvider for BasicTextContextMenuProvider {
    fn show_text_context_menu(&self, data_provider: Rc<dyn TextContextMenuDataProvider>) -> ShowTextContextMenuFuture {
        let local_session = Rc::new(BasicSession { data_provider, channel: Channel::rendezvous() });
        let session = self.session.clone();
        let mutation = self.mutator_mutex.mutate(async move {
            /// The session forgotten however the menu ends (Compose's `finally { session = null }`).
            struct Forget(Rc<ObservedCell<Option<Rc<BasicSession>>>>);
            impl Drop for Forget {
                fn drop(&mut self) {
                    self.0.set(None);
                }
            }
            session.set(Some(local_session.clone()));
            let _forget = Forget(session);
            let _ = local_session.channel.receive().await;
        });
        Box::pin(async move {
            mutation.await;
        })
    }
}

/// An open menu of a [`BasicTextContextMenuProvider`] (Compose's SessionImpl).
pub(crate) struct BasicSession {
    data_provider: Rc<dyn TextContextMenuDataProvider>,
    channel: Channel<()>,
}

impl TextContextMenuSession for BasicSession {
    fn close(&self) {
        let _ = self.channel.try_send(());
    }
}

// ---- The default dropdown --------------------------------------------------------------------------------------

/// The content with KompozR's providers where none is (Compose's internal
/// `ProvideDefaultPlatformTextContextMenuProviders`): the dropdown as the desktop's, the toolbar the platform's own
/// ([`DefaultTextContextMenuToolbarProvider`]).
#[track_caller]
pub(crate) fn provide_default_platform_text_context_menu_providers(modifier: Modifier, content: Rc<dyn Fn()>) {
    kompozable_block!({
        let dropdown_defined = LocalTextContextMenuDropdownProvider.current().is_some();
        let toolbar_defined = LocalTextContextMenuToolbarProvider.current().is_some();
        let toolbar = LocalTextToolbar.current();
        let menu = LocalPlatformContextMenu.current();
        let block = remember(|| Rc::new(open_context_menu) as ContextMenuBlock);
        // (the area's box, its modifier's nodes reading the providers: inside them, as Compose's)
        let area: Rc<dyn Fn(Modifier, Rc<dyn Fn()>)> = Rc::new(move |modifier: Modifier, content: Rc<dyn Fn()>| {
            if dropdown_defined {
                Box(propagate_min_constraints = true, modifier = modifier, content = move || content());
            } else {
                provide_basic_text_context_menu(
                    modifier,
                    &LocalTextContextMenuDropdownProvider,
                    block.clone(),
                    content,
                );
            }
        });
        if toolbar_defined {
            area(modifier, content.clone());
        } else {
            let key = (Rc::as_ptr(&toolbar) as *const () as usize, Rc::as_ptr(&menu) as usize);
            let provider = remember_keyed(key, || {
                Rc::new(DefaultTextContextMenuToolbarProvider {
                    toolbar: toolbar.clone(),
                    menu: menu.clone(),
                    anchor: ObservedCell::new(None),
                    shown: Rc::new(Cell::new(0)),
                    icons: Rc::new(ToolbarIcons::new()),
                })
            });
            let anchor = provider.anchor.clone();
            let modifier = modifier.on_globally_positioned(move |c| anchor.set(Some(c.clone())));
            // (the platform toolbar's icons drawn in the box beside the content, out of sight)
            let (icons, menu) = (provider.icons.clone(), menu.clone());
            let content: Rc<dyn Fn()> = Rc::new(move || {
                content();
                toolbar_icons_content(&icons, &menu);
            });
            let provider = provider as Rc<dyn TextContextMenuProvider>;
            KompozitionLocalProvider(&[LocalTextContextMenuToolbarProvider.provides(Some(provider))], move || {
                area(modifier.clone(), content.clone())
            });
        }
    })
}

/// The size of the platform toolbar's icons (Android's floating toolbar's: 24 dp).
const TOOLBAR_ICON_SIZE: Dp = Dp(24.0);

/// An icon's place among the toolbar's: its item's key and label.
type IconSlot = (TextContextMenuKey, String);

/// The painters of the toolbar's icons drawn so far.
#[derive(Clone, Default)]
struct DrawnIcons(HashMap<IconSlot, Rc<dyn Painter>>);

impl PartialEq for DrawnIcons {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self.0.iter().all(|(slot, a)| other.0.get(slot).is_some_and(|b| Rc::ptr_eq(a, b)))
    }
}

/// The toolbar's items' leading icons, drawn for the platform's toolbar (which takes pictures, not composables):
/// each composed out of sight in the providing box ([`toolbar_icons_content`]) at the toolbar's icon size, in the
/// color the platform draws the toolbar's texts in, recorded into a layer, and handed to the toolbar as a painter of
/// that layer (as the desktop's dropdown draws an item's leading icon in the item's color).
struct ToolbarIcons {
    /// The icons to draw, in the items' order (the last ones given).
    wanted: Rc<ObservedCell<Vec<(IconSlot, LeadingIcon)>>>,
    /// Those drawn: their painters.
    drawn: Rc<ObservedCell<DrawnIcons>>,
}

impl ToolbarIcons {
    fn new() -> ToolbarIcons {
        ToolbarIcons { wanted: ObservedCell::new(Vec::new()), drawn: ObservedCell::new(DrawnIcons::default()) }
    }

    /// Draws the icons of `items` (those of the platform's toolbar shown: none, for no toolbar), the painters of
    /// icons no longer there forgotten.
    fn want(&self, items: &ToolbarItems) {
        let wanted: Vec<(IconSlot, LeadingIcon)> = items
            .0
            .iter()
            .filter_map(|entry| match entry {
                ToolbarEntry::Item { key, label, leading_icon: Some(icon), .. } => {
                    Some(((key.clone(), label.clone()), icon.clone()))
                }
                _ => None,
            })
            .collect();
        let old = self.wanted.peek();
        if old.len() == wanted.len() && old.iter().zip(&wanted).all(|(a, b)| a.0 == b.0) {
            return;
        }
        let mut drawn = self.drawn.peek();
        let before = drawn.0.len();
        drawn.0.retain(|slot, _| wanted.iter().any(|(s, _)| s == slot));
        if drawn.0.len() != before {
            self.drawn.set(drawn);
        }
        self.wanted.set(wanted);
    }

    /// The painter of `slot`'s icon, once it is drawn.
    fn painter(&self, drawn: &DrawnIcons, slot: &IconSlot) -> Option<Rc<dyn Painter>> {
        let _ = self;
        drawn.0.get(slot).cloned()
    }
}

/// The toolbar's icons wanted, composed out of sight (a box taking no room, whose icons are recorded into layers but
/// not drawn).
#[track_caller]
fn toolbar_icons_content(icons: &Rc<ToolbarIcons>, menu: &Rc<PlatformContextMenu>) {
    let (icons, menu) = (icons.clone(), menu.clone());
    kompozable_block!({
        let wanted = icons.wanted.get();
        if !wanted.is_empty() {
            let color = menu.content_color(PlatformContextMenuStyle::FloatingToolbar).unwrap_or(Color::Black);
            let drawn = icons.drawn.clone();
            Box(
                modifier = Modifier.required_size(Dp(0.0)),
                content = move || {
                    for (slot, icon) in wanted.iter() {
                        let (icon, drawn) = (icon.clone(), drawn.clone());
                        key(slot, move || toolbar_icon(slot.clone(), icon, color, drawn));
                    }
                },
            );
        }
    })
}

/// One icon of the toolbar's, recorded into a layer as it draws; its painter told once it first is.
#[track_caller]
fn toolbar_icon(slot: IconSlot, icon: LeadingIcon, color: Color, drawn: Rc<ObservedCell<DrawnIcons>>) {
    kompozable_block!({
        let layer = remember_graphics_layer();
        let recorded = layer.clone();
        Box(
            modifier = Modifier.required_size(TOOLBAR_ICON_SIZE).draw_with_content(move |scope| {
                let size = IntSize::new(scope.size().width.round() as i32, scope.size().height.round() as i32);
                scope.record_with(&recorded, size, |scope| scope.draw_content());
                if !drawn.peek().0.contains_key(&slot) {
                    let mut icons = drawn.peek();
                    icons.0.insert(slot.clone(), layer_painter(recorded.clone()));
                    drawn.set(icons);
                }
            }),
            content_alignment = Alignment::Center,
            content = move || icon(color),
        );
    })
}

/// A painter of what `layer` recorded, scaled to the size it is drawn at (its intrinsic size the layer's).
fn layer_painter(layer: GraphicsLayer) -> Rc<dyn Painter> {
    let recorded = layer.size();
    let intrinsic = Size::new(recorded.width as f32, recorded.height as f32);
    Rc::new(DrawPainter::new(intrinsic, move |scope| {
        let recorded = layer.size();
        if recorded.width <= 0 || recorded.height <= 0 {
            return;
        }
        let size = scope.size();
        let (sx, sy) = (size.width / recorded.width as f32, size.height / recorded.height as f32);
        scope.scale_with(sx, sy, Offset::Zero, |scope| scope.draw_layer(&layer));
    }))
}

/// The default dropdown's open menu (Compose's skiko `OpenContextMenu`): at the data's position, kept where it is as
/// the anchor moves (a scroll), Compose for desktop's look.
#[track_caller]
fn open_context_menu(
    session: Rc<dyn TextContextMenuSession>,
    data_provider: Rc<dyn TextContextMenuDataProvider>,
    anchor_layout_coordinates: Rc<dyn Fn() -> LayoutCoordinates>,
) {
    kompozable_block!({
        let key = Rc::as_ptr(&data_provider) as *const () as usize;
        let positioned = data_provider.clone();
        let popup_position_provider = remember_keyed(key, move || {
            let anchor = anchor_layout_coordinates.clone();
            let positioned = positioned.clone();
            Rc::new(MaintainWindowPositionPopupPositionProvider::new(Rc::new(ContextMenuPopupPositionProvider::new(
                Rc::new(move || positioned.position(&anchor()).round()),
            )))) as Rc<dyn PopupPositionProvider>
        });
        let components = Rc::new(data_provider.data().components);
        let me = LightDefaultContextMenuRepresentation;
        let colors = ContextMenuColors {
            background_color: me.background_color,
            text_color: me.text_color,
            icon_color: me.text_color,
            disabled_text_color: me.disabled_text_color,
            disabled_icon_color: me.disabled_text_color,
            hover_color: me.item_hover_color,
        };
        DefaultOpenContextMenu(session, components, popup_position_provider, colors);
    })
}

/// Places a context menu inside the window with a corner at the anchor's point (Compose's internal
/// ContextMenuPopupPositionProvider): along each axis after the point if it fits, else before it, else against the
/// window's far edge (its near edge when the window is too small).
pub(crate) struct ContextMenuPopupPositionProvider {
    anchor_position: Rc<dyn Fn() -> IntOffset>,
}

impl ContextMenuPopupPositionProvider {
    pub(crate) fn new(anchor_position: Rc<dyn Fn() -> IntOffset>) -> ContextMenuPopupPositionProvider {
        ContextMenuPopupPositionProvider { anchor_position }
    }
}

impl PopupPositionProvider for ContextMenuPopupPositionProvider {
    fn calculate_position(
        &self,
        anchor_bounds: IntRect,
        window_size: IntSize,
        layout_direction: LayoutDirection,
        popup_content_size: IntSize,
    ) -> IntOffset {
        let anchor = (self.anchor_position)();
        IntOffset::new(
            align_popup_axis(
                anchor_bounds.left + anchor.x,
                popup_content_size.width,
                window_size.width,
                layout_direction == LayoutDirection::Ltr,
            ),
            align_popup_axis(anchor_bounds.top + anchor.y, popup_content_size.height, window_size.height, true),
        )
    }
}

/// Where a popup of `popup_length` starts along a window's axis of `window_length` to be at `position` (Compose's
/// `alignPopupAxis`; `close_affinity`: the axis starts at its near edge, left to right).
pub(crate) fn align_popup_axis(position: i32, popup_length: i32, window_length: i32, close_affinity: bool) -> i32 {
    let fits_before = |affinity: bool| {
        if affinity { popup_length <= position } else { window_length - popup_length > position }
    };
    let start_at = |affinity: bool| if affinity { position } else { position - popup_length };
    let align_start = |affinity: bool| if affinity { 0 } else { window_length - popup_length };
    if popup_length >= window_length {
        align_start(close_affinity)
    } else if fits_before(!close_affinity) {
        start_at(close_affinity)
    } else if fits_before(close_affinity) {
        start_at(!close_affinity)
    } else {
        align_start(!close_affinity)
    }
}

/// Keeps the position it calculated while only the anchor moved (Compose's skiko
/// MaintainWindowPositionPopupPositionProvider): a scroll doesn't move the menu; the window's size, the layout
/// direction or the menu's size changing place it anew.
struct MaintainWindowPositionPopupPositionProvider {
    popup_position_provider: Rc<dyn PopupPositionProvider>,
    previous: RefCell<Option<(IntSize, LayoutDirection, IntSize, IntOffset)>>,
}

impl MaintainWindowPositionPopupPositionProvider {
    fn new(popup_position_provider: Rc<dyn PopupPositionProvider>) -> MaintainWindowPositionPopupPositionProvider {
        MaintainWindowPositionPopupPositionProvider { popup_position_provider, previous: RefCell::new(None) }
    }
}

impl PopupPositionProvider for MaintainWindowPositionPopupPositionProvider {
    fn calculate_position(
        &self,
        anchor_bounds: IntRect,
        window_size: IntSize,
        layout_direction: LayoutDirection,
        popup_content_size: IntSize,
    ) -> IntOffset {
        if let Some((size, direction, content, position)) = *self.previous.borrow()
            && size == window_size
            && direction == layout_direction
            && content == popup_content_size
        {
            return position;
        }
        let position = self.popup_position_provider.calculate_position(
            anchor_bounds,
            window_size,
            layout_direction,
            popup_content_size,
        );
        *self.previous.borrow_mut() = Some((window_size, layout_direction, popup_content_size, position));
        position
    }
}

// ---- The default toolbar ---------------------------------------------------------------------------------------

/// KompozR's toolbar provider: the platform's floating toolbar over the content's bounds, again as they change.
/// Where the platform shows the app's own items in it ([`PlatformContextMenu::show_floating_toolbar`]: Android's
/// floating ActionMode) every enabled item of the menu, the app's appended ones too, a separator between groups, as
/// Compose's Android provider shows them; elsewhere the host's [`TextToolbar`] (the web page's), which takes the
/// enabled cut, copy, paste, select all and autofill items only (the app's own show in the dropdown there).
pub(crate) struct DefaultTextContextMenuToolbarProvider {
    toolbar: Rc<dyn TextToolbar>,
    menu: Rc<PlatformContextMenu>,
    /// Where the providing layout is (the bounds are asked in its root's coordinates, then put in the window's).
    anchor: Rc<ObservedCell<Option<LayoutCoordinates>>>,
    /// Which showing is the current one (an older one ending doesn't hide the newer one's toolbar).
    shown: Rc<Cell<u64>>,
    /// The leading icons of the platform toolbar's items, drawn for it.
    icons: Rc<ToolbarIcons>,
}

impl TextContextMenuProvider for DefaultTextContextMenuToolbarProvider {
    fn show_text_context_menu(&self, data_provider: Rc<dyn TextContextMenuDataProvider>) -> ShowTextContextMenuFuture {
        let (toolbar, menu, shown, anchor) =
            (self.toolbar.clone(), self.menu.clone(), self.shown.clone(), self.anchor.clone());
        let icons = self.icons.clone();
        let id = shown.get() + 1;
        shown.set(id);
        Box::pin(async move {
            // (whether the platform's toolbar shows this showing's items: until its `on_dismiss`)
            let platform_shown = Rc::new(Cell::new(false));
            /// The toolbar hidden however the showing ends (closed, or cancelled as the selection's toolbar hides), its
            /// icons no longer drawn.
            struct Hide(
                Rc<dyn TextToolbar>,
                Rc<PlatformContextMenu>,
                Rc<Cell<bool>>,
                Rc<Cell<u64>>,
                u64,
                Rc<ToolbarIcons>,
            );
            impl Drop for Hide {
                fn drop(&mut self) {
                    if self.2.take() {
                        self.1.dismiss();
                    }
                    if self.3.get() == self.4 {
                        self.0.hide();
                        self.5.want(&ToolbarItems::default());
                    }
                }
            }
            let _hide = Hide(toolbar.clone(), menu.clone(), platform_shown.clone(), shown.clone(), id, icons.clone());
            let session = Rc::new(ToolbarSession { channel: Channel::conflated() });
            let drawn = icons.drawn.clone();
            let flow = kompoz_coroutines::snapshot_flow(move || {
                let root = anchor.get().filter(|c| c.is_attached()).map(|c| c.find_root_coordinates());
                let bounds = root.map(|root| (data_provider.content_bounds(&root), root.local_to_window(Offset::Zero)));
                (bounds, toolbar_items(&data_provider.data()), drawn.get())
            });
            let closer = session.clone();
            type Shown = (Option<(Rect, Offset)>, ToolbarItems, DrawnIcons);
            kompoz_coroutines::coroutine_scope(move |scope| async move {
                let collector = scope.launch(flow.collect(move |(bounds, items, drawn): Shown| {
                    let Some((bounds, root_in_window)) = bounds else { return };
                    // (closed by the platform or by an item picked: no longer this showing's to close; the session
                    // goes on — its items close it — and the toolbar shows again as the selection changes, as the
                    // host toolbar's)
                    let dismissed = platform_shown.clone();
                    let on_dismiss = move || dismissed.set(false);
                    let in_window = bounds.translate(root_in_window);
                    let menu_items = items.menu_items(&closer, |slot| icons.painter(&drawn, slot));
                    if menu.show_floating_toolbar(in_window, menu_items, on_dismiss) {
                        platform_shown.set(true);
                        // (its icons drawn for it: shown again with them once they are)
                        icons.want(&items);
                        return;
                    }
                    icons.want(&ToolbarItems::default());
                    let action = |key: TextContextMenuKey| -> TextToolbarAction {
                        let item = items.click(key)?;
                        let closer = closer.clone();
                        Some(Rc::new(move || item(&*closer)) as Rc<dyn Fn()>)
                    };
                    toolbar.show_menu(
                        bounds,
                        action(TextContextMenuKey::Copy),
                        action(TextContextMenuKey::Paste),
                        action(TextContextMenuKey::Cut),
                        action(TextContextMenuKey::SelectAll),
                        action(TextContextMenuKey::Autofill),
                    );
                }));
                let _ = session.channel.receive().await;
                collector.cancel();
            })
            .await;
        })
    }
}

/// The toolbar's sessions: an item clicked may close it.
struct ToolbarSession {
    channel: Channel<()>,
}

impl TextContextMenuSession for ToolbarSession {
    fn close(&self) {
        let _ = self.channel.try_send(());
    }
}

type ToolbarItemClick = Rc<dyn Fn(&dyn TextContextMenuSession)>;

/// An entry of the toolbar: an enabled item (its leading icon, if any), or a separator between two groups.
#[derive(Clone)]
enum ToolbarEntry {
    Item { key: TextContextMenuKey, label: String, leading_icon: Option<LeadingIcon>, on_click: ToolbarItemClick },
    Separator,
}

/// The menu's entries a toolbar shows: its enabled items, a separator between two groups.
#[derive(Clone, Default)]
struct ToolbarItems(Vec<ToolbarEntry>);

impl PartialEq for ToolbarItems {
    fn eq(&self, other: &Self) -> bool {
        fn same_icon(a: &Option<LeadingIcon>, b: &Option<LeadingIcon>) -> bool {
            match (a, b) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        }
        self.0.len() == other.0.len()
            && self.0.iter().zip(&other.0).all(|pair| match pair {
                (
                    ToolbarEntry::Item { key: a, label: la, leading_icon: ia, on_click: ca },
                    ToolbarEntry::Item { key: b, label: lb, leading_icon: ib, on_click: cb },
                ) => a == b && la == lb && same_icon(ia, ib) && Rc::ptr_eq(ca, cb),
                (ToolbarEntry::Separator, ToolbarEntry::Separator) => true,
                _ => false,
            })
    }
}

impl ToolbarItems {
    /// The click of the first item of `key` (the host toolbar's five).
    fn click(&self, key: TextContextMenuKey) -> Option<ToolbarItemClick> {
        self.0.iter().find_map(|entry| match entry {
            ToolbarEntry::Item { key: k, on_click, .. } if *k == key => Some(on_click.clone()),
            _ => None,
        })
    }

    /// The platform toolbar's items: each picked runs its click with `session`; the platform's text actions
    /// labelled by it (their roles); an item with a leading icon showing the painter `icon` gives for it, once
    /// there is one.
    fn menu_items(
        &self,
        session: &Rc<ToolbarSession>,
        icon: impl Fn(&IconSlot) -> Option<Rc<dyn Painter>>,
    ) -> Vec<MenuItem> {
        self.0
            .iter()
            .map(|entry| match entry {
                ToolbarEntry::Separator => MenuItem::separator(),
                ToolbarEntry::Item { key, label, leading_icon, on_click } => {
                    let (click, session) = (on_click.clone(), session.clone());
                    let mut item = MenuItem::item(label.clone(), move || click(&*session));
                    if leading_icon.is_some()
                        && let Some(painter) = icon(&(key.clone(), label.clone()))
                    {
                        item = item.with_icon(painter);
                    }
                    match role(key) {
                        Some(role) => item.with_role(role),
                        None => item,
                    }
                }
            })
            .collect()
    }
}

/// The platform's text action a key is.
fn role(key: &TextContextMenuKey) -> Option<MenuItemRole> {
    Some(match key {
        TextContextMenuKey::Cut => MenuItemRole::Cut,
        TextContextMenuKey::Copy => MenuItemRole::Copy,
        TextContextMenuKey::Paste => MenuItemRole::Paste,
        TextContextMenuKey::SelectAll => MenuItemRole::SelectAll,
        TextContextMenuKey::Autofill => MenuItemRole::Autofill,
        _ => return None,
    })
}

fn toolbar_items(data: &TextContextMenuData) -> ToolbarItems {
    let mut entries = Vec::new();
    for component in &data.components {
        match component {
            TextContextMenuComponent::Item(item) if item.enabled => entries.push(ToolbarEntry::Item {
                key: item.key.clone(),
                label: item.label.clone(),
                leading_icon: item.leading_icon.clone(),
                on_click: item.on_click.clone(),
            }),
            TextContextMenuComponent::Item(_) => {}
            // (one between two groups: none first, last or twice)
            TextContextMenuComponent::Separator => {
                if matches!(entries.last(), Some(ToolbarEntry::Item { .. })) {
                    entries.push(ToolbarEntry::Separator);
                }
            }
        }
    }
    if matches!(entries.last(), Some(ToolbarEntry::Separator)) {
        entries.pop();
    }
    ToolbarItems(entries)
}
