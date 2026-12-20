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
