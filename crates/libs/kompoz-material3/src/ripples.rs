//! Material's ripple, as Compose's material3 Ripple.kt (1.6): the indication a component shows of its presses,
//! hovers, focuses and drags ([`ripple`]: the ripple node of kompoz-material3-ripple in the content color around it
//! at Material's state layer opacities, each kind of interaction shown or not as asked), how focus shows in the
//! theme below — a state layer or an inset ring of two strokes ([`LocalRippleThemeConfiguration`],
//! [`RippleThemeConfiguration`]) — and how a subtree's ripples look or whether it has any
//! ([`LocalRippleConfiguration`], [`RippleConfiguration`]). `MaterialTheme` provides the bounded one as
//! `LocalIndication`.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/Ripple.kt` (Copyright 2024 The Android Open Source
//! Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

#![allow(deprecated)]

use crate::content_color::LocalContentColor;
use crate::material_theme::{LocalMaterialTheme, MaterialThemeValues};
use crate::motion_scheme::MotionScheme;
use crate::tokens::StateTokens;
use kompoz_foundation::indication::{Indication, IndicationNode, IndicationNodeFactory};
use kompoz_foundation::interaction::InteractionSource;
use kompoz_graphics::{Color, ColorProducer, CornerSize, Dp, RectangleShape, RoundedCornerShape, Shape};
use kompoz_material_ripple::RippleAlpha;
use kompoz_material3_ripple::{
    DragConfiguration, FocusConfiguration, HoverConfiguration, InsetRing, PressConfiguration, RippleNodeConfiguration,
    create_ripple_modifier_node,
};
use kompoz_runtime::{KompozitionLocal, named};
use kompoz_ui::modifier::{DelegatedNode, ObserverModifierNode};
use kompoz_ui::{ModifierNode, NodeCx, NodeHandle, node_capabilities};
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

/// A ripple (Compose's material3 `ripple(bounded, radius, color, focusRingShape, enablePressIndication,
/// enableFocusIndication, enableHoverIndication, enableDragIndication)`): `bounded` ones spread from the press inside
/// the component, unbounded ones from its middle past it; to `radius` (unspecified: to the corners, 10 dp further
/// when bounded); in `color` (unspecified: [`LocalRippleConfiguration`]'s, else the content color around,
/// [`LocalContentColor`]) at Material's state layer opacities (or [`LocalRippleConfiguration`]'s deprecated
/// alphas); focus as [`LocalRippleThemeConfiguration`] says, an inset ring following `focus_ring_shape` (none: a
/// rounded rect of `radius`'s corners where it is specified, else a rect); each kind of interaction shown only where
/// enabled; none at all where [`LocalRippleConfiguration`] gives none. What `Modifier.clickable` and the components
/// take as their `indication`.
#[allow(clippy::too_many_arguments)]
#[named]
pub fn ripple(
    #[default(true)] bounded: bool,
    #[default(Dp::Unspecified)] radius: Dp,
    #[default(Color::Unspecified)] color: Color,
    #[default(None)] focus_ring_shape: Option<Arc<dyn Shape>>,
    #[default(true)] enable_press_indication: bool,
    #[default(true)] enable_focus_indication: bool,
    #[default(true)] enable_hover_indication: bool,
    #[default(true)] enable_drag_indication: bool,
) -> Rc<dyn Indication> {
    // (Compose hands out its two default ripples, DefaultBoundedRipple and DefaultUnboundedRipple, for the default
    // arguments: equal factories here as there)
    Rc::new(RippleNodeFactory::new(
        bounded,
        radius,
        None,
        color,
        focus_ring_shape,
        Enabled {
            press: enable_press_indication,
            focus: enable_focus_indication,
            hover: enable_hover_indication,
            drag: enable_drag_indication,
        },
    ))
}

