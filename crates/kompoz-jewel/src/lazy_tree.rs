//! Jewel's `LazyTree`: a tree's rows in a lazy column — the roots, and under each open node its children, depth
//! first — each its element's content after an arrow, indented by its depth.

use crate::state::{KeySet, TreeState, canonical, remember_tree_state};
use crate::tree::{Tree, TreeElement};
use kompoz_animation::{animate_float_as_state, tween};
use kompoz_foundation::lazy::LazyListScope;
use kompoz_foundation::lazy::layout::LazyKey;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, CornerSize, Dp, LayoutDirection, RoundedCornerShape, Shape};
use kompoz_material_icons_core::Icons;
use kompoz_material3::{MaterialTheme, VectorIcon};
use kompoz_runtime::{kompozable, mutable_state_of, named_args, remember};
use kompoz_ui::focus::{FocusRequester, FocusState};
use kompoz_ui::input::{AwaitPointerEventScope, Key, KeyEvent, KeyEventType, PointerEvent, PointerEventType};
use kompoz_ui::layout::GraphicsLayerScope;
use kompoz_ui::platform::LocalLayoutDirection;
use kompoz_ui::semantics::{CustomAccessibilityAction, SemanticsConfiguration};
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Modifier};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// What a click selects (Jewel's `SelectionMode`): nothing, one element, or several (Ctrl and Shift).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SelectionMode {
    None,
    Single,
    #[default]
    Multiple,
}

/// The tree's defaults (Jewel's lazy tree metrics).
pub struct LazyTreeDefaults;

impl LazyTreeDefaults {
    /// How far a row moves in per level of depth.
    pub const IndentSize: Dp = Dp(20.0);
}

/// The arrow before a row's content (a node's; a leaf's room is left empty).
const ARROW_WIDTH: Dp = Dp(24.0);

/// What a tree's handlers need, current as of its last composition.
struct Latest<T: 'static> {
    rows: Vec<TreeElement<T>>,
    state: TreeState,
    selection_mode: SelectionMode,
    indent_size: Dp,
    on_element_click: Option<Rc<dyn Fn(&TreeElement<T>)>>,
    on_element_double_click: Option<Rc<dyn Fn(&TreeElement<T>)>>,
    on_selection_change: Option<Rc<dyn Fn(Vec<TreeElement<T>>)>>,
    focus: FocusRequester,
}

/// The rows: the roots, and under each open node its children, depth first.
fn flatten<T: 'static>(elements: &[TreeElement<T>], open: &KeySet, out: &mut Vec<TreeElement<T>>) {
    for e in elements {
        out.push(e.clone());
        if e.is_node() && open.contains_key(&canonical(&e.id)) {
            flatten(&e.children(), open, out);
        }
    }
}

fn index_of<T: 'static>(rows: &[TreeElement<T>], key: &str) -> Option<usize> {
    rows.iter().position(|r| canonical(&r.id) == key)
}

/// Selects the row of `key` as a click with these keys held does, as the tree's selection mode allows; told to
/// `on_selection_change`.
fn select<T: 'static>(t: &Latest<T>, key: &str, ctrl: bool, shift: bool) {
    let d = &t.state.data;
    let mode = t.selection_mode;
    if mode == SelectionMode::None {
        return;
    }
    let entry = |i: usize| (canonical(&t.rows[i].id), t.rows[i].id.clone());
    let Some(at) = index_of(&t.rows, key) else { return };
    let mut selected = KeySet::new();
    let lead_known = d.lead.borrow().is_some();
    if mode == SelectionMode::Multiple && shift && lead_known {
        // The range from the anchor.
        let anchor = d.anchor.borrow().clone();
        let from = anchor.and_then(|a| index_of(&t.rows, &a)).unwrap_or(at);
        if ctrl {
            selected = d.selected.peek();
        }
        for i in from.min(at)..=from.max(at) {
            let (k, v) = entry(i);
            selected.insert(k, v);
        }
    } else if mode == SelectionMode::Multiple && ctrl {
        // One more, or one fewer.
        selected = d.selected.peek();
        if selected.remove(key).is_none() {
            let (k, v) = entry(at);
            selected.insert(k, v);
        }
        *d.anchor.borrow_mut() = Some(key.to_string());
    } else {
        let (k, v) = entry(at);
        selected.insert(k, v);
        *d.anchor.borrow_mut() = Some(key.to_string());
    }
    *d.lead.borrow_mut() = Some(key.to_string());
    if selected == d.selected.peek() {
        return;
    }
    t.state.set_selected(selected.clone());
    if let Some(f) = &t.on_selection_change {
        f(t.rows.iter().filter(|e| selected.contains_key(&canonical(&e.id))).cloned().collect());
    }
}

