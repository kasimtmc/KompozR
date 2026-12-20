//! (stage 19, KompozR's own) What a content needs at least: its intrinsic sizes asked for a window's minimum
//! (kompoz-scaling's `SmoothScaling`), where Compose's rules would panic or overstate it, and what its laid-out tree
//! shows of it. Inside [`with_content_needs`]:
//!
//! - a SubcomposeLayout (lazy lists, `BoxWithConstraints`, Scaffold) answers with its composed children's sizes, as a
//!   box would, instead of panicking (Compose's `NoIntrinsicsMessage`): what it has composed now is what it shows;
//! - a scroller needs nothing along the axis it scrolls ([`content_needs_scroll_axis`]): it can be as short as you
//!   like, its content scrolls;
//! - a default minimum size (`defaultMinSize`) needs nothing where words may wrap: it yields to its parent; so does
//!   an "at least" bound (`widthIn(min = …)`, a search bar's 360 dp);
//! - a required size (`requiredWidth`, `requiredSize`) makes no room in its parent, as in its layout, where it
//!   overflows a narrower one: its content's need is its need (one following the window would else make the window's
//!   least size grow with the window);
//! - its width comes first, its height at that width: a column asks each child's least width with all the height it
//!   wants (Compose's asks it at its max intrinsic height, where a flow row's items all go in one row), and a lazy
//!   list asks its items as a scroller asks its content;
//! - a picture (`Painter::is_picture`: a bitmap, a decoded image) needs no room of its own: it scales; an icon's
//!   vector keeps its size;
//! - a text field needs no width for its text, which it scrolls;
//! - a button group needs its overflow indicator's width: every item can go into its menu;
//! - what a layout writes as it measures for an intrinsic size is discarded (a mutable snapshot never applied): the
//!   question changes nothing the real layout reads.
//!
//! [`with_unwrapped_labels`] asks the same with labels kept whole (stage 19, WP-N2): a text whose one line is at most
//! a readable line long ([`content_needs_label_limit`]: that many characters, and no wider than that many of its
//! style's "0") needs its whole line, not its longest word — the width under which it would wrap to a second line or
//! be cut; a longer text is a paragraph, made to wrap, and needs its longest word. A default minimum size counts
//! there (a window's least width keeps it). What two or more weighted children of a row hold wraps in their shares
//! (kompoz-foundation's row: the room is the row's, divided by the weights); a sole weighted child keeps its labels.
//!
//! [`layout_needs`] reads the laid-out tree under a layout for what intrinsic sizes can't tell: how much taller its
//! window must be for the content of each scroller that could fit on the screen to show whole, without scrolling,
//! and for nothing floating over it (a floating action button) to cover any of it. The layouts say what they are by
//! [`set_content_role`].
//!
//! Outside them every layout answers as Compose's does.

use crate::layout::LayoutCoordinates;
use crate::modifier::NodeKind;
use crate::node::LayoutNode;
use crate::unit::Constraints;
use kompoz_graphics::Rect;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

kompoz_runtime::tls::thread_local! {
    static ASKING: Cell<u32> = const { Cell::new(0) };
    /// While labels are asked unwrapped: how many characters a readable line holds (0: words may wrap).
    static LABEL_LIMIT: Cell<u32> = const { Cell::new(0) };
    static ROLES: RefCell<HashMap<u64, ContentRole>> = RefCell::new(HashMap::new());
    /// The intrinsic sizes asked while a content's needs are (by node, kind, size given and label limit): each
    /// asked once, however many layouts around it ask again (a row of weights, a text field, nested intrinsics
    /// would ask a deep tree's leaves exponentially often). Emptied as the outermost asking ends.
    static MEMO: RefCell<HashMap<(usize, u8, i32, u32), i32>> = RefCell::new(HashMap::new());
}

