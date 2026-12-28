//! The order accessibility reads nodes in (Compose's SemanticsSort): nodes grouped in rows by their bounds in the
//! window, rows top to bottom, each row from the start, then by their traversal indexes; a traversal group's
//! descendants read together after it.

use super::node::SemanticsNode;
use super::properties::SemanticsProperties;
use kompoz_graphics::{LayoutDirection, Rect};
use std::cmp::Ordering;
use std::collections::HashMap;

impl SemanticsNode {
    /// The nodes of `list` and below, in reading order (Compose's `subtreeSortedByGeometryGrouping`): the visible
    /// traversal groups and screen-reader-focusable containers, each group's descendants right after it.
    pub fn subtree_sorted_by_geometry_grouping(
        &self,
        is_visible: &dyn Fn(&SemanticsNode) -> bool,
        is_focusable_container: &dyn Fn(&SemanticsNode) -> bool,
        list: Vec<SemanticsNode>,
    ) -> Vec<SemanticsNode> {
        let mut containers: HashMap<u64, Vec<SemanticsNode>> = HashMap::new();
        let mut geometry = Vec::new();
        for node in list {
            node.geometry_depth_first_search(&mut geometry, is_visible, is_focusable_container, &mut containers);
        }
        self.sort_by_geometry_groupings(geometry, is_focusable_container, &containers)
    }

    fn geometry_depth_first_search(
        &self,
        geometry: &mut Vec<SemanticsNode>,
        is_visible: &dyn Fn(&SemanticsNode) -> bool,
        is_focusable_container: &dyn Fn(&SemanticsNode) -> bool,
        containers: &mut HashMap<u64, Vec<SemanticsNode>>,
    ) {
        let is_group = self.unmerged_config().get_or_else(SemanticsProperties::IsTraversalGroup, || false);
        if (is_group || is_focusable_container(self)) && is_visible(self) {
            geometry.push(self.clone());
        }
        if is_group {
            let sorted = self.subtree_sorted_by_geometry_grouping(is_visible, is_focusable_container, self.children());
            containers.insert(self.id(), sorted);
        } else {
            for child in self.children() {
                child.geometry_depth_first_search(geometry, is_visible, is_focusable_container, containers);
            }
        }
    }

    /// `list` in reading order (Compose's `sortByGeometryGroupings`): grouped into rows of nodes whose vertical
    /// spans overlap, rows top to bottom, each row from its start (by the layout direction of this node), then a
    /// stable sort by traversal index; a container in `containers` followed by its sorted descendants (and left
    /// out itself unless it is screen-reader focusable).
    pub fn sort_by_geometry_groupings(
        &self,
        list: Vec<SemanticsNode>,
        is_focusable_container: &dyn Fn(&SemanticsNode) -> bool,
        containers: &HashMap<u64, Vec<SemanticsNode>>,
    ) -> Vec<SemanticsNode> {
        let rtl = self.layout_node().layout_direction() == LayoutDirection::Rtl;
        // Each node's bounds in the window worked out once, kept next to it for the grouping and the comparisons
        // (Compose works them out again in every comparison, a TODO of its SemanticsSort).
        let placed = list.into_iter().map(|node| {
            let bounds = node.bounds_in_window();
            (node, bounds)
        });
        let mut out = order_by_geometry(placed, rtl, &|a, b| z_order(a, b).then(a.id().cmp(&b.id())));
        out.sort_by(|a, b| cmp_f32(traversal_index(a), traversal_index(b)));
        let mut i = 0;
        while i < out.len() {
            if let Some(children) = containers.get(&out[i].id()) {
                if is_focusable_container(&out[i]) {
                    i += 1;
                } else {
                    out.remove(i);
                }
                let n = children.len();
                for (k, c) in children.iter().enumerate() {
                    out.insert(i + k, c.clone());
                }
                i += n;
            } else {
                i += 1;
            }
        }
        out
    }
}

fn cmp_f32(a: f32, b: f32) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

fn traversal_index(n: &SemanticsNode) -> f32 {
    n.unmerged_config().get_or_else(SemanticsProperties::TraversalIndex, || 0.0)
}

