//! A window's menu bar as Windows' own menu shows it (no Win32 here: tested on every host): each item's text with
//! its mnemonic (`&`, its other ampersands doubled) and its shortcut after a tab as Windows writes them ("Ctrl+Shift+S",
//! "Del", "F4"); the commands' ids (each clickable item's place in the bar, which WM_COMMAND names); the accelerator
//! table the shortcuts become (virtual keys and FCONTROL/FALT/FSHIFT, translated by the loop before the window's
//! messages are dispatched). A shortcut Windows' accelerators can't hold (with the Windows key) isn't shown either.

use crate::app::{TrayImage, TrayMenuItem};
use kompoz_ui::input::KeyModifiers;
use kompoz_ui::window::MenuItemKind;

// An accelerator's flags (winuser.h's ACCEL fVirt).
pub const FVIRTKEY: u8 = 0x01;
pub const FSHIFT: u8 = 0x04;
pub const FCONTROL: u8 = 0x08;
pub const FALT: u8 = 0x10;

/// The first command id (0 is no command; ids from 0xF000 are the system menu's).
const FIRST_ID: u16 = 1;

/// An item of the menu as Windows shows it.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub kind: MenuItemKind,
    /// Its text: the mnemonic marked, the shortcut after a tab.
    pub label: String,
    pub enabled: bool,
    /// Its command (none: a submenu, a separator).
    pub id: Option<u16>,
    pub icon: Option<TrayImage>,
    pub items: Vec<Entry>,
}

/// An accelerator: the keys (FVIRTKEY and the modifiers), the virtual key, the command.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Accel {
    pub flags: u8,
    pub key: u16,
    pub command: u16,
}

/// A menu bar as Windows shows it: its menus, each command's place in the bar (by id, from 1), the accelerators.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct MenuModel {
    pub menus: Vec<Entry>,
    pub commands: Vec<Vec<usize>>,
    pub accelerators: Vec<Accel>,
}

impl MenuModel {
    /// The bar of `menus` (each a `Menu` item with its items); `key_of` finds the virtual key (and whether Shift is
    /// held for it) that types a character on the keyboard's layout (`VkKeyScanW`), for the shortcuts of other
    /// characters than letters, digits and the named keys.
    pub fn of(menus: &[TrayMenuItem], key_of: &dyn Fn(char) -> Option<(u16, bool)>) -> MenuModel {
        let mut model = MenuModel::default();
        let entries = menus.iter().enumerate().map(|(i, m)| model.entry(m, vec![i], key_of)).collect();
        model.menus = entries;
        model
    }

    /// The place in the bar of command `id`.
    pub fn path_of(&self, id: u16) -> Option<&[usize]> {
        let i = id.checked_sub(FIRST_ID)? as usize;
        self.commands.get(i).map(Vec::as_slice)
    }

    fn entry(&mut self, item: &TrayMenuItem, path: Vec<usize>, key_of: &dyn Fn(char) -> Option<(u16, bool)>) -> Entry {
        let mut label = label(&item.text, item.mnemonic);
        let mut id = None;
        let mut items = Vec::new();
        match item.kind {
            MenuItemKind::Separator => {}
            MenuItemKind::Menu => {
                items = item
                    .items
                    .iter()
                    .enumerate()
                    .map(|(i, child)| {
                        let mut at = path.clone();
                        at.push(i);
                        self.entry(child, at, key_of)
                    })
                    .collect();
            }
            MenuItemKind::Item | MenuItemKind::Checkbox { .. } | MenuItemKind::RadioButton { .. } => {
                self.commands.push(path);
                let command = FIRST_ID + (self.commands.len() - 1) as u16;
                id = Some(command);
                if let Some((text, flags, key)) =
                    item.shortcut.as_ref().and_then(|(m, name)| shortcut(*m, name, key_of))
                {
                    label = format!("{label}\t{text}");
                    self.accelerators.push(Accel { flags, key, command });
                }
            }
        }
        Entry { kind: item.kind, label, enabled: item.enabled, id, icon: item.icon.clone(), items }
    }
}

