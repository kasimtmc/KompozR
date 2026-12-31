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
/// `overlay`), `LAYER_KEYBOARD` (`none`, `on_demand`, `exclusive`), `LAYER_RESERVE` (`0` or `false` reserves no space),
/// `LAYER_MARGIN` (dp), `LAYER_TRANSPARENT` (`1` or `true`: a translucent panel on a transparent window), `LAYER_CORNER` (dp,
/// the window's `corner_radius`) and `LAYER_SHADOW` (`0`/`false`: none; `1`/`true`: a default shadow of
/// [`DEFAULT_SHADOW`] dp; a number of dp: the shadow's blur radius), both only on a transparent panel (otherwise
/// ignored: they read 0). A value not accepted is an error.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    /// The panel's layer; none for a plain window.
    pub layer: Option<WindowLayer>,
    pub transparent: bool,
    /// The window's corner radius (`LAYER_CORNER`); 0 unless the panel is transparent.
    pub corner: Dp,
    /// The blur radius of the window's shadow (`LAYER_SHADOW`); 0: none; 0 unless the panel is transparent.
    pub shadow: Dp,
}

/// The shadow radius, in dp, that `LAYER_SHADOW=1` stands for.
pub const DEFAULT_SHADOW: f32 = 16.0;

impl Config {
    /// The configuration of the process's environment; an error names the variable and what it accepts.
    pub fn from_env() -> Result<Config, String> {
        Config::from(|name| std::env::var(name).ok())
    }

    /// The configuration of `get`'s variables (unset ones take their defaults; a value that isn't accepted is an
    /// error naming the variable and the accepted values, for every variable, also with `LAYER_ANCHOR=none`).
    pub fn from(get: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let var = |name: &str| get(name).map(|v| v.trim().to_ascii_lowercase());
        let bad = |name: &str, value: &str, accepted: &str| format!("{name}={value:?} is not accepted; use {accepted}");
        let flag = |name: &str, default: bool| -> Result<bool, String> {
            match var(name).as_deref() {
                None => Ok(default),
                Some("1" | "true") => Ok(true),
                Some("0" | "false") => Ok(false),
                Some(v) => Err(bad(name, v, "1, true, 0 or false")),
            }
        };
        let transparent = flag("LAYER_TRANSPARENT", false)?;
        let reserve_space = flag("LAYER_RESERVE", true)?;
        let anchor = match var("LAYER_ANCHOR").as_deref() {
            None => Some(LayerAnchor::Top),
            Some("none") => None,
            Some(v) => Some(parse_anchor(v).ok_or_else(|| bad("LAYER_ANCHOR", v, ANCHORS))?),
        };
        let level = match var("LAYER_LEVEL").as_deref() {
            None => LayerLevel::Top,
            Some(v) => parse_level(v).ok_or_else(|| bad("LAYER_LEVEL", v, "background, bottom, top or overlay"))?,
        };
        let keyboard = match var("LAYER_KEYBOARD").as_deref() {
            None => LayerKeyboard::None,
            Some(v) => parse_keyboard(v).ok_or_else(|| bad("LAYER_KEYBOARD", v, "none, on_demand or exclusive"))?,
        };
        let margin = match var("LAYER_MARGIN").as_deref() {
            None => 0.0,
            Some(v) => match v.parse::<f32>() {
                Ok(m) if m.is_finite() && m >= 0.0 => m,
                _ => return Err(bad("LAYER_MARGIN", v, "a number of dp, 0 or more")),
            },
        };
        let dp_var = |name: &str| -> Result<f32, String> {
            match var(name) {
                None => Ok(0.0),
                Some(v) => match v.parse::<f32>() {
                    Ok(m) if m.is_finite() && m >= 0.0 => Ok(m),
                    _ => Err(bad(name, &v, "a number of dp, 0 or more")),
                },
            }
        };
        let corner = dp_var("LAYER_CORNER")?;
        let shadow = match var("LAYER_SHADOW").as_deref() {
            None | Some("0" | "false") => 0.0,
            Some("1" | "true") => DEFAULT_SHADOW,
            Some(_) => dp_var("LAYER_SHADOW")?,
        };
        // (they shape an undecorated transparent window only)
        let (corner, shadow) = if transparent { (Dp(corner), Dp(shadow)) } else { (Dp(0.0), Dp(0.0)) };
        let layer = anchor.map(|anchor| {
            named_args!(WindowLayer(
                anchor = anchor,
                level = level,
                keyboard = keyboard,
                reserve_space = reserve_space,
                margin = Dp(margin)
            ))
        });
        Ok(Config { layer, transparent, corner, shadow })
    }

    /// A line saying what the panel is, shown in it.
    pub fn label(&self) -> String {
        match &self.layer {
            None => "plain window".to_string(),
            Some(l) => format!("{:?} {:?} {:?} reserve={}", l.anchor, l.level, l.keyboard, l.reserve_space),
        }
    }
}

