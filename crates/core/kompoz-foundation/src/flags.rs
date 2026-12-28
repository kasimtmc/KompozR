//! Compose's `ComposeFoundationFlags`: the switches of foundation's behaviour under change. KompozR follows each
//! flag at its Compose 1.12.1 default, fixed where the code says so; those an app may switch are here.

use std::sync::atomic::{AtomicBool, Ordering};

static INHERITED_TEXT_STYLE_ENABLED: AtomicBool = AtomicBool::new(false);
static NEW_CONTEXT_MENU_ENABLED: AtomicBool = AtomicBool::new(false);
static SMART_SELECTION_ENABLED: AtomicBool = AtomicBool::new(true);

/// Compose's `ComposeFoundationFlags` (an `object` of mutable flags).
pub struct KompozFoundationFlags;

impl KompozFoundationFlags {
    /// Whether `BasicText` inherits the text properties of the styles of the layouts it is in
    /// ([`styleable`](crate::style::StyleModifiers::styleable)'s `font_size`, `content_color`…; Compose's
    /// `isInheritedTextStyleEnabled`, off by default): its own style's specified properties win.
    pub fn is_inherited_text_style_enabled() -> bool {
        INHERITED_TEXT_STYLE_ENABLED.load(Ordering::Relaxed)
    }

    /// Switches it (Compose's `ComposeFoundationFlags.isInheritedTextStyleEnabled = value`).
    pub fn set_is_inherited_text_style_enabled(value: bool) {
        INHERITED_TEXT_STYLE_ENABLED.store(value, Ordering::Relaxed);
    }

    /// Whether the selection containers and text fields use the new text context menu (Compose's
    /// `isNewContextMenuEnabled`; off by default, as on Compose for desktop — Compose's Android turns it on): its
    /// menu of [`append_text_context_menu_components`](crate::text::context_menu::TextContextMenuModifiers::append_text_context_menu_components)
    /// and [`filter_text_context_menu_components`](crate::text::context_menu::TextContextMenuModifiers::filter_text_context_menu_components),
    /// shown by [`LocalTextContextMenuDropdownProvider`](crate::text::context_menu::LocalTextContextMenuDropdownProvider)
    /// (a right click) and [`LocalTextContextMenuToolbarProvider`](crate::text::context_menu::LocalTextContextMenuToolbarProvider)
    /// (a touch selection's toolbar). Off: [`LocalTextContextMenu`](crate::text::LocalTextContextMenu) and
    /// [`ContextMenuArea`](crate::context_menu::ContextMenuArea)'s menu, and the platform's toolbar. Read as the texts
    /// compose: switch it before the window opens.
    pub fn is_new_context_menu_enabled() -> bool {
        NEW_CONTEXT_MENU_ENABLED.load(Ordering::Relaxed)
    }

    /// Switches it (Compose's `ComposeFoundationFlags.isNewContextMenuEnabled = value`).
    pub fn set_is_new_context_menu_enabled(value: bool) {
        NEW_CONTEXT_MENU_ENABLED.store(value, Ordering::Relaxed);
    }

    /// Whether a long press's or a double click's selection grows to the entity it is in — a URL, an email address,
    /// a phone number — in selection containers and text fields (Compose's `isSmartSelectionEnabled`, on by
    /// default: Android's TextClassifier; KompozR's own detection on every platform, Compose for desktop having
    /// none).
    pub fn is_smart_selection_enabled() -> bool {
        SMART_SELECTION_ENABLED.load(Ordering::Relaxed)
    }

    /// Switches it (Compose's `ComposeFoundationFlags.isSmartSelectionEnabled = value`).
    pub fn set_is_smart_selection_enabled(value: bool) {
        SMART_SELECTION_ENABLED.store(value, Ordering::Relaxed);
    }
}
