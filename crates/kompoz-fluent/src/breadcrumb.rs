//! compose-fluent-ui's `BreadcrumbBar` and its `OverflowRow`.

use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, Dp, LayoutDirection};
use kompoz_material_icons_core::Icons;
use kompoz_material3::{DropdownMenu, DropdownMenuItem, LocalContentColor, LocalTextStyle, MaterialTheme, VectorIcon};
use kompoz_runtime::{
    KompozitionLocalProvider, MutableState, key, kompozable, kompozable_block, mutable_confined_state_of,
    mutable_state_of, named, named_args, remember,
};
use kompoz_ui::layout::{Placeable, SlotKey, SubcomposeLayout};
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Constraints, Modifier, VerticalAlignment};
use std::cell::RefCell;
use std::rc::Rc;

// ---- States and schemes --------------------------------------------------------------------------------------------

/// Where the items that don't fit go (compose-fluent-ui's `OverflowPosition`): folded at the start, in the middle or
/// at the end.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum OverflowPosition {
    #[default]
    Start,
    Center,
    End,
}

/// What a component's look follows (compose-fluent-ui's `VisualState`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum VisualState {
    #[default]
    Default,
    Hovered,
    Pressed,
    Disabled,
    Focused,
}

/// A value for each state (compose-fluent-ui's `VisualStateScheme`, its `PentaVisualScheme`; focused: as default).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct VisualStateScheme<T> {
    pub default: T,
    pub hovered: T,
    pub pressed: T,
    pub disabled: T,
}

/// compose-fluent-ui's `PentaVisualScheme`.
pub type PentaVisualScheme<T> = VisualStateScheme<T>;

impl<T: Clone> VisualStateScheme<T> {
    /// The value for `state` (compose-fluent-ui's `schemeFor`).
    pub fn scheme_for(&self, state: VisualState) -> T {
        match state {
            VisualState::Hovered => self.hovered.clone(),
            VisualState::Pressed => self.pressed.clone(),
            VisualState::Disabled => self.disabled.clone(),
            VisualState::Default | VisualState::Focused => self.default.clone(),
        }
    }
}

/// The state of a component from its interactions (compose-fluent-ui's `collectVisualState`): disabled, pressed,
/// hovered, focused, else default. Observed.
#[kompozable]
pub fn collect_visual_state(source: MutableInteractionSource, disabled: bool) -> VisualState {
    let pressed = source.collect_is_pressed_as_state().value();
    let hovered = source.collect_is_hovered_as_state().value();
    let focused = source.collect_is_focused_as_state().value();
    if disabled {
        VisualState::Disabled
    } else if pressed {
        VisualState::Pressed
    } else if hovered {
        VisualState::Hovered
    } else if focused {
        VisualState::Focused
    } else {
        VisualState::Default
    }
}

// ---- The scopes ----------------------------------------------------------------------------------------------------

/// Where an item of an overflow row is composed (compose-fluent-ui's `OverflowRowItemScope`): in the row, or in the
/// overflow's menu (`is_overflow`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OverflowRowItemScope {
    overflow: bool,
}

impl OverflowRowItemScope {
    /// Composed in the row.
    pub const OnContent: OverflowRowItemScope = OverflowRowItemScope { overflow: false };
    /// Composed in the overflow's menu.
    pub const OnOverflow: OverflowRowItemScope = OverflowRowItemScope { overflow: true };

    /// Whether it is composed in the overflow's menu (compose-fluent-ui's `isOverflow`).
    pub fn is_overflow(&self) -> bool {
        self.overflow
    }
}

/// An item as given.
#[derive(Clone)]
struct Entry {
    key: Option<LazyKey>,
    content: Rc<dyn Fn(&OverflowRowItemScope, i32)>,
    index: i32,
}

/// The items of a breadcrumb bar (compose-fluent-ui's `OverflowRowScope`): one at a time or by count, each with a
/// key (its place's when none) and a content type.
#[derive(Default)]
pub struct OverflowRowScope {
    entries: Vec<Entry>,
}

