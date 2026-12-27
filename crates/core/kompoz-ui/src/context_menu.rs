//! (stage 20, KompozR's own; Compose has none) The platform's own context menu for a part of the app: a file's row,
//! a picture, anything an app offers actions on. [`LocalPlatformContextMenu`]'s [`PlatformContextMenu`] hands a
//! menu of [`MenuItem`]s (Compose Desktop's menu items: texts, icons, checks, separators, submenus — built with a
//! [`MenuScope`](crate::window::MenuScope) through [`menu_items`](crate::window::menu_items)) to the platform
//! ([`PlatformCallbacks::show_context_menu`]), which shows it at an anchor in the window as its own menus show —
//! Windows' popup menu (`TrackPopupMenuEx`), macOS's `NSMenu`, Android's floating toolbar (a floating
//! `ActionMode`) — and tells the host which item was picked, or none, once it closes
//! ([`KompozHost::platform_context_menu_closed`](crate::KompozHost::platform_context_menu_closed)): the item's
//! click runs, then the menu's `on_dismiss`. Where the platform has no menu of its own to show (Linux, the web, a
//! headless host) `show` says so, and the app shows its own (foundation's `Modifier.platform_context_menu` calls
//! its `fallback` then).
//!
//! One menu shows at a time: a new one closes the one shown (its `on_dismiss` told). A floating toolbar
//! ([`PlatformContextMenuStyle::FloatingToolbar`]: a text selection's, Android's) stays shown while it is shown
//! again — over the new anchor, with the new items —, so that what follows a selection can show it as the selection
//! moves.
//!
//! It also offers what a selected text's menu adds from the platform: other apps' text actions
//! ([`process_text_actions`](PlatformContextMenu::process_text_actions), Android's `ACTION_PROCESS_TEXT`: Translate
//! and the like), run on the selection with [`process_text`](PlatformContextMenu::process_text) — an editable
//! text's result coming back to the host ([`KompozHost::process_text_result`](crate::KompozHost::process_text_result))
//! —, and the color its menus' texts are drawn in, for the icons the app draws for them.
//!
//! The menus are shown light or dark as the app is ([`PlatformContextMenuRequest::dark`]: the host's
//! `is_system_in_dark_theme`, the app's night mode applied — [`set_default_night_mode`]), not as the system is, and
//! the color of their texts is the one of that form.
//!
//! [`set_default_night_mode`]: crate::night_mode::set_default_night_mode

use crate::platform::{PlatformCallbacks, PlatformHandle};
use crate::window::menu::{MenuItem, item_at};
use kompoz_graphics::{Color, Rect};
use kompoz_runtime::KompozitionLocal;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

/// (stage 20, KompozR's own; Compose has none) How the platform shows a context menu.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PlatformContextMenuStyle {
    /// A menu at the anchor, closed by a pick or a press outside it (Windows' popup menu, macOS's context menu,
    /// Android's floating toolbar closing as the screen is touched elsewhere).
    #[default]
    Menu,
    /// A floating toolbar over the anchor (a text selection's), shown until it is dismissed or an item closes it,
    /// moving as it is shown again: Android's floating `ActionMode` alone (elsewhere `show` says no).
    FloatingToolbar,
}

/// (stage 20, KompozR's own; Compose has none) A context menu as the platform is handed it ([`PlatformCallbacks::show_context_menu`]): its number
/// (the one the platform tells back as it closes, the same while a floating toolbar is shown again), its anchor (px
/// in the window: a point's zero-size rectangle, or a part's bounds), its items, its style, and whether it is shown
/// in its dark form (`dark`: as the app is — the host's `is_system_in_dark_theme`, the app's night mode applied —,
/// whatever the system's theme is).
#[derive(Clone, Copy, Debug)]
pub struct PlatformContextMenuRequest<'a> {
    pub id: u64,
    pub anchor: Rect,
    pub items: &'a [MenuItem],
    pub style: PlatformContextMenuStyle,
    pub dark: bool,
}

/// (stage 20, KompozR's own; Compose has none) Another app's action on a selected text, as the platform offers it
/// ([`PlatformContextMenu::process_text_actions`]: Android's `ACTION_PROCESS_TEXT` activities — Translate, a
/// dictionary's, …): its label in the system's language, and what the platform knows it by (Android's component
/// name).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProcessTextAction {
    pub label: String,
    pub component: String,
}

