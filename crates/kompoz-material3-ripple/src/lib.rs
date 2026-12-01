//! KompozR's Material 3 ripple node, as Jetpack Compose's `androidx.compose.material3.ripple` (material3-ripple
//! 1.6.0-alpha01, the common path the desktop and the web take; Android's RippleDrawable is the Android platform's):
//! the node material3's `ripple()` delegates to ([`create_ripple_modifier_node`]) and what it shows, as a
//! [`RippleNodeConfiguration`] says, read again where what it read changes — ripples spreading from presses (225 ms,
//! FastOutSlowIn), fading in (75 ms) and, once let go, out (150 ms), at the press configuration's alpha; a state
//! layer for hovers, focuses and drags at theirs; or, for focus, an inset ring of two strokes inside a shape's
//! outline, growing in and out with the configuration's springs.
//!
//! Compose made this library of material-ripple's node (kompoz-material-ripple, which stays for material and for
//! design systems of their own) when material3 1.5 gave its focus an inset ring; the ripples' animation is the same
//! one (Compose copies RippleAnimation.kt, KompozR shares it).
//!
//! ```no_run
//! # use kompoz_foundation::prelude::*;
//! # use kompoz_graphics::{Color, ColorProducer, Dp};
//! # use kompoz_material3_ripple::*;
//! # use kompoz_ui::ModifierNode;
//! #[derive(PartialEq)]
//! struct MyRipple;
//!
//! impl Indication for MyRipple {
//!     fn as_node_factory(&self) -> Option<&dyn IndicationNodeFactory> {
//!         Some(self)
//!     }
//! }
//!
//! impl IndicationNodeFactory for MyRipple {
//!     fn create(&self, interaction_source: InteractionSource) -> Box<dyn ModifierNode> {
//!         let color = ColorProducer::new(|| Color::Black);
//!         create_ripple_modifier_node(interaction_source, move || RippleNodeConfiguration {
//!             is_bounded: true,
//!             radius: Dp::Unspecified,
//!             color: color.clone(),
//!             press_configuration: PressConfiguration::Opacity(0.1),
//!             focus_configuration: FocusConfiguration::Opacity(0.1),
//!             hover_configuration: HoverConfiguration::Opacity(0.08),
//!             drag_configuration: DragConfiguration::Opacity(0.16),
//!         })
//!     }
//! }
//! ```

#![allow(non_upper_case_globals, non_snake_case)]

mod border;
mod ripple;
mod ripple_node_configuration;

pub use ripple::create_ripple_modifier_node;
pub use ripple_node_configuration::{
    DragConfiguration, FocusConfiguration, HoverConfiguration, InsetRing, PressConfiguration, RippleNodeConfiguration,
};

/// What an app using the Material 3 ripple node imports.
pub mod prelude {
    pub use crate::{
        DragConfiguration, FocusConfiguration, HoverConfiguration, InsetRing, PressConfiguration,
        RippleNodeConfiguration, create_ripple_modifier_node,
    };
}
