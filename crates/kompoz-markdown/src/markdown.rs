//! `Markdown` (mikepenz's composable): a document read by [`parser`](crate::parser) and drawn as Material's
//! composables — each block a Text, a Row, a Column of them —, its kinds of blocks drawn by the components given.

use crate::model::{
    BOLD, MarkdownColors, MarkdownComponent, MarkdownComponentModel, MarkdownComponents, MarkdownPadding,
    MarkdownTypography, default_typography, markdown_typography, themed_colors,
};
use crate::parser::{self, Block, BlockKind, Inline, InlineKind, TableAlign};
use kompoz_coil::AsyncImage;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, Dp, RoundedCornerShape, Shape, TextUnit, TextUnitType};
use kompoz_material3::{Checkbox, HorizontalDivider, Text};
use kompoz_runtime::{kompozable, kompozable_block, remember_keyed};
use kompoz_text::{
    AnnotatedString, AnnotatedStringBuilder, BaselineShift, FontFamily, FontStyle, FontWeight, LinkAnnotation,
    SpanStyle, TextAlign, TextDecoration, TextStyle,
};
use kompoz_ui::semantics::Role;
use kompoz_ui::state::ToggleableState;
use kompoz_ui::{Alignment, Modifier};
use std::rc::Rc;
use std::sync::Arc;

/// What the blocks are drawn with: the source, its looks, the components given.
pub struct MarkdownContext {
    content: String,
    colors: MarkdownColors,
    typography: MarkdownTypography,
    padding: MarkdownPadding,
    components: MarkdownComponents,
}

/// A style's color, the one given where it has none.
fn with_color(mut style: TextStyle, color: Color) -> TextStyle {
    if style.color.is_unspecified() && color.is_specified() {
        style.color = color;
    }
    style
}

fn em(v: f32) -> TextUnit {
    TextUnit::new(v, TextUnitType::Em)
}

fn rounded(dp: f32) -> Arc<dyn Shape> {
    Arc::new(RoundedCornerShape(Dp(dp)))
}

/// Inline HTML's common tags as styles (`<b>`, `<i>`, `<u>`, `<s>`, `<code>`, `<sup>`, `<sub>`, `<mark>`), `<br>`
/// a line.
fn html_inline(b: &mut AnnotatedStringBuilder, tag: &str, open: &mut Vec<String>, colors: &MarkdownColors) {
    let closing = tag.as_bytes().get(1) == Some(&b'/');
    let from = if closing { 2 } else { 1 };
    let name: String = tag
        .get(from..)
        .unwrap_or("")
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if name == "br" {
        b.append("\n");
        return;
    }
    let style = match name.as_str() {
        "b" | "strong" => SpanStyle { font_weight: Some(FontWeight::Bold), ..SpanStyle::Default },
        "i" | "em" => SpanStyle { font_style: Some(FontStyle::Italic), ..SpanStyle::Default },
        "u" | "ins" => SpanStyle { text_decoration: Some(TextDecoration::Underline), ..SpanStyle::Default },
        "s" | "del" | "strike" => {
            SpanStyle { text_decoration: Some(TextDecoration::LineThrough), ..SpanStyle::Default }
        }
        "code" | "kbd" => SpanStyle {
            font_family: Some(FontFamily::Monospace),
            background: colors.inline_code_background,
            ..SpanStyle::Default
        },
        "sup" => {
            SpanStyle { font_size: em(0.75), baseline_shift: Some(BaselineShift::Superscript), ..SpanStyle::Default }
        }
        "sub" => {
            SpanStyle { font_size: em(0.75), baseline_shift: Some(BaselineShift::Subscript), ..SpanStyle::Default }
        }
        "mark" => SpanStyle { background: Color::from_argb(0xFFFF_EB3B), ..SpanStyle::Default },
        _ => return,
    };
    if closing {
        let Some(at) = open.iter().rposition(|o| *o == name) else {
            return;
        };
        // (what was opened after it closes with it)
        while open.len() > at {
            b.pop();
            open.pop();
        }
        return;
    }
    b.push_style(style);
    open.push(name);
}