#[named]
impl OverflowRowScope {
    /// One item (compose-fluent-ui's `item`).
    ///
    /// Kotlin: `item(key: Any? = null, contentType: Any? = null, content: @Composable OverflowRowItemScope.() -> Unit)`
    pub fn item(
        &mut self,
        #[default(None)] key: Option<LazyKey>,
        #[default(None)] content_type: Option<SlotKey>,
        content: impl Fn(&OverflowRowItemScope) + 'static,
    ) {
        let _ = content_type; // (a hint for reuse, as the lazy layouts take it: nothing is reused here)
        self.entries.push(Entry { key, content: Rc::new(move |s, _| content(s)), index: 0 });
    }

    /// `count` items, each given its index (compose-fluent-ui's `items`).
    ///
    /// Kotlin: `items(count: Int, key: ((index: Int) -> Any)? = null, contentType: (index: Int) -> Any? = { null }, itemContent: @Composable OverflowRowItemScope.(index: Int) -> Unit)`
    pub fn items(
        &mut self,
        count: i32,
        #[default(None)] key: Option<Rc<dyn Fn(i32) -> LazyKey>>,
        #[default(None)] content_type: Option<Rc<dyn Fn(i32) -> Option<SlotKey>>>,
        item_content: impl Fn(&OverflowRowItemScope, i32) + 'static,
    ) {
        let _ = content_type;
        let content: Rc<dyn Fn(&OverflowRowItemScope, i32)> = Rc::new(item_content);
        for i in 0..count {
            self.entries.push(Entry { key: key.as_ref().map(|k| k(i)), content: content.clone(), index: i });
        }
    }
}

/// What a bar's action reads: its items, and which are folded (`first..end`).
struct ActionData {
    entries: RefCell<Vec<Entry>>,
    range: MutableState<(i32, i32)>,
}

/// The folded items, for the overflow action (compose-fluent-ui's `OverflowActionScope`): how many, each one's key,
/// and each composed (as [`OverflowRowItemScope::OnOverflow`]). Clones are the same.
#[derive(Clone)]
pub struct OverflowActionScope {
    data: Rc<ActionData>,
}

/// The slot an item's key gives it: its key, else its place.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Slot {
    Key(LazyKey),
    At(i32),
    Action,
}

impl OverflowActionScope {
    fn slot_of(&self, at: i32) -> Slot {
        match self.data.entries.borrow().get(at as usize).and_then(|e| e.key.clone()) {
            Some(k) => Slot::Key(k),
            None => Slot::At(at),
        }
    }
}

#[named]
impl OverflowActionScope {
    /// How many are folded (observed).
    pub fn overflow_item_count(&self) -> i32 {
        let (first, end) = self.data.range.get();
        (end - first).max(0)
    }

    /// The key of folded item `index` (its place in the bar where it has none).
    pub fn overflow_item_key(&self, index: i32) -> LazyKey {
        match self.slot_of(self.data.range.get().0 + index) {
            Slot::Key(k) => k,
            Slot::At(at) => LazyKey::from(at),
            Slot::Action => LazyKey::from(-1),
        }
    }

    /// Composes folded item `index`, in a key of its own.
    #[track_caller]
    pub fn overflow_item(&self, index: i32) {
        let at = self.data.range.get().0 + index;
        let Some(entry) = self.data.entries.borrow().get(at as usize).cloned() else { return };
        let slot = self.slot_of(at);
        key(&slot, || (entry.content)(&OverflowRowItemScope::OnOverflow, entry.index));
    }

    /// The action in a box with the folded items' menu under it, which it opens by setting its scope's
    /// `is_flyout_visible` (compose-fluent-ui's `OverflowFlyoutContainer`; a Material menu here).
    ///
    /// Kotlin: `OverflowFlyoutContainer(actionButton: @Composable FlyoutContainerScope.() -> Unit)`
    #[track_caller]
    pub fn OverflowFlyoutContainer(&self, action_button: impl Fn(&FlyoutContainerScope) + 'static) {
        let (this, button): (OverflowActionScope, Rc<dyn Fn(&FlyoutContainerScope)>) =
            (self.clone(), Rc::new(action_button));
        kompozable_block!({
            FlyoutContainer(this, button, false);
        })
    }

