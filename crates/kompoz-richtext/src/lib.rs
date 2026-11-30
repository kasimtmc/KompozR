//! KompozR's rich text editor, as Compose Rich Editor (com.mohamedrejeb.richeditor) gives it — Compose has none:
//! a [`RichTextState`] holding a text and its styles (bold, italic, colors, links, code spans, headings, ordered
//! and unordered lists, nested), the editors that edit it ([`RichTextEditor`], [`OutlinedRichTextEditor`],
//! [`BasicRichTextEditor`]), [`RichText`] showing it, its HTML and Markdown in and out, its undo history.
//!
//! ```ignore
//! let state = remember_rich_text_state();
//! Row(content = || {
//!     IconButton(on_click = move || state.toggle_span_style(SpanStyle { font_weight: Some(FontWeight::Bold),
//!         ..SpanStyle::Default }), content = || Icon(Icons::Filled::FormatBold(), Some("Bold".into())));
//!     IconButton(on_click = move || state.toggle_unordered_list(),
//!         content = || Icon(Icons::Filled::FormatListBulleted(), Some("List".into())));
//! });
//! RichTextEditor(state.clone(), modifier = Modifier.fill_max_width());
//! ```
//!
//! Its Markdown is read with kompoz-markdown's parser (CommonMark and GitHub's); its HTML with its own reader of
//! the tags and inline styles rich text editors write.

#![allow(non_snake_case)]

mod editor;
mod html;
mod markdown;
mod model;
mod state;

pub use editor::{
    BasicRichText, BasicRichTextEditor, OutlinedRichTextEditor, RichText, RichTextEditor, RichTextEditorDefaults,
};
pub use model::HeadingStyle;
pub use state::{RichTextConfig, RichTextHistory, RichTextState, remember_rich_text_state};

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        BasicRichText, BasicRichTextEditor, HeadingStyle, OutlinedRichTextEditor, RichText, RichTextConfig,
        RichTextEditor, RichTextEditorDefaults, RichTextHistory, RichTextState, remember_rich_text_state,
    };
}