/// The menu shown: its number, items, style and what its closing tells.
struct Open {
    id: u64,
    items: Vec<MenuItem>,
    style: PlatformContextMenuStyle,
    on_dismiss: Rc<dyn Fn()>,
}

/// (stage 20, KompozR's own; Compose has none) The platform's own context menu, as the host hands it to the platform
/// ([`LocalPlatformContextMenu`]): [`show`](Self::show) a menu at an anchor, [`dismiss`](Self::dismiss) it.
pub struct PlatformContextMenu {
    platform: PlatformHandle,
    /// Whether the app is dark now (its host's theme; read in a composition, a change composes the reader again).
    dark: Box<dyn Fn() -> bool>,
    open: RefCell<Option<Open>>,
    next_id: Cell<u64>,
    /// The text action run last whose result is awaited: its number and what takes the text it gives back.
    processing: RefCell<Option<(u64, ProcessTextResult)>>,
}

type ProcessTextResult = Box<dyn FnOnce(String)>;

impl PlatformContextMenu {
    /// The context menu of the platform `platform` is (the host's; a default handle's: none, `show` says no), light
    /// or dark as the hosts last were ([`current_system_theme`](crate::platform::current_system_theme)).
    pub fn new(platform: PlatformHandle) -> PlatformContextMenu {
        PlatformContextMenu::with_theme(platform, || {
            crate::platform::current_system_theme() == crate::platform::SystemTheme::Dark
        })
    }

    /// The context menu of `platform`, light or dark as `dark` says (a host's: its theme, the app's night mode
    /// applied).
    pub(crate) fn with_theme(platform: PlatformHandle, dark: impl Fn() -> bool + 'static) -> PlatformContextMenu {
        PlatformContextMenu {
            platform,
            dark: Box::new(dark),
            open: RefCell::new(None),
            next_id: Cell::new(1),
            processing: RefCell::new(None),
        }
    }

    /// Shows `items` as the platform's own context menu at `anchor` (px in the window: a point's zero-size
    /// rectangle — a click's, a long press's —, or the bounds of the part it is for, the menu beside them): whether
    /// the platform shows it (none where it has no menu of its own: Linux, the web — the app shows its own). An item
    /// picked runs its click; then, however the menu closes (an item picked, a press outside it, Escape, another
    /// menu shown), `on_dismiss` is called. The menu shown before is closed first.
    ///
    /// Kotlin: `show(anchor, items, onDismiss)`
    pub fn show(&self, anchor: Rect, items: Vec<MenuItem>, on_dismiss: impl Fn() + 'static) -> bool {
        self.show_styled(anchor, items, PlatformContextMenuStyle::Menu, Rc::new(on_dismiss))
    }

    /// Shows `items` as the platform's floating toolbar over `anchor` (a text selection's: Android's floating
    /// `ActionMode`), or moves the one shown there with these items: whether the platform shows one (none but
    /// Android's). It stays until [`dismiss`](Self::dismiss) is called, an item's click dismisses it, or another menu
    /// is shown; `on_dismiss` is then called (the last one given).
    ///
    /// Kotlin: `showFloatingToolbar(anchor, items, onDismiss)`
    pub fn show_floating_toolbar(&self, anchor: Rect, items: Vec<MenuItem>, on_dismiss: impl Fn() + 'static) -> bool {
        self.show_styled(anchor, items, PlatformContextMenuStyle::FloatingToolbar, Rc::new(on_dismiss))
    }

    fn show_styled(
        &self,
        anchor: Rect,
        items: Vec<MenuItem>,
        style: PlatformContextMenuStyle,
        on_dismiss: Rc<dyn Fn()>,
    ) -> bool {
        let platform = self.platform.get();
        // (A floating toolbar shown again: the same one, moved, its items the new ones.)
        let kept = self
            .open
            .borrow()
            .as_ref()
            .filter(|o| style == PlatformContextMenuStyle::FloatingToolbar && o.style == style)
            .map(|o| o.id);
        if kept.is_none() {
            self.close_shown(&*platform);
        }
        let id = kept.unwrap_or_else(|| {
            let id = self.next_id.get();
            self.next_id.set(id + 1);
            id
        });
        let dark = (self.dark)();
        let shown = platform.show_context_menu(&PlatformContextMenuRequest { id, anchor, items: &items, style, dark });
        if shown {
            *self.open.borrow_mut() = Some(Open { id, items, style, on_dismiss });
        } else if let Some(open) = self.open.borrow_mut().take_if(|o| o.id == id) {
            // (the platform refused to show it again: it is gone)
            drop(open);
            on_dismiss();
        }
        shown
    }

