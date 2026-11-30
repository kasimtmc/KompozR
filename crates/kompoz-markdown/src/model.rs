//! The renderer's looks and components (mikepenz's `MarkdownColors`, `MarkdownTypography`, `MarkdownPadding`,
//! `MarkdownComponents`, `MarkdownComponentModel`) and the functions that fill them from the theme
//! (`markdownColor`, `markdownTypography`, `markdownPadding`, `markdownComponents`).

use crate::parser::Block;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, Dp};
use kompoz_material3::{ColorScheme, MaterialTheme, Typography, light_color_scheme};
use kompoz_runtime::{KotlinProperties, in_composition, kompozable, named_args};
use kompoz_text::{FontFamily, FontStyle, FontWeight, SpanStyle, TextDecoration, TextLinkStyles, TextStyle};
use std::rc::Rc;

/// The colors (mikepenz's `MarkdownColors`; [`markdown_color`] fills those not given from the theme).
#[derive(Clone, Copy, Debug, PartialEq, KotlinProperties)]
pub struct MarkdownColors {
    /// The text's: `onSurface`.
    pub text: Color,
    /// A code block's: `onSurfaceVariant`.
    pub code_text: Color,
    /// `` `code` ``'s: the text's.
    pub inline_code_text: Color,
    /// A link's: `primary`.
    pub link_text: Color,
    /// A code block's background: `onSurface` at 8%.
    pub code_background: Color,
    /// `` `code` ``'s background: `onSurface` at 10%.
    pub inline_code_background: Color,
    /// A rule's, a quote's bar and a table's lines: `outlineVariant`.
    pub divider_color: Color,
    /// A table's text: the text's.
    pub table_text: Color,
    /// A table's background: `surfaceContainerLow`.
    pub table_background: Color,
}

impl Default for MarkdownColors {
    fn default() -> Self {
        MarkdownColors {
            text: Color::Unspecified,
            code_text: Color::Unspecified,
            inline_code_text: Color::Unspecified,
            link_text: Color::Unspecified,
            code_background: Color::Unspecified,
            inline_code_background: Color::Unspecified,
            divider_color: Color::Unspecified,
            table_text: Color::Unspecified,
            table_background: Color::Unspecified,
        }
    }
}

/// The type styles (mikepenz's `MarkdownTypography`): headings, body text, code, quotes, list items, links,
/// tables.
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
pub struct MarkdownTypography {
    pub h1: TextStyle,
    pub h2: TextStyle,
    pub h3: TextStyle,
    pub h4: TextStyle,
    pub h5: TextStyle,
    pub h6: TextStyle,
    pub text: TextStyle,
    pub code: TextStyle,
    pub inline_code: TextStyle,
    pub quote: TextStyle,
    pub paragraph: TextStyle,
    pub ordered: TextStyle,
    pub bullet: TextStyle,
    pub list: TextStyle,
    pub text_link: TextLinkStyles,
    pub table: TextStyle,
}

/// The room around blocks (mikepenz's `MarkdownPadding`).
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
pub struct MarkdownPadding {
    /// Between blocks.
    pub block: Dp,
    /// Above and below a list.
    pub list: Dp,
    /// Above a list's item.
    pub list_item_top: Dp,
    /// Below a list's item.
    pub list_item_bottom: Dp,
    /// A nested list's in from its item's text.
    pub list_indent: Dp,
    /// Inside a code block.
    pub code_block: PaddingValues,
    /// Around a quote's text (start, top, end, bottom).
    pub block_quote: PaddingValues,
    /// Between a quote's blocks.
    pub block_quote_text: Dp,
}

impl Default for MarkdownPadding {
    fn default() -> Self {
        MarkdownPadding {
            block: Dp(8.0),
            list: Dp(0.0),
            list_item_top: Dp(4.0),
            list_item_bottom: Dp(0.0),
            list_indent: Dp(8.0),
            code_block: PaddingValues::all(Dp(16.0)),
            block_quote: PaddingValues::hv(Dp(16.0), Dp(0.0)),
            block_quote_text: Dp(4.0),
        }
    }
}

/// What a component draws (mikepenz's `MarkdownComponentModel`): the block, the Markdown it was read from, the
/// typography; an image's URL and alt text.
#[derive(Clone, KotlinProperties)]
pub struct MarkdownComponentModel {
    /// The Markdown it was read from.
    pub content: String,
    /// The block (mikepenz's ASTNode: here the parser's block).
    pub node: Block,
    pub typography: MarkdownTypography,
    /// An image's.
    pub url: String,
    /// An image's.
    pub alt: String,
    // (what MarkdownBlocks draws a block's children with)
    pub(crate) context: Option<Rc<crate::markdown::MarkdownContext>>,
}