/// `text` as a menu item's: its ampersands doubled (Windows' mnemonic mark), the first `mnemonic` in it marked.
pub fn label(text: &str, mnemonic: Option<char>) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    let mut marked = false;
    for c in text.chars() {
        if c == '&' {
            out.push_str("&&");
            continue;
        }
        if !marked && mnemonic.is_some_and(|m| m.to_lowercase().eq(c.to_lowercase())) {
            out.push('&');
            marked = true;
        }
        out.push(c);
    }
    out
}

/// A shortcut (its modifiers, its key's xkb name: "q", "F4", "Delete") as Windows writes it and as an accelerator's
/// flags and virtual key; none where Windows' accelerators can't hold it (the Windows key, a key with no virtual
/// key on the layout).
pub fn shortcut(
    modifiers: KeyModifiers,
    name: &str,
    key_of: &dyn Fn(char) -> Option<(u16, bool)>,
) -> Option<(String, u8, u16)> {
    if modifiers.contains(KeyModifiers::Meta) {
        return None;
    }
    let named: &[(&str, u16, &str)] = &[
        ("Return", 0x0D, "Enter"),
        ("Escape", 0x1B, "Esc"),
        ("Tab", 0x09, "Tab"),
        ("space", 0x20, "Space"),
        ("BackSpace", 0x08, "Backspace"),
        ("Delete", 0x2E, "Del"),
        ("Insert", 0x2D, "Ins"),
        ("Home", 0x24, "Home"),
        ("End", 0x23, "End"),
        ("Page_Up", 0x21, "PgUp"),
        ("Page_Down", 0x22, "PgDn"),
        ("Up", 0x26, "Up"),
        ("Down", 0x28, "Down"),
        ("Left", 0x25, "Left"),
        ("Right", 0x27, "Right"),
        ("plus", 0xBB, "+"),
        ("minus", 0xBD, "-"),
        ("comma", 0xBC, ","),
        ("period", 0xBE, "."),
    ];
    let mut shift = false;
    let (key, text) = if let Some(&(_, vk, text)) = named.iter().find(|(n, ..)| *n == name) {
        (vk, text.to_string())
    } else if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=24).contains(n))
    {
        (0x70 + n - 1, name.to_string())
    } else {
        let mut chars = name.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return None };
        match c.to_ascii_uppercase() {
            u @ ('A'..='Z' | '0'..='9') => (u as u16, u.to_string()),
            _ => {
                let (vk, shifted) = key_of(c)?;
                shift = shifted;
                (vk, c.to_uppercase().collect())
            }
        }
    };
    let mut flags = FVIRTKEY;
    let mut prefix = String::new();
    for (modifier, flag, word) in [
        (KeyModifiers::Ctrl, FCONTROL, "Ctrl+"),
        (KeyModifiers::Alt, FALT, "Alt+"),
        (KeyModifiers::Shift, FSHIFT, "Shift+"),
    ] {
        if modifiers.contains(modifier) || (modifier == KeyModifiers::Shift && shift) {
            flags |= flag;
            if modifiers.contains(modifier) {
                prefix.push_str(word);
            }
        }
    }
    Some((format!("{prefix}{text}"), flags, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(text: &str, kind: MenuItemKind, mnemonic: Option<char>, items: Vec<TrayMenuItem>) -> TrayMenuItem {
        TrayMenuItem {
            kind,
            text: text.into(),
            enabled: true,
            mnemonic,
            shortcut: None,
            icon: None,
            items,
            placement: Default::default(),
            role: None,
        }
    }

    fn no_layout(_: char) -> Option<(u16, bool)> {
        None
    }

    #[test]
    fn labels_and_shortcuts() {
        assert_eq!(label("Dosya", Some('d')), "&Dosya");
        assert_eq!(label("Kes & yapıştır", Some('y')), "Kes && &yapıştır");
        assert_eq!(label("Aç", None), "Aç");
        assert_eq!(label("Aç", Some('q')), "Aç");
        let ctrl_shift = KeyModifiers(KeyModifiers::Ctrl.0 | KeyModifiers::Shift.0);
        assert_eq!(
            shortcut(ctrl_shift, "s", &no_layout),
            Some(("Ctrl+Shift+S".into(), FVIRTKEY | FCONTROL | FSHIFT, 0x53))
        );
        assert_eq!(shortcut(KeyModifiers::None, "Delete", &no_layout), Some(("Del".into(), FVIRTKEY, 0x2E)));
        assert_eq!(shortcut(KeyModifiers::Alt, "F4", &no_layout), Some(("Alt+F4".into(), FVIRTKEY | FALT, 0x73)));
        assert_eq!(shortcut(KeyModifiers::Ctrl, "7", &no_layout), Some(("Ctrl+7".into(), FVIRTKEY | FCONTROL, 0x37)));
        assert_eq!(
            shortcut(KeyModifiers::Ctrl, "plus", &no_layout),
            Some(("Ctrl++".into(), FVIRTKEY | FCONTROL, 0xBB))
        );
        assert_eq!(shortcut(KeyModifiers::Meta, "q", &no_layout), None);
        assert_eq!(shortcut(KeyModifiers::Ctrl, "Mystery", &no_layout), None);
        // Another character: the layout's key, Shift with it where the layout needs it.
        let layout = |c: char| (c == '?').then_some((0xBF, true));
        assert_eq!(
            shortcut(KeyModifiers::Ctrl, "?", &layout),
            Some(("Ctrl+?".into(), FVIRTKEY | FCONTROL | FSHIFT, 0xBF))
        );
        assert_eq!(shortcut(KeyModifiers::Ctrl, "é", &layout), None);
    }

    #[test]
    fn a_bar_its_commands_and_accelerators() {
        let mut open = item("Aç", MenuItemKind::Item, Some('a'), vec![]);
        open.shortcut = Some((KeyModifiers::Ctrl, "o".into()));
        let mut wrap = item("Kaydır", MenuItemKind::Checkbox { checked: true }, None, vec![]);
        wrap.enabled = false;
        let recent = item("Son", MenuItemKind::Menu, None, vec![item("bir.txt", MenuItemKind::Item, None, vec![])]);
        let menus = vec![
            item(
                "Dosya",
                MenuItemKind::Menu,
                Some('d'),
                vec![open, item("", MenuItemKind::Separator, None, vec![]), recent],
            ),
            item("Görünüm", MenuItemKind::Menu, Some('g'), vec![wrap]),
        ];
        let model = MenuModel::of(&menus, &no_layout);
        assert_eq!(model.menus.len(), 2);
        let file = &model.menus[0];
        assert_eq!((file.label.as_str(), file.id), ("&Dosya", None));
        assert_eq!(file.items[0].label, "&Aç\tCtrl+O");
        assert_eq!(file.items[0].id, Some(1));
        assert_eq!(file.items[1].kind, MenuItemKind::Separator);
        assert_eq!(file.items[2].items[0].id, Some(2));
        let view = &model.menus[1];
        assert_eq!((view.items[0].id, view.items[0].enabled), (Some(3), false));
        assert_eq!(model.path_of(1), Some(&[0, 0][..]));
        assert_eq!(model.path_of(2), Some(&[0, 2, 0][..]));
        assert_eq!(model.path_of(3), Some(&[1, 0][..]));
        assert_eq!(model.path_of(0), None);
        assert_eq!(model.path_of(4), None);
        assert_eq!(model.accelerators, [Accel { flags: FVIRTKEY | FCONTROL, key: 0x4F, command: 1 }]);
    }
}
