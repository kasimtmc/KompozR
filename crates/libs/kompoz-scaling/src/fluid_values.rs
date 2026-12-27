//! Fluid values (CSS's `clamp()` with a width-relative middle): a size, a spacing or a text size given as a range,
//! worked out from the window's width between the policy's `min_width` and `max_width` — the least at or under the
//! one, the most at or over the other, in a straight line between.

use crate::policy::SmoothScalingPolicy;
use crate::scaling::{LocalSmoothScaling, window_size_dp};
use kompoz_graphics::{Dp, TextUnit, TextUnitType};
use kompoz_runtime::{derived_state_of, kompozable, remember_keyed};

/// How far `width` is between `from` and `to`, 0 to 1 (0 at or under `from`, 1 at or over `to`; `from` == `to`: a
/// step there). `from` over `to` turns it around (1 at `to`… 0 at `from`).
///
/// Kotlin: `fluidFraction(width: Float, from: Float, to: Float): Float`
pub fn fluid_fraction(width: f32, from: f32, to: f32) -> f32 {
    if !(width.is_finite() && from.is_finite() && to.is_finite()) {
        return 0.0;
    }
    if from == to {
        return if width >= to { 1.0 } else { 0.0 };
    }
    ((width - from) / (to - from)).clamp(0.0, 1.0)
}

/// A fluid value: `min` at or under `from`, `max` at or over `to`, in a straight line between (CSS's
/// `clamp(min, min + (max − min)·(width − from)/(to − from), max)`).
///
/// Kotlin: `fluidValue(min: Float, max: Float, width: Float, from: Float, to: Float): Float`
pub fn fluid_value(min: f32, max: f32, width: f32, from: f32, to: f32) -> f32 {
    min + (max - min) * fluid_fraction(width, from, to)
}

/// `value` to the nearest quarter (what a fluid value moves by: a scope reading one is composed again for a step it
/// can be seen to move, not for every pixel of a drag).
pub(crate) fn quarter(value: f32) -> f32 {
    (value * 4.0).round() / 4.0
}

/// The range a call says (`from`, `to`; unspecified: the policy's), in dp.
fn range_of(policy: &SmoothScalingPolicy, from: Dp, to: Dp) -> (f32, f32) {
    let from = if from.0.is_nan() { policy.min_width } else { from };
    let to = if to.0.is_nan() { policy.max_width } else { to };
    (from.0, to.0)
}

/// A fluid dp value for a window `width` dp wide under `policy`: [`fluid_value`] of `min` and `max` over the policy's
/// range (or `from`, `to`), times the policy's `spacing_scale`, to a quarter dp.
pub fn fluid_dp_at(policy: &SmoothScalingPolicy, min: Dp, max: Dp, from: Dp, to: Dp, width: f32) -> Dp {
    let (from, to) = range_of(policy, from, to);
    Dp(quarter(fluid_value(min.0, max.0, width, from, to) * policy.spacing_scale))
}

/// A fluid text size for a window `width` dp wide under `policy`: [`fluid_value`] of `min` and `max` (sp; each end
/// raised to the policy's `min_text_size` first), to a quarter sp. Still sp: the font scale multiplies it where the
/// text is laid out, after (the user's text size wins). An em or unspecified `min` is given back as it is.
pub fn fluid_sp_at(
    policy: &SmoothScalingPolicy,
    min: TextUnit,
    max: TextUnit,
    from: Dp,
    to: Dp,
    width: f32,
) -> TextUnit {
    if !min.is_sp() || !max.is_sp() {
        return min;
    }
    let floor = if policy.min_text_size.is_sp() { policy.min_text_size.value() } else { 0.0 };
    let (lo, hi) = (min.value().max(floor), max.value().max(floor));
    let (from, to) = range_of(policy, from, to);
    TextUnit::new(quarter(fluid_value(lo, hi, width, from, to)), TextUnitType::Sp)
}

/// A size or a spacing that follows the window's width (KompozR's own): `min` while the window is as narrow as the
/// policy's `min_width` (or `from`) or narrower, `max` from its `max_width` (or `to`) on, in a straight line between,
/// times the policy's `spacing_scale`. Under a [`SmoothScaling`](crate::SmoothScaling) its policy's; elsewhere the
/// standard one's. Read through a derived state: a scope using it is composed again only when it moves by a quarter
/// dp.
///
/// Kotlin: `fluid(min: Dp, max: Dp, from: Dp = Dp.Unspecified, to: Dp = Dp.Unspecified): Dp`
#[kompozable]
pub fn fluid(min: Dp, max: Dp, #[default(Dp::Unspecified)] from: Dp, #[default(Dp::Unspecified)] to: Dp) -> Dp {
    let info = LocalSmoothScaling.current();
    let window = window_size_dp();
    let keys = (min, max, from, to, info.clone(), window.clone());
    let state = remember_keyed(keys, move || {
        derived_state_of(move || {
            let width = info.as_ref().map_or_else(|| window.width(), |i| i.width());
            let policy = info.as_ref().map_or_else(SmoothScalingPolicy::default, |i| i.policy().clone());
            fluid_dp_at(&policy, min, max, from, to, width)
        })
    });
    state.get()
}