/// A composable drawing a kind of block (mikepenz's `MarkdownComponent`, a `@Composable (MarkdownComponentModel)
/// -> Unit`).
pub type MarkdownComponent = Rc<dyn Fn(&MarkdownComponentModel)>;

/// Composables of one's own for kinds of blocks (mikepenz's `MarkdownComponents`): the default for those not
/// given. Inside one, [`MarkdownBlocks`](crate::MarkdownBlocks) draws a block's children as Markdown does.
#[derive(Clone, Default)]
pub struct MarkdownComponents {
    pub paragraph: Option<MarkdownComponent>,
    pub heading1: Option<MarkdownComponent>,
    pub heading2: Option<MarkdownComponent>,
    pub heading3: Option<MarkdownComponent>,
    pub heading4: Option<MarkdownComponent>,
    pub heading5: Option<MarkdownComponent>,
    pub heading6: Option<MarkdownComponent>,
    pub block_quote: Option<MarkdownComponent>,
    /// A fenced code block's (```).
    pub code_fence: Option<MarkdownComponent>,
    /// An indented code block's.
    pub code_block: Option<MarkdownComponent>,
    pub ordered_list: Option<MarkdownComponent>,
    pub unordered_list: Option<MarkdownComponent>,
    pub image: Option<MarkdownComponent>,
    pub horizontal_rule: Option<MarkdownComponent>,
    pub table: Option<MarkdownComponent>,
    /// A task item's box.
    pub checkbox: Option<MarkdownComponent>,
}

/// The theme's scheme where there is a composition, else Material's baseline light one.
fn scheme() -> ColorScheme {
    if in_composition() { MaterialTheme::color_scheme() } else { light_color_scheme() }
}

fn type_scale() -> Typography {
    if in_composition() { MaterialTheme::typography() } else { Typography::default() }
}

/// The colors given, the theme's for the others (mikepenz's `markdownColor(…)`).
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn markdown_color(
    #[default(Color::Unspecified)] text: Color,
    #[default(Color::Unspecified)] code_text: Color,
    #[default(Color::Unspecified)] inline_code_text: Color,
    #[default(Color::Unspecified)] link_text: Color,
    #[default(Color::Unspecified)] code_background: Color,
    #[default(Color::Unspecified)] inline_code_background: Color,
    #[default(Color::Unspecified)] divider_color: Color,
    #[default(Color::Unspecified)] table_text: Color,
    #[default(Color::Unspecified)] table_background: Color,
) -> MarkdownColors {
    themed_colors(MarkdownColors {
        text,
        code_text,
        inline_code_text,
        link_text,
        code_background,
        inline_code_background,
        divider_color,
        table_text,
        table_background,
    })
}

/// `given`'s colors, the theme's where unspecified.
pub(crate) fn themed_colors(given: MarkdownColors) -> MarkdownColors {
    let cs = scheme();
    let fill = |field: Color, theme: Color| if field.is_unspecified() { theme } else { field };
    MarkdownColors {
        text: fill(given.text, cs.on_surface),
        code_text: fill(given.code_text, cs.on_surface_variant),
        link_text: fill(given.link_text, cs.primary),
        // (seen on any surface it is drawn on: the text's color, faint)
        code_background: fill(given.code_background, named_args!(cs.on_surface.copy(alpha = 0.08))),
        inline_code_background: fill(given.inline_code_background, named_args!(cs.on_surface.copy(alpha = 0.1))),
        divider_color: fill(given.divider_color, cs.outline_variant),
        table_background: fill(given.table_background, cs.surface_container_low),
        ..given
    }
}

/// The styles given, the theme's for the others (mikepenz's `markdownTypography(…)`): headings from
/// `displaySmall` down to `titleMedium`, body text `bodyLarge`, code `bodyMedium` in monospace, quotes italic,
/// links in the primary color underlined; `text` given and `paragraph` not, paragraphs are `text`.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn markdown_typography(
    #[default(None)] h1: Option<TextStyle>,
    #[default(None)] h2: Option<TextStyle>,
    #[default(None)] h3: Option<TextStyle>,
    #[default(None)] h4: Option<TextStyle>,
    #[default(None)] h5: Option<TextStyle>,
    #[default(None)] h6: Option<TextStyle>,
    #[default(None)] text: Option<TextStyle>,
    #[default(None)] code: Option<TextStyle>,
    #[default(None)] inline_code: Option<TextStyle>,
    #[default(None)] quote: Option<TextStyle>,
    #[default(None)] paragraph: Option<TextStyle>,
    #[default(None)] ordered: Option<TextStyle>,
    #[default(None)] bullet: Option<TextStyle>,
    #[default(None)] list: Option<TextStyle>,
    #[default(None)] text_link: Option<TextLinkStyles>,
    #[default(None)] table: Option<TextStyle>,
) -> MarkdownTypography {
    let mut t = default_typography();
    let text_given = text.is_some();
    let paragraph_given = paragraph.is_some();
    let set = |field: &mut TextStyle, given: Option<TextStyle>| {
        if let Some(g) = given {
            *field = g;
        }
    };
    set(&mut t.h1, h1);
    set(&mut t.h2, h2);
    set(&mut t.h3, h3);
    set(&mut t.h4, h4);
    set(&mut t.h5, h5);
    set(&mut t.h6, h6);
    set(&mut t.text, text);
    set(&mut t.code, code);
    set(&mut t.inline_code, inline_code);
    set(&mut t.quote, quote);
    set(&mut t.paragraph, paragraph);
    set(&mut t.ordered, ordered);
    set(&mut t.bullet, bullet);
    set(&mut t.list, list);
    set(&mut t.table, table);
    if let Some(l) = text_link {
        t.text_link = l;
    }
    // (text given and paragraph not: paragraphs are text)
    if text_given && !paragraph_given {
        t.paragraph = t.text.clone();
    }
    t
}

