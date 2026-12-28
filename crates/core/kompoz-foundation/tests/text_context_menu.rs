//! Compose 1.12's new text context menu (`KompozFoundationFlags::is_new_context_menu_enabled`) and smart selection
//! (`is_smart_selection_enabled`): the selection containers' and text fields' items, an app's own added by
//! `append_text_context_menu_components` and taken away by `filter_text_context_menu_components`, shown by a right
//! click in the dropdown (KompozR's, Compose for desktop's look, or an app's provider) and by a touch selection in the
//! toolbar (the host's text toolbar, or an app's provider); a long press's or a double click's selection grown to
//! the URL, email address or phone number it is in. The flags are global: each test sets them and puts them back.
//! Numbers in px (density 1; the test font's characters 8 px wide at 16 sp).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::context_menu::ShowTextContextMenuFuture;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_text::{TextRange, TextStyle};
use kompoz_ui::input::{PointerButton, PointerType};
use kompoz_ui::platform::{LocalTextToolbar, PlatformCallbacks, TextToolbar, TextToolbarAction, TextToolbarStatus};
use kompoz_ui::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn at(x: f32, y: f32) -> Offset {
    Offset::new(x, y)
}

fn style() -> TextStyle {
    TextStyle { font_size: 16.sp(), ..TextStyle::Default }
}

/// The flags as a test wants them, put back as it ends.
struct Flags;

impl Flags {
    fn set(new_menu: bool, smart_selection: bool) -> Flags {
        KompozFoundationFlags::set_is_new_context_menu_enabled(new_menu);
        KompozFoundationFlags::set_is_smart_selection_enabled(smart_selection);
        Flags
    }
}

impl Drop for Flags {
    fn drop(&mut self) {
        KompozFoundationFlags::set_is_new_context_menu_enabled(false);
        KompozFoundationFlags::set_is_smart_selection_enabled(true);
    }
}

#[derive(Default)]
struct ClipboardPlatform {
    clipboard: RefCell<Option<String>>,
}

impl PlatformCallbacks for ClipboardPlatform {
    fn get_clip_entry(&self) -> Option<kompoz_ui::clipboard::ClipEntry> {
        self.clipboard.borrow().clone().map(kompoz_ui::clipboard::ClipEntry::with_plain_text)
    }
    fn set_clip_entry(&self, entry: Option<kompoz_ui::clipboard::ClipEntry>) {
        *self.clipboard.borrow_mut() = entry.and_then(|e| e.read_plain_text());
    }
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).fetch_semantics_node().bounds_in_root()
}

fn secondary_click(rule: &KompozTestRule, p: Offset) {
    rule.host().mouse_button(p, -1, PointerButton::Secondary, true);
    rule.host().mouse_button(p, -1, PointerButton::Secondary, false);
    rule.wait_for_idle();
}

fn escape(rule: &KompozTestRule) {
    rule.host().key_down(kompoz_ui::input::Key::Escape, kompoz_ui::input::KeyModifiers::None);
    rule.host().key_up(kompoz_ui::input::Key::Escape, kompoz_ui::input::KeyModifiers::None);
    rule.wait_for_idle();
}

/// Mouse clicks at `p`, `n` in a row, after a pause that ends a previous series.
fn clicks(rule: &KompozTestRule, p: Offset, n: usize) {
    rule.advance_time_by(500);
    for _ in 0..n {
        rule.host().pointer_down(p, -1, 0, PointerType::Mouse);
        rule.host().pointer_up(p, -1, 0);
    }
    rule.wait_for_idle();
}

fn long_press(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
    rule.advance_time_by(500);
    rule.host().pointer_up(p, -1, 0);
    rule.wait_for_idle();
}