    /// The same, the folded items in a lazy column at most 120 dp wide (compose-fluent-ui's
    /// `LazyOverflowFlyoutContainer`).
    ///
    /// Kotlin: `LazyOverflowFlyoutContainer(actionButton: @Composable FlyoutContainerScope.() -> Unit)`
    #[track_caller]
    pub fn LazyOverflowFlyoutContainer(&self, action_button: impl Fn(&FlyoutContainerScope) + 'static) {
        let (this, button): (OverflowActionScope, Rc<dyn Fn(&FlyoutContainerScope)>) =
            (self.clone(), Rc::new(action_button));
        kompozable_block!({
            FlyoutContainer(this, button, true);
        })
    }
}

/// Whether a flyout container's menu is open (compose-fluent-ui's `FlyoutContainerScope`). Clones are the same.
#[derive(Clone)]
pub struct FlyoutContainerScope {
    visible: MutableState<bool>,
}

impl FlyoutContainerScope {
    /// Whether its menu is open (observed).
    pub fn is_flyout_visible(&self) -> bool {
        self.visible.get()
    }

    /// Opens or closes its menu.
    pub fn set_is_flyout_visible(&self, visible: bool) {
        self.visible.set(visible);
    }
}

/// The action in a box, the folded items in a Material menu under it; its scope remembered, so what the action's
/// callbacks keep of it lasts.
#[kompozable]
fn FlyoutContainer(action: OverflowActionScope, action_button: Rc<dyn Fn(&FlyoutContainerScope)>, lazy: bool) {
    let container = remember(|| FlyoutContainerScope { visible: mutable_state_of(false) });
    Box(content = || {
        action_button(&container);
        let visible = container.clone();
        let action = action.clone();
        DropdownMenu(
            container.is_flyout_visible(),
            move || visible.set_is_flyout_visible(false),
            content = move || {
                let count = action.overflow_item_count();
                if !lazy {
                    for i in 0..count {
                        action.overflow_item(i);
                    }
                    return;
                }
                let action = action.clone();
                LazyColumn(
                    modifier = named_args!(Modifier.width_in(max = Dp(120.0))),
                    content = move |s: &mut LazyListScope| {
                        let (a, b) = (action.clone(), action.clone());
                        named_args!(s.items(
                            count,
                            key = Some(Rc::new(move |i: i32| a.overflow_item_key(i)) as Rc<dyn Fn(i32) -> LazyKey>),
                            item_content = move |i: i32| b.overflow_item(i),
                        ));
                    },
                );
            },
        );
    });
}

// ---- Colors and the tag --------------------------------------------------------------------------------------------

/// compose-fluent-ui's `BreadcrumbBarDefaults`, its colors Material's.
pub struct BreadcrumbBarDefaults;

/// compose-fluent-ui's FontIconSize: small and standard glyphs.
const SMALL_ICON: Dp = Dp(12.0);
const STANDARD_ICON: Dp = Dp(16.0);

fn given(c: Color, or: Color) -> Color {
    if c == Color::Unspecified { or } else { c }
}

fn scheme(base: Color, hover: Color, d: Color, h: Color, p: Color, x: Color) -> VisualStateScheme<Color> {
    let cs = MaterialTheme::color_scheme();
    VisualStateScheme {
        default: given(d, base),
        hovered: given(h, hover),
        pressed: given(p, named_args!(cs.on_surface_variant.copy(alpha = 0.7))),
        disabled: given(x, named_args!(cs.on_surface.copy(alpha = 0.38))),
    }
}