/// The theme's typography for Markdown, nothing given.
pub(crate) fn default_typography() -> MarkdownTypography {
    let ty = type_scale();
    let mut quote = ty.body_large.clone();
    quote.font_style = Some(FontStyle::Italic);
    let mut code = ty.body_medium.clone();
    code.font_family = Some(FontFamily::Monospace);
    let mut inline_code = ty.body_large.clone();
    inline_code.font_family = Some(FontFamily::Monospace);
    let link =
        SpanStyle { color: scheme().primary, text_decoration: Some(TextDecoration::Underline), ..SpanStyle::Default };
    MarkdownTypography {
        h1: ty.display_small.clone(),
        h2: ty.headline_large.clone(),
        h3: ty.headline_medium.clone(),
        h4: ty.headline_small.clone(),
        h5: ty.title_large.clone(),
        h6: ty.title_medium.clone(),
        text: ty.body_large.clone(),
        code,
        inline_code,
        quote,
        paragraph: ty.body_large.clone(),
        ordered: ty.body_large.clone(),
        bullet: ty.body_large.clone(),
        list: ty.body_large.clone(),
        text_link: TextLinkStyles::new(Some(link), None, None, None),
        table: ty.body_medium.clone(),
    }
}

/// The room around blocks, as given (mikepenz's `markdownPadding(…)`).
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn markdown_padding(
    #[default(Dp(8.0))] block: Dp,
    #[default(Dp(0.0))] list: Dp,
    #[default(Dp(4.0))] list_item_top: Dp,
    #[default(Dp(0.0))] list_item_bottom: Dp,
    #[default(Dp(8.0))] list_indent: Dp,
    #[default(PaddingValues::all(Dp(16.0)))] code_block: PaddingValues,
    #[default(PaddingValues::hv(Dp(16.0), Dp(0.0)))] block_quote: PaddingValues,
    #[default(Dp(4.0))] block_quote_text: Dp,
) -> MarkdownPadding {
    MarkdownPadding {
        block,
        list,
        list_item_top,
        list_item_bottom,
        list_indent,
        code_block,
        block_quote,
        block_quote_text,
    }
}

/// Composables of one's own for kinds of blocks, the default for those not given (mikepenz's
/// `markdownComponents(codeBlock = { model -> … }, …)`).
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn markdown_components(
    #[default(None)] paragraph: Option<MarkdownComponent>,
    #[default(None)] heading1: Option<MarkdownComponent>,
    #[default(None)] heading2: Option<MarkdownComponent>,
    #[default(None)] heading3: Option<MarkdownComponent>,
    #[default(None)] heading4: Option<MarkdownComponent>,
    #[default(None)] heading5: Option<MarkdownComponent>,
    #[default(None)] heading6: Option<MarkdownComponent>,
    #[default(None)] block_quote: Option<MarkdownComponent>,
    #[default(None)] code_fence: Option<MarkdownComponent>,
    #[default(None)] code_block: Option<MarkdownComponent>,
    #[default(None)] ordered_list: Option<MarkdownComponent>,
    #[default(None)] unordered_list: Option<MarkdownComponent>,
    #[default(None)] image: Option<MarkdownComponent>,
    #[default(None)] horizontal_rule: Option<MarkdownComponent>,
    #[default(None)] table: Option<MarkdownComponent>,
    #[default(None)] checkbox: Option<MarkdownComponent>,
) -> MarkdownComponents {
    MarkdownComponents {
        paragraph,
        heading1,
        heading2,
        heading3,
        heading4,
        heading5,
        heading6,
        block_quote,
        code_fence,
        code_block,
        ordered_list,
        unordered_list,
        image,
        horizontal_rule,
        table,
        checkbox,
    }
}

/// (the weight a bold heading or table header takes)
pub(crate) const BOLD: FontWeight = FontWeight::Bold;
