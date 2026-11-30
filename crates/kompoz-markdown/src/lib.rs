//! KompozR's Markdown renderer, as mikepenz's multiplatform-markdown-renderer (its Material 3 module,
//! `com.mikepenz.markdown.m3`) gives it — Compose has none: [`Markdown`] draws a document as Material's
//! composables, its colors ([`markdown_color`]), typography ([`markdown_typography`]) and padding
//! ([`markdown_padding`]) from the theme where not given, each kind of block drawn by a component of one's own where
//! [`markdown_components`] gives one ([`MarkdownBlocks`] draws a block's children inside it).
//!
//! What it reads is [`parser`]'s: CommonMark (headings, paragraphs, block quotes, lists, fenced and indented code,
//! thematic breaks, emphasis, code spans, links, images, autolinks, hard breaks, escapes and entities) and GitHub's
//! Markdown (tables, task list items, strikethrough, bare URLs) — the C++ Kompoz's parser, which kompoz-richtext's
//! Markdown in and out reads with too.
//!
//! ```ignore
//! Markdown("# Notes\nA **bold** word, a [link](https://kompoz.dev) and `code`.\n- [x] done",
//!     modifier = Modifier.fill_max_width());
//! ```

#![allow(non_snake_case)]

mod markdown;
mod model;
pub mod parser;

pub use markdown::{Markdown, MarkdownBlocks, MarkdownContext, build_markdown_annotated_string};
pub use model::{
    MarkdownColors, MarkdownComponent, MarkdownComponentModel, MarkdownComponents, MarkdownPadding, MarkdownTypography,
    markdown_color, markdown_components, markdown_padding, markdown_typography,
};

/// What an app writes with (the parser's types stay in [`parser`]).
pub mod prelude {
    pub use crate::{
        Markdown, MarkdownBlocks, MarkdownColors, MarkdownComponent, MarkdownComponentModel, MarkdownComponents,
        MarkdownPadding, MarkdownTypography, build_markdown_annotated_string, markdown_color, markdown_components,
        markdown_padding, markdown_typography,
    };
}
