//! (stage 19) An app of a single instance (`App::single_instance`): as it starts, the app claims its id
//! ([`claim`]); the first launch keeps it and listens, a later one hands its command line, the directory it was
//! started in and its activation token to the first and ends. What the first hears is queued from any thread
//! ([`deliver`]: its listener's, Android's new intents, macOS's reopen and URLs), the root host woken; the app core
//! takes it at its next frame ([`take`]) and gives it to the app (`KompozHost::second_instance`), the window brought to
//! the front first, an address among the arguments opened as a deep link.
//!
//! (stage 20) How a desktop's launches find each other — the session bus or an abstract socket on Linux, a Unix
//! socket on macOS, a named mutex and pipe on Windows — is the KompozR library kompoz-single-instance's, which sets the
//! claim as it registers ([`set_single_instance_claim`]). Android keeps one activity itself (the manifest's
//! `launchMode`), a macOS bundle opened again is the system's own (its reopen and URLs delivered here by the app's
//! delegate): both the core's. The web has none.
//!
//! (stage 20) A headless run (`KOMPOZ_HEADLESS=1`) is its own unless `KOMPOZ_HEADLESS_SINGLE_INSTANCE=<group>` names a
//! group: it then claims `<app id>.headless.<group>`, so the runs of that group are a single
//! instance among themselves — a test of the handover — and never reach the user's app running on the display.

pub use kompoz_ui::single_instance::{Claim, SingleInstanceClaim, deliver, set_single_instance_claim, take};

/// This launch, as the first is told it: `args` (the program first), the directory it runs in, its activation token
/// (Wayland's `XDG_ACTIVATION_TOKEN`, else X11's `DESKTOP_STARTUP_ID`: the launcher's, taken from the environment so
/// that nothing started by the app inherits it).
pub fn this_launch(args: &[String]) -> kompoz_ui::single_instance::SecondInstance {
    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let token = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.trim().is_empty()));
    kompoz_ui::single_instance::SecondInstance { args: args.to_vec(), cwd, activation_token: token }
}

/// (stage 20) The name a launch of the app `app_id` claims: the id itself on a display; on the headless platform
/// (`headless`) only where `KOMPOZ_HEADLESS_SINGLE_INSTANCE` names a `group` — `<app_id>.headless.<group>`, so that
/// headless runs find only each other, those of one group (a test's), never the user's running app (whose claim is
/// the id's: a session bus name, a socket, a pipe of its own on each system) — none without one (each run its own).
pub(crate) fn instance_name(app_id: &str, headless: bool, group: Option<&str>) -> Option<String> {
    if !headless {
        return Some(app_id.to_string());
    }
    let group = group.map(str::trim).filter(|g| !g.is_empty())?;
    Some(format!("{app_id}.headless.{group}"))
}

/// Claims the app's id `app_id` for this launch (`args`: its command line) through the library's claim:
/// [`Claim::HandedOver`] where one runs and was told this launch; else [`Claim::First`] — also where no library
/// claims (kompoz-single-instance not linked: logged) or the claim failed.
pub fn claim(app_id: &str, args: &[String]) -> Claim {
    match kompoz_ui::single_instance::single_instance_claim() {
        Some(claim) => claim(app_id, &this_launch(args)),
        None => {
            crate::system::log(
                "kompoz: App::single_instance needs the KompozR library kompoz-single-instance (the umbrella links it): \
                 this launch runs as the first",
            );
            Claim::First
        }
    }
}

#[cfg(test)]
mod tests {
    use super::instance_name;

    /// (stage 20) A display's launch claims the app's id; a headless run a name of its group's, never the id (the
    /// user's running app's), and none without a group (each run its own, as before).
    #[test]
    fn headless_runs_claim_their_groups_name() {
        assert_eq!(instance_name("dev.kompozr.sergi", false, None).as_deref(), Some("dev.kompozr.sergi"));
        assert_eq!(instance_name("dev.kompozr.sergi", false, Some("ci")).as_deref(), Some("dev.kompozr.sergi"));
        assert_eq!(instance_name("dev.kompozr.sergi", true, None), None);
        assert_eq!(instance_name("dev.kompozr.sergi", true, Some("  ")), None);
        assert_eq!(
            instance_name("dev.kompozr.sergi", true, Some(" ci ")).as_deref(),
            Some("dev.kompozr.sergi.headless.ci")
        );
    }
}