fn annotate(
    b: &mut AnnotatedStringBuilder,
    nodes: &[Inline],
    colors: &MarkdownColors,
    ty: &MarkdownTypography,
    open: &mut Vec<String>,
) {
    for n in nodes {
        match n.kind {
            InlineKind::Text => b.append(n.text.as_str()),
            InlineKind::SoftBreak => b.append(" "),
            InlineKind::HardBreak => b.append("\n"),
            InlineKind::Html => html_inline(b, &n.text, open, colors),
            InlineKind::Code => {
                let s = SpanStyle {
                    font_family: Some(FontFamily::Monospace),
                    font_size: ty.inline_code.font_size,
                    color: colors.inline_code_text,
                    background: colors.inline_code_background,
                    ..SpanStyle::Default
                };
                b.with_style(s, |b| b.append(n.text.as_str()));
            }
            InlineKind::Image => b.append(parser::plain_text(&n.children).as_str()),
            InlineKind::Link => {
                let link = LinkAnnotation::url_with(n.url.clone(), Some(ty.text_link.clone()), None);
                b.with_link(link, |b| annotate(b, &n.children, colors, ty, open));
            }
            InlineKind::Strong => {
                b.with_style(SpanStyle { font_weight: Some(FontWeight::Bold), ..SpanStyle::Default }, |b| {
                    annotate(b, &n.children, colors, ty, open)
                });
            }
            InlineKind::Emphasis => {
                b.with_style(SpanStyle { font_style: Some(FontStyle::Italic), ..SpanStyle::Default }, |b| {
                    annotate(b, &n.children, colors, ty, open)
                });
            }
            InlineKind::Strikethrough => {
                b.with_style(
                    SpanStyle { text_decoration: Some(TextDecoration::LineThrough), ..SpanStyle::Default },
                    |b| annotate(b, &n.children, colors, ty, open),
                );
            }
        }
    }
}

fn annotated(nodes: &[Inline], colors: &MarkdownColors, ty: &MarkdownTypography) -> AnnotatedString {
    let mut b = AnnotatedStringBuilder::new();
    let mut open = Vec::new();
    annotate(&mut b, nodes, colors, ty, &mut open);
    for _ in open {
        b.pop();
    }
    b.to_annotated_string()
}

/// Inlines as styled text (bold, italic, code, links, …), for a component's own Text, in the theme's colors and
/// typography.
#[kompozable]
pub fn build_markdown_annotated_string(inlines: &[Inline]) -> AnnotatedString {
    annotated(inlines, &themed_colors(MarkdownColors::default()), &default_typography())
}

/// A paragraph of images alone (white space between them): shown as images, not their alt texts.
fn images_only(nodes: &[Inline]) -> bool {
    let mut any = false;
    for n in nodes {
        match n.kind {
            InlineKind::Image => any = true,
            InlineKind::SoftBreak | InlineKind::HardBreak => {}
            InlineKind::Text if n.text.bytes().all(|b| b == b' ') => {}
            _ => return false,
        }
    }
    any
}

fn model_of(b: &Block, c: &Rc<MarkdownContext>) -> MarkdownComponentModel {
    MarkdownComponentModel {
        content: c.content.clone(),
        node: b.clone(),
        typography: c.typography.clone(),
        url: String::new(),
        alt: String::new(),
        context: Some(c.clone()),
    }
}

fn list_view(list: &Block, c: &Rc<MarkdownContext>, depth: usize, quoted: bool) {
    kompozable_block!({
        let t = &c.typography;
        Column(
            modifier = Modifier.fill_max_width().padding_sides_with(Dp(0.0), c.padding.list, Dp(0.0), c.padding.list),
            content = || {
                for (i, item) in list.children.iter().enumerate() {
                    Row(
                        modifier = Modifier.fill_max_width().padding_sides_with(
                            Dp(0.0),
                            c.padding.list_item_top,
                            Dp(0.0),
                            c.padding.list_item_bottom,
                        ),
                        horizontal_arrangement = Arrangement::spaced_by(Dp(6.0)),
                        vertical_alignment = Alignment::Top,
                        content = || {
                            if let Some(checked) = item.checked {
                                match &c.components.checkbox {
                                    Some(own) => own(&model_of(item, c)),
                                    // (not toggled from here, so no toggleable of its own: still a checkbox, checked or not, to
                                    // screen readers)
                                    None => Checkbox(
                                        checked,
                                        None,
                                        modifier = Modifier.size(Dp(24.0)).semantics(move |s| {
                                            s.set_role(Role::Checkbox);
                                            s.set_toggleable_state(ToggleableState::of(checked));
                                        }),
                                        enabled = false,
                                    ),
                                }
                            } else {
                                const BULLETS: [&str; 3] = ["•", "◦", "▪"];
                                let marker = if list.ordered {
                                    format!("{}{}", list.start + i as i32, list.marker)
                                } else {
                                    BULLETS[depth % 3].to_string()
                                };
                                let style = with_color(
                                    if list.ordered { t.ordered.clone() } else { t.bullet.clone() },
                                    c.colors.text,
                                );
                                Text(AnnotatedString::new(marker), style = style);
                            }
                            let spacing = if list.tight { Dp(2.0) } else { c.padding.block };
                            Column(
                                modifier = Modifier.weight(1.0),
                                vertical_arrangement = Arrangement::spaced_by(spacing),
                                content = || blocks(&item.children, c, depth + 1, quoted),
                            );
                        },
                    );
                }
            },
        );
    });
}

