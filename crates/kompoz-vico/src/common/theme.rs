use kompoz_graphics::Color;
use kompoz_material3::MaterialTheme;
use kompoz_runtime::{KompozitionLocal, KompozitionLocalProvider, KotlinProperties, kompozable, named, remember_keyed};
use kompoz_ui::platform::is_system_in_dark_theme;

/// The colors of a candlestick layer's candles (Vico's `VicoTheme.CandlestickCartesianLayerColors`).
///
/// Kotlin: `VicoTheme.CandlestickCartesianLayerColors`
#[derive(Clone, Copy, PartialEq, Debug, KotlinProperties)]
pub struct CandlestickCartesianLayerColors {
    pub bullish: Color,
    pub neutral: Color,
    pub bearish: Color,
}

/// Candles' colors.
///
/// Kotlin: `VicoTheme.CandlestickCartesianLayerColors(bullish: Color, neutral: Color, bearish: Color)`
#[named(type)]
pub fn CandlestickCartesianLayerColors(
    bullish: Color,
    neutral: Color,
    bearish: Color,
) -> CandlestickCartesianLayerColors {
    CandlestickCartesianLayerColors { bullish, neutral, bearish }
}

/// The colors charts have by default (Vico's `VicoTheme`): their layers' (each series the next one), the axes' lines,
/// ticks and guidelines, their labels.
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct VicoTheme {
    pub candlestick_cartesian_layer_colors: CandlestickCartesianLayerColors,
    pub column_cartesian_layer_colors: Vec<Color>,
    pub line_cartesian_layer_colors: Vec<Color>,
    pub pie_chart_colors: Vec<Color>,
    pub line_color: Color,
    pub text_color: Color,
}

/// A theme (Vico's `VicoTheme`).
#[named(type)]
pub fn VicoTheme(
    candlestick_cartesian_layer_colors: CandlestickCartesianLayerColors,
    column_cartesian_layer_colors: Vec<Color>,
    #[default(column_cartesian_layer_colors.clone())] line_cartesian_layer_colors: Vec<Color>,
    #[default(column_cartesian_layer_colors.clone())] pie_chart_colors: Vec<Color>,
    line_color: Color,
    text_color: Color,
) -> VicoTheme {
    VicoTheme {
        candlestick_cartesian_layer_colors,
        column_cartesian_layer_colors,
        line_cartesian_layer_colors,
        pie_chart_colors,
        line_color,
        text_color,
    }
}

impl VicoTheme {
    fn of(neutral: Color, line_color: Color) -> VicoTheme {
        let colors = vec![Color(0xff3287ffu32), Color(0xff0ac285u32), Color(0xffffab02u32)];
        VicoTheme {
            candlestick_cartesian_layer_colors: CandlestickCartesianLayerColors {
                bullish: Color(0xff0ac285u32),
                neutral,
                bearish: Color(0xffe8304fu32),
            },
            column_cartesian_layer_colors: colors.clone(),
            line_cartesian_layer_colors: colors.clone(),
            pie_chart_colors: colors,
            line_color,
            text_color: neutral,
        }
    }

    /// Vico's light colors.
    pub fn light() -> VicoTheme {
        VicoTheme::of(Color::Black, Color(0xffbcbfc2u32))
    }

    /// Vico's dark colors.
    pub fn dark() -> VicoTheme {
        VicoTheme::of(Color::White, Color(0xff494c50u32))
    }
}

#[named]
impl VicoTheme {
    /// This with those given in place of its own (Vico's `copy`).
    pub fn copy(
        &self,
        #[default(self.candlestick_cartesian_layer_colors)]
        candlestick_cartesian_layer_colors: CandlestickCartesianLayerColors,
        #[default(self.column_cartesian_layer_colors.clone())] column_cartesian_layer_colors: Vec<Color>,
        #[default(self.line_cartesian_layer_colors.clone())] line_cartesian_layer_colors: Vec<Color>,
        #[default(self.pie_chart_colors.clone())] pie_chart_colors: Vec<Color>,
        #[default(self.line_color)] line_color: Color,
        #[default(self.text_color)] text_color: Color,
    ) -> VicoTheme {
        VicoTheme {
            candlestick_cartesian_layer_colors,
            column_cartesian_layer_colors,
            line_cartesian_layer_colors,
            pie_chart_colors,
            line_color,
            text_color,
        }
    }
}

static LocalVicoTheme: KompozitionLocal<Option<VicoTheme>> = KompozitionLocal::new(|| None);

/// The theme in effect (Vico's `vicoTheme`): the one [`ProvideVicoTheme`] gives, else Vico's light or dark colors as
/// the system is.
#[kompozable]
pub fn vico_theme() -> VicoTheme {
    let dark = is_system_in_dark_theme();
    LocalVicoTheme.current().unwrap_or_else(|| if dark { VicoTheme::dark() } else { VicoTheme::light() })
}

/// Gives the charts in `content` a theme (Vico's `ProvideVicoTheme`).
#[kompozable]
pub fn ProvideVicoTheme(theme: VicoTheme, content: impl Fn() + 'static) {
    KompozitionLocalProvider(&[LocalVicoTheme.provides(Some(theme))], content);
}

/// The Material theme's colors as a [`VicoTheme`] (Vico's `rememberM3VicoTheme`, its compose-m3 module): the layers'
/// primary, secondary and tertiary, the lines' outline, the labels' onBackground (`None`, Kotlin's default).
#[kompozable]
pub fn remember_m3_vico_theme(
    #[default(None)] candlestick_cartesian_layer_colors: Option<CandlestickCartesianLayerColors>,
    #[default(None)] column_cartesian_layer_colors: Option<Vec<Color>>,
    #[default(None)] line_cartesian_layer_colors: Option<Vec<Color>>,
    #[default(None)] pie_chart_colors: Option<Vec<Color>>,
    #[default(None)] line_color: Option<Color>,
    #[default(None)] text_color: Option<Color>,
) -> VicoTheme {
    let scheme = MaterialTheme::color_scheme();
    let dark = is_system_in_dark_theme();
    let columns =
        column_cartesian_layer_colors.unwrap_or_else(|| vec![scheme.primary, scheme.secondary, scheme.tertiary]);
    let theme = VicoTheme {
        candlestick_cartesian_layer_colors: candlestick_cartesian_layer_colors.unwrap_or_else(|| {
            let default = if dark { VicoTheme::dark() } else { VicoTheme::light() };
            default.candlestick_cartesian_layer_colors
        }),
        line_cartesian_layer_colors: line_cartesian_layer_colors.unwrap_or_else(|| columns.clone()),
        pie_chart_colors: pie_chart_colors.unwrap_or_else(|| columns.clone()),
        column_cartesian_layer_colors: columns,
        line_color: line_color.unwrap_or(scheme.outline),
        text_color: text_color.unwrap_or(scheme.on_background),
    };
    remember_keyed(theme.clone(), move || theme)
}