#[named]
impl BreadcrumbBarDefaults {
    /// A crumb's text colors by its state (compose-fluent-ui's `breadcrumbItemColors`): the theme's text on its
    /// surface, its variant hovered, that at 70% pressed, the text at 38% disabled; each given one in its place.
    #[track_caller]
    pub fn breadcrumb_item_colors(
        &self,
        #[default(Color::Unspecified)] default: Color,
        #[default(Color::Unspecified)] hovered: Color,
        #[default(Color::Unspecified)] pressed: Color,
        #[default(Color::Unspecified)] disabled: Color,
    ) -> VisualStateScheme<Color> {
        let cs = MaterialTheme::color_scheme();
        scheme(cs.on_surface, cs.on_surface_variant, default, hovered, pressed, disabled)
    }

    /// A parent crumb's (compose-fluent-ui's `breadcrumbItemInactiveColors`).
    #[track_caller]
    pub fn breadcrumb_item_inactive_colors(
        &self,
        #[default(Color::Unspecified)] default: Color,
        #[default(Color::Unspecified)] hovered: Color,
        #[default(Color::Unspecified)] pressed: Color,
        #[default(Color::Unspecified)] disabled: Color,
    ) -> VisualStateScheme<Color> {
        let cs = MaterialTheme::color_scheme();
        scheme(cs.on_surface, cs.on_surface_variant, default, hovered, pressed, disabled)
    }

    /// A large crumb's (compose-fluent-ui's `largeBreadcrumbItemColors`).
    #[track_caller]
    pub fn large_breadcrumb_item_colors(
        &self,
        #[default(Color::Unspecified)] default: Color,
        #[default(Color::Unspecified)] hovered: Color,
        #[default(Color::Unspecified)] pressed: Color,
        #[default(Color::Unspecified)] disabled: Color,
    ) -> VisualStateScheme<Color> {
        let cs = MaterialTheme::color_scheme();
        scheme(cs.on_surface, cs.on_surface_variant, default, hovered, pressed, disabled)
    }

    /// A large parent crumb's: from the variant (compose-fluent-ui's `largeBreadcrumbItemInactiveColors`).
    #[track_caller]
    pub fn large_breadcrumb_item_inactive_colors(
        &self,
        #[default(Color::Unspecified)] default: Color,
        #[default(Color::Unspecified)] hovered: Color,
        #[default(Color::Unspecified)] pressed: Color,
        #[default(Color::Unspecified)] disabled: Color,
    ) -> VisualStateScheme<Color> {
        let cs = MaterialTheme::color_scheme();
        scheme(cs.on_surface_variant, cs.on_surface, default, hovered, pressed, disabled)
    }

    /// The "…" tag's and the chevrons' (compose-fluent-ui's `overflowTagColors`): from the variant.
    #[track_caller]
    pub fn overflow_tag_colors(
        &self,
        #[default(Color::Unspecified)] default: Color,
        #[default(Color::Unspecified)] hovered: Color,
        #[default(Color::Unspecified)] pressed: Color,
        #[default(Color::Unspecified)] disabled: Color,
    ) -> VisualStateScheme<Color> {
        let cs = MaterialTheme::color_scheme();
        scheme(cs.on_surface_variant, cs.on_surface, default, hovered, pressed, disabled)
    }

    /// The "…" tag that opens the folded crumbs (compose-fluent-ui's `BreadcrumbBarDefaults.OverflowTag`): a more
    /// icon (read out as "More options"), its chevron after it as a crumb's.
    ///
    /// Kotlin: `OverflowTag(modifier: Modifier = Modifier, colorScheme: VisualStateScheme<Color> = overflowTagColors(), chevronVisible: Boolean = true, enabled: Boolean = true, onClick: () -> Unit)`
    #[track_caller]
    pub fn OverflowTag(
        &self,
        #[default(Modifier)] modifier: Modifier,
        #[default(None)] color_scheme: Option<VisualStateScheme<Color>>,
        #[default(true)] chevron_visible: bool,
        #[default(true)] enabled: bool,
        on_click: impl Fn() + 'static,
    ) {
        let on_click: Rc<dyn Fn()> = Rc::new(on_click);
        kompozable_block!({
            OverflowTagOf(false, modifier, color_scheme, chevron_visible, enabled, on_click);
        })
    }