/// A text size that follows the window's width (KompozR's own; Kotlin's `fluid(18.sp, 28.sp)`): as
/// [`fluid`] for sp, each end raised to the policy's `min_text_size` (12 sp in the standard profile) so text never
/// gets too small to read; the system's font scale multiplies it where the text is laid out (it stays sp), so the
/// user's text size always wins. An em or unspecified `min` is given back as it is.
///
/// Kotlin: `fluid(min: TextUnit, max: TextUnit, from: Dp = Dp.Unspecified, to: Dp = Dp.Unspecified): TextUnit`
#[kompozable]
pub fn fluid_sp(
    min: TextUnit,
    max: TextUnit,
    #[default(Dp::Unspecified)] from: Dp,
    #[default(Dp::Unspecified)] to: Dp,
) -> TextUnit {
    let info = LocalSmoothScaling.current();
    let window = window_size_dp();
    let keys = (min, max, from, to, info.clone(), window.clone());
    let state = remember_keyed(keys, move || {
        derived_state_of(move || {
            let width = info.as_ref().map_or_else(|| window.width(), |i| i.width());
            let policy = info.as_ref().map_or_else(SmoothScalingPolicy::default, |i| i.policy().clone());
            fluid_sp_at(&policy, min, max, from, to, width)
        })
    });
    state.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SmoothScalingDefaults;

    #[test]
    fn fractions_clamp_at_their_ends() {
        assert_eq!(fluid_fraction(100.0, 360.0, 1440.0), 0.0);
        assert_eq!(fluid_fraction(360.0, 360.0, 1440.0), 0.0);
        assert_eq!(fluid_fraction(900.0, 360.0, 1440.0), 0.5);
        assert_eq!(fluid_fraction(1440.0, 360.0, 1440.0), 1.0);
        assert_eq!(fluid_fraction(3000.0, 360.0, 1440.0), 1.0);
        // (turned around, a step, nothing known)
        assert_eq!(fluid_fraction(1440.0, 1440.0, 360.0), 0.0);
        assert_eq!(fluid_fraction(360.0, 1440.0, 360.0), 1.0);
        assert_eq!(fluid_fraction(599.0, 600.0, 600.0), 0.0);
        assert_eq!(fluid_fraction(600.0, 600.0, 600.0), 1.0);
        assert_eq!(fluid_fraction(f32::NAN, 0.0, 1.0), 0.0);
    }

    #[test]
    fn values_go_in_a_straight_line() {
        assert_eq!(fluid_value(18.0, 28.0, 360.0, 360.0, 1440.0), 18.0);
        assert_eq!(fluid_value(18.0, 28.0, 900.0, 360.0, 1440.0), 23.0);
        assert_eq!(fluid_value(18.0, 28.0, 2000.0, 360.0, 1440.0), 28.0);
        // (a range that shrinks as the window grows)
        assert_eq!(fluid_value(24.0, 8.0, 900.0, 360.0, 1440.0), 16.0);
    }

    #[test]
    fn dp_values_scale_and_round_to_quarters() {
        let standard = SmoothScalingDefaults::standard();
        assert_eq!(fluid_dp_at(&standard, Dp(8.0), Dp(24.0), Dp::Unspecified, Dp::Unspecified, 900.0), Dp(16.0));
        assert_eq!(fluid_dp_at(&standard, Dp(8.0), Dp(24.0), Dp::Unspecified, Dp::Unspecified, 361.0), Dp(8.0));
        assert_eq!(fluid_dp_at(&standard, Dp(8.0), Dp(24.0), Dp(600.0), Dp(840.0), 720.0), Dp(16.0));
        let dense = SmoothScalingDefaults::dense();
        assert_eq!(fluid_dp_at(&dense, Dp(10.0), Dp(10.0), Dp::Unspecified, Dp::Unspecified, 900.0), Dp(8.0));
    }

    #[test]
    fn text_keeps_its_floor_and_stays_sp() {
        let standard = SmoothScalingDefaults::standard();
        let sp = |v: f32| TextUnit::new(v, TextUnitType::Sp);
        let u = Dp::Unspecified;
        assert_eq!(fluid_sp_at(&standard, sp(18.0), sp(28.0), u, u, 900.0), sp(23.0));
        // (a lower end under 12 sp raised to it; both under: 12 everywhere)
        assert_eq!(fluid_sp_at(&standard, sp(8.0), sp(16.0), u, u, 360.0), sp(12.0));
        assert_eq!(fluid_sp_at(&standard, sp(8.0), sp(10.0), u, u, 1440.0), sp(12.0));
        // (em passes through)
        let em = TextUnit::new(1.5, TextUnitType::Em);
        assert_eq!(fluid_sp_at(&standard, em, em, u, u, 900.0), em);
        // (a floor of 0: the app's own)
        let no_floor = SmoothScalingPolicy { min_text_size: sp(0.0), ..standard };
        assert_eq!(fluid_sp_at(&no_floor, sp(8.0), sp(16.0), u, u, 360.0), sp(8.0));
    }
}