/// Brings row `index` into view.
fn reveal(state: &TreeState, index: usize) {
    use kompoz_foundation::gestures::ScrollableState as _;
    let list = state.lazy_list_state();
    let info = list.layout_info();
    for item in info.visible_items_info() {
        if item.index() == index as i32 {
            let end = info.viewport_end_offset() - info.after_content_padding();
            if item.offset() < info.viewport_start_offset() {
                list.dispatch_raw_delta((item.offset() - info.viewport_start_offset()) as f32);
            } else if item.offset() + item.size() > end {
                list.dispatch_raw_delta((item.offset() + item.size() - end) as f32);
            }
            return;
        }
    }
    list.request_scroll_to_item(index as i32);
}

/// The tree's keys (it is focused as one): Up and Down move the selection (Shift extends it), Right opens a node or
/// goes to its first child, Left closes it or goes to its parent, Home and End, Enter is a double click, Ctrl+A
/// selects all.
fn tree_key<T: 'static>(latest: &RefCell<Latest<T>>, e: &KeyEvent) -> bool {
    if e.r#type != KeyEventType::KeyDown {
        return false;
    }
    let t = latest.borrow();
    let d = &t.state.data;
    if t.rows.is_empty() {
        return false;
    }
    let last = t.rows.len() - 1;
    let go = |index: usize| {
        let index = index.min(last);
        let extend = e.is_shift_pressed() && t.selection_mode == SelectionMode::Multiple;
        let anchor = d.anchor.borrow().clone();
        select(&t, &canonical(&t.rows[index].id), false, extend);
        if extend {
            *d.anchor.borrow_mut() = anchor;
        }
        reveal(&t.state, index);
        true
    };
    let lead = d.lead.borrow().clone();
    let Some(at) = lead.and_then(|l| index_of(&t.rows, &l)) else {
        // Nothing chosen yet: the first row (the last for End).
        return match e.key {
            Key::DirectionUp | Key::DirectionDown | Key::MoveHome => go(0),
            Key::MoveEnd => go(last),
            _ => false,
        };
    };
    let element = t.rows[at].clone();
    let key = canonical(&element.id);
    let open = element.is_node() && d.open.peek().contains_key(&key);
    match e.key {
        Key::DirectionUp => go(at.saturating_sub(1)),
        Key::DirectionDown => go(at + 1),
        Key::MoveHome => go(0),
        Key::MoveEnd => go(last),
        // (The way into the tree; right to left the arrows the user sees say it too.)
        Key::DirectionRight => {
            if element.is_node() && !open {
                t.state.toggle_canonical(&key, &element.id);
            } else if open && at < last && t.rows[at + 1].depth > element.depth {
                return go(at + 1);
            }
            true
        }
        Key::DirectionLeft => {
            if open {
                t.state.toggle_canonical(&key, &element.id);
            } else if let Some(parent) = element.parent()
                && let Some(i) = index_of(&t.rows, &canonical(&parent.id))
            {
                return go(i);
            }
            true
        }
        Key::Enter | Key::NumPadEnter => {
            if element.is_node() {
                t.state.toggle_canonical(&key, &element.id);
            }
            if let Some(f) = t.on_element_double_click.clone() {
                drop(t);
                f(&element);
            }
            true
        }
        Key::A if e.is_ctrl_pressed() && t.selection_mode == SelectionMode::Multiple => {
            let all: KeySet = t.rows.iter().map(|r| (canonical(&r.id), r.id.clone())).collect();
            if all != d.selected.peek() {
                t.state.set_selected(all);
                if let Some(f) = &t.on_selection_change {
                    f(t.rows.clone());
                }
            }
            true
        }
        _ => false,
    }
}

/// What the last press on a row held, when and where (a click there, on the arrow, opens or closes it).
#[derive(Clone, Copy, Default)]
struct Press {
    ctrl: bool,
    shift: bool,
    at: Option<i64>,
    x: f32,
    width: f32,
}