fn own_or(own: &Option<MarkdownComponent>, b: &Block, c: &Rc<MarkdownContext>) -> bool {
    kompozable_block!({
        match own {
            Some(own) => {
                own(&model_of(b, c));
                true
            }
            None => false,
        }
    })
}

fn block_view(b: &Block, c: &Rc<MarkdownContext>, depth: usize, quoted: bool) {
    kompozable_block!({
        let t = &c.typography;
        let colors = &c.colors;
        let comp = &c.components;
        match b.kind {
            BlockKind::Paragraph => {
                if own_or(&comp.paragraph, b, c) {
                    return;
                }
                if images_only(&b.inlines) {
                    for n in b.inlines.iter().filter(|n| n.kind == InlineKind::Image) {
                        let mut m = model_of(b, c);
                        m.url = n.url.clone();
                        m.alt = parser::plain_text(&n.children);
                        match &comp.image {
                            Some(own) => own(&m),
                            None => {
                                AsyncImage(m.url.clone(), Some(m.alt.clone()), modifier = Modifier.fill_max_width())
                            }
                        }
                    }
                    return;
                }
                let style = with_color(if quoted { t.quote.clone() } else { t.paragraph.clone() }, colors.text);
                Text(annotated(&b.inlines, colors, t), modifier = Modifier.fill_max_width(), style = style);
            }
            BlockKind::Heading => {
                let level = b.level.clamp(1, 6) as usize - 1;
                let own =
                    [&comp.heading1, &comp.heading2, &comp.heading3, &comp.heading4, &comp.heading5, &comp.heading6];
                if own_or(own[level], b, c) {
                    return;
                }
                let styles = [&t.h1, &t.h2, &t.h3, &t.h4, &t.h5, &t.h6];
                Text(
                    annotated(&b.inlines, colors, t),
                    modifier = Modifier.fill_max_width().semantics(|s| s.heading()),
                    style = with_color(styles[level].clone(), colors.text),
                );
            }
            BlockKind::BlockQuote => {
                if own_or(&comp.block_quote, b, c) {
                    return;
                }
                Row(
                    modifier = Modifier.fill_max_width().height_intrinsic(IntrinsicSize::Min),
                    content = || {
                        Box(modifier =
                            Modifier.width(Dp(3.0)).fill_max_height().background(colors.divider_color, rounded(2.0)));
                        Column(
                            modifier = Modifier.weight(1.0).padding_values(c.padding.block_quote.clone()),
                            vertical_arrangement = Arrangement::spaced_by(c.padding.block_quote_text),
                            content = || blocks(&b.children, c, depth, true),
                        );
                    },
                );
            }
            BlockKind::List => {
                let own = if b.ordered { &comp.ordered_list } else { &comp.unordered_list };
                if own_or(own, b, c) {
                    return;
                }
                list_view(b, c, depth, quoted);
            }
            BlockKind::ListItem => blocks(&b.children, c, depth, quoted),
            BlockKind::CodeBlock => {
                let own = if b.fenced { &comp.code_fence } else { &comp.code_block };
                if own_or(own, b, c) {
                    return;
                }
                let scroll = remember_scroll_state();
                Box(
                    modifier = Modifier
                        .fill_max_width()
                        .background(colors.code_background, rounded(8.0))
                        .horizontal_scroll(&scroll)
                        .padding_values(c.padding.code_block.clone()),
                    content = || {
                        let style = with_color(t.code.clone(), colors.code_text);
                        Text(AnnotatedString::new(b.literal.clone()), soft_wrap = false, style = style);
                    },
                );
            }
            BlockKind::ThematicBreak => {
                if own_or(&comp.horizontal_rule, b, c) {
                    return;
                }
                HorizontalDivider(
                    modifier = Modifier.padding_hv(Dp(0.0), Dp(8.0)),
                    thickness = Dp(1.0),
                    color = colors.divider_color,
                );
            }
            BlockKind::Table => {
                if own_or(&comp.table, b, c) {
                    return;
                }
                Column(
                    modifier = Modifier
                        .fill_max_width()
                        .clip(RoundedCornerShape(Dp(8.0)))
                        .background(colors.table_background, Arc::new(kompoz_graphics::RectangleShape))
                        .border(Dp(1.0), colors.divider_color, rounded(8.0)),
                    content = || {
                        for (r, row) in b.rows.iter().enumerate() {
                            if r > 0 {
                                HorizontalDivider(thickness = Dp(1.0), color = colors.divider_color);
                            }
                            Row(
                                modifier = Modifier.fill_max_width(),
                                content = || {
                                    for (col, cell) in row.iter().enumerate() {
                                        let mut style = with_color(t.table.clone(), colors.table_text);
                                        if r == 0 {
                                            style.font_weight = Some(BOLD);
                                        }
                                        style.text_align = match b.aligns.get(col).copied().unwrap_or_default() {
                                            TableAlign::Center => TextAlign::Center,
                                            TableAlign::Right => TextAlign::End,
                                            _ => TextAlign::Start,
                                        };
                                        Box(
                                            modifier = Modifier.weight(1.0).padding_hv(Dp(10.0), Dp(8.0)),
                                            content = || {
                                                Text(
                                                    annotated(cell, colors, t),
                                                    modifier = Modifier.fill_max_width(),
                                                    style = style,
                                                );
                                            },
                                        );
                                    }
                                },
                            );
                        }
                    },
                );
            }
            BlockKind::HtmlBlock => {
                let html = AnnotatedString::from_html_with(&b.literal, Some(t.text_link.clone()), None);
                Text(html, modifier = Modifier.fill_max_width(), style = with_color(t.paragraph.clone(), colors.text));
            }
        }
    });
}

