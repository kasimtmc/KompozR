//! (stage 20) A context menu's items flattened for a platform that takes them as arrays (Android's
//! KompozContextMenu, through JNI): each entry's title, its numbers ([`ENTRY_INFO`] of them: its parent, its kind,
//! its flags, its role, its icon's size), the icons' pixels one after another, and each entry's path in the items
//! (what its pick is told back as). No platform calls here: tested on every host.

use super::TrayMenuItem;
use kompoz_ui::context_menu::ProcessTextAction;
use kompoz_ui::window::{MenuItemKind, MenuItemPlacement, MenuItemRole};

/// How many numbers each entry has in [`FlatMenu::info`]: its parent entry (-1: the menu's own), its kind
/// ([`KIND_ITEM`]…), its flags ([`ENABLED`]…), its role ([`role_number`]), its icon's width and height (0: none).
pub const ENTRY_INFO: usize = 6;

pub const KIND_ITEM: i32 = 0;
pub const KIND_SEPARATOR: i32 = 1;
pub const KIND_SUBMENU: i32 = 2;

pub const ENABLED: i32 = 1;
pub const CHECKABLE: i32 = 2;
pub const CHECKED: i32 = 4;
pub const OVERFLOW: i32 = 8;
pub const RADIO: i32 = 16;

/// A menu's items flattened, parents before their children.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct FlatMenu {
    pub titles: Vec<String>,
    pub info: Vec<i32>,
    /// The icons' pixels (ARGB, straight: Android's `Bitmap.createBitmap(int[], …)`), each entry's with an icon in
    /// the entries' order.
    pub pixels: Vec<i32>,
    pub paths: Vec<Vec<usize>>,
}

/// A role as the platform's number (KompozContextMenu's `ROLE_*`): 0 none, then cut, copy, paste, select all,
/// autofill.
pub fn role_number(role: Option<MenuItemRole>) -> i32 {
    match role {
        None => 0,
        Some(MenuItemRole::Cut) => 1,
        Some(MenuItemRole::Copy) => 2,
        Some(MenuItemRole::Paste) => 3,
        Some(MenuItemRole::SelectAll) => 4,
        Some(MenuItemRole::Autofill) => 5,
    }
}

/// `items` flattened.
pub fn flatten(items: &[TrayMenuItem]) -> FlatMenu {
    fn add(items: &[TrayMenuItem], parent: i32, at: &[usize], out: &mut FlatMenu) {
        for (i, item) in items.iter().enumerate() {
            let mut path = at.to_vec();
            path.push(i);
            let index = out.titles.len() as i32;
            let kind = match item.kind {
                MenuItemKind::Separator => KIND_SEPARATOR,
                MenuItemKind::Menu => KIND_SUBMENU,
                _ => KIND_ITEM,
            };
            let mut flags = if item.enabled { ENABLED } else { 0 };
            match item.kind {
                MenuItemKind::Checkbox { checked } => flags |= CHECKABLE | if checked { CHECKED } else { 0 },
                MenuItemKind::RadioButton { selected } => {
                    flags |= CHECKABLE | RADIO | if selected { CHECKED } else { 0 }
                }
                _ => {}
            }
            if item.placement == MenuItemPlacement::Overflow {
                flags |= OVERFLOW;
            }
            let (width, height) = match &item.icon {
                Some(icon) if icon.width > 0 && icon.height > 0 => {
                    let (pixels, _) = icon.rgba.as_chunks::<4>();
                    let count = (icon.width * icon.height) as usize;
                    if pixels.len() >= count {
                        out.pixels.extend(pixels[..count].iter().map(|p| i32::from_be_bytes([p[3], p[0], p[1], p[2]])));
                        (icon.width, icon.height)
                    } else {
                        (0, 0)
                    }
                }
                _ => (0, 0),
            };
            out.titles.push(item.text.clone());
            let info: [i32; ENTRY_INFO] = [parent, kind, flags, role_number(item.role), width, height];
            out.info.extend(info);
            out.paths.push(path.clone());
            if item.kind == MenuItemKind::Menu {
                add(&item.items, index, &path, out);
            }
        }
    }
    let mut out = FlatMenu::default();
    add(items, -1, &[], &mut out);
    out
}

