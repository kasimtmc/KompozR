//! KompozR's Layer Panel: a panel along an edge of the screen (a layer window, `Window(layer = WindowLayer(..))`) and,
//! as its button is pressed, a launcher in the middle of the screen that takes the keyboard as it is clicked and closes
//! on Escape. Written in Rust ([`Shell`]) and in Kotlin's syntax (`src/shell.kr`, read by `kompoz_file!`); the same
//! windows. [`Config`] reads the environment, so each anchor, level and keyboard can be tried (README.md).

#![allow(non_snake_case)]

use kompoz::prelude::*;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("src/shell.kr");
}

pub use kotlin::ApplicationScopeKotlinShellExt;

/// What the environment asks of the panel: `LAYER_ANCHOR` (a [`LayerAnchor`]'s name in lower case with underscores,
/// `top_start`; `none`: a plain undecorated window, no layer), `LAYER_LEVEL` (`background`, `bottom`, `top`,
/// `overlay`), `LAYER_KEYBOARD` (`none`, `on_demand`, `exclusive`), `LAYER_RESERVE` (`0` reserves no space),
/// `LAYER_MARGIN` (dp), `LAYER_TRANSPARENT` (`1`: a translucent panel on a transparent window).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    /// The panel's layer; none for a plain window.
    pub layer: Option<WindowLayer>,
    pub transparent: bool,
}

impl Config {
    /// The configuration of the process's environment.
    pub fn from_env() -> Config {
        Config::from(|name| std::env::var(name).ok())
    }

    /// The configuration of `get`'s variables.
    pub fn from(get: impl Fn(&str) -> Option<String>) -> Config {
        let var = |name: &str| get(name).map(|v| v.trim().to_ascii_lowercase());
        let transparent = var("LAYER_TRANSPARENT").is_some_and(|v| v == "1");
        let anchor = var("LAYER_ANCHOR").unwrap_or_else(|| "top".to_string());
        if anchor == "none" {
            return Config { layer: None, transparent };
        }
        let layer = named_args!(WindowLayer(
            anchor = parse_anchor(&anchor).unwrap_or(LayerAnchor::Top),
            level = var("LAYER_LEVEL").as_deref().and_then(parse_level).unwrap_or(LayerLevel::Top),
            keyboard = var("LAYER_KEYBOARD").as_deref().and_then(parse_keyboard).unwrap_or(LayerKeyboard::None),
            reserve_space = var("LAYER_RESERVE").is_none_or(|v| v != "0"),
            margin = Dp(var("LAYER_MARGIN").and_then(|v| v.parse().ok()).unwrap_or(0.0))
        ));
        Config { layer: Some(layer), transparent }
    }

    /// A line saying what the panel is, shown in it.
    pub fn label(&self) -> String {
        match &self.layer {
            None => "plain window".to_string(),
            Some(l) => format!("{:?} {:?} {:?} reserve={}", l.anchor, l.level, l.keyboard, l.reserve_space),
        }
    }
}

fn parse_anchor(name: &str) -> Option<LayerAnchor> {
    Some(match name {
        "top" => LayerAnchor::Top,
        "bottom" => LayerAnchor::Bottom,
        "center" => LayerAnchor::Center,
        "fill" => LayerAnchor::Fill,
        "start" => LayerAnchor::Start,
        "end" => LayerAnchor::End,
        "top_start" => LayerAnchor::TopStart,
        "top_end" => LayerAnchor::TopEnd,
        "bottom_start" => LayerAnchor::BottomStart,
        "bottom_end" => LayerAnchor::BottomEnd,
        "left" => LayerAnchor::Left,
        "right" => LayerAnchor::Right,
        "top_left" => LayerAnchor::TopLeft,
        "top_right" => LayerAnchor::TopRight,
        "bottom_left" => LayerAnchor::BottomLeft,
        "bottom_right" => LayerAnchor::BottomRight,
        _ => return None,
    })
}