/// The labels of the menu's items, in order (a separator: "|").
fn labels(data: &TextContextMenuData) -> Vec<String> {
    data.components
        .iter()
        .map(|c| match c {
            TextContextMenuComponent::Item(item) => item.label.clone(),
            TextContextMenuComponent::Separator => "|".to_string(),
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------

fn selection_container_menu_has_the_apps_items_filtered() {
    // A selection container's menu (copy, select all), with an app's item added around it and select all filtered
    // out: shown by a right click in KompozR's dropdown, the item run and the menu closed.
    let _flags = Flags::set(true, true);
    let searched: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let s = searched.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let s = s.clone();
            SelectionContainer(
                modifier = Modifier
                    .append_text_context_menu_components(move |scope: &mut TextContextMenuBuilderScope| {
                        let s = s.clone();
                        scope.separator();
                        named_args!(scope.item(
                            key = TextContextMenuKey::from("search"),
                            label = "Search",
                            on_click = move |session: &dyn TextContextMenuSession| {
                                s.borrow_mut().push("search".into());
                                session.close();
                            },
                        ));
                    })
                    .filter_text_context_menu_components(|c: &TextContextMenuComponent| {
                        c.key() != TextContextMenuKey::SelectAll
                    }),
                content = || BasicText("seçilir metin", modifier = Modifier.test_tag("metin"), style = style()),
            );
        }),
        IntSize::new(400, 400),
    );
    let platform = Rc::new(ClipboardPlatform::default());
    rule.host().set_callbacks(platform.clone());
    let word = at(bounds(&rule, "metin").left + 4.0, bounds(&rule, "metin").center().y);
    clicks(&rule, word, 2);
    secondary_click(&rule, word);
    assert_eq!(rule.host().overlay_count(), 1);
    rule.on_node_with_text("Copy").assert_is_enabled();
    rule.on_node_with_text("Search").assert_is_enabled();
    assert!(!rule.on_node_with_text("Select all").exists());
    rule.on_node_with_text("Search").perform_click();
    rule.wait_for_idle();
    assert_eq!(*searched.borrow(), ["search"]);
    assert_eq!(rule.host().overlay_count(), 0);
    secondary_click(&rule, word);
    rule.on_node_with_text("Copy").perform_click();
    rule.wait_for_idle();
    assert_eq!(platform.clipboard.borrow().as_deref(), Some("seçilir"));
    assert_eq!(rule.host().overlay_count(), 0);
}

/// A dropdown provider of the app's: what it is given to show.
#[derive(Default)]
struct RecordingProvider {
    shown: RefCell<Vec<Vec<String>>>,
}

impl TextContextMenuProvider for RecordingProvider {
    fn show_text_context_menu(&self, data_provider: Rc<dyn TextContextMenuDataProvider>) -> ShowTextContextMenuFuture {
        self.shown.borrow_mut().push(labels(&data_provider.data()));
        Box::pin(async {})
    }
}

fn text_fields_menus_and_an_apps_dropdown_provider() {
    // A state-based field's menu (cut, copy, paste, select all, between separators), and a value-based field's, given
    // to the app's dropdown provider; then KompozR's dropdown runs the field's items.
    let _flags = Flags::set(true, true);
    let provider = Rc::new(RecordingProvider::default());
    let state = TextFieldState::new("merhaba dünya");
    let value = mutable_state_of(kompoz_text::TextFieldValue::from_text("eski metin", TextRange::Zero, None));
    let use_app_provider = mutable_state_of(true);
    let (p, f, v, u) = (provider.clone(), state.clone(), value.clone(), use_app_provider.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (f, v) = (f.clone(), v.clone());
            let fields = move || {
                let (f, v) = (f.clone(), v.clone());
                Column(
                    modifier =
                        Modifier.append_text_context_menu_components(|scope: &mut TextContextMenuBuilderScope| {
                            scope.item(
                                TextContextMenuKey::from("dictionary"),
                                "Look up",
                                |_: &dyn TextContextMenuSession| {},
                            );
                        }),
                    content = move || {
                        BasicTextField(f.clone(), modifier = Modifier.width(300.dp()).test_tag("alan"));
                        let v2 = v.clone();
                        BasicTextFieldValue(
                            v.get(),
                            move |it: kompoz_text::TextFieldValue| v2.set(it),
                            modifier = Modifier.width(300.dp()).test_tag("eski"),
                        );
                    },
                );
            };
            if u.get() {
                let provider: Option<Rc<dyn TextContextMenuProvider>> = Some(p.clone());
                KompozitionLocalProvider(&[LocalTextContextMenuDropdownProvider.provides(provider)], fields);
            } else {
                fields();
            }
        }),
        IntSize::new(400, 400),
    );
    let platform = Rc::new(ClipboardPlatform::default());
    *platform.clipboard.borrow_mut() = Some("pano".into());
    rule.host().set_callbacks(platform.clone());
    let alan = bounds(&rule, "alan");
    secondary_click(&rule, alan.center());
    assert_eq!(rule.host().overlay_count(), 0);
    assert_eq!(*provider.shown.borrow(), [["Cut", "Copy", "Paste", "Select all", "|", "Look up"]]);
    let eski = bounds(&rule, "eski");
    secondary_click(&rule, eski.center());
    assert_eq!(provider.shown.borrow()[1], ["Cut", "Copy", "Paste", "Select all", "|", "Look up"]);
    // KompozR's dropdown: the field's items run (select all, then copy keeping the selection).
    use_app_provider.set(false);
    rule.wait_for_idle();
    secondary_click(&rule, alan.center());
    assert_eq!(rule.host().overlay_count(), 1);
    rule.on_node_with_text("Cut").assert_is_not_enabled();
    rule.on_node_with_text("Paste").assert_is_enabled();
    rule.on_node_with_text("Look up").assert_is_enabled();
    rule.on_node_with_text("Select all").perform_click();
    rule.wait_for_idle();
    assert_eq!(state.selection(), TextRange::new(0, "merhaba dünya".len()));
    secondary_click(&rule, alan.center());
    rule.on_node_with_text("Copy").perform_click();
    rule.wait_for_idle();
    assert_eq!(platform.clipboard.borrow().as_deref(), Some("merhaba dünya"));
    secondary_click(&rule, eski.center());
    rule.on_node_with_text("Select all").perform_click();
    rule.wait_for_idle();
    assert_eq!(value.peek().selection(), TextRange::new(0, "eski metin".len()));
    secondary_click(&rule, eski.center());
    rule.on_node_with_text("Cut").perform_click();
    rule.wait_for_idle();
    assert!(value.peek().text().is_empty());
    assert_eq!(platform.clipboard.borrow().as_deref(), Some("eski metin"));
    escape(&rule);
}

