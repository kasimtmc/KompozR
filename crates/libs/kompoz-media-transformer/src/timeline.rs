//! (stage 20) A sequence's timing: each item's place in the sequence's output (after the one before it, after a
//! gap, at the start `from_timeline` gave it, or overlapping the one before it by its `transition_in`), and how an
//! item shows and sounds at each time of it (its transitions: an alpha, black over it, a slide; a gain). The export
//! reads it at each frame and each piece of sound; a preview reads the same at any time it seeks to.

use crate::composition::{EditedMediaItem, Transition, TransitionKind};
use std::f64::consts::FRAC_PI_2;

/// An item's place in its sequence (µs of the sequence's output).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    /// Its index in the sequence's items.
    pub entry: usize,
    pub start_us: i64,
    pub len_us: i64,
    /// How it comes in, and whether over the span before it (it overlaps that one by the duration) or over the
    /// layers below.
    pub transition_in: Option<Transition>,
    pub over_previous: bool,
    /// How it goes out over the layers below (none where the next span comes in over it).
    pub transition_out: Option<Transition>,
}

/// How a span shows at a time: its alpha, the black drawn over it (0..1), and how far it is slid (a share of its
/// place's width, to the right where positive).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SpanLook {
    pub alpha: f32,
    pub black: f32,
    pub slide: f32,
}

impl SpanLook {
    pub const PLAIN: SpanLook = SpanLook { alpha: 1.0, black: 0.0, slide: 0.0 };
}

impl Span {
    pub fn end_us(&self) -> i64 {
        self.start_us + self.len_us
    }

    /// Whether it is on at `t_us` (of the sequence).
    pub fn is_on(&self, t_us: i64) -> bool {
        (self.start_us..self.end_us()).contains(&t_us)
    }

    /// How far through its transition in `t_us` is (0..1), if it is in it.
    fn progress_in(&self, t_us: i64) -> Option<(Transition, f64)> {
        let t = self.transition_in?;
        (t_us < self.start_us + t.duration_us).then(|| (t, ((t_us - self.start_us) as f64 / t.duration_us as f64)))
    }

    /// How far through its way out `t_us` is (0..1): the next span coming in over it, or its own transition out.
    fn progress_out(&self, t_us: i64, next: Option<&Span>) -> Option<(Transition, f64, bool)> {
        if let Some(n) = next.filter(|n| n.over_previous)
            && let Some(t) = n.transition_in
        {
            return (t_us >= n.start_us).then(|| (t, (t_us - n.start_us) as f64 / t.duration_us as f64, true));
        }
        let t = self.transition_out?;
        let from = self.end_us() - t.duration_us;
        (t_us >= from).then(|| (t, (t_us - from) as f64 / t.duration_us as f64, false))
    }

    /// How it shows at `t_us` (of the sequence; `next`: the span after it), none where it isn't shown.
    pub fn look_at(&self, t_us: i64, next: Option<&Span>) -> Option<SpanLook> {
        if !self.is_on(t_us) {
            return None;
        }
        let mut look = SpanLook::PLAIN;
        if let Some((t, p)) = self.progress_in(t_us) {
            let p = p as f32;
            match (t.kind, self.over_previous) {
                (TransitionKind::Crossfade, _) => look.alpha *= p,
                // (over the one before it: black through the first half, then in from black)
                (TransitionKind::FadeToBlack, true) if p < 0.5 => return None,
                (TransitionKind::FadeToBlack, true) => look.black = look.black.max(2.0 * (1.0 - p)),
                (TransitionKind::FadeToBlack, false) => look.black = look.black.max(1.0 - p),
                (TransitionKind::SlideLeft, _) => look.slide += 1.0 - p,
                (TransitionKind::SlideRight, _) => look.slide -= 1.0 - p,
            }
        }
        if let Some((t, q, under_next)) = self.progress_out(t_us, next) {
            let q = q as f32;
            match (t.kind, under_next) {
                // (under the one coming in: it blends over this)
                (TransitionKind::Crossfade, true) => {}
                (TransitionKind::Crossfade, false) => look.alpha *= 1.0 - q,
                (TransitionKind::FadeToBlack, true) if q >= 0.5 => return None,
                (TransitionKind::FadeToBlack, true) => look.black = look.black.max(2.0 * q),
                (TransitionKind::FadeToBlack, false) => look.black = look.black.max(q),
                (TransitionKind::SlideLeft, _) => look.slide -= q,
                (TransitionKind::SlideRight, _) => look.slide += q,
            }
        }
        Some(look)
    }

