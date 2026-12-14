//! Marks on a slider's track without steps (KompozR's own, not Compose's: Compose draws ticks only for `steps`, which
//! also hold the value to them). [`SliderMarks`] says where — `SliderMarks.evenly(4)` as four steps' ticks would
//! stand, `SliderMarks.at(0.25f, 0.8f)` at fractions of the range — and `SliderDefaults.MarkedTrack(state, marks)`
//! ([`SliderDefaultsMarks`]) draws them on a track otherwise [`SliderDefaults.Track`](SliderDefaults::Track)'s, the
//! value still moving freely. Compose's own `SliderDefaults.Track` is untouched.

use kompoz_graphics::Dp;
use kompoz_material3::{
    DrawStopIndicator, DrawTick, MARKED_TRACK_INSIDE_CORNER_SIZE, MARKED_TRACK_THUMB_TRACK_GAP_SIZE,
    MarkedRangeTrackImpl, MarkedTrackImpl, RangeSliderState, SliderColors, SliderDefaults, SliderState, TrackMarks,
    slider_default_draw_tick,
};
use kompoz_runtime::{kompozable_block, named};
use kompoz_ui::Modifier;
use std::rc::Rc;

/// Where a marked track's marks stand, as fractions of the slider's range (0 its start, 1 its end; those outside
/// left out). KompozR's own. A value made by its companion: `SliderMarks.evenly(4)`, `SliderMarks.at(0.25f, 0.8f)`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SliderMarks {
    fractions: Option<Rc<[f32]>>,
}

/// The companion (Kotlin's `SliderMarks`, as in `SliderMarks.evenly(4)`): no marks.
#[allow(non_upper_case_globals)]
pub const SliderMarks: SliderMarks = SliderMarks { fractions: None };

// (plain methods, no builders: none has a default; `at` takes Kotlin's vararg as it is)
impl SliderMarks {
    /// `count` marks spread evenly between the range's ends (not on them), where `count` steps' ticks would be.
    ///
    /// Kotlin: `evenly(count: Int): SliderMarks`
    pub fn evenly(&self, count: i32) -> SliderMarks {
        let count = count.max(0);
        let fractions: Vec<f32> = (1..=count).map(|i| i as f32 / (count + 1) as f32).collect();
        SliderMarks { fractions: Some(fractions.into()) }
    }

    /// Marks at these fractions of the range (kept in order; those outside 0..1, or NaN, left out).
    ///
    /// Kotlin: `at(vararg fractions: Float): SliderMarks`
    pub fn at(&self, fractions: impl IntoIterator<Item = f32>) -> SliderMarks {
        let mut kept: Vec<f32> = fractions.into_iter().filter(|f| (0.0..=1.0).contains(f)).collect();
        kept.sort_by(f32::total_cmp);
        SliderMarks { fractions: Some(kept.into()) }
    }

    /// The marks' places of a value from `value_range`: `values`' places in it (Kotlin's `values(…)`,
    /// `SliderMarks.values(listOf(20f, 50f), 0f..100f)`).
    ///
    /// Kotlin: `values(values: List<Float>, valueRange: ClosedFloatingPointRange<Float>): SliderMarks`
    pub fn values(
        &self,
        values: impl IntoIterator<Item = f32>,
        value_range: std::ops::RangeInclusive<f32>,
    ) -> SliderMarks {
        let (start, end) = (*value_range.start(), *value_range.end());
        let span = end - start;
        let fractions = values.into_iter().map(move |v| if span == 0.0 { 0.0 } else { (v - start) / span });
        self.at(fractions)
    }

    /// The fractions marked, in order.
    pub fn fractions(&self) -> &[f32] {
        self.fractions.as_deref().unwrap_or(&[])
    }

    fn track_marks(&self, draw_mark: DrawTick) -> TrackMarks {
        TrackMarks { fractions: self.fractions.clone().unwrap_or_else(|| Rc::from([])), draw_mark }
    }
}