#[derive(Default)]
struct RecordingToolbar {
    shows: Cell<usize>,
    status: Cell<Option<TextToolbarStatus>>,
    copy: RefCell<TextToolbarAction>,
    select_all: RefCell<TextToolbarAction>,
}

impl TextToolbar for RecordingToolbar {
    fn show_menu(
        &self,
        _rect: Rect,
        on_copy_requested: TextToolbarAction,
        _on_paste_requested: TextToolbarAction,
        _on_cut_requested: TextToolbarAction,
        on_select_all_requested: TextToolbarAction,
        _on_autofill_requested: TextToolbarAction,
    ) {
        self.shows.set(self.shows.get() + 1);
        *self.copy.borrow_mut() = on_copy_requested;
        *self.select_all.borrow_mut() = on_select_all_requested;
        self.status.set(Some(TextToolbarStatus::Shown));
    }
    fn hide(&self) {
        self.status.set(Some(TextToolbarStatus::Hidden));
    }
    fn status(&self) -> TextToolbarStatus {
        self.status.get().unwrap_or(TextToolbarStatus::Hidden)
    }
}

fn touch_selection_shows_the_platform_toolbar() {
    // A long press in a selection container: the toolbar of the new menu is the host's text toolbar, its copy and
    // select all items the menu's (an app's own item isn't one of the platform toolbar's); copy copies and hides
    // it. A long press in a state-based field and in a value-based one: their toolbars too.
    let _flags = Flags::set(true, false);
    let toolbar = Rc::new(RecordingToolbar::default());
    let field = TextFieldState::new("merhaba dünya");
    let value = mutable_state_of(kompoz_text::TextFieldValue::from_text("eski metin", TextRange::Zero, None));
    let (t, f, v) = (toolbar.clone(), field.clone(), value.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let t: Rc<dyn TextToolbar> = t.clone();
            let (f, v) = (f.clone(), v.clone());
            KompozitionLocalProvider(&[LocalTextToolbar.provides_unequal(t)], move || {
                let (f, v) = (f.clone(), v.clone());
                Column(
                    content = move || {
                        SelectionContainer(
                            content =
                                || BasicText("seçilir metin", modifier = Modifier.test_tag("metin"), style = style()),
                        );
                        BasicTextField(
                            f.clone(),
                            modifier = Modifier.width(300.dp()).test_tag("alan"),
                            text_style = style(),
                        );
                        let v2 = v.clone();
                        BasicTextFieldValue(
                            v.get(),
                            move |it: kompoz_text::TextFieldValue| v2.set(it),
                            modifier = Modifier.width(300.dp()).test_tag("eski"),
                            text_style = style(),
                        );
                    },
                );
            });
        }),
        IntSize::new(400, 400),
    );
    let platform = Rc::new(ClipboardPlatform::default());
    rule.host().set_callbacks(platform.clone());
    let word = at(bounds(&rule, "metin").left + 4.0, bounds(&rule, "metin").center().y);
    long_press(&rule, word);
    assert!(toolbar.shows.get() >= 1);
    assert_eq!(toolbar.status(), TextToolbarStatus::Shown);
    assert!(toolbar.select_all.borrow().is_some());
    let copy = toolbar.copy.borrow().clone().expect("copy offered");
    copy();
    rule.wait_for_idle();
    assert_eq!(platform.clipboard.borrow().as_deref(), Some("seçilir"));
    assert_eq!(toolbar.status(), TextToolbarStatus::Hidden);
    let alan = bounds(&rule, "alan");
    long_press(&rule, at(alan.left + 4.0, alan.top + 8.0));
    assert_eq!(field.selection(), TextRange::new(0, "merhaba".len()));
    assert_eq!(toolbar.status(), TextToolbarStatus::Shown);
    let copy = toolbar.copy.borrow().clone().expect("copy offered");
    copy();
    rule.wait_for_idle();
    assert_eq!(platform.clipboard.borrow().as_deref(), Some("merhaba"));
    let eski = bounds(&rule, "eski");
    long_press(&rule, at(eski.left + 4.0, eski.top + 8.0));
    assert_eq!(value.peek().selection(), TextRange::new(0, "eski".len()));
    assert_eq!(toolbar.status(), TextToolbarStatus::Shown);
    let select_all = toolbar.select_all.borrow().clone().expect("select all offered");
    select_all();
    rule.wait_for_idle();
    assert_eq!(value.peek().selection(), TextRange::new(0, "eski metin".len()));
}