    /// Closes the menu shown, if any (its `on_dismiss` called).
    ///
    /// Kotlin: `dismiss()`
    pub fn dismiss(&self) {
        self.close_shown(&*self.platform.get());
    }

    /// Whether a menu is shown.
    ///
    /// Kotlin: `isShown`
    pub fn is_shown(&self) -> bool {
        self.open.borrow().is_some()
    }

    /// The menu shown closed by the app: the platform told, its `on_dismiss` called.
    fn close_shown(&self, platform: &dyn PlatformCallbacks) {
        let open = self.open.borrow_mut().take();
        if let Some(open) = open {
            platform.dismiss_context_menu(open.id);
            (open.on_dismiss)();
        }
    }

    /// The platform closed menu `id`: the item at `picked` (its path in the menu: an index at each level) picked, or
    /// none. Its click runs, then the menu's `on_dismiss`; a menu no longer shown (closed by the app, or replaced)
    /// is left out.
    pub fn closed(&self, id: u64, picked: Option<&[usize]>) {
        let open = self.open.borrow_mut().take_if(|o| o.id == id);
        let Some(open) = open else { return };
        if let Some(item) = picked.and_then(|path| item_at(&open.items, path)) {
            item.click();
        }
        (open.on_dismiss)();
    }

    /// The color the platform's menus of `style` draw their texts in, if it says (an icon the app draws for an item
    /// is drawn in it): their dark form's or their light one's, as the app is (read in a composition, the app's
    /// theme changing composes the reader again).
    ///
    /// Kotlin: `contentColor(style)`
    pub fn content_color(&self, style: PlatformContextMenuStyle) -> Option<Color> {
        self.platform.get().context_menu_content_color(style, (self.dark)())
    }

    /// Other apps' actions on a selected text the platform offers, in its order (Android's `ACTION_PROCESS_TEXT`
    /// activities, as its text views list them: Translate, a dictionary's, …): none where it has none (every
    /// platform but Android).
    ///
    /// Kotlin: `processTextActions()`
    pub fn process_text_actions(&self) -> Vec<ProcessTextAction> {
        self.platform.get().process_text_actions()
    }

    /// Runs `action` on `text` (what is selected): whether it started. For an `editable` text the action may give
    /// back a text, which `on_result` is given (to put in place of the selection, as Android's text views do); a
    /// read-only text's gives nothing back. An action run again before the last one gave its text back takes its
    /// place (the last one's text is left out).
    ///
    /// Kotlin: `processText(action, text, editable, onResult)`
    pub fn process_text(
        &self,
        action: &ProcessTextAction,
        text: &str,
        editable: bool,
        on_result: impl FnOnce(String) + 'static,
    ) -> bool {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.processing.borrow_mut().take();
        let started = self.platform.get().process_text(id, action, text, editable);
        if started && editable {
            *self.processing.borrow_mut() = Some((id, Box::new(on_result)));
        }
        started
    }

    /// The text action `id` gave back `text`: given to its `on_result` (left out where another action ran since).
    pub fn process_text_result(&self, id: u64, text: String) {
        let awaited = self.processing.borrow_mut().take_if(|(awaited, _)| *awaited == id);
        if let Some((_, on_result)) = awaited {
            on_result(text);
        }
    }
}

impl PartialEq for PlatformContextMenu {
    /// The same menu.
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl fmt::Debug for PlatformContextMenu {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let open = self.open.borrow();
        f.debug_struct("PlatformContextMenu")
            .field("shown", &open.as_ref().map(|o| (o.id, o.style, o.items.len())))
            .finish()
    }
}

