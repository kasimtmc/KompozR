//! What the updater keeps between launches, in a Preferences DataStore of its own (`kompoz-updater`): whether it
//! checks by itself (`auto_check`, on unless turned off), when it last checked (`last_check`), the ETag of GitHub's
//! last answer (`etag`: asked again with it, an unchanged release costs nothing of the rate limit), the version a
//! notice was given for (`announced`), and the version being installed (`installing`: the running one at the next
//! start, the update took — `Installed` once).
//!
//! The last answer itself (what a `304` stands for) is a file in the updates' folder beside it.

use kompoz_datastore::{
    DataStore, Preferences, PreferencesKey, boolean_preferences_key, long_preferences_key, string_preferences_key,
};
use std::time::{Duration, SystemTime};

/// The store's name: its file `kompoz-updater.preferences_pb` in the app's stores' folder.
pub(crate) const STORE_NAME: &str = "kompoz-updater";

/// What was kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Saved {
    pub auto_check: bool,
    pub last_check: Option<SystemTime>,
    pub etag: Option<String>,
    pub announced: Option<String>,
    pub installing: Option<String>,
}

/// The updater's store.
#[derive(Clone)]
pub(crate) struct Store {
    data: DataStore<Preferences>,
}

fn auto_check() -> PreferencesKey<bool> {
    boolean_preferences_key("auto_check")
}
fn last_check() -> PreferencesKey<i64> {
    long_preferences_key("last_check")
}
fn etag() -> PreferencesKey<String> {
    string_preferences_key("etag")
}
fn announced() -> PreferencesKey<String> {
    string_preferences_key("announced")
}
fn installing() -> PreferencesKey<String> {
    string_preferences_key("installing")
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Store {
    /// The app's updater store.
    pub fn app() -> Store {
        Store { data: kompoz_datastore::preferences_data_store(STORE_NAME) }
    }

    /// A store of `data` (a test's).
    #[cfg(test)]
    pub fn of(data: DataStore<Preferences>) -> Store {
        Store { data }
    }

    /// What was kept (the defaults where the file can't be read: logged).
    pub async fn load(&self) -> Saved {
        let read = self.data.try_update_data(std::future::ready).await;
        let prefs = match read {
            Ok(prefs) => prefs,
            Err(e) => {
                kompoz_platform_sys::system::log(&format!("kompoz-updater: its settings: {e}"));
                return Saved { auto_check: true, ..Saved::default() };
            }
        };
        let text = |key: PreferencesKey<String>| prefs.get(&key).filter(|s| !s.is_empty());
        Saved {
            auto_check: prefs.get(&auto_check()).unwrap_or(true),
            last_check: prefs
                .get(&last_check())
                .filter(|&m| m > 0)
                .map(|m| SystemTime::UNIX_EPOCH + Duration::from_millis(m as u64)),
            etag: text(etag()),
            announced: text(announced()),
            installing: text(installing()),
        }
    }

    /// `change` written (a failure logged: the settings stay as they were).
    async fn edit(&self, change: impl FnOnce(&mut kompoz_datastore::MutablePreferences)) {
        if let Err(e) = self.data.try_edit(change).await {
            kompoz_platform_sys::system::log(&format!("kompoz-updater: its settings not saved: {e}"));
        }
    }

    pub async fn set_auto_check(&self, on: bool) {
        self.edit(|p| p.set(&auto_check(), on)).await
    }

    /// A check done at `at`, its answer's ETag `tag` (none: forgotten).
    pub async fn set_checked(&self, at: SystemTime, tag: Option<String>) {
        self.edit(move |p| {
            p.set(&last_check(), millis(at));
            match tag {
                Some(tag) => p.set(&etag(), tag),
                None => {
                    p.remove(&etag());
                }
            }
        })
        .await
    }

    pub async fn set_announced(&self, version: &str) {
        let version = version.to_string();
        self.edit(move |p| p.set(&announced(), version)).await
    }

    /// The version being installed (none: none).
    pub async fn set_installing(&self, version: Option<&str>) {
        let version = version.map(String::from);
        self.edit(move |p| match version {
            Some(v) => p.set(&installing(), v),
            None => {
                p.remove(&installing());
            }
        })
        .await
    }
}