/// A ripple whose color `color` gives as it draws (Compose's material3 `ripple(color: ColorProducer, bounded,
/// radius, focusRingShape, enablePressIndication, enableFocusIndication, enableHoverIndication,
/// enableDragIndication)`): an animated color redraws it without composing it again; unspecified: as [`ripple`]'s.
///
/// Kotlin: `ripple(color: ColorProducer, bounded: Boolean = true, radius: Dp = Dp.Unspecified, focusRingShape: Shape? = null, enablePressIndication: Boolean = true, enableFocusIndication: Boolean = true, enableHoverIndication: Boolean = true, enableDragIndication: Boolean = true)`
#[allow(clippy::too_many_arguments)]
#[named]
pub fn ripple_color_producer(
    color: ColorProducer,
    #[default(true)] bounded: bool,
    #[default(Dp::Unspecified)] radius: Dp,
    #[default(None)] focus_ring_shape: Option<Arc<dyn Shape>>,
    #[default(true)] enable_press_indication: bool,
    #[default(true)] enable_focus_indication: bool,
    #[default(true)] enable_hover_indication: bool,
    #[default(true)] enable_drag_indication: bool,
) -> Rc<dyn Indication> {
    Rc::new(RippleNodeFactory::new(
        bounded,
        radius,
        Some(color),
        Color::Unspecified,
        focus_ring_shape,
        Enabled {
            press: enable_press_indication,
            focus: enable_focus_indication,
            hover: enable_hover_indication,
            drag: enable_drag_indication,
        },
    ))
}

/// Material's ripple defaults (Compose's material3 RippleDefaults).
pub struct RippleDefaults;

impl RippleDefaults {
    /// The state layers' opacities (Material's state tokens): pressed 0.1, focused 0.1, dragged 0.16, hovered 0.08.
    #[deprecated(note = "Use other configuration options in RippleThemeConfiguration and RippleConfiguration")]
    pub const RippleAlpha: RippleAlpha = RippleAlpha::new(
        StateTokens::DraggedStateLayerOpacity,
        StateTokens::FocusStateLayerOpacity,
        StateTokens::HoverStateLayerOpacity,
        StateTokens::PressedStateLayerOpacity,
    );

    /// Focus shown as a state layer at Material's focus opacity (Compose's `OpacityFocusThemeConfiguration`).
    pub const OpacityFocusThemeConfiguration: RippleThemeConfiguration =
        RippleThemeConfiguration { focus: RippleThemeConfigurationFocus::Opacity };

    /// Focus shown as an inset ring (Compose's `InsetFocusRingThemeConfiguration`): an outer stroke 2 dp wide on the
    /// outline, an inner one 3 dp wide 1 dp in (under it: a 1 dp ring of the inner color inside the outer one).
    pub const InsetFocusRingThemeConfiguration: RippleThemeConfiguration = RippleThemeConfiguration {
        focus: RippleThemeConfigurationFocus::InsetRing {
            outer_stroke_inset: Dp(0.0),
            outer_stroke_width: Dp(2.0),
            inner_stroke_inset: Dp(1.0),
            inner_stroke_width: Dp(3.0),
        },
    };

    /// The theme's default (Compose's `ThemeConfiguration`): the state layer.
    pub const ThemeConfiguration: RippleThemeConfiguration = RippleDefaults::OpacityFocusThemeConfiguration;
}

/// How focus shows in the ripples below (Compose's LocalRippleThemeConfiguration):
/// [`RippleDefaults::ThemeConfiguration`] by default; a theme's choice, applying to every component's ripple.
pub static LocalRippleThemeConfiguration: KompozitionLocal<RippleThemeConfiguration> =
    KompozitionLocal::new(|| RippleDefaults::ThemeConfiguration);

/// A theme's configuration of its ripples (Compose's RippleThemeConfiguration): how `focus` shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RippleThemeConfiguration {
    pub focus: RippleThemeConfigurationFocus,
}

/// Compose's `RippleThemeConfiguration(focus)`.
#[named(type)]
pub fn RippleThemeConfiguration(focus: RippleThemeConfigurationFocus) -> RippleThemeConfiguration {
    RippleThemeConfiguration { focus }
}

/// How focus shows (Compose's `RippleThemeConfiguration.Focus`): as a state layer at the focus opacity, or as an
/// inset ring of two strokes, the outer one `outer_stroke_inset` in from the component's focus ring shape and
/// `outer_stroke_width` wide, the inner one likewise (their colors: [`RippleConfigurationFocus::InsetRing`]'s, else
/// the color scheme's secondary and on-secondary).
///
/// Kotlin: `RippleThemeConfiguration.Focus`
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RippleThemeConfigurationFocus {
    Opacity,
    InsetRing { outer_stroke_inset: Dp, outer_stroke_width: Dp, inner_stroke_inset: Dp, inner_stroke_width: Dp },
}

/// How the ripples below look (Compose's material3 LocalRippleConfiguration): Material's (the content color, its
/// opacities) by default, another color or focus ring colors where provided; none (`None` provided): no ripples
/// there (a component that shows its interactions otherwise).
pub static LocalRippleConfiguration: KompozitionLocal<Option<RippleConfiguration>> =
    KompozitionLocal::new(|| Some(RippleConfiguration::default()));

