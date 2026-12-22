//! The nodes of a window that aren't covered (Compose's Android `getAllUncoveredSemanticsNodesToIntObjectMap`): a
//! node all drawn over by the siblings above it (and what is in them) is left out, the rest kept with the part of
//! their touch bounds nothing above covers. What Android's accessibility and content capture are told; Compose
//! Desktop's and the web's accessibility don't leave covered nodes out.

use super::node::SemanticsNode;
use kompoz_graphics::IntRect;
use std::collections::HashMap;

/// An area of whole pixels (Compose's SemanticsRegion, Android's `Region`): rectangles that don't overlap.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Region {
    rects: Vec<IntRect>,
}

impl Region {
    /// The area of `rect` only (none if it is empty).
    pub(crate) fn set(&mut self, rect: IntRect) {
        self.rects.clear();
        if !rect.is_empty() {
            self.rects.push(rect);
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    /// The box around it (all zeros where it is empty, as Android's).
    pub(crate) fn bounds(&self) -> IntRect {
        let mut it = self.rects.iter();
        let Some(first) = it.next() else { return IntRect::Zero };
        it.fold(*first, |b, r| {
            IntRect::new(b.left.min(r.left), b.top.min(r.top), b.right.max(r.right), b.bottom.max(r.bottom))
        })
    }

    /// Cut to what it shares with `other`; whether something is left.
    pub(crate) fn intersect(&mut self, other: &Region) -> bool {
        let mut out = Vec::new();
        for a in &self.rects {
            for b in &other.rects {
                let r = a.intersect(*b);
                if !r.is_empty() {
                    out.push(r);
                }
            }
        }
        self.rects = out;
        !self.is_empty()
    }

    /// `rect` taken out of it; whether something is left.
    pub(crate) fn difference(&mut self, rect: IntRect) -> bool {
        if rect.is_empty() {
            return !self.is_empty();
        }
        let mut out = Vec::with_capacity(self.rects.len());
        for a in self.rects.drain(..) {
            let cut = a.intersect(rect);
            if cut.is_empty() {
                out.push(a);
                continue;
            }
            // What is above the cut, below it, then left and right of it between the two.
            let pieces = [
                IntRect::new(a.left, a.top, a.right, cut.top),
                IntRect::new(a.left, cut.bottom, a.right, a.bottom),
                IntRect::new(a.left, cut.top, cut.left, cut.bottom),
                IntRect::new(cut.right, cut.top, a.right, cut.bottom),
            ];
            out.extend(pieces.into_iter().filter(|p| !p.is_empty()));
        }
        self.rects = out;
        !self.is_empty()
    }
}

impl SemanticsNode {
    /// The nodes of the unmerged tree below this window's root (it, taken as the root of its window, included) that
    /// show (Compose's Android `getAllUncoveredSemanticsNodesToIntObjectMap`), by id, each with the part of its
    /// touch bounds in the root (rounded to whole pixels) that nothing drawn over it covers (the box around it).
    ///
    /// Each node's children are looked at from the one drawn last (on top, `z_index` counted) to the first; a
    /// node that tells accessibility something (Compose's `isImportantForAccessibility`: not hidden nor transparent,
    /// merging its descendants or with a property important for accessibility — a click, a text, a container…)
    /// covers its touch bounds for the nodes looked at after it (its siblings below it, and what is in them). A node
    /// whose touch bounds have nothing uncovered left is left out, and everything in it; so is one not placed. A
    /// node that tells nothing (a plain `Box`, a background) covers nothing. A fake node (a merging node's role or
    /// description) is kept with its parent's bounds while anything is uncovered.
    pub fn uncovered_nodes(&self) -> HashMap<u64, IntRect> {
        let mut nodes = HashMap::new();
        let root = SemanticsNode::of(self.layout_node().clone(), false);
        if !root.is_placed() || !root.layout_node().is_attached() {
            return nodes;
        }
        let mut unaccounted = Region::default();
        unaccounted.set(root.bounds_in_root().round_to_int_rect());
        visit(&root, root.id(), &mut Region::default(), &mut unaccounted, &mut nodes);
        nodes
    }
}

fn visit(
    node: &SemanticsNode,
    root: u64,
    region: &mut Region,
    unaccounted: &mut Region,
    nodes: &mut HashMap<u64, IntRect>,
) {
    if node.is_fake() {
        // (A fake node has no bounds of its own: its parent's, Compose's `addFakeNode`.)
        if !unaccounted.is_empty() {
            let parent = node.parent().filter(|p| p.is_placed());
            let bounds = parent.map_or(IntRect::new(0, 0, 10, 10), |p| p.bounds_in_root().round_to_int_rect());
            nodes.insert(node.id(), bounds);
        }
        return;
    }
    let is_root = node.id() == root;
    if (unaccounted.is_empty() && !is_root) || !node.is_placed() || !node.layout_node().is_attached() {
        return;
    }
    let touch_bounds = node.touch_bounds_in_root().round_to_int_rect();
    region.set(touch_bounds);
    if region.intersect(unaccounted) {
        nodes.insert(node.id(), region.bounds());
        for child in node.replaced_children().iter().rev() {
            visit(child, root, region, unaccounted, nodes);
        }
        if node.is_important_for_accessibility() {
            unaccounted.difference(touch_bounds);
        }
    } else if is_root {
        // (The root is always told, even with no size.)
        nodes.insert(node.id(), region.bounds());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(r: IntRect) -> Region {
        let mut out = Region::default();
        out.set(r);
        out
    }

    #[test]
    fn a_rectangle_taken_out_of_its_middle_leaves_the_frame_around_it() {
        let mut r = region(IntRect::new(0, 0, 100, 100));
        assert!(r.difference(IntRect::new(25, 25, 75, 75)));
        assert_eq!(r.rects.len(), 4);
        assert_eq!(r.rects.iter().map(|p| p.width() * p.height()).sum::<i32>(), 100 * 100 - 50 * 50);
        assert_eq!(r.bounds(), IntRect::new(0, 0, 100, 100));
        // What is left meets a rectangle inside the hole nowhere, one across the frame in its parts.
        let mut inside = region(IntRect::new(30, 30, 70, 70));
        assert!(!inside.intersect(&r));
        assert_eq!(inside.bounds(), IntRect::Zero);
        let mut across = region(IntRect::new(10, 40, 90, 60));
        assert!(across.intersect(&r));
        assert_eq!(across.bounds(), IntRect::new(10, 40, 90, 60));
    }

    #[test]
    fn a_region_all_taken_out_is_empty() {
        let mut r = region(IntRect::new(0, 0, 10, 10));
        assert!(r.difference(IntRect::new(0, 0, 10, 5)));
        assert_eq!(r.bounds(), IntRect::new(0, 5, 10, 10));
        assert!(!r.difference(IntRect::new(-5, 0, 20, 20)));
        assert!(r.is_empty());
        assert!(region(IntRect::new(5, 5, 5, 9)).is_empty());
    }
}
