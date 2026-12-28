//! (stage 19) The activity's picture-in-picture on desktops: the core's state as the activity and the window's
//! controls ask for it, the platform's window made the small window in a corner of the screen and back (see
//! [`crate::app::pip`]). (stage 20 U2) Built with the kompoz-pip library only (kompoz-platform's `picture-in-picture`
//! feature, which it enables); without it `no_pip.rs`: never entered.

use super::*;
use crate::app::pip::{pip_window, pip_window_resized};

impl<P: Platform> AppCore<P> {
    /// The platform told the size it enters picture-in-picture at by itself while the activity's parameters say it
    /// enters it so (the web's media session; none otherwise), as they change.
    pub(super) fn tell_pip_auto(&mut self) {
        if self.pip_support == PipChange::Unsupported {
            return;
        }
        let auto = self
            .host
            .as_ref()
            .and_then(|h| h.picture_in_picture_params())
            .filter(|p| p.is_auto_enter_enabled() && self.pip.is_none())
            .map(|p| pip_window(self.platform.screen_area(), p.aspect_ratio(), self.point_to_px / self.scale));
        if auto != self.pip_auto {
            self.platform.set_picture_in_picture_auto(auto.as_ref());
            self.pip_auto = auto;
        }
    }

    /// The platform entered picture-in-picture by itself (the web's media session): the core's state with it, the
    /// activity's parameters' controls over the content.
    pub(super) fn pip_entered_by_platform(&mut self) {
        if self.pip.is_some() || self.pip_support == PipChange::Unsupported {
            return;
        }
        let Some(params) = self.host.as_ref().and_then(|h| h.picture_in_picture_params()) else { return };
        let k = self.point_to_px / self.scale;
        let window = pip_window(self.platform.screen_area(), params.aspect_ratio(), k);
        let m = self.platform.metrics();
        let restore = (Dp(m.point_width as f32 * k), Dp(m.point_height as f32 * k));
        self.pip_overlay.set(Some(PipOverlay::of(&params)));
        self.pip = Some(PipActive { window, params, restore });
        self.metrics_changed = true;
        self.update_lifecycle();
        if let Some(host) = &self.host {
            host.request_redraw();
        }
    }

    /// What the activity or the window's controls asked.
    pub(super) fn pip_request(&mut self, request: PipRequest) {
        match request {
            PipRequest::Enter(params) => {
                self.enter_pip(*params);
            }
            PipRequest::Expand => self.leave_pip(false),
            PipRequest::Close => self.leave_pip(true),
            PipRequest::Action(id) => {
                if let Some(host) = &self.host
                    && !host.picture_in_picture_action(id)
                {
                    self.logf(&format!("kompoz: a picture-in-picture action of no parameters now ({id})"));
                }
            }
            PipRequest::Window(action, at) => self.window_action(action, at),
        }
    }

    /// The window into picture-in-picture with `params` (again while in it: its new parameters — a new aspect ratio
    /// a new size, its bottom right corner kept): whether it is.
    pub(super) fn enter_pip(&mut self, params: kompoz_lifecycle::PictureInPictureParams) -> bool {
        if self.pip_support == PipChange::Unsupported || self.host.is_none() || !self.shown {
            return false;
        }
        if let Some(active) = &self.pip {
            let mut active = active.clone();
            if active.params.aspect_ratio() != params.aspect_ratio() {
                active.window = pip_window_resized(active.window, params.aspect_ratio());
                self.platform.set_picture_in_picture(Some(&active.window));
            }
            self.pip_overlay.set(Some(PipOverlay::of(&params)));
            active.params = params;
            self.pip = Some(active);
            return true;
        }
        let k = self.point_to_px / self.scale; // (dp per point)
        let window = pip_window(self.platform.screen_area(), params.aspect_ratio(), k);
        let m = self.platform.metrics();
        let restore = (Dp(m.point_width as f32 * k), Dp(m.point_height as f32 * k));
        match self.pip_support {
            PipChange::InPlace => self.platform.set_picture_in_picture(Some(&window)),
            PipChange::Reopen => {
                if !self.reopen_window(PipReopen::Into(window)) {
                    // (back as it was)
                    self.reopen_window(PipReopen::Back { size: restore, minimized: self.minimized });
                    return false;
                }
            }
            PipChange::Unsupported => return false,
        }
        self.logf(&format!("kompoz: picture-in-picture: {} by {} points", window.width, window.height));
        self.minimized = false;
        self.hidden = false;
        self.minimized_by_user(false);
        self.pip_overlay.set(Some(PipOverlay::of(&params)));
        self.pip = Some(PipActive { window, params, restore });
        self.metrics_changed = true;
        self.update_lifecycle();
        if let Some(host) = &self.host {
            host.set_in_picture_in_picture_mode(true);
            host.request_redraw();
        }
        true
    }