/// (stage 20) A platform whose floating toolbar shows the app's items (Android's), with a clipboard: the toolbars
/// it was handed (number, style, items' texts and roles).
#[derive(Default)]
struct FloatingToolbarPlatform {
    clipboard: RefCell<Option<String>>,
    shown: RefCell<Vec<(u64, kompoz_ui::context_menu::PlatformContextMenuStyle, Vec<String>, Vec<bool>)>>,
    dismissed: RefCell<Vec<u64>>,
}

impl PlatformCallbacks for FloatingToolbarPlatform {
    fn get_clip_entry(&self) -> Option<kompoz_ui::clipboard::ClipEntry> {
        self.clipboard.borrow().clone().map(kompoz_ui::clipboard::ClipEntry::with_plain_text)
    }
    fn set_clip_entry(&self, entry: Option<kompoz_ui::clipboard::ClipEntry>) {
        *self.clipboard.borrow_mut() = entry.and_then(|e| e.read_plain_text());
    }
    fn show_context_menu(&self, menu: &kompoz_ui::context_menu::PlatformContextMenuRequest<'_>) -> bool {
        let texts = menu.items.iter().map(|i| i.text.clone()).collect();
        let roles = menu.items.iter().map(|i| i.role.is_some()).collect();
        self.shown.borrow_mut().push((menu.id, menu.style, texts, roles));
        true
    }
    fn dismiss_context_menu(&self, id: u64) {
        self.dismissed.borrow_mut().push(id);
    }
}

