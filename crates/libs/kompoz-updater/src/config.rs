//! The updater's configuration: where the app's releases are and what this copy is ([`AppUpdateConfig`]), as
//! `app_updates!()` makes it from the app's manifest (`[package.metadata.kompoz.updates]`) at build time.

use crate::version::Version;
use std::time::Duration;

/// How long after the start the first check runs (unless one ran less than [`CHECK_INTERVAL`] ago).
pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(20);
/// How often the updater checks while the app runs and `auto_check` is on.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);

/// Where an app's releases are and what this copy is: `kompoz::app_updates!()` reads them from the app's manifest
/// (`[package.metadata.kompoz.updates]`: `github`, `prereleases`, `public_key`) with its package's name and version;
/// the times are the defaults' unless the app sets them.
///
/// ```ignore
/// let updates = AppUpdateManager::create(kompoz::app_updates!());
/// ```
///
/// Kotlin: `appUpdates()`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppUpdateConfig {
    /// The GitHub repository of the releases, `owner/repo`.
    pub repository: String,
    /// The app's version (its Cargo version, SemVer).
    pub current_version: String,
    /// The Cargo package's name: what the release's files start with (`raf-0.2.0-linux-x86_64.AppImage`).
    pub package: String,
    /// The app's name as the texts say it ("Raf").
    pub app_name: String,
    /// Whether pre-releases are taken too (`0.3.0-beta.1`).
    pub prereleases: bool,
    /// signify's Ed25519 public key (`RWQ…`): with one, a release's SHA256SUMS must be signed by it.
    pub public_key: Option<String>,
    /// How long after the start the first automatic check runs ([`FIRST_CHECK_DELAY`]).
    pub first_check_delay: Duration,
    /// How often the automatic check runs while the app does ([`CHECK_INTERVAL`]).
    pub check_interval: Duration,
}

impl Default for AppUpdateConfig {
    /// Nothing named yet; the first check after 20 s, then every 12 h.
    fn default() -> Self {
        AppUpdateConfig {
            repository: String::new(),
            current_version: String::new(),
            package: String::new(),
            app_name: String::new(),
            prereleases: false,
            public_key: None,
            first_check_delay: FIRST_CHECK_DELAY,
            check_interval: CHECK_INTERVAL,
        }
    }
}

impl AppUpdateConfig {
    /// The repository's owner and name; none where `repository` isn't `owner/repo`.
    pub(crate) fn owner_repo(&self) -> Option<(&str, &str)> {
        let (owner, repo) = self.repository.split_once('/')?;
        let part =
            |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        (part(owner) && part(repo) && !owner.contains(['_', '.'])).then_some((owner, repo))
    }

    /// The running version.
    pub(crate) fn version(&self) -> Result<Version, String> {
        Version::parse(&self.current_version)
    }

    /// The `User-Agent` the updater sends: `<app name>/<version>` (a space in the name a `-`: one product token).
    pub(crate) fn user_agent(&self) -> String {
        let name: String = self
            .app_name
            .chars()
            .map(|c| if c.is_whitespace() || c == '/' { '-' } else { c })
            .filter(|c| !c.is_control())
            .collect();
        let name = if name.is_empty() { self.package.clone() } else { name };
        format!("{name}/{}", self.current_version)
    }

    /// The release page of the repository (its releases), where a release's own isn't known.
    pub(crate) fn releases_page(&self) -> String {
        format!("https://github.com/{}/releases", self.repository)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_and_the_derived_values() {
        let config = AppUpdateConfig::default();
        assert_eq!(config.first_check_delay, Duration::from_secs(20));
        assert_eq!(config.check_interval, Duration::from_secs(43_200));
        assert!(!config.prereleases && config.public_key.is_none());
        let raf = AppUpdateConfig {
            repository: "kasimtmc/Raf".into(),
            current_version: "0.1.0".into(),
            package: "raf".into(),
            app_name: "Raf Files".into(),
            ..Default::default()
        };
        assert_eq!(raf.owner_repo(), Some(("kasimtmc", "Raf")));
        assert_eq!(raf.user_agent(), "Raf-Files/0.1.0");
        assert_eq!(raf.releases_page(), "https://github.com/kasimtmc/Raf/releases");
        for bad in ["", "a", "a/", "/b", "a/b/c", "a b/c", "a_b/c", "a/b?x"] {
            let c = AppUpdateConfig { repository: bad.into(), ..Default::default() };
            assert_eq!(c.owner_repo(), None, "{bad}");
        }
    }
}
