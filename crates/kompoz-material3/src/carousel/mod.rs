//! Material's carousels, as Compose's `androidx.compose.material3.carousel` package: items of a collection changing
//! size as they scroll — [`HorizontalMultiBrowseCarousel`] (large, medium and small items for quick browsing),
//! [`HorizontalUncontainedCarousel`] (items of one size, the last cut off), [`HorizontalCenteredHeroCarousel`] (a
//! large item centered between small ones) —, their state ([`CarouselState`], [`remember_carousel_state`]), the
//! scope of an item's content ([`CarouselItemScope`]: clipping and bordering to the item's mask, its
//! [`CarouselItemDrawInfo`]), the defaults ([`CarouselDefaults`]: the flings, the small items' sizes, the spacing
//! and padding), and the parallax scroll effect giving any lazy row, column or grid the look of an uncontained
//! multi-aspect carousel ([`CarouselParallaxScrollEffectModifiers::carousel_parallax_scroll_effect`],
//! [`CarouselParallaxScrollEffectState`]: material3 1.6's, in place of the multi-aspect carousel scope it removed).
//!
//! Inside, as Compose's: the keylines (`keyline_list`: fixed places along the axis giving an item centered there
//! its size), the configurations' keylines (`keylines`, fitted by an `arrangement`), the strategy shifting them as
//! the carousel scrolls to its ends (`strategy`), where items snap (`keyline_snap_position`).

pub(crate) mod arrangement;
#[allow(clippy::module_inception)]
mod carousel;
mod carousel_item_scope;
mod carousel_parallax_scroll_effect;
mod carousel_state;
pub(crate) mod keyline_list;
pub(crate) mod keyline_snap_position;
pub(crate) mod keylines;
pub(crate) mod strategy;
#[cfg(test)]
mod tests;

pub use carousel::{
    CarouselDefaults, CarouselItemContent, HorizontalCenteredHeroCarousel, HorizontalMultiBrowseCarousel,
    HorizontalUncontainedCarousel,
};
pub use carousel_item_scope::CarouselItemScope;
pub use carousel_parallax_scroll_effect::{
    CarouselParallaxScrollEffectItemInfo, CarouselParallaxScrollEffectModifiers, CarouselParallaxScrollEffectState,
    GridCarouselParallaxScrollEffectState,
};
pub use carousel_state::{CarouselItemDrawInfo, CarouselState, remember_carousel_state};