fn touch_selection_shows_the_apps_items_in_the_platforms_floating_toolbar() {
    // (stage 20) Where the platform's floating toolbar shows the app's items: a long press in a selection container
    // shows every enabled item of its menu there — copy and select all (the platform's text actions: roles), a
    // separator, the app's own — rather than the host's text toolbar; the app's item picked runs and closes the
    // session (the toolbar dismissed); copy picked copies.
    let _flags = Flags::set(true, false);
    let toolbar = Rc::new(RecordingToolbar::default());
    let searched: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let (t, s) = (toolbar.clone(), searched.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let t: Rc<dyn TextToolbar> = t.clone();
            let s = s.clone();
            KompozitionLocalProvider(&[LocalTextToolbar.provides_unequal(t)], move || {
                let s = s.clone();
                SelectionContainer(
                    modifier =
                        Modifier.append_text_context_menu_components(move |scope: &mut TextContextMenuBuilderScope| {
                            let s = s.clone();
                            scope.separator();
                            named_args!(scope.item(
                                key = TextContextMenuKey::from("search"),
                                label = "Search",
                                on_click = move |session: &dyn TextContextMenuSession| {
                                    s.borrow_mut().push("search".into());
                                    session.close();
                                },
                            ));
                        }),
                    content = || BasicText("seçilir metin", modifier = Modifier.test_tag("metin"), style = style()),
                );
            });
        }),
        IntSize::new(400, 400),
    );
    let platform = Rc::new(FloatingToolbarPlatform::default());
    rule.host().set_callbacks(platform.clone());
    let word = at(bounds(&rule, "metin").left + 4.0, bounds(&rule, "metin").center().y);
    long_press(&rule, word);
    assert_eq!(toolbar.shows.get(), 0);
    let (id, style, texts, roles) = platform.shown.borrow().last().cloned().expect("the platform's toolbar shown");
    assert_eq!(style, kompoz_ui::context_menu::PlatformContextMenuStyle::FloatingToolbar);
    assert_eq!(texts, ["Copy", "Select all", "", "Search"]);
    assert_eq!(roles, [true, true, false, false]);
    rule.host().platform_context_menu_closed(id, Some(&[3]));
    rule.wait_for_idle();
    assert_eq!(*searched.borrow(), ["search"]);
    long_press(&rule, word);
    let (id, _, texts, _) = platform.shown.borrow().last().cloned().unwrap();
    assert_eq!(texts[0], "Copy");
    rule.host().platform_context_menu_closed(id, Some(&[0]));
    rule.wait_for_idle();
    assert_eq!(platform.clipboard.borrow().as_deref(), Some("seçilir"));
    assert_eq!(toolbar.shows.get(), 0);
}

/// (stage 20) A platform with a floating toolbar of the app's items (Android's) and other apps' text actions
/// (Android's ACTION_PROCESS_TEXT activities), its toolbars' texts written down with whether each item has an icon
/// (its intrinsic size), and the actions run (number, component, text, editable).
#[derive(Default)]
struct TextActionsPlatform {
    shown: RefCell<Vec<(u64, Vec<String>, Vec<Option<Size>>)>>,
    processed: RefCell<Vec<(u64, String, String, bool)>>,
}

impl PlatformCallbacks for TextActionsPlatform {
    fn show_context_menu(&self, menu: &kompoz_ui::context_menu::PlatformContextMenuRequest<'_>) -> bool {
        let texts = menu.items.iter().map(|i| i.text.clone()).collect();
        let icons = menu.items.iter().map(|i| i.icon.as_ref().map(|p| p.intrinsic_size())).collect();
        self.shown.borrow_mut().push((menu.id, texts, icons));
        true
    }
    fn context_menu_content_color(
        &self,
        _style: kompoz_ui::context_menu::PlatformContextMenuStyle,
        _dark: bool,
    ) -> Option<Color> {
        Some(Color::White)
    }
    fn process_text_actions(&self) -> Vec<kompoz_ui::context_menu::ProcessTextAction> {
        [("Translate", "app/.Translate"), ("Define", "dict/.Define")]
            .map(|(label, component)| kompoz_ui::context_menu::ProcessTextAction {
                label: label.into(),
                component: component.into(),
            })
            .to_vec()
    }
    fn process_text(
        &self,
        id: u64,
        action: &kompoz_ui::context_menu::ProcessTextAction,
        text: &str,
        editable: bool,
    ) -> bool {
        self.processed.borrow_mut().push((id, action.component.clone(), text.to_string(), editable));
        true
    }
}