/// A tree's rows, composed as they come into view (Jewel's `LazyTree`): the roots, and under each open node its
/// children, each `node_content` of its element after an arrow that opens and closes it (a double click does too),
/// indented `indent_size` per level. A click selects a row (Ctrl adds one or takes it away, Shift a range, as
/// `selection_mode` allows; told to `on_selection_change`), and is told to `on_element_click`; a double click (or
/// Enter) to `on_element_double_click`. The tree takes the keyboard focus as one: Up and Down move the selection
/// (Shift extends it), Right opens a node or goes to its first child, Left closes it or goes to its parent, Home and
/// End, Ctrl+A selects all. To accessibility services each row says whether it is selected and open, with actions
/// that open and close it. Without a state, one of its own.
///
/// Kotlin: `LazyTree(tree: Tree<T>, modifier: Modifier = Modifier, treeState: TreeState = rememberTreeState(), selectionMode: SelectionMode = SelectionMode.Multiple, onElementClick: (Tree.Element<T>) -> Unit = {}, onElementDoubleClick: (Tree.Element<T>) -> Unit = {}, onSelectionChange: (List<Tree.Element<T>>) -> Unit = {}, indentSize: Dp = 20.dp, nodeContent: @Kompozable (Tree.Element<T>) -> Unit)`
#[allow(clippy::too_many_arguments)]
#[kompozable]
pub fn LazyTree<T: 'static>(
    tree: Tree<T>,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] tree_state: Option<TreeState>,
    #[default(SelectionMode::Multiple)] selection_mode: SelectionMode,
    #[default(None)] on_element_click: Option<Rc<dyn Fn(&TreeElement<T>)>>,
    #[default(None)] on_element_double_click: Option<Rc<dyn Fn(&TreeElement<T>)>>,
    #[default(None)] on_selection_change: Option<Rc<dyn Fn(Vec<TreeElement<T>>)>>,
    #[default(LazyTreeDefaults::IndentSize)] indent_size: Dp,
    node_content: impl Fn(&TreeElement<T>) + 'static,
) {
    let own = remember_tree_state();
    let state = tree_state.unwrap_or(own);
    let focus = remember(FocusRequester::new);
    let mut rows = Vec::new();
    flatten(&tree.roots(), &state.data.open.get(), &mut rows);
    let latest: Rc<RefCell<Latest<T>>> = remember(|| {
        Rc::new(RefCell::new(Latest {
            rows: Vec::new(),
            state: state.clone(),
            selection_mode,
            indent_size,
            on_element_click: None,
            on_element_double_click: None,
            on_selection_change: None,
            focus: focus.clone(),
        }))
    });
    *latest.borrow_mut() = Latest {
        rows: rows.clone(),
        state: state.clone(),
        selection_mode,
        indent_size,
        on_element_click,
        on_element_double_click,
        on_selection_change,
        focus: focus.clone(),
    };
    let focused = remember(|| mutable_state_of(false));
    let content: Rc<dyn Fn(&TreeElement<T>)> = Rc::new(node_content);
    let (keys, focus_seen) = (latest.clone(), focused.clone());
    let m = modifier
        .focus_requester(&focus)
        .on_focus_changed(move |f: FocusState| {
            if focus_seen.peek() != f.is_focused() {
                focus_seen.set(f.is_focused());
            }
        })
        .on_key_event(move |e: &KeyEvent| tree_key(&keys, e))
        .focusable();
    let rows = Rc::new(rows);
    let row = move |e: &TreeElement<T>| TreeRow(e.clone(), latest.clone(), content.clone(), focused.clone());
    let row: Rc<dyn Fn(&TreeElement<T>)> = Rc::new(row);
    named_args!(LazyColumn(
        modifier = m,
        state = Some(state.lazy_list_state()),
        content = move |s: &mut LazyListScope| {
            let row = row.clone();
            named_args!(s.items_list(
                rows.clone(),
                key = Some(
                    Rc::new(|e: &TreeElement<T>| e.id.clone()) as Rc<dyn for<'a> Fn(&'a TreeElement<T>) -> LazyKey>
                ),
                item_content = move |e: &TreeElement<T>| row(e),
            ));
        },
    ));
}