    /// Out of picture-in-picture: the window back as it was, to the front — or, closed (`minimize`), minimized
    /// (Android's activity stopped as its picture-in-picture window is closed: a player hears it and pauses).
    pub(super) fn leave_pip(&mut self, minimize: bool) {
        let Some(active) = self.pip.take() else { return };
        self.pip_overlay.set(None);
        match self.pip_support {
            PipChange::InPlace => self.platform.set_picture_in_picture(None),
            PipChange::Reopen => {
                self.reopen_window(PipReopen::Back { size: active.restore, minimized: minimize });
            }
            PipChange::Unsupported => {}
        }
        self.pip_closed = minimize;
        if minimize {
            if self.pip_support == PipChange::InPlace {
                self.platform.set_minimized(true);
            }
            self.minimized = true;
            self.minimized_by_user(true);
        } else {
            self.platform.to_front();
        }
        self.metrics_changed = true;
        self.update_lifecycle();
        if let Some(host) = &self.host {
            host.set_in_picture_in_picture_mode(false);
            host.request_redraw();
        }
    }

    /// The platform left picture-in-picture by itself (the web's picture-in-picture window closed by the user, or one
    /// it couldn't open): the core's state with it.
    pub(super) fn pip_left_by_platform(&mut self) {
        if self.pip.is_none() {
            return;
        }
        // (a window opened anew for it — Wayland's layer surface, its output gone —: opened again as it was)
        if self.pip_support == PipChange::Reopen {
            self.leave_pip(false);
            return;
        }
        self.pip = None;
        self.pip_overlay.set(None);
        self.metrics_changed = true;
    }

    /// While in picture-in-picture: the activity's parameters as they change (its controls' actions; a new aspect
    /// ratio, a new size).
    pub(super) fn follow_pip_params(&mut self) {
        let Some(params) = self.host.as_ref().and_then(|h| h.picture_in_picture_params()) else { return };
        if self.pip.as_ref().is_some_and(|a| a.params != params) {
            self.enter_pip(params);
        }
    }

    /// The parameters `event` takes the window into picture-in-picture with, by itself: minimized (on Wayland, which
    /// tells a client nothing of its minimizing, hidden: suspended by the compositor) while the activity's parameters
    /// say so (Android's `setAutoEnterEnabled`, the user leaving the app).
    pub(super) fn auto_enter_params(&self, event: &Event) -> Option<kompoz_lifecycle::PictureInPictureParams> {
        if PHONE || self.pip.is_some() || self.pip_support == PipChange::Unsupported || !self.shown || self.pip_closed {
            return None;
        }
        if !matches!(event, Event::Minimized | Event::Hidden) {
            return None;
        }
        self.host.as_ref()?.picture_in_picture_params().filter(|p| p.is_auto_enter_enabled())
    }

    /// The window closed and opened again (a `Reopen` platform's picture-in-picture, or back from it): its GPU device
    /// made afresh (the app's bitmaps taken over again where it had them), all of it drawn. False if it couldn't be
    /// (logged).
    pub(super) fn reopen_window(&mut self, how: PipReopen) -> bool {
        self.pip_reopen = Some(how);
        self.applied.menu_bar = None; // (told again as it opens)
        let owner = self.bitmaps_owner;
        self.release_gpu();
        self.retake_bitmaps = owner;
        let opened = self.start_planned_gpu();
        self.retake_bitmaps = false;
        self.pip_reopen = None;
        if !opened {
            self.logf("kompoz: picture-in-picture: the window couldn't be opened again: no GPU device");
            return false;
        }
        if owner {
            self.own_bitmaps();
        }
        self.display.invalidate();
        self.show_frame = true;
        self.metrics_changed = true;
        if let Some(host) = &self.host {
            host.request_redraw();
        }
        true
    }
}