/// `placed` (items and their bounds) grouped into rows of items whose vertical spans overlap (each item joining the
/// first row it overlaps, whose span narrows to the overlap), rows top to bottom, each row from its start (from the
/// right if `rtl`) by its items' bounds, then by `tie`: Compose's `sortByGeometryGroupings` before its sort by
/// traversal index, on bounds worked out once.
fn order_by_geometry<T>(
    placed: impl IntoIterator<Item = (T, Rect)>,
    rtl: bool,
    tie: &dyn Fn(&T, &T) -> Ordering,
) -> Vec<T> {
    let mut rows: Vec<(Rect, Vec<(T, Rect)>)> = Vec::new();
    for (item, bounds) in placed {
        match rows.iter_mut().find(|(row, _)| overlaps(row, &bounds)) {
            Some((row, items)) => {
                *row = Rect::new(row.left.max(0.0), row.top.max(bounds.top), row.right, row.bottom.min(bounds.bottom));
                items.push((item, bounds));
            }
            None => rows.push((bounds, vec![(item, bounds)])),
        }
    }
    rows.sort_by(|a, b| cmp_f32(a.0.top, b.0.top).then(cmp_f32(a.0.bottom, b.0.bottom)));
    let mut out = Vec::new();
    for (_, mut row) in rows {
        row.sort_by(|(a, ab), (b, bb)| {
            let bounds = if rtl { rtl_bounds(ab, bb) } else { ltr_bounds(ab, bb) };
            bounds.then_with(|| tie(a, b))
        });
        out.extend(row.into_iter().map(|(item, _)| item));
    }
    out
}

/// Whether an entry of `bounds` overlaps a row's span vertically (neither of them empty).
fn overlaps(row: &Rect, bounds: &Rect) -> bool {
    let entry_empty = bounds.top >= bounds.bottom;
    let row_empty = row.top >= row.bottom;
    !entry_empty && !row_empty && bounds.top.max(row.top) < bounds.bottom.min(row.bottom)
}

fn ltr_bounds(ab: &Rect, bb: &Rect) -> Ordering {
    cmp_f32(ab.left, bb.left)
        .then(cmp_f32(ab.top, bb.top))
        .then(cmp_f32(ab.bottom, bb.bottom))
        .then(cmp_f32(ab.right, bb.right))
}

fn rtl_bounds(ab: &Rect, bb: &Rect) -> Ordering {
    cmp_f32(bb.right, ab.right)
        .then(cmp_f32(ab.top, bb.top))
        .then(cmp_f32(ab.bottom, bb.bottom))
        .then(cmp_f32(bb.left, ab.left))
}

/// Compose's LayoutNode.ZComparator: by z-index, then by the order their parents placed them.
fn z_order(a: &SemanticsNode, b: &SemanticsNode) -> Ordering {
    let (a, b) = (a.layout_node(), b.layout_node());
    cmp_f32(a.z_index.get(), b.z_index.get()).then(a.place_order.get().cmp(&b.place_order.get()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        Rect::new(left, top, right, bottom)
    }

    #[test]
    fn items_group_in_rows_read_from_the_start_on_their_bounds_given_once() {
        let placed = vec![
            ("b", rect(50.0, 0.0, 90.0, 20.0)),
            ("c", rect(0.0, 30.0, 40.0, 50.0)),
            ("a", rect(0.0, 5.0, 40.0, 25.0)),
            ("d", rect(50.0, 30.0, 90.0, 50.0)),
            // The same bounds as "d": the tie decides.
            ("e", rect(50.0, 30.0, 90.0, 50.0)),
            // Empty: a row of its own, read by its top.
            ("z", rect(0.0, 26.0, 10.0, 26.0)),
        ];
        let ties = Cell::new(0);
        let tie = |a: &&str, b: &&str| {
            // Only equal bounds reach the tie.
            assert!(matches!((*a, *b), ("d", "e") | ("e", "d")), "{a} {b}");
            ties.set(ties.get() + 1);
            b.cmp(a)
        };
        assert_eq!(order_by_geometry(placed.clone(), false, &tie), ["a", "b", "z", "c", "e", "d"]);
        assert_eq!(order_by_geometry(placed, true, &tie), ["b", "a", "z", "e", "d", "c"]);
        assert!(ties.get() >= 2);
    }

    #[test]
    fn a_row_narrows_to_the_overlap_of_what_joined_it() {
        // "b" overlaps "a" (0..20 with 15..40) and the row narrows to 15..20; "c" (25..40) overlaps "b" but not
        // the narrowed row, so it starts its own.
        let placed = vec![
            ("a", rect(10.0, 0.0, 20.0, 20.0)),
            ("b", rect(0.0, 15.0, 5.0, 40.0)),
            ("c", rect(30.0, 25.0, 40.0, 40.0)),
        ];
        assert_eq!(order_by_geometry(placed, false, &|a: &&str, b: &&str| a.cmp(b)), ["b", "a", "c"]);
    }
}