    /// The large one (compose-fluent-ui's `BreadcrumbBarDefaults.LargeOverflowTag`).
    ///
    /// Kotlin: `LargeOverflowTag(modifier: Modifier = Modifier, colorScheme: VisualStateScheme<Color> = overflowTagColors(), chevronVisible: Boolean = true, enabled: Boolean = true, onClick: () -> Unit)`
    #[track_caller]
    pub fn LargeOverflowTag(
        &self,
        #[default(Modifier)] modifier: Modifier,
        #[default(None)] color_scheme: Option<VisualStateScheme<Color>>,
        #[default(true)] chevron_visible: bool,
        #[default(true)] enabled: bool,
        on_click: impl Fn() + 'static,
    ) {
        let on_click: Rc<dyn Fn()> = Rc::new(on_click);
        kompozable_block!({
            OverflowTagOf(true, modifier, color_scheme, chevron_visible, enabled, on_click);
        })
    }
}

#[kompozable]
fn OverflowTagOf(
    large: bool,
    modifier: Modifier,
    color_scheme: Option<VisualStateScheme<Color>>,
    chevron_visible: bool,
    enabled: bool,
    on_click: Rc<dyn Fn()>,
) {
    let colors = color_scheme.unwrap_or_else(|| named_args!(BreadcrumbBarDefaults.overflow_tag_colors()));
    let size = if large { STANDARD_ICON } else { SMALL_ICON };
    let description = LocalStrings.current().more_options.clone(); // (read out: the tag is an icon alone)
    Item(
        large,
        Rc::new(move || on_click()),
        modifier,
        chevron_visible,
        enabled,
        false,
        Some(colors),
        None,
        None,
        Rc::new(move || {
            VectorIcon(
                kompoz_material_icons_extended::Icons::Filled::MoreHoriz(),
                Some(description.clone()),
                modifier = Modifier.size(size),
            )
        }),
    );
}

// ---- Items ---------------------------------------------------------------------------------------------------------

#[kompozable]
fn Item(
    large: bool,
    on_click: Rc<dyn Fn()>,
    modifier: Modifier,
    chevron_visible: bool,
    enabled: bool,
    inactive: bool,
    color_scheme: Option<VisualStateScheme<Color>>,
    chevron_colors: Option<VisualStateScheme<Color>>,
    interaction: Option<MutableInteractionSource>,
    content: Rc<dyn Fn()>,
) {
    let own = remember(MutableInteractionSource::new);
    let source = interaction.unwrap_or(own);
    let d = BreadcrumbBarDefaults;
    let colors = color_scheme.unwrap_or_else(|| match (large, inactive) {
        (true, true) => named_args!(d.large_breadcrumb_item_inactive_colors()),
        (true, false) => named_args!(d.large_breadcrumb_item_colors()),
        (false, true) => named_args!(d.breadcrumb_item_inactive_colors()),
        (false, false) => named_args!(d.breadcrumb_item_colors()),
    });
    let chevrons = chevron_colors.unwrap_or_else(|| named_args!(d.overflow_tag_colors()));
    let color = colors.scheme_for(collect_visual_state(source.clone(), !enabled));
    let chevron = chevrons.scheme_for(if enabled { VisualState::Default } else { VisualState::Disabled });
    let typography = MaterialTheme::typography();
    let text = if large { typography.headline_medium } else { typography.body_medium };
    let chevron_size = if large { STANDARD_ICON } else { SMALL_ICON };
    Row(
        modifier = modifier,
        vertical_alignment = Alignment::CenterVertically,
        content = || {
            let on_click = on_click.clone();
            Box(
                modifier = named_args!(Modifier.clickable_indication(
                    Some(source.clone()),
                    None,
                    enabled = enabled,
                    on_click = move || on_click()
                )),
                content = || {
                    let content = content.clone();
                    KompozitionLocalProvider(
                        &[LocalContentColor.provides(color), LocalTextStyle.provides(text.clone())],
                        move || content(),
                    );
                },
            );
            if chevron_visible {
                VectorIcon(
                    Icons::AutoMirrored::Filled::KeyboardArrowRight(),
                    None,
                    modifier = named_args!(Modifier.padding_hv(horizontal = Dp(4.0))).size(chevron_size),
                    tint = chevron,
                );
            }
        },
    );
}

