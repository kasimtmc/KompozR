//! Bullets drawn before paragraphs (Compose 1.8's `androidx.compose.ui.text.Bullet`, an
//! `AnnotatedString.Annotation`; what `withBulletList` and `withBulletListItem` put on a list's items): its shape,
//! size, padding and paint. A bullet adds no room of its own: its paragraph's text indent makes it (the bullet list
//! builders add one), and where that is too small, the room for the bullet and its padding is added to the
//! paragraph's lines (Android's CustomBulletSpan, a LeadingMarginSpan). It is drawn once, centred on the first
//! line of its range, its end its padding away from where the indented text starts.

use kompoz_graphics::{Brush, CircleShape, DrawStyle, Shape, TextUnit, TextUnitType};
use kompoz_runtime::named;
use std::fmt;
use std::sync::Arc;

/// A bullet drawn before a paragraph (Compose's Bullet): a `shape` of `width` by `height` (sp or em; em of the
/// paragraph's font size), `padding` between its end and the paragraph's text, painted with `brush` (None: as the
/// text around it is) at `alpha` (NaN: the paint's own), filled or stroked as `draw_style` says.
///
/// Bullets add no indentation: the paragraph must leave room for one and its padding (a `ParagraphStyle`'s
/// `textIndent`, which the bullet list builders give); where it leaves too little, the room missing is added.
#[derive(Clone)]
pub struct Bullet {
    pub shape: Arc<dyn Shape>,
    pub width: TextUnit,
    pub height: TextUnit,
    pub padding: TextUnit,
    pub brush: Option<Brush>,
    pub alpha: f32,
    pub draw_style: DrawStyle,
}

/// Compose's `Bullet(shape, width, height, padding, brush = null, alpha = Float.NaN, drawStyle = Fill)`.
#[named(type)]
pub fn Bullet(
    shape: Arc<dyn Shape>,
    width: TextUnit,
    height: TextUnit,
    padding: TextUnit,
    #[default(None)] brush: Option<Brush>,
    #[default(f32::NAN)] alpha: f32,
    #[default(DrawStyle::Fill)] draw_style: DrawStyle,
) -> Bullet {
    Bullet { shape, width, height, padding, brush, alpha, draw_style }
}

impl Bullet {
    /// The indentation the [`Default`](Bullet::Default) bullet needs (Compose's Bullet.DefaultIndentation): 1 em.
    pub const DefaultIndentation: TextUnit = TextUnit::new(1.0, TextUnitType::Em);
    /// The [`Default`](Bullet::Default) bullet's width and height (Compose's Bullet.DefaultSize): 0.25 em.
    pub const DefaultSize: TextUnit = TextUnit::new(0.25, TextUnitType::Em);
    /// The padding between the [`Default`](Bullet::Default) bullet and its paragraph's text (Compose's
    /// Bullet.DefaultPadding): 0.25 em.
    pub const DefaultPadding: TextUnit = TextUnit::new(0.25, TextUnitType::Em);

    /// The bullet of the bullet lists (Compose's Bullet.Default): a circle of [`DefaultSize`](Bullet::DefaultSize),
    /// [`DefaultPadding`](Bullet::DefaultPadding) before the text, painted as the text is.
    #[allow(non_snake_case)]
    pub fn Default() -> Bullet {
        Bullet {
            shape: Arc::new(CircleShape),
            width: Bullet::DefaultSize,
            height: Bullet::DefaultSize,
            padding: Bullet::DefaultPadding,
            brush: None,
            alpha: f32::NAN,
            draw_style: DrawStyle::Fill,
        }
    }
}

#[named]
impl Bullet {
    /// The same with what is given replaced (Compose's copy).
    #[allow(clippy::too_many_arguments)]
    pub fn copy(
        &self,
        #[default(self.shape.clone())] shape: Arc<dyn Shape>,
        #[default(self.width)] width: TextUnit,
        #[default(self.height)] height: TextUnit,
        #[default(self.padding)] padding: TextUnit,
        #[default(self.brush.clone())] brush: Option<Brush>,
        #[default(self.alpha)] alpha: f32,
        #[default(self.draw_style.clone())] draw_style: DrawStyle,
    ) -> Bullet {
        Bullet { shape, width, height, padding, brush, alpha, draw_style }
    }
}

/// Equal by all it holds (Compose's equals). An unchanged alpha, NaN, equals another: Compose compares the same
/// bullet object by identity first, so a bullet equals itself, and a Rust value has no identity to compare.
impl PartialEq for Bullet {
    fn eq(&self, o: &Bullet) -> bool {
        *self.shape == *o.shape
            && self.width == o.width
            && self.height == o.height
            && self.padding == o.padding
            && self.brush == o.brush
            && (self.alpha == o.alpha || self.alpha.is_nan() && o.alpha.is_nan())
            && self.draw_style == o.draw_style
    }
}

/// Compose's toString: `Bullet(shape=…, size=(…, …), padding=…, brush=…, alpha=…, drawStyle=…)`.
impl fmt::Debug for Bullet {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "Bullet(shape={:?}, size=({:?}, {:?}), padding={:?}, brush={:?}, alpha={}, drawStyle={:?})",
            self.shape, self.width, self.height, self.padding, self.brush, self.alpha, self.draw_style
        )
    }
}
