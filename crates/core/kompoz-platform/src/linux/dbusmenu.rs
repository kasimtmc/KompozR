//! (stage 20 WP4c) A menu exported on the session bus as a `com.canonical.dbusmenu` (version 3): what a global
//! menu bar serves (the windows' menus on KDE's, Unity's desktops: [`global_menu`](super::global_menu)) and a
//! StatusNotifierItem's menu (the KompozR library kompoz-tray's tray icons). A menu of [`TrayMenuItem`]s is
//! [`flatten`]ed into [`Item`]s (dbusmenu's ids their indices: the root 0), and each call on its object answered by
//! [`answer`] (its layout, its items' properties, its introspection), an item clicked told as its path in the menu.
//! Public for the KompozR libraries through `kompoz_platform::backend::linux`.

use super::dbus::{Message, Type, Value, errors};
use crate::app::TrayMenuItem;
use kompoz_ui::input::KeyModifiers;
use kompoz_ui::window::MenuItemKind;

pub const MENU: &str = "com.canonical.dbusmenu";
pub const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
pub const INTROSPECTABLE: &str = "org.freedesktop.DBus.Introspectable";
/// An item of an icon's menu as the bus's thread shows it (dbusmenu's id its index: from 1, 0 the root): its
/// children, where it is in the request's menu (what a click names), what it shows.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub children: Vec<i32>,
    pub path: Vec<usize>,
    pub item: Option<TrayMenuItem>,
}

/// A menu flattened for dbusmenu: the root (0), then each item in order, a submenu's after it.
pub fn flatten(menu: &[TrayMenuItem]) -> Vec<Item> {
    fn add(items: &[TrayMenuItem], parent: i32, at: &[usize], out: &mut Vec<Item>) {
        for (i, m) in items.iter().enumerate() {
            let id = out.len() as i32;
            let mut path = at.to_vec();
            path.push(i);
            out.push(Item { children: Vec::new(), path: path.clone(), item: Some(m.clone()) });
            out[parent as usize].children.push(id);
            if m.kind == MenuItemKind::Menu {
                add(&m.items, id, &path, out);
            }
        }
    }
    let mut out = vec![Item::default()];
    add(menu, 0, &[], &mut out);
    out
}

/// A label as dbusmenu has it: an underscore before the mnemonic's letter (the first such), other underscores
/// doubled.
pub fn label(text: &str, mnemonic: Option<char>) -> String {
    let mut out = String::new();
    let mut marked = false;
    for c in text.chars() {
        if !marked && mnemonic.is_some_and(|m| m.to_lowercase().eq(c.to_lowercase())) {
            out.push('_');
            marked = true;
        }
        if c == '_' {
            out.push('_');
        }
        out.push(c);
    }
    out
}

/// A dbusmenu item's properties (the root's: a submenu).
pub fn item_properties(item: &Item) -> Value {
    let mut p: Vec<(Value, Value)> = Vec::new();
    let mut entry = |key: &str, value: Value| p.push((Value::str(key), Value::variant(value)));
    match &item.item {
        None => entry("children-display", Value::str("submenu")),
        Some(m) if m.kind == MenuItemKind::Separator => entry("type", Value::str("separator")),
        Some(m) => {
            entry("label", Value::String(label(&m.text, m.mnemonic)));
            // (Both ways told: some hosts keep a disabled state when a later layout leaves it out.)
            entry("enabled", Value::Boolean(m.enabled));
            match m.kind {
                MenuItemKind::Checkbox { checked } => {
                    entry("toggle-type", Value::str("checkmark"));
                    entry("toggle-state", Value::Int32(checked as i32));
                }
                MenuItemKind::RadioButton { selected } => {
                    entry("toggle-type", Value::str("radio"));
                    entry("toggle-state", Value::Int32(selected as i32));
                }
                MenuItemKind::Menu => entry("children-display", Value::str("submenu")),
                _ => {}
            }
            if let Some((modifiers, key)) = &m.shortcut {
                let mut keys = Vec::new();
                for (m, name) in [
                    (KeyModifiers::Ctrl, "Control"),
                    (KeyModifiers::Alt, "Alt"),
                    (KeyModifiers::Shift, "Shift"),
                    (KeyModifiers::Meta, "Super"),
                ] {
                    if modifiers.contains(m) {
                        keys.push(Value::str(name));
                    }
                }
                keys.push(Value::str(key.as_str()));
                let combo = Value::array(Type::String, keys);
                entry("shortcut", Value::array(Type::Array(Box::new(Type::String)), vec![combo]));
            }
            if let Some(icon) = &m.icon
                && let Some(png) = kompoz_graphics::encode_png(icon.width, icon.height, &icon.rgba)
            {
                entry("icon-data", Value::Array(Type::Byte, png.into_iter().map(Value::Byte).collect()));
            }
        }
    }
    Value::dict(Type::String, Type::Variant, p)
}