fn blocks(list: &[Block], c: &Rc<MarkdownContext>, depth: usize, quoted: bool) {
    kompozable_block!({
        for b in list {
            block_view(b, c, depth, quoted);
        }
    });
}

/// Markdown shown as composables (mikepenz's `Markdown`): CommonMark and GitHub's Markdown — headings,
/// paragraphs, emphasis, links (opened with `LocalUriHandler`), images (`AsyncImage`), block quotes, lists
/// (nested, ordered from their start, task items with checkboxes), fenced and indented code, thematic breaks,
/// tables (their columns aligned) and inline HTML's common tags — in a Column, `padding.block` between its blocks.
/// `content` is read again only when it changes. `colors`: the theme's where unspecified; each kind of block drawn
/// by a component of `components` where given.
///
/// Kotlin: `Markdown(content: String, colors: MarkdownColors = markdownColor(), typography: MarkdownTypography = markdownTypography(), modifier: Modifier = Modifier, padding: MarkdownPadding = markdownPadding(), components: MarkdownComponents = markdownComponents())`
#[kompozable]
pub fn Markdown(
    content: impl Into<String>,
    #[default(MarkdownColors::default())] colors: MarkdownColors,
    #[default(markdown_typography())] typography: MarkdownTypography,
    #[default(Modifier)] modifier: Modifier,
    #[default(MarkdownPadding::default())] padding: MarkdownPadding,
    #[default(MarkdownComponents::default())] components: MarkdownComponents,
) {
    let content: String = content;
    // Read again only when the text changes.
    let key = content.clone();
    let parsed = remember_keyed(key, || Rc::new(parser::parse(&content)));
    let themed = themed_colors(colors);
    let mut ty = typography;
    if let Some(style) = ty.text_link.style.as_mut()
        && style.color.is_unspecified()
    {
        style.color = themed.link_text;
    }
    let spacing = padding.block;
    let c = Rc::new(MarkdownContext { content, colors: themed, typography: ty, padding, components });
    Column(
        modifier = modifier,
        vertical_arrangement = Arrangement::spaced_by(spacing),
        content = || {
            blocks(&parsed, &c, 0, false);
        },
    );
}

/// A block's children drawn as [`Markdown`] draws them (inside a component of one's own, around them).
pub fn MarkdownBlocks(model: &MarkdownComponentModel) {
    let Some(c) = model.context.clone() else {
        return;
    };
    let quoted = model.node.kind == BlockKind::BlockQuote;
    kompozable_block!({
        blocks(&model.node.children, &c, 0, quoted);
    });
}