/// `f` run with intrinsic sizes asked as a content's needs (see the module): what a window's minimum size is worked
/// out from.
#[doc(hidden)]
pub fn with_content_needs<R>(f: impl FnOnce() -> R) -> R {
    struct Leave;
    impl Drop for Leave {
        fn drop(&mut self) {
            if ASKING.with(|a| a.replace(a.get() - 1)) == 1 {
                MEMO.with(|m| m.borrow_mut().clear());
            }
        }
    }
    let outermost = ASKING.with(|a| a.replace(a.get() + 1)) == 0;
    let _leave = Leave;
    // (a question that leaves no trace: what a layout writes as it measures for an intrinsic size — a tab row's
    // positions, a slider's width, a text field's layout at another width — is discarded, so the real layout
    // never reads it, nor is measured again because of it)
    // (nor are its reads observed: what changes the answer measures the node it changes again, which tells its
    // intrinsics' user — the structural way, as Compose's intrinsics)
    if outermost {
        kompoz_runtime::without_read_observation(|| kompoz_runtime::Snapshot::with_writes_discarded(f))
    } else {
        f()
    }
}

/// `f` run as [`with_content_needs`], a text of at most `characters` of its style's "0" on one line needing all of
/// that line (a label kept whole); a longer one its longest word (a paragraph). `characters` 0: every text its
/// longest word.
#[doc(hidden)]
pub fn with_unwrapped_labels<R>(characters: u32, f: impl FnOnce() -> R) -> R {
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            LABEL_LIMIT.with(|l| l.set(self.0));
        }
    }
    let _restore = Restore(LABEL_LIMIT.with(|l| l.replace(characters)));
    with_content_needs(f)
}

/// A layout node's intrinsic size (`node`: its address, `kind`: which of the four, `size`: the size given), asked
/// once while a content's needs are ([`with_content_needs`]: the layout doesn't change meanwhile); else `f`'s.
pub(crate) fn content_needs_intrinsic(node: usize, kind: u8, size: i32, f: impl FnOnce() -> i32) -> i32 {
    if !asking_content_needs() {
        return f();
    }
    let key = (node, kind, size, LABEL_LIMIT.with(Cell::get));
    if let Some(v) = MEMO.with(|m| m.borrow().get(&key).copied()) {
        return v;
    }
    let v = f();
    MEMO.with(|m| m.borrow_mut().insert(key, v));
    v
}

/// What a layout measured for an intrinsic size (by Compose's default: measured with its children answering with
/// theirs) is given as its unbounded side: Compose's infinity.
pub(crate) fn content_needs_unbounded() -> i32 {
    Constraints::Infinity
}

/// A size measured for an intrinsic size: while a content's needs are asked, none where it took all of an unbounded
/// side (a layout that takes all it is given — a bar, an app bar, one written for bounded constraints alone — and
/// whose size was held within range, [`content_needs_size`], where Compose's would be out of range).
pub(crate) fn content_needs_measured(size: i32) -> i32 {
    if asking_content_needs() && size >= ContentNeedsHuge { 0 } else { size }
}

/// A measured size out of range (over 2^24 - 1 px: one taking all of an unbounded side) while a content's needs are
/// asked: held at the range's end (it then needs nothing, [`content_needs_measured`]); else none (Compose's error).
pub(crate) fn content_needs_size(size: i32) -> Option<i32> {
    (size > 0xFF_FFFF && asking_content_needs()).then_some(0xFF_FFFF)
}

/// What a measured size counts as all of an unbounded side from (half the range: whatever paddings it got).
const ContentNeedsHuge: i32 = 1 << 23;

/// Whether intrinsic sizes are being asked as a content's needs ([`with_content_needs`]).
#[doc(hidden)]
pub fn asking_content_needs() -> bool {
    ASKING.with(|a| a.get() > 0)
}

/// While labels are asked unwrapped ([`with_unwrapped_labels`]), how many characters a text's one line may hold (and
/// how many of its style's "0" it may be wide) and still be a label kept whole (none otherwise).
#[doc(hidden)]
pub fn content_needs_label_limit() -> Option<u32> {
    if !asking_content_needs() {
        return None;
    }
    let limit = LABEL_LIMIT.with(Cell::get);
    (limit > 0).then_some(limit)
}