    /// Its sound's gain at `t_us` (of the sequence; `next`: the span after it): equal power in and out over its
    /// transitions; through black, out over the first half and in over the second.
    pub fn gain_at(&self, t_us: i64, next: Option<&Span>) -> f32 {
        if !self.is_on(t_us) {
            return 0.0;
        }
        let mut gain = 1.0f64;
        if let Some((t, p)) = self.progress_in(t_us) {
            gain *= match (t.kind, self.over_previous) {
                (TransitionKind::FadeToBlack, true) => (FRAC_PI_2 * (2.0 * p - 1.0).max(0.0)).sin(),
                _ => (FRAC_PI_2 * p).sin(),
            };
        }
        if let Some((t, q, under_next)) = self.progress_out(t_us, next) {
            gain *= match (t.kind, under_next) {
                (TransitionKind::FadeToBlack, true) => (FRAC_PI_2 * (2.0 * q).min(1.0)).cos(),
                _ => (FRAC_PI_2 * q).cos(),
            };
        }
        gain.max(0.0) as f32
    }
}

/// A sequence's spans and length.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Placed {
    pub spans: Vec<Span>,
    pub duration_us: i64,
}

impl Placed {
    /// Whether its items follow one another from 0 with neither gaps nor transitions.
    pub fn is_plain(&self) -> bool {
        let mut at = 0;
        for s in &self.spans {
            if s.start_us != at || s.transition_in.is_some() || s.transition_out.is_some() {
                return false;
            }
            at = s.end_us();
        }
        at == self.duration_us
    }
}