/// A crumb (compose-fluent-ui's `BreadcrumbBarItem`): its content (a Text) in its state's color (`color_scheme`;
/// none: by `inactive`, the defaults) and body text, a chevron after it (`chevron_colors`; none: the overflow tag's)
/// unless it is the last.
///
/// Kotlin: `BreadcrumbBarItem(onClick: () -> Unit, modifier: Modifier = Modifier, chevronVisible: Boolean = true, enabled: Boolean = true, inactive: Boolean = false, colorScheme: VisualStateScheme<Color>? = null, chevronColors: VisualStateScheme<Color>? = null, interaction: MutableInteractionSource? = null, content: @Composable () -> Unit)`
#[kompozable]
pub fn BreadcrumbBarItem(
    on_click: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] chevron_visible: bool,
    #[default(true)] enabled: bool,
    #[default(false)] inactive: bool,
    #[default(None)] color_scheme: Option<VisualStateScheme<Color>>,
    #[default(None)] chevron_colors: Option<VisualStateScheme<Color>>,
    #[default(None)] interaction: Option<MutableInteractionSource>,
    content: impl Fn() + 'static,
) {
    Item(
        false,
        Rc::new(on_click),
        modifier,
        chevron_visible,
        enabled,
        inactive,
        color_scheme,
        chevron_colors,
        interaction,
        Rc::new(content),
    );
}

/// A large crumb (compose-fluent-ui's `LargeBreadcrumbBarItem`): headline text, a 16 dp chevron.
///
/// Kotlin: `LargeBreadcrumbBarItem(onClick: () -> Unit, modifier: Modifier = Modifier, chevronVisible: Boolean = true, enabled: Boolean = true, inactive: Boolean = false, colorScheme: VisualStateScheme<Color>? = null, chevronColors: VisualStateScheme<Color>? = null, interaction: MutableInteractionSource? = null, content: @Composable () -> Unit)`
#[kompozable]
pub fn LargeBreadcrumbBarItem(
    on_click: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] chevron_visible: bool,
    #[default(true)] enabled: bool,
    #[default(false)] inactive: bool,
    #[default(None)] color_scheme: Option<VisualStateScheme<Color>>,
    #[default(None)] chevron_colors: Option<VisualStateScheme<Color>>,
    #[default(None)] interaction: Option<MutableInteractionSource>,
    content: impl Fn() + 'static,
) {
    Item(
        true,
        Rc::new(on_click),
        modifier,
        chevron_visible,
        enabled,
        inactive,
        color_scheme,
        chevron_colors,
        interaction,
        Rc::new(content),
    );
}

/// A folded crumb, in the overflow's menu (compose-fluent-ui's `OverflowBreadcrumbBarItem`): a Material menu item
/// (its colors and interactions the menu item's: the original's ListItem colors and interaction aren't taken).
///
/// Kotlin: `OverflowBreadcrumbBarItem(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable () -> Unit)`
#[kompozable]
pub fn OverflowBreadcrumbBarItem(
    on_click: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    content: impl Fn() + 'static,
) {
    let (on_click, content) = (Rc::new(on_click), Rc::new(content));
    Box(
        modifier = modifier,
        content = move || {
            let (on_click, content) = (on_click.clone(), content.clone());
            DropdownMenuItem(move || content(), move || on_click(), enabled = enabled);
        },
    );
}