/// A row: the arrow (a node's) and the content, indented by depth; a click selects it, a second one soon after on
/// it is a double click (and opens or closes a node).
#[kompozable]
fn TreeRow<T: 'static>(
    element: TreeElement<T>,
    latest: Rc<RefCell<Latest<T>>>,
    content: Rc<dyn Fn(&TreeElement<T>)>,
    focused: kompoz_runtime::MutableState<bool>,
) {
    let (state, selection_mode, indent_size) = {
        let t = latest.borrow();
        (t.state.clone(), t.selection_mode, t.indent_size)
    };
    let d = state.data.clone();
    let key = canonical(&element.id);
    let selected = d.selected.get().contains_key(&key);
    let open = element.is_node() && d.open.get().contains_key(&key);
    let lead = focused.get() && d.lead.borrow().as_deref() == Some(key.as_str());
    let rtl = LocalLayoutDirection.current() == LayoutDirection::Rtl;
    let strings = LocalStrings.current();
    let density = kompoz_ui::platform::LocalDensity.current();
    let scheme = MaterialTheme::color_scheme();
    let turn =
        named_args!(animate_float_as_state(if open { 90.0 } else { 0.0 }, animation_spec = Arc::new(tween(150))));
    let press = remember(|| Rc::new(Cell::new(Press::default())));
    let shape: Arc<dyn Shape> = Arc::new(RoundedCornerShape(CornerSize::dp(Dp(8.0))));
    let background = if !selected {
        Color::Transparent
    } else if focused.get() {
        scheme.secondary_container
    } else {
        scheme.surface_container_highest
    };
    let semantics = {
        let (state, id, key) = (state.clone(), element.id.clone(), key.clone());
        let node = element.is_node();
        let description = if !node {
            None
        } else if open {
            Some(strings.expanded.clone())
        } else {
            Some(strings.collapsed.clone())
        };
        let action = if open { strings.collapse.clone() } else { strings.expand.clone() };
        move |c: &mut SemanticsConfiguration| {
            if let Some(description) = &description {
                c.set_state_description(description.clone());
            }
            if selection_mode != SelectionMode::None {
                c.set_selected(selected);
            }
            if node {
                let (state, id, key) = (state.clone(), id.clone(), key.clone());
                c.set_custom_actions(vec![CustomAccessibilityAction::new(action.clone(), move || {
                    state.toggle_canonical(&key, &id);
                    true
                })]);
            }
        }
    };
    let (pressed, clicked) = (press.clone(), press);
    let click = {
        let (latest, element, key) = (latest.clone(), element.clone(), key.clone());
        move || {
            let t = latest.borrow();
            let d = &t.state.data;
            let p = clicked.replace(Press::default());
            t.focus.request_focus();
            // On a node's arrow (the row's one target, so that the arrow, small, takes no touches from the name
            // beside it): opens or closes it.
            let arrow_start = density.to_px(t.indent_size) * element.depth as f32;
            let arrow_end = arrow_start + density.to_px(ARROW_WIDTH);
            let x = if rtl { p.width - p.x } else { p.x };
            if element.is_node() && p.at.is_some() && x >= arrow_start && x < arrow_end {
                t.state.toggle_canonical(&key, &element.id);
                return;
            }
            let at = p.at.unwrap_or(-1);
            let twice =
                at >= 0 && d.last_click.get() >= 0 && *d.last_clicked.borrow() == key && at - d.last_click.get() <= 300;
            d.last_click.set(if twice { -1 } else { at });
            *d.last_clicked.borrow_mut() = key.clone();
            select(&t, &key, p.ctrl, p.shift);
            let (on_click, on_double) = (t.on_element_click.clone(), t.on_element_double_click.clone());
            let state = t.state.clone();
            drop(t);
            if let Some(f) = on_click {
                f(&element);
            }
            if twice {
                if element.is_node() {
                    state.toggle_canonical(&key, &element.id);
                }
                if let Some(f) = on_double {
                    f(&element);
                }
            }
        }
    };
    let mut m = Modifier
        .animate_item()
        .fill_max_width()
        .height_in_with(Dp(32.0), Dp::Unspecified)
        .background(background, shape.clone())
        .on_pointer_event(PointerEventType::Press, move |s: &AwaitPointerEventScope, e: &PointerEvent| {
            // (Only noting what each press held, for the click.)
            if let Some(change) = e.changes.first() {
                pressed.set(Press {
                    ctrl: e.keyboard_modifiers.is_ctrl_pressed(),
                    shift: e.keyboard_modifiers.is_shift_pressed(),
                    at: Some(change.uptime_millis),
                    x: change.position.x,
                    width: s.size().width as f32,
                });
            }
        })
        .focus_properties(|p| p.can_focus = false)
        .clickable(click)
        .semantics_with(false, semantics);
    if lead {
        m = m.border(Dp(1.0), scheme.primary, shape);
    }
    let m = m.padding_sides_with(Dp(indent_size.0 * element.depth as f32), Dp(0.0), Dp(4.0), Dp(0.0));
    let tint = scheme.on_surface_variant;
    Row(
        modifier = m,
        vertical_alignment = Alignment::CenterVertically,
        content = || {
            let arrow = Modifier.size(ARROW_WIDTH);
            if element.is_node() {
                // The arrow opens and closes it (pointing the way the rows go: mirrored right to left).
                let turn = turn.clone();
                Box(
                    modifier = arrow,
                    content_alignment = Alignment::Center,
                    content = || {
                        let turn = turn.clone();
                        VectorIcon(
                            Icons::AutoMirrored::Filled::KeyboardArrowRight(),
                            None,
                            modifier =
                                Modifier.size(Dp(20.0)).graphics_layer_block(move |l: &mut GraphicsLayerScope| {
                                    // (while drawing: not composed again)
                                    l.rotation_z = if rtl { -turn.value() } else { turn.value() };
                                }),
                            tint = tint,
                        );
                    },
                );
            } else {
                Box(modifier = arrow);
            }
            content(&element);
        },
    );
}