/// The layout of a menu of `items` from item `id`, `depth` levels down (-1: all), as GetLayout gives it.
pub fn layout(items: &[Item], id: i32, depth: i32) -> Value {
    let item = &items[id as usize];
    let children = if depth == 0 {
        Vec::new()
    } else {
        item.children
            .iter()
            .map(|&c| Value::variant(layout(items, c, if depth < 0 { -1 } else { depth - 1 })))
            .collect()
    };
    Value::Struct(vec![Value::Int32(id), item_properties(item), Value::array(Type::Variant, children)])
}

pub type Answer = Result<Option<Vec<Value>>, (&'static str, &'static str)>;

/// A `com.canonical.dbusmenu` call (its properties, its introspection) on a menu of `items` at `revision`: a tray
/// icon's, a window's menu bar's; `clicked` told the path of an item clicked.
pub fn answer(
    items: &[Item],
    revision: u32,
    interface: &str,
    member: &str,
    call: &Message,
    clicked: &mut dyn FnMut(Vec<usize>),
) -> Answer {
    let arg_i32 = |i: usize| call.arg(i).and_then(|v| v.unwrap_variants().as_i32());
    let arg_str = |i: usize| call.arg(i).and_then(Value::as_str).unwrap_or("");
    if interface == INTROSPECTABLE && member == "Introspect" {
        return Ok(Some(vec![Value::str(MENU_XML)]));
    }
    if interface == PROPERTIES {
        let (of, name) = (arg_str(0), arg_str(1));
        if member == "Set" {
            return Err((errors::PROPERTY_READ_ONLY, "Read only"));
        }
        let all: Vec<(String, Value)> = if of == MENU {
            vec![
                ("Version".into(), Value::variant(Value::Uint32(3))),
                ("TextDirection".into(), Value::variant(Value::str("ltr"))),
                ("Status".into(), Value::variant(Value::str("normal"))),
                ("IconThemePath".into(), Value::variant(Value::array(Type::String, Vec::new()))),
            ]
        } else {
            Vec::new()
        };
        return match member {
            "Get" => match all.into_iter().find(|(n, _)| n == name) {
                Some((_, v)) => Ok(Some(vec![v])),
                None => Err((errors::UNKNOWN_PROPERTY, "No such property")),
            },
            "GetAll" => {
                let entries = all.into_iter().map(|(n, v)| (Value::String(n), v)).collect();
                Ok(Some(vec![Value::dict(Type::String, Type::Variant, entries)]))
            }
            _ => Err((errors::UNKNOWN_METHOD, "No such method")),
        };
    }
    if interface != MENU {
        return Err((errors::UNKNOWN_METHOD, "No such method"));
    }
    let mut click = |id: i32, kind: &str| {
        if kind == "clicked"
            && let Some(it) = usize::try_from(id).ok().filter(|&i| i > 0).and_then(|i| items.get(i))
            && it
                .item
                .as_ref()
                .is_some_and(|m| m.enabled && !matches!(m.kind, MenuItemKind::Separator | MenuItemKind::Menu))
        {
            clicked(it.path.clone());
        }
    };
    match member {
        "GetLayout" => {
            let parent = arg_i32(0).filter(|&p| p >= 0 && (p as usize) < items.len()).unwrap_or(0);
            let depth = arg_i32(1).unwrap_or(-1);
            Ok(Some(vec![Value::Uint32(revision), layout(items, parent, depth)]))
        }
        "GetGroupProperties" => {
            let mut ids: Vec<i32> = call
                .arg(0)
                .and_then(Value::items)
                .map(|items| items.iter().filter_map(Value::as_i32).collect())
                .unwrap_or_default();
            if ids.is_empty() {
                ids = (0..items.len() as i32).collect();
            }
            let entries = ids
                .into_iter()
                .filter(|&id| id >= 0 && (id as usize) < items.len())
                .map(|id| Value::Struct(vec![Value::Int32(id), item_properties(&items[id as usize])]))
                .collect();
            let element = Type::Struct(vec![Type::Int32, Type::dict(Type::String, Type::Variant)]);
            Ok(Some(vec![Value::array(element, entries)]))
        }
        "GetProperty" => {
            let id = arg_i32(0).unwrap_or(-1);
            let props = usize::try_from(id).ok().and_then(|i| items.get(i)).map(item_properties);
            let wanted = arg_str(1);
            let value = props.as_ref().and_then(|p| p.get(wanted)).cloned();
            match value {
                Some(v) => Ok(Some(vec![v])),
                None => Err((errors::INVALID_ARGS, "No such property")),
            }
        }
        "Event" => {
            click(arg_i32(0).unwrap_or(-1), arg_str(1));
            Ok(Some(Vec::new()))
        }
        "EventGroup" => {
            for e in call.arg(0).and_then(Value::items).unwrap_or(&[]) {
                if let Some([id, kind, ..]) = e.fields() {
                    click(id.as_i32().unwrap_or(-1), kind.as_str().unwrap_or(""));
                }
            }
            Ok(Some(vec![Value::array(Type::Int32, Vec::new())]))
        }
        "AboutToShow" => Ok(Some(vec![Value::Boolean(false)])),
        "AboutToShowGroup" => {
            Ok(Some(vec![Value::array(Type::Int32, Vec::new()), Value::array(Type::Int32, Vec::new())]))
        }
        _ => Err((errors::UNKNOWN_METHOD, "No such method")),
    }
}