fn the_platforms_text_actions_follow_the_texts_items() {
    // (stage 20) Other apps' text actions (Compose's Android ProcessText items) after a text's own items, between
    // separators: a selection container's run on its selection, read-only; a field's on its selection, the text an
    // action gives back put in its place (as Android's text views do); a value-based field's too. Smart selection
    // off (Compose's flag): none.
    let _flags = Flags::set(true, true);
    let field = TextFieldState::new("eski metin");
    let value = mutable_state_of(kompoz_text::TextFieldValue::from_text("yeni yazı", TextRange::Zero, None));
    let (f, v) = (field.clone(), value.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (f, v) = (f.clone(), v.clone());
            Column(
                content = move || {
                    SelectionContainer(
                        content = || BasicText("seçilir metin", modifier = Modifier.test_tag("metin"), style = style()),
                    );
                    BasicTextField(
                        f.clone(),
                        modifier = Modifier.width(300.dp()).test_tag("alan"),
                        text_style = style(),
                    );
                    let v2 = v.clone();
                    BasicTextFieldValue(
                        v.get(),
                        move |it: kompoz_text::TextFieldValue| v2.set(it),
                        modifier = Modifier.width(300.dp()).test_tag("eski"),
                        text_style = style(),
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    );
    let platform = Rc::new(TextActionsPlatform::default());
    rule.host().set_callbacks(platform.clone());
    let last_shown = || platform.shown.borrow().last().cloned().expect("the platform's toolbar shown");
    let word = at(bounds(&rule, "metin").left + 4.0, bounds(&rule, "metin").center().y);
    long_press(&rule, word);
    let (id, texts, _) = last_shown();
    assert_eq!(texts, ["Copy", "Select all", "", "Translate", "Define"]);
    rule.host().platform_context_menu_closed(id, Some(&[4]));
    rule.wait_for_idle();
    let (_, component, text, editable) = platform.processed.borrow()[0].clone();
    assert_eq!((component.as_str(), text.as_str(), editable), ("dict/.Define", "seçilir", false));
    // A field: its selection's text replaced by the action's.
    let alan = bounds(&rule, "alan");
    long_press(&rule, at(alan.left + 4.0, alan.top + 8.0));
    let (id, texts, _) = last_shown();
    assert_eq!(&texts[texts.len() - 3..], ["", "Translate", "Define"]);
    let translate = texts.len() - 2;
    rule.host().platform_context_menu_closed(id, Some(&[translate]));
    rule.wait_for_idle();
    let (action, component, text, editable) = platform.processed.borrow()[1].clone();
    assert_eq!((component.as_str(), text.as_str(), editable), ("app/.Translate", "eski", true));
    rule.host().process_text_result(action, "old".into());
    rule.wait_for_idle();
    assert_eq!(field.text().to_string(), "old metin");
    // A value-based field, the same.
    let eski = bounds(&rule, "eski");
    long_press(&rule, at(eski.left + 4.0, eski.top + 8.0));
    let (id, texts, _) = last_shown();
    rule.host().platform_context_menu_closed(id, Some(&[texts.len() - 2]));
    rule.wait_for_idle();
    let (action, _, text, editable) = platform.processed.borrow()[2].clone();
    assert_eq!((text.as_str(), editable), ("yeni", true));
    rule.host().process_text_result(action, "new".into());
    rule.wait_for_idle();
    assert_eq!(value.peek().text(), "new yazı");
    // Another word of the container: the action runs on it.
    long_press(&rule, at(word.x + 8.0 * 8.0, word.y));
    let (id, _, _) = last_shown();
    rule.host().platform_context_menu_closed(id, Some(&[3]));
    rule.wait_for_idle();
    let (_, component, text, _) = platform.processed.borrow()[3].clone();
    assert_eq!((component.as_str(), text.as_str()), ("app/.Translate", "metin"));
    // A right click's dropdown has them too; smart selection off, none (a flag read as the menu is built).
    secondary_click(&rule, word);
    rule.on_node_with_text("Translate").assert_exists();
    escape(&rule);
    KompozFoundationFlags::set_is_smart_selection_enabled(false);
    secondary_click(&rule, word);
    rule.on_node_with_text("Copy").assert_exists();
    rule.on_node_with_text("Translate").assert_does_not_exist();
    escape(&rule);
}

fn the_apps_leading_icons_show_in_the_platforms_toolbar() {
    // (stage 20) An item's leading icon (a composable) drawn for the platform's floating toolbar: composed out of
    // sight in the platform's text color, at the toolbar's 24 dp, and handed over as a painter once drawn (the toolbar
    // shown again with it); items without one have none.
    let _flags = Flags::set(true, false);
    let colors: Rc<RefCell<Vec<Color>>> = Rc::new(RefCell::new(Vec::new()));
    let c = colors.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let c = c.clone();
            SelectionContainer(
                modifier =
                    Modifier.append_text_context_menu_components(move |scope: &mut TextContextMenuBuilderScope| {
                        let c = c.clone();
                        let icon: kompoz_foundation::text::context_menu::LeadingIcon = Rc::new(move |color: Color| {
                            c.borrow_mut().push(color);
                            named_args!(Box(modifier = Modifier.size(16.dp()).background(color)));
                        });
                        scope.separator();
                        named_args!(scope.item(
                            key = TextContextMenuKey::from("search"),
                            label = "Search",
                            leading_icon = Some(icon),
                            on_click = |session: &dyn TextContextMenuSession| session.close(),
                        ));
                    }),
                content = || BasicText("seçilir metin", modifier = Modifier.test_tag("metin"), style = style()),
            );
        }),
        IntSize::new(400, 400),
    );
    let platform = Rc::new(TextActionsPlatform::default());
    rule.host().set_callbacks(platform.clone());
    let word = at(bounds(&rule, "metin").left + 4.0, bounds(&rule, "metin").center().y);
    long_press(&rule, word);
    rule.wait_for_idle();
    let (_, texts, icons) = platform.shown.borrow().last().cloned().expect("the platform's toolbar shown");
    assert_eq!(texts, ["Copy", "Select all", "", "Search"]);
    assert_eq!(icons, [None, None, None, Some(Size::new(24.0, 24.0))]);
    assert_eq!(colors.borrow().last(), Some(&Color::White));
}