/// Other apps' text actions as a platform gives them in one array (Android's KompozView `processTextActions`): each
/// one's label, then its component; an action without a label or a component is left out (an odd last string too).
pub fn process_text_actions_of(flat: Vec<String>) -> Vec<ProcessTextAction> {
    let mut actions = Vec::with_capacity(flat.len() / 2);
    let mut strings = flat.into_iter();
    while let (Some(label), Some(component)) = (strings.next(), strings.next()) {
        if !label.is_empty() && !component.is_empty() {
            actions.push(ProcessTextAction { label, component });
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::TrayImage;

    fn item(text: &str, kind: MenuItemKind, items: Vec<TrayMenuItem>) -> TrayMenuItem {
        TrayMenuItem {
            kind,
            text: text.into(),
            enabled: true,
            mnemonic: None,
            shortcut: None,
            icon: None,
            items,
            placement: MenuItemPlacement::Action,
            role: None,
        }
    }

    #[test]
    fn items_are_flattened_with_their_flags_paths_and_icons() {
        let mut open = item("Open", MenuItemKind::Item, vec![]);
        open.icon = Some(TrayImage { width: 1, height: 2, rgba: vec![255, 0, 0, 255, 0, 0, 255, 128] });
        let mut delete = item("Delete", MenuItemKind::Item, vec![]);
        delete.placement = MenuItemPlacement::Overflow;
        delete.enabled = false;
        let mut copy = item("Copy", MenuItemKind::Item, vec![]);
        copy.role = Some(MenuItemRole::Copy);
        let menu = vec![
            open,
            item("", MenuItemKind::Separator, vec![]),
            item(
                "Sort",
                MenuItemKind::Menu,
                vec![
                    item("Name", MenuItemKind::RadioButton { selected: true }, vec![]),
                    item("Hidden", MenuItemKind::Checkbox { checked: false }, vec![]),
                ],
            ),
            delete,
            copy,
        ];
        let flat = flatten(&menu);
        assert_eq!(flat.titles, ["Open", "", "Sort", "Name", "Hidden", "Delete", "Copy"]);
        assert_eq!(flat.paths, [vec![0], vec![1], vec![2], vec![2, 0], vec![2, 1], vec![3], vec![4]]);
        let info: Vec<&[i32]> = flat.info.chunks(ENTRY_INFO).collect();
        assert_eq!(info[0], [-1, KIND_ITEM, ENABLED, 0, 1, 2]);
        assert_eq!(info[1], [-1, KIND_SEPARATOR, ENABLED, 0, 0, 0]);
        assert_eq!(info[2], [-1, KIND_SUBMENU, ENABLED, 0, 0, 0]);
        assert_eq!(info[3], [2, KIND_ITEM, ENABLED | CHECKABLE | RADIO | CHECKED, 0, 0, 0]);
        assert_eq!(info[4], [2, KIND_ITEM, ENABLED | CHECKABLE, 0, 0, 0]);
        assert_eq!(info[5], [-1, KIND_ITEM, OVERFLOW, 0, 0, 0]);
        assert_eq!(info[6], [-1, KIND_ITEM, ENABLED, 2, 0, 0]);
        // (ARGB: opaque red, then half-transparent blue)
        assert_eq!(flat.pixels, [0xFFFF0000_u32 as i32, 0x800000FF_u32 as i32]);
    }

    #[test]
    fn text_actions_are_read_in_pairs() {
        let flat = ["Translate", "app/.Translate", "", "broken/.NoLabel", "Define", "dict/.Define", "Odd"];
        let actions = process_text_actions_of(flat.iter().map(|s| s.to_string()).collect());
        let pairs: Vec<(&str, &str)> = actions.iter().map(|a| (a.label.as_str(), a.component.as_str())).collect();
        assert_eq!(pairs, [("Translate", "app/.Translate"), ("Define", "dict/.Define")]);
        assert!(process_text_actions_of(Vec::new()).is_empty());
    }
}
