//! A check of `open_app` on Android (a file `kompoz-open-app-check` in the app's files: `cargo xtask android
//! open-app-check`): as the screen first shows, the app asks to open a package that isn't installed
//! (`dev.kompozr.check.not_installed`: `NotFound`), a name that isn't a package's (`Failed`, never reaching the
//! system), then Settings (`com.android.settings`, named in the showcase's `[package.metadata.kompoz.android.queries]`
//! so Android 11+ shows it to the app: `Opened`, Settings brought to the front — the xtask checks that its activity
//! is the one resumed). Each step is logged ("kompoz: open-app check: …"), then "passed", or "FAILED" and why.

use kompoz::prelude::*;
use std::path::Path;

const FILE: &str = "kompoz-open-app-check";
/// What the check opens: a package nobody installs, and the system's Settings.
pub const NOT_INSTALLED: &str = "dev.kompozr.check.not_installed";
pub const SETTINGS: &str = "com.android.settings";

pub fn asked() -> bool {
    cfg!(target_os = "android") && Path::new(FILE).exists()
}

fn say(what: &str) {
    kompoz::platform::system::log(&format!("kompoz: open-app check: {what}"));
}

/// The steps, in order; the first that answers otherwise than it should, its failure.
fn steps() -> Result<(), String> {
    let expect = |name: &str, want: fn(&OpenAppResult) -> bool| {
        let got = open_app(name);
        say(&format!("{name}: {got:?}"));
        if want(&got) { Ok(()) } else { Err(format!("{name}: {got:?}")) }
    };
    expect(NOT_INSTALLED, |r| *r == OpenAppResult::NotFound)?;
    expect("not a package", |r| matches!(r, OpenAppResult::Failed(why) if why.contains("isn't a package name")))?;
    expect(SETTINGS, |r| *r == OpenAppResult::Opened)
}

/// The check: its steps run once the screen shows.
#[kompozable]
pub fn OpenAppCheck() {
    LaunchedEffect((), async move {
        match steps() {
            Ok(()) => say("passed"),
            Err(e) => say(&format!("FAILED: {e}")),
        }
    });
    Text("open-app check");
}
