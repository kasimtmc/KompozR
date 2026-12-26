//! (stage 20) A transparent window's backdrop on Wayland (`Window(backdrop = …)`, KompozR's): the compositor asked to
//! blur what is behind the window's surface, in a region of it — the whole surface, its corners rounded as rectangles
//! a pixel row each ([`crate::app::backdrop::rounded_region`]), square while the window is maximized, full screen or
//! tiled. ext-background-effect-v1 where the compositor offers it with its blur capability (KWin 6.5 on), else KDE's
//! own `org_kde_kwin_blur` (older KWin), else nothing (GNOME's Mutter, Weston: the window stays transparent). Each
//! window's region is given again as its size or state changes, and every window's as the compositor's support comes
//! or goes (the capability's event, the global's removal or arrival: KWin's blur effect turned off or on).

use super::WaylandPlatform;
use super::generated::*;
use crate::app::Platform;
use crate::app::backdrop::{corner_radius_points, rounded_region};
use kompoz_ui::window::WindowPlacement;

/// A window's blur, as the compositor's protocol has it.
pub(super) enum Blur {
    Ext(ExtBackgroundEffectSurfaceV1),
    Kwin(OrgKdeKwinBlur),
}

/// Which protocol blurs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum BlurKind {
    Ext,
    Kwin,
}

impl Blur {
    fn kind(&self) -> BlurKind {
        match self {
            Blur::Ext(_) => BlurKind::Ext,
            Blur::Kwin(_) => BlurKind::Kwin,
        }
    }
}

/// The compositor's ways to blur, as bound: each manager with its global's name (what its removal names), and
/// whether ext-background-effect's capabilities include blur (none until they are told).
#[derive(Default)]
pub(super) struct BlurManagers {
    pub ext: Option<(u32, ExtBackgroundEffectManagerV1)>,
    pub ext_blurs: bool,
    pub kwin: Option<(u32, OrgKdeKwinBlurManager)>,
}

impl BlurManagers {
    /// The protocol that blurs here now: ext-background-effect where it says it blurs, else KDE's.
    pub(super) fn kind(&self) -> Option<BlurKind> {
        if self.ext.is_some() && self.ext_blurs {
            Some(BlurKind::Ext)
        } else if self.kwin.is_some() {
            Some(BlurKind::Kwin)
        } else {
            None
        }
    }
}

/// What a window's blur was last given: its protocol, the surface's size and the corners' radius (in 1/64 points).
pub(super) type BlurApplied = (BlurKind, i32, i32, i32);

impl WaylandPlatform {
    /// The window's backdrop given to the compositor as it is now (its blur made, its region given, or taken away),
    /// committed; nothing if it is as it was last given.
    pub(super) fn apply_backdrop(&mut self) {
        let wanted = !self.win.backdrop.is_none();
        if !wanted && self.win.window.as_ref().is_none_or(|w| w.blur.is_none()) {
            return; // (none asked, none given)
        }
        let kind = self.blur.kind().filter(|_| wanted);
        let placement = if self.win.state.floating() { WindowPlacement::Floating } else { WindowPlacement::Maximized };
        let radius = corner_radius_points(&self.win.backdrop, &self.metrics(), placement);
        let (width, height) = (self.win.width, self.win.height);
        let Some(w) = &mut self.win.window else { return };
        let applied = kind.map(|k| (k, width, height, (radius * 64.0).round() as i32));
        if w.blur_applied == applied && w.blur.as_ref().map(Blur::kind) == kind {
            return;
        }
        // (A blur of the other protocol, or none wanted: taken away first.)
        if w.blur.as_ref().is_some_and(|b| Some(b.kind()) != kind) {
            match w.blur.take() {
                Some(Blur::Ext(b)) => {
                    b.set_blur_region(None);
                    drop(b);
                }
                Some(Blur::Kwin(b)) => {
                    if let Some((_, manager)) = &self.blur.kwin {
                        manager.unset(&w.surface);
                    }
                    drop(b);
                }
                None => {}
            }
        }
        if w.blur.is_none() {
            w.blur = match kind {
                Some(BlurKind::Ext) => {
                    self.blur.ext.as_ref().and_then(|(_, m)| m.get_background_effect(&w.surface)).map(Blur::Ext)
                }
                Some(BlurKind::Kwin) => self.blur.kwin.as_ref().and_then(|(_, m)| m.create(&w.surface)).map(Blur::Kwin),
                None => None,
            };
        }
        if let Some(blur) = &w.blur {
            let region = self.globals.compositor.as_ref().and_then(|c| c.create_region());
            if let Some(region) = &region {
                for r in rounded_region(width, height, radius) {
                    region.add(r.left, r.top, r.width(), r.height());
                }
            }
            // (copied as it is given: the region destroyed after)
            match blur {
                Blur::Ext(b) => b.set_blur_region(region.as_ref()),
                Blur::Kwin(b) => {
                    b.set_region(region.as_ref());
                    b.commit();
                }
            }
        }
        w.blur_applied = applied;
        w.commit(self.win.presenting.as_ref());
        let _ = self.connection.flush();
    }

    /// Every window's backdrop given again (the compositor's support came or went).
    pub(super) fn apply_backdrops(&mut self) {
        for id in self.window_ids() {
            self.select(id);
            if let Some(w) = &mut self.win.window {
                w.blur_applied = None;
            }
            self.apply_backdrop();
        }
    }

    /// ext-background-effect's capabilities told (as it is bound, and as they change: KWin's blur effect turned off
    /// or on).
    pub(super) fn on_background_effect(&mut self, e: ExtBackgroundEffectManagerV1Event) {
        let ExtBackgroundEffectManagerV1Event::Capabilities { flags } = e;
        let blurs = flags.contains(ExtBackgroundEffectManagerV1Capability::BLUR);
        if blurs != self.blur.ext_blurs {
            self.blur.ext_blurs = blurs;
            self.forget_blurs(BlurKind::Ext);
            self.apply_backdrops();
        }
    }

    /// A global removed: a blur manager's (KWin's blur effect turned off) let go with the windows' blurs made of it,
    /// whose backdrops are given again (by the other protocol, if there is one). Whether it was one.
    pub(super) fn blur_global_removed(&mut self, name: u32) -> bool {
        let kind = if self.blur.ext.as_ref().is_some_and(|(n, _)| *n == name) {
            BlurKind::Ext
        } else if self.blur.kwin.as_ref().is_some_and(|(n, _)| *n == name) {
            BlurKind::Kwin
        } else {
            return false;
        };
        self.forget_blurs(kind);
        match kind {
            BlurKind::Ext => {
                self.blur.ext = None;
                self.blur.ext_blurs = false;
            }
            BlurKind::Kwin => self.blur.kwin = None,
        }
        self.apply_backdrops();
        true
    }

    /// The windows' blurs of `kind` let go of (their manager gone, or no longer blurring).
    fn forget_blurs(&mut self, kind: BlurKind) {
        for id in self.window_ids() {
            self.select(id);
            if let Some(w) = &mut self.win.window
                && w.blur.as_ref().is_some_and(|b| b.kind() == kind)
            {
                w.blur = None;
                w.blur_applied = None;
            }
        }
    }

    /// Whether the compositor blurs behind the window now: its backdrop asked for, its blur made by a protocol that
    /// blurs.
    pub(super) fn backdrop_blurred(&self) -> bool {
        let Some(w) = &self.win.window else { return false };
        !self.win.backdrop.is_none() && w.blur.is_some() && w.blur.as_ref().map(Blur::kind) == self.blur.kind()
    }
}