/// A ripple's look (Compose's material3 RippleConfiguration): its `color` (unspecified: the content color's), its
/// focus ring's colors (`focus`; none: the theme's), and, deprecated, its alphas (none: Material's).
#[derive(Clone, Copy, PartialEq)]
pub struct RippleConfiguration {
    pub color: Color,
    pub focus: Option<RippleConfigurationFocus>,
    #[deprecated(
        note = "Use other configuration options in RippleThemeConfiguration, RippleConfiguration and ripple. Changing \
                whether focus is displayed by opacity or inset focus rings is changed by providing different values \
                with LocalRippleThemeConfiguration. Disabling individual types of interactions are displayed by a \
                specific ripple can be done with the boolean parameters on ripple."
    )]
    pub ripple_alpha: Option<RippleAlpha>,
}

impl RippleConfiguration {
    /// Compose's deprecated `RippleConfiguration(color, rippleAlpha)`.
    pub const fn new(color: Color, ripple_alpha: Option<RippleAlpha>) -> RippleConfiguration {
        RippleConfiguration { color, focus: None, ripple_alpha }
    }

    /// Compose's `RippleConfiguration(focus, color)`: a ripple of `color` whose focus is `focus`.
    pub const fn with_focus(focus: Option<RippleConfigurationFocus>, color: Color) -> RippleConfiguration {
        RippleConfiguration { color, focus, ripple_alpha: None }
    }
}

/// Compose's `RippleConfiguration(color = Color.Unspecified)`, `RippleConfiguration(focus, color)` and the
/// deprecated `RippleConfiguration(color, rippleAlpha)`, by their names (a Kotlin call giving `focus` names it).
#[named(type)]
pub fn RippleConfiguration(
    #[default(Color::Unspecified)] color: Color,
    #[default(None)] ripple_alpha: Option<RippleAlpha>,
    #[default(None)] focus: Option<RippleConfigurationFocus>,
) -> RippleConfiguration {
    RippleConfiguration { color, focus, ripple_alpha }
}

impl Default for RippleConfiguration {
    fn default() -> RippleConfiguration {
        RippleConfiguration::new(Color::Unspecified, None)
    }
}

/// How a configured ripple's focus shows (Compose's `RippleConfiguration.Focus`): as the theme says with its
/// opacity, or, where the theme shows an inset ring, in these colors.
///
/// Kotlin: `RippleConfiguration.Focus`
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RippleConfigurationFocus {
    Opacity,
    InsetRing { outer_stroke_color: Color, inner_stroke_color: Color },
}

/// Compose's toString.
impl fmt::Display for RippleConfiguration {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "RippleConfiguration(color={:?}, focus=", self.color)?;
        match &self.focus {
            Some(focus) => write!(f, "{focus:?}")?,
            None => f.write_str("null")?,
        }
        match &self.ripple_alpha {
            Some(a) => write!(f, ", rippleAlpha={a})"),
            None => f.write_str(", rippleAlpha=null)"),
        }
    }
}