fn smart_selection_grows_to_the_entity() {
    // A double click on a URL's word selects the URL; a long press in a field on an email address's word, the
    // address; smart selection off: the word only.
    let _flags = Flags::set(false, true);
    let field = TextFieldState::new("yaz: ada@example.com");
    let f = field.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let f = f.clone();
            Column(
                content = move || {
                    SelectionContainer(
                        content = || {
                            BasicText(
                                "bak www.example.com sonra",
                                modifier = Modifier.test_tag("metin"),
                                style = style(),
                            )
                        },
                    );
                    BasicTextField(
                        f.clone(),
                        modifier = Modifier.width(300.dp()).test_tag("alan"),
                        text_style = style(),
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    );
    let platform = Rc::new(ClipboardPlatform::default());
    rule.host().set_callbacks(platform.clone());
    let metin = bounds(&rule, "metin");
    // "example" starts at character 8.
    let example = at(metin.left + 8.0 * 9.0 + 2.0, metin.center().y);
    clicks(&rule, example, 2);
    // (what is selected, copied with the container's menu)
    secondary_click(&rule, example);
    rule.on_node_with_text("Copy").assert_is_enabled().perform_click();
    rule.wait_for_idle();
    assert_eq!(platform.clipboard.borrow().as_deref(), Some("www.example.com"));
    let alan = bounds(&rule, "alan");
    let address = at(alan.left + 8.0 * 10.0 + 2.0, alan.top + 8.0);
    long_press(&rule, address);
    assert_eq!(field.selection(), TextRange::new(5, "yaz: ada@example.com".len()));
}

fn smart_selection_off_selects_the_word() {
    let _flags = Flags::set(false, false);
    let field = TextFieldState::new("yaz: ada@example.com");
    let f = field.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            BasicTextField(f.clone(), modifier = Modifier.width(300.dp()).test_tag("alan"), text_style = style());
        }),
        IntSize::new(400, 400),
    );
    rule.host().set_callbacks(Rc::new(ClipboardPlatform::default()));
    let alan = bounds(&rule, "alan");
    clicks(&rule, at(alan.left + 8.0 * 10.0 + 2.0, alan.top + 8.0), 2);
    let selection = field.selection();
    // (the word clicked, "example.com", not the address)
    assert_eq!(selection, TextRange::new(9, "yaz: ada@example.com".len()));
}

tests!(
    selection_container_menu_has_the_apps_items_filtered,
    text_fields_menus_and_an_apps_dropdown_provider,
    touch_selection_shows_the_platform_toolbar,
    touch_selection_shows_the_apps_items_in_the_platforms_floating_toolbar,
    the_platforms_text_actions_follow_the_texts_items,
    the_apps_leading_icons_show_in_the_platforms_toolbar,
    smart_selection_grows_to_the_entity,
    smart_selection_off_selects_the_word,
);
