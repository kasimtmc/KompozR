//! (stage 17 A1) What KompozWindow (the activity's window for a video: brightness, orientation, the system bars) is
//! told, as plain Rust tested on every host: the system bars' codes. (stage 20 U2: the picture-in-picture parameters'
//! encoding kompoz-pip's.)
//!
use kompoz_ui::activity_window::{SystemBarsBehavior, SystemBarsType};

/// The system bars' codes KompozWindow's `setSystemBarsHidden` takes: (0, 0) all shown.
pub fn system_bars_codes(hidden: Option<(SystemBarsType, SystemBarsBehavior)>) -> (i32, i32) {
    match hidden {
        None => (0, 0),
        Some((types, behavior)) => (
            match types {
                SystemBarsType::SystemBars => 1,
                SystemBarsType::StatusBars => 2,
                SystemBarsType::NavigationBars => 3,
            },
            match behavior {
                SystemBarsBehavior::ShowTransientBarsBySwipe => 0,
                SystemBarsBehavior::Default => 1,
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_bars_are_told_by_their_codes() {
        assert_eq!(system_bars_codes(None), (0, 0));
        assert_eq!(
            system_bars_codes(Some((SystemBarsType::SystemBars, SystemBarsBehavior::ShowTransientBarsBySwipe))),
            (1, 0)
        );
        assert_eq!(system_bars_codes(Some((SystemBarsType::StatusBars, SystemBarsBehavior::Default))), (2, 1));
        assert_eq!(system_bars_codes(Some((SystemBarsType::NavigationBars, SystemBarsBehavior::Default))), (3, 1));
    }
}