/// A text's min intrinsic width as a content's needs: its whole line (`max`, px) where it is a label — its longest
/// line (`text`'s, by its line breaks) at most `limit` characters, and at most `limit` of `zero` px (its style's
/// "0") wide — while labels are asked unwrapped; else its longest word (`min`). A text of more characters is a
/// paragraph however narrow its letters are (a proportional font's average letter is narrower than its "0": a line
/// of 90 of them can be under 75 "0" wide): kept whole, it would need a line longer than a readable one — and in a
/// row's weighted share, that line times the row's weights.
#[doc(hidden)]
pub fn content_needs_text_width(min: i32, max: i32, text: &str, zero: impl FnOnce() -> f32) -> i32 {
    match content_needs_label_limit() {
        Some(limit)
            if max > min
                && text.lines().map(|l| l.chars().count()).max().unwrap_or(0) <= limit as usize
                && max as f32 <= limit as f32 * zero() =>
        {
            max
        }
        _ => min,
    }
}

/// A scroller's min intrinsic size along the axis it scrolls while a content's needs are asked: none (else what its
/// content needs, `child`).
#[doc(hidden)]
pub fn content_needs_scroll_axis(child: impl FnOnce() -> i32) -> i32 {
    if asking_content_needs() { 0 } else { child() }
}

// ---------------------------------------------------------------------------------------------------------------
// What the laid-out tree shows

/// What a layout is to [`layout_needs`] (set by the modifier or the layout that makes it so).
#[doc(hidden)]
#[derive(Clone)]
pub enum ContentRole {
    /// A scroller (`vertical` or across): its viewport's coordinates and how far its content is scrolled (px) now,
    /// none while it isn't placed. Its content is what is in its layout.
    Scroller { vertical: bool, viewport: Rc<dyn Fn() -> Option<(LayoutCoordinates, f32)>> },
    /// What scrolls by its nature (a lazy list: its items are composed as they scroll in): it needs nothing more.
    ScrollsByNature,
    /// What floats over the content, anchored to the window's bottom (a floating action button): none of the
    /// content of the scrollers shown whole may be under it.
    Floating,
    /// A navigation component at the window's start or along its bottom (a navigation suite's): the room it takes.
    Navigation,
}

/// `node` is `role` to [`layout_needs`] (none: nothing particular). The modifier node or layout that sets it takes
/// it back as it leaves.
#[doc(hidden)]
pub fn set_content_role(node: &LayoutNode, role: Option<ContentRole>) {
    let id = node.id();
    ROLES.with(|r| match role {
        Some(role) => {
            r.borrow_mut().insert(id, role);
        }
        None => {
            r.borrow_mut().remove(&id);
        }
    });
}

/// A layout's fixed role to [`layout_needs`], as a modifier: what scrolls by its nature, floats or is a navigation
/// component (a scroller's comes from its scroll modifier).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixedContentRole {
    ScrollsByNature,
    Floating,
    Navigation,
}

impl crate::Modifier {
    /// Its layout is `role` to a window's minimum ([`layout_needs`]; KompozR's own, hidden from Kotlin).
    #[doc(hidden)]
    pub fn content_role(self, role: FixedContentRole) -> crate::Modifier {
        self.then_element(ContentRoleElement(role))
    }
}

#[derive(PartialEq)]
struct ContentRoleElement(FixedContentRole);

impl crate::ModifierNodeElement for ContentRoleElement {
    type Node = ContentRoleNode;
    fn create(&self) -> ContentRoleNode {
        ContentRoleNode(self.0, None)
    }
    fn update(&self, node: &mut ContentRoleNode) {
        if node.0 != self.0 {
            node.0 = self.0;
            if let Some(n) = node.1.as_ref().and_then(|h| h.cx()).and_then(|cx| cx.layout_node()) {
                set_content_role(&n, Some(node.role()));
            }
        }
    }
    fn name(&self) -> &'static str {
        "contentRole"
    }
}

struct ContentRoleNode(FixedContentRole, Option<crate::modifier::NodeHandle>);

impl ContentRoleNode {
    fn role(&self) -> ContentRole {
        match self.0 {
            FixedContentRole::ScrollsByNature => ContentRole::ScrollsByNature,
            FixedContentRole::Floating => ContentRole::Floating,
            FixedContentRole::Navigation => ContentRole::Navigation,
        }
    }
}

