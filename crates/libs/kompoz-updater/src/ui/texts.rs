//! The card's texts: the library's string resources (`kompozResources/values*/strings.xml`, CMP's way), in the UI's
//! language — [`LocalStrings`]' locale, its region's translation, else its language's, else English. English and
//! Turkish only for now (the user's decision); the translations stage adds `values-<language>/` beside them.

use super::state::{AppUpdateCardState, remember_app_update_state};
use crate::state::{AppUpdateState, UpdateError};
use kompoz_resources::{StringResource, string_resource, string_resource_formatted};
use kompoz_runtime::kompozable;
use kompoz_runtime::kt::{KtToString, TimeZone};
use kompoz_ui::strings::LocalStrings;
use std::time::{SystemTime, UNIX_EPOCH};

kompoz_resources::kompoz_resources!();

pub(crate) use Res::string as text;

/// A text with its places filled.
#[kompozable]
pub(crate) fn formatted(resource: StringResource, args: Vec<String>) -> String {
    let args: Vec<&dyn KtToString> = args.iter().map(|a| a as &dyn KtToString).collect();
    string_resource_formatted(resource, &args)
}

/// A text.
#[kompozable]
pub(crate) fn plain(resource: StringResource) -> String {
    string_resource(resource)
}

/// Where the update is, in words of the UI's language — "Raf is up to date", "Raf 0.2.0 is out", "Downloading ·
/// 12 MB / 40 MB", a failure's reason — as [`AppUpdateCard`](crate::AppUpdateCard) says it under its title: for a
/// card of the app's own. None before the first check.
///
/// Kotlin: `appUpdateStatus(state: AppUpdateCardState = rememberAppUpdateState()): String?`
#[kompozable]
pub fn app_update_status(#[default(remember_app_update_state())] state: AppUpdateCardState) -> Option<String> {
    status(state.state(), state.app_name())
}

/// What the card says under its title for `state` (none: nothing to say, as before the first check).
#[kompozable]
pub(crate) fn status(state: AppUpdateState, app: String) -> Option<String> {
    let decimal = LocalStrings.current().decimal_separator.clone();
    Some(match state {
        AppUpdateState::Idle => return None,
        AppUpdateState::Checking => plain(text::checking()),
        AppUpdateState::UpToDate { .. } => formatted(text::up_to_date(), vec![app]),
        AppUpdateState::Available(info) => formatted(text::available(), vec![app, info.available_version]),
        AppUpdateState::Downloading { bytes_downloaded, total_bytes_to_download, .. } => formatted(
            text::downloading(),
            vec![size_text(bytes_downloaded, &decimal), size_text(total_bytes_to_download, &decimal)],
        ),
        AppUpdateState::Verifying(_) => plain(text::verifying()),
        AppUpdateState::Downloaded(info) => formatted(text::downloaded(), vec![app, info.available_version]),
        AppUpdateState::RequiresPermission(_) => formatted(text::allow_installs(), vec![app]),
        AppUpdateState::Installing(_) => plain(text::installing()),
        AppUpdateState::PendingUserAction(_) => plain(text::confirm_install()),
        AppUpdateState::InstallingBySystem(_) => plain(text::finish_in_software_center()),
        AppUpdateState::RestartRequired { version } => formatted(text::restart_required(), vec![app, version]),
        AppUpdateState::Restarting => plain(text::restarting()),
        AppUpdateState::Installed { version } => formatted(text::installed(), vec![app, version]),
        AppUpdateState::Failed { error, .. } => error_text(error),
    })
}

/// What a failure says: one text for each [`UpdateError`].
#[kompozable]
pub(crate) fn error_text(error: UpdateError) -> String {
    match error {
        UpdateError::Http(_) => plain(text::error_http()),
        UpdateError::RateLimited { reset_at: Some(at) } => formatted(text::error_rate_limited(), vec![clock_time(at)]),
        UpdateError::RateLimited { reset_at: None } => plain(text::error_rate_limited_later()),
        UpdateError::NoRelease => plain(text::error_no_release()),
        UpdateError::BadRelease(_) => plain(text::error_bad_release()),
        UpdateError::NoAsset => plain(text::error_no_asset()),
        UpdateError::NoChecksum => plain(text::error_no_checksum()),
        UpdateError::NoSignature => plain(text::error_no_signature()),
        UpdateError::BadSignature => plain(text::error_bad_signature()),
        UpdateError::ChecksumMismatch { .. } => plain(text::error_checksum_mismatch()),
        UpdateError::NotWritable(_) => plain(text::error_not_writable()),
        UpdateError::NoPolkit => plain(text::error_no_polkit()),
        UpdateError::NotAuthorized => plain(text::error_not_authorized()),
        UpdateError::InstallFailed { .. } => plain(text::error_install_failed()),
        UpdateError::Aborted => plain(text::error_aborted()),
        UpdateError::ConflictingSignature => plain(text::error_conflicting_signature()),
        UpdateError::Incompatible => plain(text::error_incompatible()),
        UpdateError::Storage => plain(text::error_storage()),
        UpdateError::Blocked => plain(text::error_blocked()),
        UpdateError::Invalid => plain(text::error_invalid()),
        UpdateError::Cancelled => plain(text::error_cancelled()),
    }
}

/// A size as a person reads it, in SI units as Android's `Formatter.formatShortFileSize`: `512 B`, `1.5 kB`,
/// `12 MB`, `1.2 GB` — one decimal under 10, `decimal` the language's separator.
pub(crate) fn size_text(bytes: u64, decimal: &str) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    let number = if unit > 0 && value < 9.95 {
        format!("{value:.1}").replace('.', decimal)
    } else {
        format!("{}", value.round() as u64)
    };
    format!("{number} {}", UNITS[unit])
}

/// A moment as the local clock shows it, `HH:MM` (the default time zone's).
pub(crate) fn clock_time(at: SystemTime) -> String {
    let millis = match at.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    };
    let local = millis + TimeZone::get_default().get_offset(millis) as i64;
    let minutes = local.div_euclid(60_000).rem_euclid(24 * 60);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}
