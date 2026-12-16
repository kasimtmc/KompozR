//! (stage 19, smooth scaling) The window's least size from what its content needs: each `SmoothScaling` of the
//! window's composition tells the size its content needs (px, [`PlatformCallbacks::set_content_min_size`]); the
//! core keeps the largest of them and, between frames, gives the platform that in its points
//! ([`Platform::set_min_size`]), kept under nine tenths of the screen (values that grow with the window — fluid
//! spacing — can't push it past the screen).
//!
//! [`PlatformCallbacks::set_content_min_size`]: kompoz_ui::platform::PlatformCallbacks::set_content_min_size
//! [`Platform::set_min_size`]: super::Platform::set_min_size

use kompoz_graphics::IntSize;
use std::collections::BTreeMap;

/// What the window's `SmoothScaling`s asked, by owner, and whether it changed since it was last applied.
#[derive(Default, Debug)]
pub(crate) struct ContentMin {
    by_owner: BTreeMap<u64, IntSize>,
    changed: bool,
    /// What the platform was given last (points; none: no least size).
    applied: Option<(i32, i32)>,
    /// The screen's size, px, as last told (what a `SmoothScaling` shows whole only what fits on).
    screen_px: Option<IntSize>,
}

impl ContentMin {
    /// `owner` asks for `size` (px), or no longer.
    pub fn set(&mut self, owner: u64, size: Option<IntSize>) {
        let before = self.by_owner.get(&owner).copied();
        if before == size {
            return;
        }
        match size {
            Some(size) => self.by_owner.insert(owner, size),
            None => self.by_owner.remove(&owner),
        };
        self.changed = true;
    }

    /// The largest asked, px (none: nobody asks).
    pub fn largest(&self) -> Option<IntSize> {
        self.by_owner.values().copied().reduce(|a, b| IntSize::new(a.width.max(b.width), a.height.max(b.height)))
    }

    /// What the platform is to be given now, if that changed: the largest asked in points (`point_to_px` px a
    /// point, rounded up: never under what the content needs), kept under nine tenths of `screen` (its points,
    /// where told). `Some(None)`: no least size any more.
    pub fn take_change(&mut self, point_to_px: f32, screen: Option<(i32, i32)>) -> Option<Option<(i32, i32)>> {
        if !std::mem::take(&mut self.changed) {
            return None;
        }
        let scale = if point_to_px > 0.0 { point_to_px } else { 1.0 };
        let wanted = self.largest().map(|px| {
            let (mut w, mut h) = ((px.width as f32 / scale).ceil() as i32, (px.height as f32 / scale).ceil() as i32);
            if let Some((sw, sh)) = screen.filter(|(w, h)| *w > 0 && *h > 0) {
                w = w.min(sw * 9 / 10);
                h = h.min(sh * 9 / 10);
            }
            (w.max(1), h.max(1))
        });
        if wanted == self.applied {
            return None;
        }
        self.applied = wanted;
        Some(wanted)
    }

    /// The screen is `screen` points (none: not told), `point_to_px` px a point.
    pub fn set_screen(&mut self, screen: Option<(i32, i32)>, point_to_px: f32) {
        let scale = if point_to_px > 0.0 { point_to_px } else { 1.0 };
        self.screen_px = screen
            .filter(|(w, h)| *w > 0 && *h > 0)
            .map(|(w, h)| IntSize::new((w as f32 * scale).round() as i32, (h as f32 * scale).round() as i32));
    }

    /// The screen's size, px (none: not told).
    pub fn screen_px(&self) -> Option<IntSize> {
        self.screen_px
    }

    /// Given again at the next chance (a window opened anew: its platform window knows none).
    pub fn reapply(&mut self) {
        self.applied = None;
        self.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_in_points_capped_by_the_screen() {
        let mut m = ContentMin::default();
        assert_eq!(m.take_change(2.0, None), None, "nothing asked, nothing changed");
        m.set(1, Some(IntSize::new(801, 400)));
        m.set(2, Some(IntSize::new(600, 1000)));
        assert_eq!(m.take_change(2.0, None), Some(Some((401, 500))), "the largest each way, rounded up");
        assert_eq!(m.take_change(2.0, None), None, "told once");
        m.set(2, Some(IntSize::new(600, 1000)));
        assert_eq!(m.take_change(2.0, None), None, "the same again is no change");
        m.set(1, Some(IntSize::new(4000, 400)));
        assert_eq!(m.take_change(1.0, Some((1920, 1080))), Some(Some((1728, 972))), "nine tenths of the screen");
        m.set(1, None);
        m.set(2, None);
        assert_eq!(m.take_change(1.0, None), Some(None), "nobody asks: no least size");
        m.reapply();
        assert_eq!(m.take_change(1.0, None), None, "none applied already");
        m.set(3, Some(IntSize::new(10, 10)));
        m.take_change(1.0, None);
        m.reapply();
        assert_eq!(m.take_change(1.0, None), Some(Some((10, 10))), "a new window given it again");
        assert_eq!(m.screen_px(), None);
        m.set_screen(Some((1280, 800)), 1.5);
        assert_eq!(m.screen_px(), Some(IntSize::new(1920, 1200)), "the screen in px");
    }
}