impl crate::ModifierNode for ContentRoleNode {
    fn on_attach(&mut self, cx: &crate::modifier::NodeCx) {
        self.1 = Some(cx.handle());
        if let Some(n) = cx.layout_node() {
            set_content_role(&n, Some(self.role()));
        }
    }

    fn on_detach(&mut self, cx: &crate::modifier::NodeCx) {
        self.1 = None;
        if let Some(n) = cx.layout_node() {
            set_content_role(&n, None);
        }
    }
}

/// Whether `node` scrolls by its nature (a lazy layout, [`ContentRole::ScrollsByNature`]).
pub(crate) fn scrolls_by_nature(node: &LayoutNode) -> bool {
    matches!(role_of(node), Some(ContentRole::ScrollsByNature))
}

fn role_of(node: &LayoutNode) -> Option<ContentRole> {
    if ROLES.with(|r| r.borrow().is_empty()) {
        return None;
    }
    ROLES.with(|r| r.borrow().get(&node.id()).cloned())
}

/// What a layout's laid-out tree needs of its window beyond what intrinsic sizes say ([`layout_needs`]), px.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutNeeds {
    /// How much taller the layout must be (negative: how much shorter it may be) for the content of each scroller
    /// that fits under `max_height` to show whole at its scroll's start, and for nothing floating to cover any of
    /// it; none where it has no such content.
    pub extra_height: Option<f32>,
    /// The room a navigation component takes in it: its width at its start, its height along its bottom.
    pub navigation_start: f32,
    pub navigation_bottom: f32,
}

/// What `root`'s laid-out tree needs (see [`LayoutNeeds`]): the content of each vertical scroller under it, as if it
/// were scrolled to its start — what draws in it (its leaves that draw: texts, icons, controls; not a card's surface
/// or an empty padding at its end) — must reach no lower than its viewport's bottom, and no floating layout may
/// cover any of it; a scroller whose content would make the layout taller than `max_height` (px) scrolls by its
/// nature, as lazy lists do, and needs nothing. Content outside scrollers isn't read: its intrinsic size says what
/// it needs. A walk of the tree, no measuring: cheap next to a layout pass.
#[doc(hidden)]
pub fn layout_needs(root: &LayoutNode, max_height: Option<f32>) -> LayoutNeeds {
    let mut needs = LayoutNeeds::default();
    if !root.is_placed() && root.parent().is_some() {
        return needs;
    }
    let base = root.coordinates();
    let size = base.size();
    let mut walk = Walk {
        base: base.clone(),
        height: size.height as f32,
        max_height: max_height.unwrap_or(f32::INFINITY),
        shown: Vec::new(),
        floating: Vec::new(),
        extra: None,
        navigation: None,
    };
    for child in root.children() {
        walk.visit(&child, 0.0, None);
    }
    for f in &walk.floating {
        for l in &walk.shown {
            if l.left < f.right && l.right > f.left {
                raise(&mut walk.extra, l.bottom - f.top);
            }
        }
    }
    needs.extra_height = walk.extra;
    if let Some(n) = walk.navigation {
        let (w, h) = (size.width as f32, size.height as f32);
        // Along the bottom: as wide as the layout, ending at its bottom; else at its start.
        if n.width() >= w * 0.5 && (n.bottom - h).abs() <= 1.0 {
            needs.navigation_bottom = n.height();
        } else {
            needs.navigation_start = n.width();
        }
    }
    needs
}

fn raise(extra: &mut Option<f32>, by: f32) {
    *extra = Some(extra.map_or(by, |e| e.max(by)));
}

struct Walk {
    base: LayoutCoordinates,
    height: f32,
    max_height: f32,
    /// What draws in the scrollers shown whole, as if they were at their start (the base's coordinates).
    shown: Vec<Rect>,
    floating: Vec<Rect>,
    extra: Option<f32>,
    navigation: Option<Rect>,
}

impl Walk {
    fn bounds(&self, node: &LayoutNode) -> Rect {
        self.base.local_bounding_box_of(&node.coordinates(), false)
    }

