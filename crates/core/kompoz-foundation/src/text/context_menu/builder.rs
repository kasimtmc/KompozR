//! Building a text context menu (Compose's text.contextmenu.builder): the scope
//! [`append_text_context_menu_components`](super::TextContextMenuModifiers::append_text_context_menu_components)'s
//! builders add items and separators to, and what it makes of them.

use super::TextContextMenuSession;
use super::{LeadingIcon, TextContextMenuComponent, TextContextMenuData, TextContextMenuItem, TextContextMenuKey};
use kompoz_runtime::named;
use std::rc::Rc;

/// A filter of a menu's components (`filter_text_context_menu_components`'s).
pub(crate) type ComponentFilter = Rc<dyn Fn(&TextContextMenuComponent) -> bool>;

/// What the builders of
/// [`append_text_context_menu_components`](super::TextContextMenuModifiers::append_text_context_menu_components) add
/// a text context menu's components to (Compose's TextContextMenuBuilderScope): [`item`](Self::item)s and
/// [`separator`](Self::separator)s, in order.
pub struct TextContextMenuBuilderScope {
    components: Vec<TextContextMenuComponent>,
    filters: Vec<ComponentFilter>,
}

impl TextContextMenuBuilderScope {
    pub(crate) fn new() -> TextContextMenuBuilderScope {
        TextContextMenuBuilderScope { components: Vec::new(), filters: Vec::new() }
    }

    /// The menu its components make (Compose's `build`): no separator first, last or after another, and every
    /// item passing every filter (separators aren't filtered).
    pub(crate) fn build(self) -> TextContextMenuData {
        let mut result: Vec<TextContextMenuComponent> = Vec::new();
        for current in self.components {
            let is_separator = matches!(current, TextContextMenuComponent::Separator);
            if is_separator && result.last().is_none_or(|p| matches!(p, TextContextMenuComponent::Separator)) {
                continue;
            }
            if !is_separator && self.filters.iter().any(|filter| !filter(&current)) {
                continue;
            }
            result.push(current);
        }
        if matches!(result.last(), Some(TextContextMenuComponent::Separator)) {
            result.pop();
        }
        TextContextMenuData::new(result)
    }

    /// Adds a filter `build` applies to each item (Compose's `addFilter`).
    pub(crate) fn add_filter(&mut self, filter: ComponentFilter) {
        self.filters.push(filter);
    }

    /// Adds a component (Compose's `addComponent`).
    pub(crate) fn add_component(&mut self, component: TextContextMenuComponent) {
        self.components.push(component);
    }

    /// Adds a separator (Compose's `separator()`): successive ones become one, and none shows first or last.
    pub fn separator(&mut self) {
        self.components.push(TextContextMenuComponent::Separator);
    }
}

#[named]
impl TextContextMenuBuilderScope {
    /// Adds an item (Compose's `TextContextMenuBuilderScope.item`, the desktop's): `key` identifies it (to filter it
    /// by), `label` is its text, `enabled` whether it can be chosen, `leading_icon` drawn before the label in the
    /// color given, and `on_click` what choosing it does — given the session, to close the menu
    /// (`session.close()`).
    ///
    /// Kotlin: `item(key, label, enabled, leadingIcon, onClick)`
    pub fn item(
        &mut self,
        key: impl Into<TextContextMenuKey>,
        label: impl Into<String>,
        #[default(true)] enabled: bool,
        #[default(None)] leading_icon: Option<LeadingIcon>,
        on_click: impl Fn(&dyn TextContextMenuSession) + 'static,
    ) {
        self.add_component(TextContextMenuComponent::Item(TextContextMenuItem {
            key: key.into(),
            label: label.into(),
            enabled,
            leading_icon,
            on_click: Rc::new(on_click),
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(data: &TextContextMenuData) -> Vec<String> {
        data.components
            .iter()
            .map(|c| match c {
                TextContextMenuComponent::Item(item) => item.label.clone(),
                TextContextMenuComponent::Separator => "|".into(),
            })
            .collect()
    }

    #[test]
    fn separators_collapse_and_filters_apply_to_items() {
        let mut scope = TextContextMenuBuilderScope::new();
        for label in ["|", "|", "a", "|", "|", "b", "|", "c", "|"] {
            if label == "|" {
                scope.separator();
            } else {
                scope.item(label.into(), label, |_: &dyn TextContextMenuSession| {});
            }
        }
        scope.add_filter(Rc::new(|c| c.key() != TextContextMenuKey::from("c")));
        // (a filtered item's separators stay, and collapse with the next)
        assert_eq!(labels(&scope.build()), ["a", "|", "b"]);
        assert!(TextContextMenuBuilderScope::new().build().components.is_empty());
    }
}