pub const MENU_XML: &str = r#"<node><interface name="com.canonical.dbusmenu">
<property name="Version" type="u" access="read"/><property name="TextDirection" type="s" access="read"/>
<property name="Status" type="s" access="read"/><property name="IconThemePath" type="as" access="read"/>
<method name="GetLayout"><arg type="i" name="parentId" direction="in"/><arg type="i" name="recursionDepth" direction="in"/>
<arg type="as" name="propertyNames" direction="in"/><arg type="u" name="revision" direction="out"/>
<arg type="(ia{sv}av)" name="layout" direction="out"/></method>
<method name="GetGroupProperties"><arg type="ai" name="ids" direction="in"/><arg type="as" name="propertyNames" direction="in"/>
<arg type="a(ia{sv})" name="properties" direction="out"/></method>
<method name="GetProperty"><arg type="i" name="id" direction="in"/><arg type="s" name="name" direction="in"/>
<arg type="v" name="value" direction="out"/></method>
<method name="Event"><arg type="i" name="id" direction="in"/><arg type="s" name="eventId" direction="in"/>
<arg type="v" name="data" direction="in"/><arg type="u" name="timestamp" direction="in"/></method>
<method name="EventGroup"><arg type="a(isvu)" name="events" direction="in"/><arg type="ai" name="idErrors" direction="out"/></method>
<method name="AboutToShow"><arg type="i" name="id" direction="in"/><arg type="b" name="needUpdate" direction="out"/></method>
<method name="AboutToShowGroup"><arg type="ai" name="ids" direction="in"/><arg type="ai" name="updatesNeeded" direction="out"/>
<arg type="ai" name="idErrors" direction="out"/></method>
<signal name="ItemsPropertiesUpdated"><arg type="a(ia{sv})" name="updatedProps"/><arg type="a(ias)" name="removedProps"/></signal>
<signal name="LayoutUpdated"><arg type="u" name="revision"/><arg type="i" name="parent"/></signal>
</interface></node>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_mark_their_mnemonic_and_double_underscores() {
        assert_eq!(label("Open", Some('O')), "_Open");
        assert_eq!(label("Save as", Some('a')), "S_ave as");
        assert_eq!(label("snake_case", None), "snake__case");
        assert_eq!(label("Quit", Some('x')), "Quit");
    }

    #[test]
    fn menus_are_flattened_parents_before_children() {
        let item = |text: &str, kind, items| TrayMenuItem {
            kind,
            text: text.into(),
            enabled: true,
            mnemonic: None,
            shortcut: None,
            icon: None,
            items,
            placement: Default::default(),
            role: None,
        };
        let menu = vec![
            item("A", MenuItemKind::Item, vec![]),
            item("Sub", MenuItemKind::Menu, vec![item("B", MenuItemKind::Item, vec![])]),
            item("C", MenuItemKind::Item, vec![]),
        ];
        let flat = flatten(&menu);
        assert_eq!(flat.len(), 5);
        assert_eq!(flat[0].children, [1, 2, 4]);
        assert_eq!(flat[2].children, [3]);
        assert_eq!(flat[3].path, [1, 0]);
        assert_eq!(flat[4].path, [2]);
    }
}