/// (stage 20, KompozR's own; Compose has none) The platform's own context menu (the host's, which hands it to the
/// platform): [`PlatformContextMenu::show`] a menu of items at an anchor in the window.
pub static LocalPlatformContextMenu: KompozitionLocal<Rc<PlatformContextMenu>> =
    KompozitionLocal::new(|| Rc::new(PlatformContextMenu::new(PlatformHandle::default())));

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::{MenuItemKind, MenuItemRole};
    use kompoz_graphics::Offset;

    /// A platform that shows the styles it is made with, and records what it is asked.
    #[derive(Default)]
    struct FakePlatform {
        menus: bool,
        toolbars: bool,
        shown: RefCell<Vec<(u64, Rect, PlatformContextMenuStyle, Vec<String>)>>,
        /// Whether each menu shown was asked dark.
        dark: RefCell<Vec<bool>>,
        dismissed: RefCell<Vec<u64>>,
        actions: Vec<ProcessTextAction>,
        /// The text actions run: number, component, text, editable.
        processed: RefCell<Vec<(u64, String, String, bool)>>,
    }

    impl FakePlatform {
        fn showing(menus: bool, toolbars: bool) -> Rc<FakePlatform> {
            Rc::new(FakePlatform { menus, toolbars, ..Default::default() })
        }
        fn last_id(&self) -> u64 {
            self.shown.borrow().last().expect("a menu shown").0
        }
    }

    impl PlatformCallbacks for FakePlatform {
        fn show_context_menu(&self, menu: &PlatformContextMenuRequest<'_>) -> bool {
            let texts = menu.items.iter().map(|i| i.text.clone()).collect();
            self.shown.borrow_mut().push((menu.id, menu.anchor, menu.style, texts));
            self.dark.borrow_mut().push(menu.dark);
            match menu.style {
                PlatformContextMenuStyle::Menu => self.menus,
                PlatformContextMenuStyle::FloatingToolbar => self.toolbars,
            }
        }
        fn dismiss_context_menu(&self, id: u64) {
            self.dismissed.borrow_mut().push(id);
        }
        fn context_menu_content_color(&self, style: PlatformContextMenuStyle, dark: bool) -> Option<Color> {
            let color = if dark { Color::White } else { Color::Black };
            (style == PlatformContextMenuStyle::FloatingToolbar && self.toolbars).then_some(color)
        }
        fn process_text_actions(&self) -> Vec<ProcessTextAction> {
            self.actions.clone()
        }
        fn process_text(&self, id: u64, action: &ProcessTextAction, text: &str, editable: bool) -> bool {
            self.processed.borrow_mut().push((id, action.component.clone(), text.to_string(), editable));
            self.actions.contains(action)
        }
    }

    fn log() -> Rc<RefCell<Vec<String>>> {
        Rc::new(RefCell::new(Vec::new()))
    }

    fn push(log: &Rc<RefCell<Vec<String>>>, what: &str) -> impl Fn() + 'static {
        let (log, what) = (log.clone(), what.to_string());
        move || log.borrow_mut().push(what.clone())
    }

    /// The items handed over as they are; a pick (a submenu's item by its path) runs its click, then `on_dismiss`;
    /// a closing told again, or of another menu, is left out.
    #[test]
    fn a_menu_is_handed_over_and_its_pick_runs_then_dismisses() {
        let platform = FakePlatform::showing(true, false);
        let menu = PlatformContextMenu::new(PlatformHandle::new(platform.clone()));
        let heard = log();
        let anchor = Rect::from_center(Offset::new(40.0, 30.0), 0.0);
        let items = vec![
            MenuItem::item("Open", push(&heard, "open")),
            MenuItem::separator(),
            MenuItem::submenu("Sort", vec![MenuItem::item("By name", push(&heard, "name"))]),
            MenuItem::item("Copy", push(&heard, "copy")).with_role(MenuItemRole::Copy),
        ];
        assert!(menu.show(anchor, items, push(&heard, "dismissed")));
        assert!(menu.is_shown());
        let (id, at, style, texts) = platform.shown.borrow()[0].clone();
        assert_eq!((at, style), (anchor, PlatformContextMenuStyle::Menu));
        assert_eq!(texts, ["Open", "", "Sort", "Copy"]);
        menu.closed(id + 1, Some(&[0])); // (not this one)
        assert!(heard.borrow().is_empty() && menu.is_shown());
        menu.closed(id, Some(&[2, 0]));
        assert_eq!(*heard.borrow(), ["name", "dismissed"]);
        assert!(!menu.is_shown());
        menu.closed(id, Some(&[0])); // (closed already)
        assert_eq!(heard.borrow().len(), 2);
        assert!(platform.dismissed.borrow().is_empty());
    }

    /// Closed with nothing picked: only `on_dismiss`. Dismissed by the app: the platform told, `on_dismiss` called,
    /// the platform's late closing left out. A second menu closes the first (told as dismissed).
    #[test]
    fn dismissing_and_replacing_close_the_menu_once() {
        let platform = FakePlatform::showing(true, false);
        let menu = PlatformContextMenu::new(PlatformHandle::new(platform.clone()));
        let heard = log();
        menu.show(Rect::Zero, vec![MenuItem::item("A", push(&heard, "a"))], push(&heard, "first closed"));
        menu.closed(platform.last_id(), None);
        assert_eq!(*heard.borrow(), ["first closed"]);
        menu.show(Rect::Zero, vec![MenuItem::item("B", push(&heard, "b"))], push(&heard, "second closed"));
        let second = platform.last_id();
        menu.dismiss();
        assert_eq!(*platform.dismissed.borrow(), [second]);
        menu.closed(second, Some(&[0]));
        assert_eq!(*heard.borrow(), ["first closed", "second closed"]);
        menu.show(Rect::Zero, vec![MenuItem::item("C", || {})], push(&heard, "third closed"));
        let third = platform.last_id();
        menu.show(Rect::Zero, vec![MenuItem::item("D", || {})], push(&heard, "fourth closed"));
        assert_ne!(platform.last_id(), third);
        assert_eq!(*platform.dismissed.borrow(), [second, third]);
        assert_eq!(heard.borrow().last().map(String::as_str), Some("third closed"));
    }

    /// No menus of the platform's own: `show` says no, nothing is shown, `on_dismiss` isn't called; the default
    /// local's menu has none either.
    #[test]
    fn a_platform_without_menus_says_no() {
        let platform = FakePlatform::showing(false, false);
        let menu = PlatformContextMenu::new(PlatformHandle::new(platform.clone()));
        let heard = log();
        assert!(!menu.show(Rect::Zero, vec![MenuItem::item("A", || {})], push(&heard, "closed")));
        assert!(!menu.show_floating_toolbar(Rect::Zero, vec![MenuItem::item("A", || {})], push(&heard, "closed")));
        assert!(!menu.is_shown() && heard.borrow().is_empty());
        let none = PlatformContextMenu::new(PlatformHandle::default());
        assert!(!none.show(Rect::Zero, vec![MenuItem::item("A", || {})], || {}));
    }

    /// A floating toolbar shown again keeps its number (moved, its items the new ones), and its `on_dismiss` is the
    /// last one given; a menu shown over it closes it.
    #[test]
    fn a_floating_toolbar_shown_again_is_the_same_one() {
        let platform = FakePlatform::showing(true, true);
        let menu = PlatformContextMenu::new(PlatformHandle::new(platform.clone()));
        let heard = log();
        let first = Rect::from_corners(Offset::new(0.0, 0.0), Offset::new(50.0, 20.0));
        let moved = first.translate(Offset::new(10.0, 40.0));
        assert!(menu.show_floating_toolbar(first, vec![MenuItem::item("Copy", || {})], push(&heard, "old")));
        let id = platform.last_id();
        assert!(menu.show_floating_toolbar(
            moved,
            vec![MenuItem::item("Copy", || {}), MenuItem::item("Search", push(&heard, "search"))],
            push(&heard, "new"),
        ));
        let shown = platform.shown.borrow().clone();
        assert_eq!((shown[1].0, shown[1].1, shown[1].3.len()), (id, moved, 2));
        assert!(platform.dismissed.borrow().is_empty() && heard.borrow().is_empty());
        menu.closed(id, Some(&[1]));
        assert_eq!(*heard.borrow(), ["search", "new"]);
        menu.show_floating_toolbar(first, vec![MenuItem::item("Copy", || {})], push(&heard, "toolbar"));
        let toolbar = platform.last_id();
        assert_ne!(toolbar, id);
        menu.show(Rect::Zero, vec![MenuItem::item("Open", || {})], || {});
        assert_eq!(*platform.dismissed.borrow(), [toolbar]);
        assert_eq!(heard.borrow().last().map(String::as_str), Some("toolbar"));
        assert_eq!(platform.shown.borrow().last().unwrap().2, PlatformContextMenuStyle::Menu);
    }

    /// The menu built with a MenuScope: its items' kinds, checks, placement and roles as given.
    #[test]
    fn menu_items_are_built_with_a_scope() {
        use crate::window::{MenuItemPlacement, menu_items};
        use kompoz_runtime::named_args;
        let items = menu_items(|scope| {
            named_args!(scope.Item(text = "Rename".to_string(), on_click = || {}));
            scope.Separator();
            named_args!(scope.CheckboxItem(
                text = "Hidden".to_string(),
                checked = true,
                placement = MenuItemPlacement::Overflow,
                on_checked_change = |_| {},
            ));
        });
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].kind, MenuItemKind::Item);
        assert_eq!(items[1].kind, MenuItemKind::Separator);
        assert!(matches!(items[2].kind, MenuItemKind::Checkbox { checked: true }));
        assert_eq!(items[2].placement, MenuItemPlacement::Overflow);
    }

    /// The platform's text actions listed as it gives them; one run on an editable text gets its result once (a
    /// result of an action run before the last, or of a read-only text's, is left out); none without a platform.
    #[test]
    fn text_actions_run_and_an_editable_texts_result_comes_back_once() {
        let translate = ProcessTextAction { label: "Translate".into(), component: "app/.Translate".into() };
        let define = ProcessTextAction { label: "Define".into(), component: "dict/.Define".into() };
        let platform = Rc::new(FakePlatform {
            toolbars: true,
            actions: vec![translate.clone(), define.clone()],
            ..Default::default()
        });
        let menu = PlatformContextMenu::with_theme(PlatformHandle::new(platform.clone()), || true);
        assert_eq!(menu.process_text_actions(), [translate.clone(), define.clone()]);
        assert_eq!(menu.content_color(PlatformContextMenuStyle::FloatingToolbar), Some(Color::White));
        assert_eq!(menu.content_color(PlatformContextMenuStyle::Menu), None);
        let heard = log();
        let result = |what: &str| {
            let (heard, what) = (heard.clone(), what.to_string());
            move |text: String| heard.borrow_mut().push(format!("{what}: {text}"))
        };
        assert!(menu.process_text(&translate, "hello", true, result("first")));
        let first = platform.processed.borrow()[0].0;
        assert!(menu.process_text(&define, "hello", true, result("second")));
        let second = platform.processed.borrow()[1].0;
        menu.process_text_result(first, "hallo".into()); // (another ran since)
        assert!(heard.borrow().is_empty());
        menu.process_text_result(second, "a greeting".into());
        menu.process_text_result(second, "again".into());
        assert_eq!(*heard.borrow(), ["second: a greeting"]);
        assert!(menu.process_text(&translate, "read only", false, result("read-only")));
        let read_only = platform.processed.borrow()[2].clone();
        assert_eq!((read_only.1.as_str(), read_only.2.as_str(), read_only.3), ("app/.Translate", "read only", false));
        menu.process_text_result(read_only.0, "ignored".into());
        assert_eq!(heard.borrow().len(), 1);
        let gone = ProcessTextAction { label: "Gone".into(), component: "gone/.Gone".into() };
        assert!(!menu.process_text(&gone, "x", true, result("gone")));
        let none = PlatformContextMenu::new(PlatformHandle::default());
        assert!(none.process_text_actions().is_empty() && !none.process_text(&translate, "x", true, |_| {}));
    }

    /// The menus asked dark or light as the theme they are made with says at each show, the content color of that
    /// form.
    #[test]
    fn menus_are_asked_in_the_apps_light_or_dark_form() {
        let platform = FakePlatform::showing(true, true);
        let dark = Rc::new(Cell::new(false));
        let theme = dark.clone();
        let menu = PlatformContextMenu::with_theme(PlatformHandle::new(platform.clone()), move || theme.get());
        menu.show(Rect::Zero, vec![MenuItem::item("Open", || {})], || {});
        assert_eq!(menu.content_color(PlatformContextMenuStyle::FloatingToolbar), Some(Color::Black));
        dark.set(true);
        menu.show_floating_toolbar(Rect::Zero, vec![MenuItem::item("Copy", || {})], || {});
        assert_eq!(menu.content_color(PlatformContextMenuStyle::FloatingToolbar), Some(Color::White));
        assert_eq!(*platform.dark.borrow(), [false, true]);
    }
}