/// The names `LAYER_ANCHOR` accepts, besides `none`.
const ANCHORS: &str = "top, bottom, center, fill, start, end, top_start, top_end, bottom_start, bottom_end, \
     left, right, top_left, top_right, bottom_left, bottom_right or none";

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
/// of the screen: a layer at the overlay level that takes the keyboard as it is clicked; Escape closes it
/// (`close_on_escape`: the panel's own Escape is its content's).
#[kompozable]
pub fn Shell(
    app: ApplicationScope,
    layer: Option<WindowLayer>,
    transparent: bool,
    corner: Dp,
    shadow: Dp,
    label: String,
) {
    let mut launcher = remember(mutable_state_of(false));
    Window(
        on_close_request = { app.exit_application() },
        title = "Layer panel".to_string(),
        undecorated = true,
        transparent = transparent,
        layer = layer,
        corner_radius = corner,
        shadow = if shadow.0 > 0.0 {
            Some(named_args!(ShapeShadow(radius = shadow, color = Color::Black.copy(alpha = 0.4))))
        } else {
            None
        },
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
                keyboard = LayerKeyboard::OnDemand,
                close_on_escape = true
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

    fn config(vars: &[(&str, &str)]) -> Result<Config, String> {
        Config::from(|name| vars.iter().find(|v| v.0 == name).map(|v| v.1.to_string()))
    }

    #[test]
    fn the_default_is_a_reserving_top_panel_that_takes_no_keyboard() {
        let layer = config(&[]).unwrap().layer.expect("a layer");
        assert_eq!(layer.anchor, LayerAnchor::Top);
        assert_eq!((layer.level, layer.keyboard, layer.reserve_space), (LayerLevel::Top, LayerKeyboard::None, true));
        assert_eq!(layer.margin, Dp(0.0));
    }

    #[test]
    fn the_variables_set_each_part() {
        let c = config(&[
            ("LAYER_ANCHOR", "Bottom_End"),
            ("LAYER_LEVEL", "overlay"),
            ("LAYER_KEYBOARD", "exclusive"),
            ("LAYER_RESERVE", "0"),
            ("LAYER_MARGIN", "8.5"),
            ("LAYER_TRANSPARENT", "1"),
        ])
        .unwrap();
        let layer = c.layer.expect("a layer");
        assert_eq!(layer.anchor, LayerAnchor::BottomEnd);
        assert_eq!(
            (layer.level, layer.keyboard, layer.reserve_space),
            (LayerLevel::Overlay, LayerKeyboard::Exclusive, false)
        );
        assert_eq!(layer.margin, Dp(8.5));
        assert!(c.transparent);
        assert_eq!((c.corner, c.shadow), (Dp(0.0), Dp(0.0)));
        assert_eq!(config(&[("LAYER_ANCHOR", "none")]).unwrap().layer, None);
        assert_eq!(
            config(&[("LAYER_KEYBOARD", "on_demand")]).unwrap().layer.unwrap().keyboard,
            LayerKeyboard::OnDemand
        );
    }

    #[test]
    fn corner_and_shadow_apply_to_a_transparent_panel_only() {
        let on = |extra: &[(&str, &str)]| {
            let mut v = vec![("LAYER_TRANSPARENT", "1")];
            v.extend_from_slice(extra);
            let c = config(&v).unwrap();
            (c.corner, c.shadow)
        };
        assert_eq!(on(&[]), (Dp(0.0), Dp(0.0)));
        assert_eq!(on(&[("LAYER_CORNER", "12")]), (Dp(12.0), Dp(0.0)));
        assert_eq!(on(&[("LAYER_SHADOW", "1")]), (Dp(0.0), Dp(DEFAULT_SHADOW)));
        assert_eq!(on(&[("LAYER_SHADOW", "true")]).1, Dp(DEFAULT_SHADOW));
        assert_eq!(on(&[("LAYER_SHADOW", "0")]).1, Dp(0.0));
        assert_eq!(on(&[("LAYER_SHADOW", "24.5"), ("LAYER_CORNER", "8")]), (Dp(8.0), Dp(24.5)));
        let c = config(&[("LAYER_CORNER", "12"), ("LAYER_SHADOW", "1")]).unwrap();
        assert_eq!((c.corner, c.shadow), (Dp(0.0), Dp(0.0)), "ignored without LAYER_TRANSPARENT");
    }

    #[test]
    fn the_flags_take_exactly_zero_one_true_false() {
        for (v, want) in [("0", false), ("1", true), ("true", true), ("FALSE", false), (" 1 ", true)] {
            assert_eq!(config(&[("LAYER_RESERVE", v)]).unwrap().layer.unwrap().reserve_space, want, "{v}");
            assert_eq!(config(&[("LAYER_TRANSPARENT", v)]).unwrap().transparent, want, "{v}");
        }
        for name in ["LAYER_RESERVE", "LAYER_TRANSPARENT"] {
            for v in ["", "2", "yes", "no", "on"] {
                let e = config(&[(name, v)]).unwrap_err();
                assert!(e.contains(name) && e.contains("1, true, 0 or false"), "{e}");
            }
        }
    }

    #[test]
    fn a_value_not_accepted_is_an_error_naming_the_variable() {
        for (name, value, accepted) in [
            ("LAYER_ANCHOR", "topp", "top_start"),
            ("LAYER_LEVEL", "above", "overlay"),
            ("LAYER_KEYBOARD", "always", "on_demand"),
            ("LAYER_MARGIN", "wide", "dp"),
            ("LAYER_MARGIN", "-1", "dp"),
            ("LAYER_MARGIN", "NaN", "dp"),
            ("LAYER_MARGIN", "inf", "dp"),
            ("LAYER_MARGIN", "", "dp"),
            ("LAYER_CORNER", "round", "dp"),
            ("LAYER_CORNER", "-2", "dp"),
            ("LAYER_SHADOW", "big", "dp"),
            ("LAYER_SHADOW", "-1", "dp"),
        ] {
            let e = config(&[(name, value)]).unwrap_err();
            assert!(e.starts_with(name) && e.contains(accepted), "{e}");
        }
        // (also beside LAYER_ANCHOR=none: the other variables are still read)
        assert!(config(&[("LAYER_ANCHOR", "none"), ("LAYER_LEVEL", "x")]).is_err());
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
