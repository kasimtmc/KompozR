//! `Modifier.recompose_highlighter()`: a border that shows how often the composable emitting its layout ran, from
//! the android/snippets RecomposeHighlighter (the debugging aid Compose's docs give; the C++ Kompoz's
//! `rekompozHighlighter`): blue after one composition, green after two, then yellow turning red and thicker.

use super::{ContentDrawScope, DrawModifierNode};
use crate::modifier::{Modifier, ModifierNode, ModifierNodeElement, NodeCx};
use crate::node_capabilities;
use kompoz_graphics::{Color, Dp, Offset, Stroke, lerp_color};

impl Modifier {
    /// A border showing how many times the composable that emits this layout ran (android/snippets'
    /// `Modifier.recomposeHighlighter()`): 1 blue and thin, 2 green, then from yellow to red as they near 100, up to
    /// 6 dp thick (at most half the smaller side). Counted by the layout node itself, so reading it causes no
    /// composition; a recomposition of the emitting scope redraws it.
    pub fn recompose_highlighter(self) -> Modifier {
        self.then_element(RecomposeHighlighterElement)
    }
}

/// Never equal to the last one: the emitting scope's recomposition updates the node, which redraws its border with
/// the new count (the layout's own counter; nothing else is changed by it).
struct RecomposeHighlighterElement;

impl PartialEq for RecomposeHighlighterElement {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

impl ModifierNodeElement for RecomposeHighlighterElement {
    type Node = RecomposeHighlighterNode;
    fn create(&self) -> RecomposeHighlighterNode {
        RecomposeHighlighterNode { cx: None }
    }
    fn update(&self, node: &mut RecomposeHighlighterNode) {
        if let Some(cx) = &node.cx {
            cx.invalidate_draw();
        }
    }
    fn name(&self) -> &'static str {
        "recomposeHighlighter"
    }
}

/// The highlighter's node: it draws the content, then the border of its layout's composition count.
pub struct RecomposeHighlighterNode {
    cx: Option<NodeCx>,
}

impl ModifierNode for RecomposeHighlighterNode {
    node_capabilities!(draw);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.cx = Some(cx.clone());
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.cx = None;
    }
}

/// The border's color and width (dp) after `n` compositions (the snippet's).
pub(crate) fn highlight_of(n: u32, min_side_dp: f32) -> (Color, f32) {
    let color = match n {
        1 => Color::from_argb(0xFF00_00FF),
        2 => Color::from_argb(0xFF00_FF00),
        _ => lerp_color(
            Color::new(1.0, 1.0, 0.0, 0.8),
            Color::new(1.0, 0.0, 0.0, 0.5),
            ((n - 1) as f32 / 100.0).min(1.0),
        ),
    };
    let width = if n == 1 { 0.5 } else { (n as f32).min(6.0).min(min_side_dp / 2.0) };
    (color, width)
}

impl DrawModifierNode for RecomposeHighlighterNode {
    fn draw(&mut self, scope: &mut ContentDrawScope) {
        scope.draw_content();
        let n = self.cx.as_ref().and_then(|cx| cx.layout_node()).map_or(0, |node| node.compositions());
        let size = scope.size();
        if n == 0 || size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let density = scope.density();
        let px = density.to_px(Dp(1.0));
        let (color, width) = highlight_of(n, size.width.min(size.height) / px);
        let stroke = Stroke::new(width * px, Stroke::DefaultMiter, Stroke::DefaultCap, Stroke::DefaultJoin, None);
        scope.draw_rect_with(color, Offset::Zero, size, 1.0, stroke.into(), None, super::DefaultBlendMode);
    }
}