impl fmt::Debug for RippleConfiguration {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Which interactions a ripple shows (`ripple`'s `enable…Indication`).
#[derive(Clone, Copy, PartialEq)]
struct Enabled {
    press: bool,
    focus: bool,
    hover: bool,
    drag: bool,
}

/// The ripple's factory (Compose's RippleNodeFactory): equal to another of the same bounds, radius, color (its
/// producer the same one), focus ring shape and enabled interactions.
struct RippleNodeFactory {
    bounded: bool,
    radius: Dp,
    color_producer: Option<ColorProducer>,
    color: Color,
    focus_ring_shape: Arc<dyn Shape>,
    enabled: Enabled,
}

impl RippleNodeFactory {
    fn new(
        bounded: bool,
        radius: Dp,
        color_producer: Option<ColorProducer>,
        color: Color,
        focus_ring_shape: Option<Arc<dyn Shape>>,
        enabled: Enabled,
    ) -> RippleNodeFactory {
        // (no shape: one following the ripple's radius where it has one, else the component's bounds)
        let focus_ring_shape = focus_ring_shape.unwrap_or_else(|| {
            if radius.is_specified() {
                Arc::new(RoundedCornerShape(CornerSize::dp(radius)))
            } else {
                Arc::new(RectangleShape)
            }
        });
        RippleNodeFactory { bounded, radius, color_producer, color, focus_ring_shape, enabled }
    }
}

impl PartialEq for RippleNodeFactory {
    fn eq(&self, other: &Self) -> bool {
        // (as Kotlin's value classes compare: `Dp.Unspecified` and `Color.Unspecified` equal to themselves)
        self.bounded == other.bounded
            && self.radius.0.to_bits() == other.radius.0.to_bits()
            && self.color_producer == other.color_producer
            && self.color == other.color
            && *self.focus_ring_shape == *other.focus_ring_shape
            && self.enabled == other.enabled
    }
}

impl Indication for RippleNodeFactory {
    fn as_node_factory(&self) -> Option<&dyn IndicationNodeFactory> {
        Some(self)
    }
}

impl IndicationNodeFactory for RippleNodeFactory {
    fn create(&self, interaction_source: InteractionSource) -> Box<dyn ModifierNode> {
        let color = self.color;
        let color_producer = self.color_producer.clone().unwrap_or_else(|| ColorProducer::new(move || color));
        Box::new(DelegatingThemeAwareRippleNode {
            interaction_source,
            bounded: self.bounded,
            radius: self.radius,
            color: color_producer,
            focus_ring_shape: self.focus_ring_shape.clone(),
            enabled: self.enabled,
            ripple_node: None,
            handle: None,
        })
    }
}

/// The node of a ripple (Compose's DelegatingThemeAwareRippleNode): it delegates to a ripple node while
/// [`LocalRippleConfiguration`] gives a configuration; the ripple node's configuration worked out of the theme's
/// (its motion scheme and colors), [`LocalRippleThemeConfiguration`] and [`LocalRippleConfiguration`], its colors
/// read from them and the content color as it draws.
struct DelegatingThemeAwareRippleNode {
    interaction_source: InteractionSource,
    bounded: bool,
    radius: Dp,
    color: ColorProducer,
    focus_ring_shape: Arc<dyn Shape>,
    enabled: Enabled,
    ripple_node: Option<DelegatedNode<IndicationNode>>,
    handle: Option<NodeHandle>,
}

/// What the ripple node's configuration was last worked out of, and it (Compose's cached… fields): worked out again
/// only when one of them changes (the shape, bounds, radius and enabled interactions make another node).
struct ConfigurationCache {
    theme_configuration: RippleThemeConfiguration,
    configuration: Option<RippleConfiguration>,
    motion_scheme: MotionScheme,
    node_configuration: RippleNodeConfiguration,
}

impl DelegatingThemeAwareRippleNode {
    fn update_configuration(&mut self) {
        let Some(cx) = self.handle.as_ref().and_then(NodeHandle::cx) else { return };
        let configuration = cx.observe_reads(|| cx.current_value_of(&LocalRippleConfiguration));
        match configuration {
            None => self.remove_ripple(&cx),
            Some(_) if self.ripple_node.is_none() => self.attach_new_ripple(&cx),
            Some(_) => {}
        }
    }

    fn attach_new_ripple(&mut self, cx: &NodeCx) {
        let handle = cx.handle();
        let color = self.color.clone();
        let read = handle.clone();
        // The ripple's color: the one asked for, else the configuration's, else the content color's.
        let calculate_color = ColorProducer::new(move || {
            let user_defined_color = color.get();
            if user_defined_color.is_specified() {
                return user_defined_color;
            }
            let Some(cx) = read.cx() else { return Color::Unspecified };
            match cx.current_value_of(&LocalRippleConfiguration) {
                Some(c) if c.color.is_specified() => c.color,
                _ => cx.current_value_of(&LocalContentColor),
            }
        });
        // The focus ring's: the configuration's, else the color scheme's secondary and on-secondary.
        let ring_color =
            |outer: bool| {
                let read = handle.clone();
                ColorProducer::new(move || {
                    let Some(cx) = read.cx() else { return Color::Unspecified };
                    match cx.current_value_of(&LocalRippleConfiguration).and_then(|c| c.focus) {
                        Some(RippleConfigurationFocus::InsetRing { outer_stroke_color, inner_stroke_color }) => {
                            if outer { outer_stroke_color } else { inner_stroke_color }
                        }
                        _ => {
                            let scheme = cx.current_value_of(&LocalMaterialTheme).color_scheme;
                            if outer { scheme.secondary } else { scheme.on_secondary }
                        }
                    }
                })
            };
        let calculate_outer_stroke_color = ring_color(true);
        let calculate_inner_stroke_color = ring_color(false);
        let (bounded, radius, enabled, shape) =
            (self.bounded, self.radius, self.enabled, self.focus_ring_shape.clone());
        let cache: RefCell<Option<ConfigurationCache>> = RefCell::new(None);
        let calculate_ripple_node_configuration = move || {
            let Some(cx) = handle.cx() else {
                return cache
                    .borrow()
                    .as_ref()
                    .map(|c| c.node_configuration.clone())
                    .unwrap_or_else(|| unconfigured(bounded, radius, calculate_color.clone()));
            };
            let theme: MaterialThemeValues = cx.current_value_of(&LocalMaterialTheme);
            let motion_scheme = theme.motion_scheme;
            let theme_configuration = cx.current_value_of(&LocalRippleThemeConfiguration);
            // (none removes the ripple: it is there in use)
            let configuration = cx.current_value_of(&LocalRippleConfiguration);
            if let Some(c) = cache.borrow().as_ref()
                && c.theme_configuration == theme_configuration
                && c.configuration == configuration
                && c.motion_scheme == motion_scheme
            {
                return c.node_configuration.clone();
            }
            let alpha = configuration.and_then(|c| c.ripple_alpha);
            let press_configuration = if enabled.press {
                PressConfiguration::Opacity(alpha.map_or(StateTokens::PressedStateLayerOpacity, |a| a.pressed_alpha))
            } else {
                PressConfiguration::None
            };
            let focus_configuration = if enabled.focus {
                match theme_configuration.focus {
                    RippleThemeConfigurationFocus::Opacity => FocusConfiguration::Opacity(
                        alpha.map_or(StateTokens::FocusStateLayerOpacity, |a| a.focused_alpha),
                    ),
                    RippleThemeConfigurationFocus::InsetRing {
                        outer_stroke_inset,
                        outer_stroke_width,
                        inner_stroke_inset,
                        inner_stroke_width,
                    } => FocusConfiguration::InsetRing(InsetRing {
                        shape: shape.clone(),
                        outer_stroke_inset,
                        outer_stroke_width,
                        outer_stroke_color: calculate_outer_stroke_color.clone(),
                        inner_stroke_inset,
                        inner_stroke_width,
                        inner_stroke_color: calculate_inner_stroke_color.clone(),
                        focusing_animation_spec: motion_scheme.fast_spatial_spec(),
                        unfocusing_animation_spec: motion_scheme.fast_effects_spec(),
                    }),
                }
            } else {
                FocusConfiguration::None
            };
            let hover_configuration = if enabled.hover {
                HoverConfiguration::Opacity(alpha.map_or(StateTokens::HoverStateLayerOpacity, |a| a.hovered_alpha))
            } else {
                HoverConfiguration::None
            };
            let drag_configuration = if enabled.drag {
                DragConfiguration::Opacity(alpha.map_or(StateTokens::DraggedStateLayerOpacity, |a| a.dragged_alpha))
            } else {
                DragConfiguration::None
            };
            let node_configuration = RippleNodeConfiguration {
                is_bounded: bounded,
                radius,
                color: calculate_color.clone(),
                press_configuration,
                focus_configuration,
                hover_configuration,
                drag_configuration,
            };
            *cache.borrow_mut() = Some(ConfigurationCache {
                theme_configuration,
                configuration,
                motion_scheme,
                node_configuration: node_configuration.clone(),
            });
            node_configuration
        };
        let node = create_ripple_modifier_node(self.interaction_source.clone(), calculate_ripple_node_configuration);
        self.ripple_node = Some(cx.delegate(IndicationNode::new(node)));
    }

    fn remove_ripple(&mut self, cx: &NodeCx) {
        if let Some(node) = self.ripple_node.take() {
            cx.undelegate(&node);
        }
    }
}

/// A configuration before the node is anywhere to read its theme (never drawn: a ripple node reads its
/// configuration once attached): no interaction shown.
fn unconfigured(bounded: bool, radius: Dp, color: ColorProducer) -> RippleNodeConfiguration {
    RippleNodeConfiguration {
        is_bounded: bounded,
        radius,
        color,
        press_configuration: PressConfiguration::None,
        focus_configuration: FocusConfiguration::None,
        hover_configuration: HoverConfiguration::None,
        drag_configuration: DragConfiguration::None,
    }
}

impl ModifierNode for DelegatingThemeAwareRippleNode {
    node_capabilities!(observer);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
        self.update_configuration();
    }
}

impl ObserverModifierNode for DelegatingThemeAwareRippleNode {
    fn on_observed_reads_changed(&mut self) {
        self.update_configuration();
    }
}