/// The items placed: `lengths` their output lengths (none: not known yet, what that leaves unchecked unchecked),
/// starts within `tolerance_us` of where they would be snapped there. The spans of items whose start isn't known
/// are left out (`from_timeline`'s checks, before the media are opened); an error says which item is wrong.
pub fn place(items: &[EditedMediaItem], lengths: &[Option<i64>], tolerance_us: i64) -> Result<Placed, String> {
    let mut spans: Vec<Span> = Vec::new();
    // (the end of what came before, where known; the span ending there, a media item's)
    let mut cursor: Option<i64> = Some(0);
    let mut previous: Option<usize> = None;
    let mut known = true;
    for (i, item) in items.iter().enumerate() {
        let name = || {
            let uri = &item.media_item.uri;
            if uri.is_empty() { format!("item {i}") } else { format!("item {i} ({uri})") }
        };
        for t in [item.transition_in, item.transition_out].into_iter().flatten() {
            t.check().map_err(|e| format!("{}: {e}", name()))?;
        }
        if item.is_gap() {
            if item.duration_us <= 0 {
                return Err(format!("{}: a gap of {} µs", name(), item.duration_us));
            }
            cursor = cursor.map(|c| c + item.duration_us);
            previous = None;
            continue;
        }
        let len = lengths.get(i).copied().flatten();
        if let Some(l) = len
            && l <= 0
        {
            return Err(format!("{}: nothing of it is exported", name()));
        }
        let wanted = item.timeline_start_us;
        let mut start = None;
        let mut over_previous = false;
        if let (Some(t), Some(p), Some(c)) = (item.transition_in, previous, cursor) {
            let at = c - t.duration_us;
            if wanted.is_none_or(|w| (w - at).abs() <= tolerance_us) {
                let before = &spans[p];
                let used = before.transition_in.map_or(0, |t| t.duration_us);
                if before.len_us < used + t.duration_us {
                    return Err(format!(
                        "{}: its transition ({} µs) is longer than what the item before it has after its own",
                        name(),
                        t.duration_us
                    ));
                }
                start = Some(at);
                over_previous = true;
            }
        }
        if !over_previous {
            start = match (wanted, cursor) {
                (Some(w), Some(c)) if w < c - tolerance_us => {
                    return Err(match item.transition_in {
                        Some(t) => format!(
                            "{}: starts at {w} µs, {} µs before the item before it ends: it may overlap it only by its \
                             transition's {} µs",
                            name(),
                            c - w,
                            t.duration_us
                        ),
                        None => format!(
                            "{}: starts at {w} µs, {} µs before the item before it ends (only a transition in overlaps)",
                            name(),
                            c - w
                        ),
                    });
                }
                (Some(w), Some(c)) if w <= c + tolerance_us => Some(c),
                (Some(w), _) => Some(w),
                (None, c) => c,
            };
        }
        if let (Some(t), Some(l)) = (item.transition_in, len)
            && l < t.duration_us
        {
            return Err(format!("{}: shorter than its transition in ({} µs)", name(), t.duration_us));
        }
        match (start, len) {
            (Some(s), Some(l)) => {
                spans.push(Span {
                    entry: i,
                    start_us: s,
                    len_us: l,
                    transition_in: item.transition_in,
                    over_previous,
                    transition_out: item.transition_out,
                });
                previous = Some(spans.len() - 1);
                cursor = Some(s + l);
            }
            // (a later item's start is known again where it says it)
            _ => {
                known = false;
                previous = None;
                cursor = None;
            }
        }
    }
    // Each span's way out: the next one's coming in over it, or its own over the layers below.
    for k in 0..spans.len() {
        let next_over = spans.get(k + 1).copied().filter(|n| n.over_previous && n.start_us < spans[k].end_us());
        if next_over.is_some() {
            spans[k].transition_out = None;
        }
        let s = spans[k];
        let used_in = s.transition_in.map_or(0, |t| t.duration_us);
        let used_out = match next_over {
            Some(n) => n.transition_in.map_or(0, |t| t.duration_us),
            None => s.transition_out.map_or(0, |t| t.duration_us),
        };
        if used_in + used_out > s.len_us {
            return Err(format!(
                "item {}: its transitions ({used_in} µs in, {used_out} µs out) are longer than it ({} µs)",
                s.entry, s.len_us
            ));
        }
    }
    let duration_us = if known { cursor.unwrap_or(0) } else { spans.iter().map(Span::end_us).max().unwrap_or(0) };
    Ok(Placed { spans, duration_us })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::{ClippingConfiguration, EditedMediaItem, EditedMediaItemSequence, MediaItem};

    fn item(uri: &str) -> EditedMediaItem {
        EditedMediaItem::Builder(MediaItem::from_uri(uri)).build()
    }

    fn fade(kind: TransitionKind, us: i64) -> Transition {
        Transition::new(kind, us).unwrap()
    }

    #[test]
    fn items_follow_one_another_gaps_push_them_and_transitions_overlap_them() {
        let seq = EditedMediaItemSequence::Builder(vec![item("a")])
            .add_gap(500_000)
            .add_item(item("b").build_upon().set_transition_in(fade(TransitionKind::SlideLeft, 400_000)).build())
            .add_item(item("c").build_upon().set_transition_in(fade(TransitionKind::Crossfade, 500_000)).build())
            .build();
        let lengths = [Some(2_000_000), None, Some(1_000_000), Some(3_000_000)];
        let p = place(&seq.edited_media_items, &lengths, 33_333).unwrap();
        let at: Vec<(usize, i64, i64, bool)> =
            p.spans.iter().map(|s| (s.entry, s.start_us, s.len_us, s.over_previous)).collect();
        // a from 0; b after the gap (its transition over the layers below: nothing of its sequence before it); c over
        // b's last 0.5 s.
        assert_eq!(at, [(0, 0, 2_000_000, false), (2, 2_500_000, 1_000_000, false), (3, 3_000_000, 3_000_000, true)]);
        assert_eq!(p.duration_us, 6_000_000);
        assert!(!p.is_plain());
        let plain = place(&[item("a"), item("b")], &[Some(1), Some(2)], 0).unwrap();
        assert!(plain.is_plain() && plain.duration_us == 3);
    }

    #[test]
    fn a_timeline_puts_each_item_at_its_start_and_refuses_overlaps_without_a_transition() {
        let clipped = |uri: &str, end_ms| {
            let clip = ClippingConfiguration::Builder().set_end_position_ms(end_ms).build();
            EditedMediaItem::Builder(MediaItem::Builder().set_uri(uri).set_clipping_configuration(clip).build()).build()
        };
        let a = || clipped("a", 4_000);
        let b = || clipped("b", 3_000);
        // A gap from 4 s to 5 s; b at 5 s.
        let seq = EditedMediaItemSequence::from_timeline(vec![(5_000_000, b()), (0, a())]).unwrap();
        assert_eq!(seq.edited_media_items[0].media_item.uri, "a");
        let lengths = [Some(4_000_000), Some(3_000_000)];
        let p = place(&seq.edited_media_items, &lengths, 33_333).unwrap();
        assert_eq!((p.spans[1].start_us, p.duration_us), (5_000_000, 8_000_000));
        // Within a frame of a's end: they meet.
        let seq = EditedMediaItemSequence::from_timeline(vec![(0, a()), (3_990_000, b())]).unwrap();
        assert_eq!(place(&seq.edited_media_items, &lengths, 33_333).unwrap().spans[1].start_us, 4_000_000);
        // Overlapping by more: an error, unless by b's transition.
        let e = EditedMediaItemSequence::from_timeline(vec![(0, a()), (3_500_000, b())]).unwrap_err();
        assert!(e.contains("before the item before it ends"), "{e}");
        let b_in = b().build_upon().set_transition_in(fade(TransitionKind::Crossfade, 500_000)).build();
        let seq = EditedMediaItemSequence::from_timeline(vec![(0, a()), (3_500_000, b_in.clone())]).unwrap();
        let p = place(&seq.edited_media_items, &lengths, 33_333).unwrap();
        assert!(p.spans[1].over_previous && p.spans[1].start_us == 3_500_000 && p.duration_us == 6_500_000);
        let e = EditedMediaItemSequence::from_timeline(vec![(0, a()), (3_000_000, b_in)]).unwrap_err();
        assert!(e.contains("only by its transition's 500000 µs"), "{e}");
        assert!(EditedMediaItemSequence::from_timeline(vec![(-1, a())]).is_err());
        assert!(EditedMediaItemSequence::from_timeline(vec![(0, a()), (0, b())]).is_err());
        // A transition out of range, or longer than its item.
        let bad = Transition { kind: TransitionKind::Crossfade, duration_us: 100_000 };
        assert!(Transition::new(TransitionKind::Crossfade, 100_000).is_err());
        assert!(place(&[item("a").build_upon().set_transition_out(bad).build()], &[Some(1_000_000)], 0).is_err());
        let long = fade(TransitionKind::Crossfade, 2_000_000);
        assert!(place(&[item("a").build_upon().set_transition_in(long).build()], &[Some(1_000_000)], 0).is_err());
    }

    #[test]
    fn transitions_show_and_sound_as_their_kind_says() {
        let tr = |kind| Some(fade(kind, 1_000_000));
        let a = Span {
            entry: 0,
            start_us: 0,
            len_us: 3_000_000,
            transition_in: None,
            over_previous: false,
            transition_out: None,
        };
        let b = |kind| Span {
            entry: 1,
            start_us: 2_000_000,
            len_us: 3_000_000,
            transition_in: tr(kind),
            over_previous: true,
            transition_out: None,
        };
        // Crossfade: b's alpha up through the overlap, a's untouched under it; equal power sound.
        let x = b(TransitionKind::Crossfade);
        assert_eq!(x.look_at(2_250_000, None).unwrap().alpha, 0.25);
        assert_eq!(a.look_at(2_250_000, Some(&x)), Some(SpanLook::PLAIN));
        let (ga, gb) = (a.gain_at(2_500_000, Some(&x)), x.gain_at(2_500_000, None));
        assert!((ga * ga + gb * gb - 1.0).abs() < 1e-5 && (ga - gb).abs() < 1e-6);
        assert_eq!(a.gain_at(3_000_000, Some(&x)), 0.0);
        // Through black: a to black, then b from black; sound out then in.
        let k = b(TransitionKind::FadeToBlack);
        assert_eq!(a.look_at(2_250_000, Some(&k)).unwrap().black, 0.5);
        assert_eq!(a.look_at(2_600_000, Some(&k)), None);
        assert_eq!(k.look_at(2_250_000, None), None);
        assert!((k.look_at(2_750_000, None).unwrap().black - 0.5).abs() < 1e-6);
        assert_eq!(k.gain_at(2_400_000, None), 0.0);
        assert!(a.gain_at(2_600_000, Some(&k)) < 1e-6);
        // A push to the left: a out to the left, b in from the right.
        let s = b(TransitionKind::SlideLeft);
        assert_eq!(a.look_at(2_250_000, Some(&s)).unwrap().slide, -0.25);
        assert_eq!(s.look_at(2_250_000, None).unwrap().slide, 0.75);
        // Over the layers below: in from transparent, out to black.
        let alone = Span {
            transition_in: tr(TransitionKind::Crossfade),
            over_previous: false,
            transition_out: tr(TransitionKind::FadeToBlack),
            ..a
        };
        assert_eq!(alone.look_at(500_000, None).unwrap().alpha, 0.5);
        assert_eq!(alone.look_at(2_500_000, None).unwrap().black, 0.5);
        assert_eq!(alone.look_at(3_000_000, None), None);
    }
}
