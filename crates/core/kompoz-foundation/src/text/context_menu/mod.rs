//! Text context menus (Compose's text.contextmenu): what one holds (its data: items and separators, their keys,
//! the session that closes it, the TextContextMenuItems of CommonContextMenuArea.kt), how apps add to and filter it
//! ([`TextContextMenuModifiers`], [`TextContextMenuBuilderScope`]) and how it shows ([`TextContextMenuProvider`]s
//! of a right click's dropdown and a touch selection's toolbar) — Compose 1.12's new text context menu, which the
//! selection containers and text fields use when
//! [`KompozFoundationFlags::is_new_context_menu_enabled`](crate::flags::KompozFoundationFlags::is_new_context_menu_enabled).

pub mod builder;
pub mod modifier;
pub(crate) mod process_text;
pub mod provider;

pub use builder::TextContextMenuBuilderScope;
pub use modifier::TextContextMenuModifiers;
pub use provider::{
    LocalTextContextMenuDropdownProvider, LocalTextContextMenuToolbarProvider, ShowTextContextMenuFuture,
    TextContextMenuDataProvider, TextContextMenuProvider,
};

use std::fmt;
use std::rc::Rc;

/// What identifies a component of a text context menu, to filter it by (Compose's component `key` and
/// TextContextMenuKeys).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TextContextMenuKey {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Autofill,
    /// A separator's.
    Separator,
    /// (stage 20) Another app's text action the platform offers, the `n`th it lists (Compose's Android
    /// ProcessTextKey: Android's `ACTION_PROCESS_TEXT` activities — Translate, a dictionary's, …), to filter them
    /// by.
    ProcessText(u32),
    /// An app's own item's.
    Other(Rc<str>),
}

impl From<&str> for TextContextMenuKey {
    /// An app's own key (`TextContextMenuKey::Other`).
    fn from(key: &str) -> TextContextMenuKey {
        TextContextMenuKey::Other(key.into())
    }
}

impl From<String> for TextContextMenuKey {
    /// An app's own key (`TextContextMenuKey::Other`).
    fn from(key: String) -> TextContextMenuKey {
        TextContextMenuKey::Other(key.into())
    }
}

/// An open text context menu (Compose's TextContextMenuSession): what an item's click is given to close it.
pub trait TextContextMenuSession: kompoz_runtime::kt::KtClassOf {
    fn close(&self);
}

type ItemClick = Rc<dyn Fn(&dyn TextContextMenuSession)>;
/// An item's leading icon, drawn in the color given (Compose's `leadingIcon: @Composable (color: Color) -> Unit`).
pub type LeadingIcon = Rc<dyn Fn(kompoz_graphics::Color)>;

/// An item of a text context menu (Compose's TextContextMenuItem and the desktop's
/// TextContextMenuItemWithComposableLeadingIcon): its key, its label, whether it can be chosen now, its leading icon
/// if any, and what choosing it does (given the session, to close the menu).
#[derive(Clone)]
pub struct TextContextMenuItem {
    pub key: TextContextMenuKey,
    pub label: String,
    pub enabled: bool,
    pub leading_icon: Option<LeadingIcon>,
    pub on_click: ItemClick,
}

impl fmt::Debug for TextContextMenuItem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "TextContextMenuItem(key={:?}, label={:?}, enabled={})", self.key, self.label, self.enabled)
    }
}

/// A component of a text context menu (Compose's TextContextMenuComponent): an item or a separator.
#[derive(Clone, Debug)]
pub enum TextContextMenuComponent {
    Item(TextContextMenuItem),
    /// A line between items (Compose's TextContextMenuSeparator).
    Separator,
}

impl TextContextMenuComponent {
    /// Its key.
    pub fn key(&self) -> TextContextMenuKey {
        match self {
            TextContextMenuComponent::Item(item) => item.key.clone(),
            TextContextMenuComponent::Separator => TextContextMenuKey::Separator,
        }
    }

    /// One of the text items (copy, select all, …) with its key and label, that runs `on_click` and closes the
    /// menu when chosen.
    pub fn item(kind: TextContextMenuItems, enabled: bool, on_click: impl Fn() + 'static) -> TextContextMenuComponent {
        TextContextMenuComponent::Item(TextContextMenuItem {
            key: kind.key(),
            label: kind.label().to_string(),
            enabled,
            leading_icon: None,
            on_click: Rc::new(move |session| {
                on_click();
                session.close();
            }),
        })
    }
}

/// What a text context menu shows (Compose's TextContextMenuData): its components, in order.
#[derive(Clone, Debug, Default)]
pub struct TextContextMenuData {
    pub components: Vec<TextContextMenuComponent>,
}

impl TextContextMenuData {
    /// A menu of nothing (Compose's TextContextMenuData.Empty).
    pub const Empty: TextContextMenuData = TextContextMenuData { components: Vec::new() };

    pub fn new(components: Vec<TextContextMenuComponent>) -> TextContextMenuData {
        TextContextMenuData { components }
    }
}

/// The text items of a context menu or toolbar (Compose's TextContextMenuItems): each one's key and label.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TextContextMenuItems {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Autofill,
}

impl TextContextMenuItems {
    pub fn key(self) -> TextContextMenuKey {
        match self {
            TextContextMenuItems::Cut => TextContextMenuKey::Cut,
            TextContextMenuItems::Copy => TextContextMenuKey::Copy,
            TextContextMenuItems::Paste => TextContextMenuKey::Paste,
            TextContextMenuItems::SelectAll => TextContextMenuKey::SelectAll,
            TextContextMenuItems::Autofill => TextContextMenuKey::Autofill,
        }
    }

    /// Its label (Android's English strings).
    pub fn label(self) -> &'static str {
        match self {
            TextContextMenuItems::Cut => "Cut",
            TextContextMenuItems::Copy => "Copy",
            TextContextMenuItems::Paste => "Paste",
            TextContextMenuItems::SelectAll => "Select all",
            TextContextMenuItems::Autofill => "Autofill",
        }
    }
}
