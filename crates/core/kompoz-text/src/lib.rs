//! KompozR's text, as Compose's `ui-text`: text styles (TextStyle, SpanStyle, ParagraphStyle and what they hold),
//! AnnotatedString with its styles, annotations and links and its HTML reader, fonts and families and what
//! resolves them, locales, a text field's value, and the contracts the text pipeline is built on — what laid out
//! text is drawn as ([`TextDraw`], glyph runs naming fonts in the [`FontRegistry`]) and the font backend at its
//! bottom ([`FontBackend`]: [`HarfrustBackend`] shaping with harfrust in the fonts of a [`FontCollection`] — the
//! system's or registered ones — that [`FontFamilyResolverImpl`] resolves families to, and [`FakeBackend`] measuring
//! by fixed numbers for tests), and text segmentation ([`segment`]: grapheme clusters, words, sentences, emoji).
//!
//! Some of these APIs are experimental in Jetpack Compose (`@ExperimentalTextApi`); in KompozR they need no opt-in:
//! KompozR has no opt-in markers, and the Kotlin syntax accepts and ignores a ported `@OptIn(…)`.
//!
//! Font-agnostic text algorithms: bidirectional text ([`bidi`]: UAX #9 levels, lines in visual order, carets),
//! line breaking ([`line_break`]: UAX #14 opportunities, minikin's greedy and optimal strategies over a measure)
//! and word boundaries for selection ([`word_boundary`](mod@word_boundary)).
//!
//! The paragraph engine over them, as Compose's ui-text on Android: [`ParagraphIntrinsics`] (text shaped once) and
//! [`Paragraph`] (laid out in a width: lines, ellipsis, line heights, alignment, hit testing, its draw list),
//! [`MultiParagraph`] (paragraph styles' pieces stacked), [`TextLayoutResult`] and [`TextMeasurer`] (with its
//! layout cache).
//!
//! Offsets into text are UTF-8 bytes, always on character boundaries (a [`TextRange`] slices its text directly);
//! platform bridges convert to UTF-16 or characters at their edge. Lengths are px; what an app writes is in sp and
//! em ([`TextUnit`](kompoz_graphics::TextUnit)), turned into px by a [`Density`](kompoz_graphics::Density).
//!
//! [`FontRegistry`]: font::FontRegistry

#![allow(non_upper_case_globals, non_snake_case)]

pub mod annotated_string;
pub mod bidi;
pub mod bullet;
pub mod draw;
mod edit_command;
mod edit_processor;
mod editing_buffer;
pub mod font;
mod html;
pub mod input;
pub mod intl;
mod kotlin;
pub mod line_break;
pub mod link;
pub mod multi_paragraph;
pub mod normalize;
pub mod paragraph;
pub mod paragraph_style;
pub mod placeholder;
pub mod platform_style;
pub mod range;
mod savers;
pub mod segment;
pub mod shape;
pub mod span_style;
pub mod style;
pub mod text_granularity;
pub mod text_layout_result;
pub mod text_measurer;
pub mod text_style;
mod visual_transformation;
pub mod word_boundary;

pub use annotated_string::{
    AnnotatedString, AnnotatedStringBuilder, Annotation, BuilderAppend, BuilderStyle, BulletScope, INLINE_CONTENT_TAG,
    Range, SuspendingBuilderStyle, build_annotated_string, build_annotated_string_async,
};
pub use bidi::{BidiLine, BidiParagraph, BidiRun};
pub use bullet::Bullet;
pub use draw::{Glyph, GlyphColorKind, GlyphRun, GlyphSynthesis, TextDraw, TextRunStyle};
pub use font::{
    DeviceFontFamilyName, Font, FontCollection, FontFamily, FontFamilyResolver, FontFamilyResolverImpl, FontFeature,
    FontId, FontListFontFamily, FontLoadingStrategy, FontRegistry, FontSource, FontStyle, FontSynthesis, FontVariation,
    FontVariationSetting, FontVariationSettings, FontWeight, GenericFontFamily, Typeface, font_file, lerp_font_weight,
};
pub use input::{
    EditCommand, EditProcessor, EditingBuffer, MaskVisualTransformation, OffsetMapping, PasswordVisualTransformation,
    TextFieldValue, TransformedText, VisualTransformation,
};
pub use intl::{Locale, LocaleList};
pub use line_break::{
    BreakOpportunity, BrokenLine, HyphenatorMap, LineBreakParams, LineMeasure, LineWidths, PatternHyphenator, TabStops,
    break_lines, break_opportunities,
};
pub use link::{LinkAnnotation, LinkInteractionListener, TextLinkStyles, TtsAnnotation, UrlAnnotation};
pub use multi_paragraph::{MultiParagraph, MultiParagraphIntrinsics, ParagraphInfo, ParagraphIntrinsicInfo};
pub use paragraph::{DefaultMaxLines, Paragraph, ParagraphIntrinsics, TextPaint, TextPaintOp, TextPaintStyle};
pub use paragraph_style::{ParagraphStyle, lerp_paragraph_style};
pub use placeholder::{Placeholder, PlaceholderVerticalAlign};
pub use platform_style::{EmojiSupportMatch, PlatformParagraphStyle, PlatformSpanStyle, PlatformTextStyle};
pub use range::{StringTextRangeExt, TextRange, TextRangeArgs};
pub use shape::{FakeBackend, FakeFontFamilyResolver, FontBackend, FontMetrics, HarfrustBackend};
pub use span_style::{SpanStyle, TextForegroundStyle, lerp_span_style};
pub use style::{
    BaselineShift, Hyphens, LineBreak, LineHeightStyle, LineHeightStyleAlignment, LineHeightStyleMode,
    LineHeightStyleTrim, ResolvedTextDirection, TextAlign, TextDecoration, TextDirection, TextGeometricTransform,
    TextIndent, TextMotion, TextOverflow, resolve_text_direction,
};
pub use text_granularity::{TextGranularity, TextInclusionStrategy};
pub use text_layout_result::{TextLayoutInput, TextLayoutResult};
pub use text_measurer::{DefaultCacheSize, TextLayoutCache, TextMeasurer};
pub use text_style::{TextStyle, lerp_text_style};
pub use word_boundary::{WordIterator, WordSegmentFinder, word_boundary};

/// The nearer of two values: `a` below a half, `b` from it (Compose's lerpDiscrete).
pub(crate) fn lerp_discrete<T>(a: T, b: T, fraction: f32) -> T {
    if fraction < 0.5 { a } else { b }
}

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;