/// The default overflow action: the overflow tag opening the folded items' menu.
pub fn default_overflow_action(scope: &OverflowActionScope) {
    scope.OverflowFlyoutContainer(|flyout: &FlyoutContainerScope| {
        let flyout = flyout.clone();
        kompozable_block!({
            BreadcrumbBarDefaults.OverflowTag(on_click = move || flyout.set_is_flyout_visible(true));
        })
    });
}

// ---- The bar -------------------------------------------------------------------------------------------------------

/// A breadcrumb bar (compose-fluent-ui's `BreadcrumbBar` and its `OverflowRow`): the items `content` gives (its
/// receiver's `items`), measured one by one from the side they are kept at (`overflow`: the end ones kept when
/// folding at the start, the start ones at the end, both alternately in the middle) until the room runs out, then
/// some given back until `overflow_action` (the "…" tag by default, composed only when something is folded) fits;
/// those left out are the folded ones the action shows. Arranged by `horizontal_arrangement`, aligned by
/// `vertical_alignment`.
///
/// Kotlin: `BreadcrumbBar(modifier: Modifier = Modifier, overflow: OverflowPosition = OverflowPosition.Start, horizontalArrangement: Arrangement.Horizontal = Arrangement.Start, verticalAlignment: Alignment.Vertical = Alignment.CenterVertically, overflowAction: @Composable OverflowActionScope.() -> Unit = { … }, content: OverflowRowScope.() -> Unit)`
#[kompozable]
pub fn BreadcrumbBar(
    #[default(Modifier)] modifier: Modifier,
    #[default(OverflowPosition::Start)] overflow: OverflowPosition,
    #[default(Arrangement::Start)] horizontal_arrangement: HorizontalArrangement,
    #[default(Alignment::CenterVertically)] vertical_alignment: VerticalAlignment,
    #[default(Rc::new(default_overflow_action))] overflow_action: Rc<dyn Fn(&OverflowActionScope)>,
    content: impl Fn(&mut OverflowRowScope) + 'static,
) {
    let mut row = OverflowRowScope::default();
    content(&mut row);
    let action = remember(|| OverflowActionScope {
        data: Rc::new(ActionData { entries: RefCell::new(Vec::new()), range: mutable_confined_state_of((0, 0)) }),
    });
    *action.data.entries.borrow_mut() = row.entries;
    let a = action.clone();
    SubcomposeLayout(
        modifier = modifier,
        measure_policy = move |s, c: Constraints| {
            let list = a.data.entries.borrow().clone();
            let count = list.len() as i32;
            if count == 0 || !c.has_bounded_width() {
                return s.layout(0, 0, |_| {});
            }
            let item_constraints = Constraints::new(0, c.max_width, 0, c.max_height);
            let measure_item = |i: i32| -> Placeable {
                let entry = list[i as usize].clone();
                let slot = match &entry.key {
                    Some(k) => Slot::Key(k.clone()),
                    None => Slot::At(i),
                };
                let m = s.subcompose(slot, move || (entry.content)(&OverflowRowItemScope::OnContent, entry.index));
                m.first().map_or_else(|| Placeable::empty(0, 0), |m| m.measure(item_constraints))
            };
            let spacing = s.round_to_px(horizontal_arrangement.spacing());
            let mut action_placeable: Option<Placeable> = None;
            let (mut width, mut height) = (c.max_width, 0);
            let mut action_width = 0;
            // The action, composed only when something is folded (not left in the tree unplaced).
            let need_action = |action_placeable: &mut Option<Placeable>, action_width: &mut i32, height: &mut i32| {
                if action_placeable.is_some() {
                    return;
                }
                let (a, f) = (a.clone(), overflow_action.clone());
                let m = s.subcompose(Slot::Action, move || f(&a));
                if let Some(m) = m.first() {
                    let p = m.measure(item_constraints);
                    *action_width = p.width();
                    *height = (*height).max(p.height());
                    *action_placeable = Some(p);
                }
            };
            // The items shown at the start and at the end, in order.
            let mut start: Vec<Placeable> = Vec::new();
            let mut end: Vec<Placeable> = Vec::new();
            let (first, last);
            match overflow {
                OverflowPosition::Start => {
                    let mut remaining = count;
                    loop {
                        remaining -= 1;
                        let p = measure_item(remaining);
                        height = height.max(p.height());
                        width -= p.width() + if remaining == 0 { 0 } else { spacing };
                        end.insert(0, p);
                        if !(remaining > 0 && width > 0) {
                            break;
                        }
                    }
                    if width < 0 {
                        need_action(&mut action_placeable, &mut action_width, &mut height);
                        loop {
                            if end.is_empty() {
                                break;
                            }
                            let p = end.remove(0);
                            remaining += 1;
                            width += p.width() + if remaining == 1 { 0 } else { spacing };
                            if width >= action_width + spacing {
                                break;
                            }
                        }
                    }
                    (first, last) = (0, remaining);
                }
                OverflowPosition::End => {
                    let mut remaining = -1;
                    loop {
                        remaining += 1;
                        let p = measure_item(remaining);
                        height = height.max(p.height());
                        width -= p.width() + if remaining == count - 1 { 0 } else { spacing };
                        start.push(p);
                        if !(remaining < count - 1 && width > 0) {
                            break;
                        }
                    }
                    if width < 0 {
                        need_action(&mut action_placeable, &mut action_width, &mut height);
                        loop {
                            let Some(p) = start.pop() else { break };
                            remaining -= 1;
                            width += p.width() + if remaining == count - 2 { 0 } else { spacing };
                            if width >= action_width + spacing {
                                break;
                            }
                        }
                    }
                    (first, last) = (remaining + 1, count);
                }
                OverflowPosition::Center => {
                    let (mut start_index, mut end_index) = (-1, count);
                    width += spacing;
                    loop {
                        if start.len() == end.len() {
                            start_index += 1;
                            let p = measure_item(start_index);
                            height = height.max(p.height());
                            width -= p.width() + spacing;
                            start.push(p);
                        } else {
                            end_index -= 1;
                            let p = measure_item(end_index);
                            height = height.max(p.height());
                            width -= p.width() + spacing;
                            end.insert(0, p);
                        }
                        if !(end_index - start_index > 1 && width > 0) {
                            break;
                        }
                    }
                    if width < 0 {
                        need_action(&mut action_placeable, &mut action_width, &mut height);
                        loop {
                            if start.len() > end.len() {
                                let Some(p) = start.pop() else { break };
                                width += p.width() + spacing;
                                start_index -= 1;
                            } else {
                                if end.is_empty() {
                                    break;
                                }
                                let p = end.remove(0);
                                width += p.width() + spacing;
                                end_index += 1;
                            }
                            if width >= action_width + spacing {
                                break;
                            }
                        }
                    }
                    (first, last) = (start_index + 1, end_index);
                }
            }
            if a.data.range.peek() != (first, last) {
                a.data.range.set((first, last));
            }
            let has_overflow = last > first;
            if has_overflow {
                need_action(&mut action_placeable, &mut action_width, &mut height);
            }
            let content_width = c.max_width - width + if has_overflow { action_width + spacing } else { 0 };
            let layout_width = c.min_width.max(content_width);
            // Their places by the arrangement: the start ones, the action, the end ones.
            let mut placed: Vec<Placeable> = start;
            if has_overflow && let Some(p) = action_placeable {
                placed.push(p); // (else not placed: not shown)
            }
            placed.extend(end);
            let sizes: Vec<i32> = placed.iter().map(|p| p.width()).collect();
            let mut positions = vec![0; sizes.len()];
            horizontal_arrangement.arrange(&s.density(), layout_width, &sizes, LayoutDirection::Ltr, &mut positions);
            let alignment = vertical_alignment.clone();
            s.layout(layout_width, height, move |p| {
                for (placeable, x) in placed.iter().zip(&positions) {
                    p.place_relative(placeable, *x, alignment.align(placeable.height(), height));
                }
            })
        },
    );
}