/// The marked tracks (KompozR's own), on [`SliderDefaults`]: `SliderDefaults.MarkedTrack(state, marks)`.
#[named(trait SliderDefaultsMarks)]
#[allow(non_snake_case)]
impl SliderDefaults {
    /// A slider's track with `marks` on it (KompozR's own): [`SliderDefaults::Track`]'s (with `track_corner_size`
    /// given, [`SliderDefaults::CornerSizeTrack`]'s; `centered`, [`SliderDefaults::CenteredTrack`]'s) and its
    /// parameters, a mark drawn by `draw_mark` (a tick by default) at each of `marks`' places — in the active tick
    /// color on the active stretch, the inactive one's elsewhere, none in the gaps round the thumb. The steps'
    /// ticks, if any, are drawn as well.
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    fn MarkedTrack(
        &self,
        slider_state: SliderState,
        marks: SliderMarks,
        #[default(Modifier)] modifier: Modifier,
        #[default(true)] enabled: bool,
        #[default(SliderDefaults.colors())] colors: SliderColors,
        #[default(None)] draw_stop_indicator: Option<Option<DrawStopIndicator>>,
        #[default(slider_default_draw_tick())] draw_mark: DrawTick,
        #[default(slider_default_draw_tick())] draw_tick: DrawTick,
        #[default(MARKED_TRACK_THUMB_TRACK_GAP_SIZE)] thumb_track_gap_size: Dp,
        #[default(MARKED_TRACK_INSIDE_CORNER_SIZE)] track_inside_corner_size: Dp,
        #[default(Dp::Unspecified)] track_corner_size: Dp,
        #[default(false)] centered: bool,
    ) {
        kompozable_block!({
            MarkedTrackImpl(
                slider_state,
                marks.track_marks(draw_mark),
                track_corner_size,
                centered,
                modifier,
                enabled,
                colors,
                draw_stop_indicator,
                draw_tick,
                thumb_track_gap_size,
                track_inside_corner_size,
            );
        })
    }

    /// A range slider's track with `marks` on it (KompozR's own): [`SliderDefaults::RangeTrack`]'s and its
    /// parameters (with `track_corner_size` given, its corners that size), a mark drawn by `draw_mark` at each of
    /// `marks`' places, in the tick colors of the stretch it is on, none in the gaps round the thumbs.
    ///
    /// Kotlin: `MarkedTrack(rangeSliderState: RangeSliderState, marks: SliderMarks)`
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    fn MarkedRangeTrack(
        &self,
        range_slider_state: RangeSliderState,
        marks: SliderMarks,
        #[default(Modifier)] modifier: Modifier,
        #[default(true)] enabled: bool,
        #[default(SliderDefaults.colors())] colors: SliderColors,
        #[default(None)] draw_stop_indicator: Option<Option<DrawStopIndicator>>,
        #[default(slider_default_draw_tick())] draw_mark: DrawTick,
        #[default(slider_default_draw_tick())] draw_tick: DrawTick,
        #[default(MARKED_TRACK_THUMB_TRACK_GAP_SIZE)] thumb_track_gap_size: Dp,
        #[default(MARKED_TRACK_INSIDE_CORNER_SIZE)] track_inside_corner_size: Dp,
        #[default(Dp::Unspecified)] track_corner_size: Dp,
    ) {
        kompozable_block!({
            MarkedRangeTrackImpl(
                range_slider_state,
                marks.track_marks(draw_mark),
                track_corner_size,
                modifier,
                enabled,
                colors,
                draw_stop_indicator,
                draw_tick,
                thumb_track_gap_size,
                track_inside_corner_size,
            );
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_stand_where_steps_ticks_would() {
        assert_eq!(SliderMarks.evenly(3).fractions(), &[0.25, 0.5, 0.75]);
        assert_eq!(SliderMarks.evenly(0).fractions(), &[] as &[f32]);
        assert_eq!(SliderMarks.at([0.8, -0.1, 0.25, f32::NAN, 1.5]).fractions(), &[0.25, 0.8]);
        assert_eq!(SliderMarks.values([20.0, 50.0], 0.0..=100.0).fractions(), &[0.2, 0.5]);
        assert_eq!(SliderMarks.fractions(), &[] as &[f32]);
    }
}