fn parse_level(name: &str) -> Option<LayerLevel> {
    Some(match name {
        "background" => LayerLevel::Background,
        "bottom" => LayerLevel::Bottom,
        "top" => LayerLevel::Top,
        "overlay" => LayerLevel::Overlay,
        _ => return None,
    })
}

fn parse_keyboard(name: &str) -> Option<LayerKeyboard> {
    Some(match name {
        "none" => LayerKeyboard::None,
        "on_demand" => LayerKeyboard::OnDemand,
        "exclusive" => LayerKeyboard::Exclusive,
        _ => return None,
    })
}

/// A panel (a window of `layer`; none: a plain undecorated one) and, as its button is pressed, a launcher in the middle
/// of the screen: a layer at the overlay level that takes the keyboard as it is clicked; Escape closes it.
#[kompozable]
pub fn Shell(app: ApplicationScope, layer: Option<WindowLayer>, transparent: bool, label: String) {
    let mut launcher = remember(mutable_state_of(false));
    Window(
        on_close_request = { app.exit_application() },
        title = "Layer panel".to_string(),
        undecorated = true,
        transparent = transparent,
        layer = layer,
        state = remember_window_state(size = DpSize(300.dp(), 36.dp())),
        content = |_: &FrameWindowScope| {
            Row(
                modifier = Modifier
                    .fill_max_size()
                    .background(Color(0xFFDDE3F0_i64).copy(alpha = if transparent { 0.6 } else { 1.0 })),
                content = || {
                    Button(on_click = launcher = true, content = { Text("Apps") });
                    Text(label.clone(), modifier = Modifier.padding_sides(start = 8.dp(), top = 8.dp()));
                },
            );
        },
    );
    if launcher {
        Window(
            on_close_request = launcher = false,
            title = "Launcher".to_string(),
            undecorated = true,
            layer = Some(named_args!(WindowLayer(
                anchor = LayerAnchor::Center,
                level = LayerLevel::Overlay,
                keyboard = LayerKeyboard::OnDemand
            ))),
            state = remember_window_state(size = DpSize(480.dp(), 320.dp())),
            content = |_: &FrameWindowScope| {
                Column(
                    modifier = Modifier.fill_max_size().background(Color::White).padding(16.dp()),
                    content = || Text("Type to search; Escape closes"),
                );
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(vars: &[(&str, &str)]) -> Config {
        Config::from(|name| vars.iter().find(|v| v.0 == name).map(|v| v.1.to_string()))
    }

    #[test]
    fn the_default_is_a_reserving_top_panel_that_takes_no_keyboard() {
        let layer = config(&[]).layer.expect("a layer");
        assert_eq!(layer.anchor, LayerAnchor::Top);
        assert_eq!((layer.level, layer.keyboard, layer.reserve_space), (LayerLevel::Top, LayerKeyboard::None, true));
    }

    #[test]
    fn the_variables_set_each_part() {
        let c = config(&[
            ("LAYER_ANCHOR", "Bottom_End"),
            ("LAYER_LEVEL", "overlay"),
            ("LAYER_KEYBOARD", "exclusive"),
            ("LAYER_RESERVE", "0"),
            ("LAYER_MARGIN", "8"),
            ("LAYER_TRANSPARENT", "1"),
        ]);
        let layer = c.layer.expect("a layer");
        assert_eq!(layer.anchor, LayerAnchor::BottomEnd);
        assert_eq!(
            (layer.level, layer.keyboard, layer.reserve_space),
            (LayerLevel::Overlay, LayerKeyboard::Exclusive, false)
        );
        assert_eq!(layer.margin, Dp(8.0));
        assert!(c.transparent);
        assert_eq!(config(&[("LAYER_ANCHOR", "none")]).layer, None);
    }

    #[test]
    fn every_anchor_has_a_name() {
        for name in [
            "top",
            "bottom",
            "center",
            "fill",
            "start",
            "end",
            "top_start",
            "top_end",
            "bottom_start",
            "bottom_end",
            "left",
            "right",
            "top_left",
            "top_right",
            "bottom_left",
            "bottom_right",
        ] {
            assert!(parse_anchor(name).is_some(), "{name}");
        }
    }
}
