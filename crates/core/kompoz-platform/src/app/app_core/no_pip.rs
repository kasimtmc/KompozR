//! (stage 20 U2) Without the kompoz-pip library: the activity's picture-in-picture never entered on desktops (its
//! machinery, `pip.rs`, not built: kompoz-platform's `picture-in-picture` feature off).

use super::*;

impl<P: Platform> AppCore<P> {
    pub(super) fn tell_pip_auto(&mut self) {}

    pub(super) fn pip_entered_by_platform(&mut self) {}

    pub(super) fn pip_request(&mut self, request: PipRequest) {
        let _ = request;
    }

    pub(super) fn enter_pip(&mut self, params: kompoz_lifecycle::PictureInPictureParams) -> bool {
        let _ = params;
        false
    }

    pub(super) fn pip_left_by_platform(&mut self) {}

    pub(super) fn follow_pip_params(&mut self) {}

    pub(super) fn auto_enter_params(&self, event: &Event) -> Option<kompoz_lifecycle::PictureInPictureParams> {
        let _ = event;
        None
    }
}