    /// `node` and what is in it, `shift` px down to where it would be with the scrollers it is in at their starts;
    /// `shown`: the list its drawing leaves go to (in a scroller), none outside scrollers.
    fn visit(&mut self, node: &Rc<LayoutNode>, shift: f32, shown: Option<&mut Vec<Rect>>) {
        if !node.is_placed() || node.is_deactivated() {
            return;
        }
        match role_of(node) {
            Some(ContentRole::ScrollsByNature) => return,
            Some(ContentRole::Floating) => {
                let b = self.bounds(node);
                self.floating.push(b);
                return;
            }
            // (the app's own: outside scrollers, the outermost; a navigation shown in a screen is its content)
            Some(ContentRole::Navigation) if shown.is_none() && self.navigation.is_none() => {
                let b = self.bounds(node);
                if b.width() > 0.0 && b.height() > 0.0 {
                    self.navigation = Some(b);
                }
            }
            Some(ContentRole::Scroller { vertical: true, viewport }) => {
                let Some((coords, offset)) = viewport() else { return };
                let port = self.base.local_bounding_box_of(&coords, false).translate_by(0.0, shift);
                let mut leaves = Vec::new();
                for child in node.children() {
                    self.visit(&child, shift + offset, Some(&mut leaves));
                }
                let Some(bottom) = leaves.iter().map(|l| l.bottom).reduce(f32::max) else { return };
                let extra = bottom - port.bottom;
                // (what would make the layout taller than the screen allows scrolls by its nature)
                if self.height + extra > self.max_height {
                    return;
                }
                raise(&mut self.extra, extra);
                match shown {
                    Some(outer) => outer.extend(leaves),
                    None => self.shown.extend(leaves),
                }
                return;
            }
            _ => {}
        }
        let children = node.children();
        if children.is_empty() {
            if let Some(shown) = shown
                && node.has_kind(NodeKind::Draw)
            {
                let b = self.bounds(node).translate_by(0.0, shift);
                if b.width() > 0.0 && b.height() > 0.0 {
                    shown.push(b);
                }
            }
            return;
        }
        match shown {
            Some(shown) => {
                for child in children {
                    self.visit(&child, shift, Some(shown));
                }
            }
            None => {
                for child in children {
                    self.visit(&child, shift, None);
                }
            }
        }
    }
}

/// Runs `f` once the layout pass `node` is laid out in has ended (every layout placed; Compose's
/// `Owner.registerOnLayoutCompletedListener`): at once where `node` is in no host.
#[doc(hidden)]
pub fn after_layout(node: &LayoutNode, f: impl FnOnce() + 'static) {
    match node.owner() {
        Some(owner) => owner.register_on_layout_completed(Box::new(f)),
        None => f(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_and_left_on_unwind() {
        assert!(!asking_content_needs());
        with_content_needs(|| {
            assert!(asking_content_needs());
            with_content_needs(|| assert!(asking_content_needs()));
            assert!(asking_content_needs());
            assert_eq!(content_needs_scroll_axis(|| 5), 0);
        });
        assert!(!asking_content_needs());
        assert_eq!(content_needs_scroll_axis(|| 5), 5);
    }

    #[test]
    fn labels_need_their_line_paragraphs_their_longest_word() {
        // (outside: Compose's, the longest word)
        let label = "twenty characters ok";
        assert_eq!(content_needs_text_width(40, 200, label, || 10.0), 40);
        with_content_needs(|| assert_eq!(content_needs_text_width(40, 200, label, || 10.0), 40));
        with_unwrapped_labels(20, || {
            assert_eq!(content_needs_label_limit(), Some(20));
            // (20 "0"s of 10 px: a line of 200 px is a label, 201 a paragraph)
            assert_eq!(content_needs_text_width(40, 200, label, || 10.0), 200);
            assert_eq!(content_needs_text_width(40, 201, label, || 10.0), 40);
            // (more than 20 characters is a paragraph, however narrow; its lines counted apart)
            assert_eq!(content_needs_text_width(40, 150, "twenty-one characters", || 10.0), 40);
            assert_eq!(content_needs_text_width(40, 150, "twenty characters ok\nand another line", || 10.0), 150);
            with_unwrapped_labels(0, || assert_eq!(content_needs_text_width(40, 200, label, || 10.0), 40));
            assert_eq!(content_needs_label_limit(), Some(20));
        });
        assert_eq!(content_needs_label_limit(), None);
    }
}
