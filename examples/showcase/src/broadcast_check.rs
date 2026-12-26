//! A check of kompoz-broadcast on Android (a file `kompoz-broadcast-check` in the app's files: `cargo xtask android
//! broadcast-check`): while the screen is resumed, three receivers of `dev.kompozr.check.BROADCAST`, registered as
//! Compose code registers them (`LifecycleResumeEffect`, `ContextCompat.registerReceiver`), answer the ordered
//! broadcasts the xtask sends with `am broadcast` from the shell:
//!
//! - priority 20, only for senders holding a permission nobody holds: never reached (it would answer 99 and abort);
//! - priority 10, for senders holding `android.permission.DUMP` (the shell does): `RESULT_OK` and the extras' URIS,
//!   the app's selection as it is then (a state changed after the receiver was registered) and the file the intent
//!   names (its extra);
//! - priority 0, no permission: the URIS it finds in the result's extras, joined, as the result's data — the extras
//!   crossed Android whole.
//!
//! The xtask reads `am broadcast`'s "Broadcast completed: result=-1, data=…", sends the app to the background (paused:
//! the receivers unregistered) and sends again: the result its own, 0. Each step is logged ("kompoz: broadcast
//! check: …").

use kompoz::broadcast::*;
use kompoz::prelude::*;
use kompoz::ui::configuration::Context;
use std::path::Path;

const FILE: &str = "kompoz-broadcast-check";
const ACTION: &str = "dev.kompozr.check.BROADCAST";
const NAME: &str = "dev.kompozr.check.extra.NAME";
const URIS: &str = "dev.kompozr.check.extra.URIS";

pub fn asked() -> bool {
    cfg!(target_os = "android") && Path::new(FILE).exists()
}

fn say(what: &str) {
    kompoz::platform::system::log(&format!("kompoz: broadcast check: {what}"));
}

fn filter(priority: i32) -> IntentFilter {
    let f = IntentFilter::with_action(ACTION);
    f.set_priority(priority);
    f
}

/// The check: the receivers while resumed, the selection changed once they are.
#[kompozable]
pub fn BroadcastCheck() {
    let context = LocalContext.current();
    let selection = remember(mutable_state_of(vec!["file:///sdcard/a.txt".to_string()]));
    let current = remember_updated_state!(selection.get());
    LifecycleResumeEffect(
        context.clone(),
        effects = move |scope: &LifecycleResumePauseEffectScope| {
            let current = current.clone();
            let nobody = BroadcastReceiver::from_fn(|r: &BroadcastReceiver, _: &Context, _: &Intent| {
                say("FAILED: the receiver of a permission nobody holds was reached");
                r.set_result_code(99);
                r.abort_broadcast();
            });
            let first = BroadcastReceiver::from_fn(move |r: &BroadcastReceiver, _: &Context, intent: &Intent| {
                let mut uris = current.get();
                if let Some(name) = intent.get_string_extra(NAME) {
                    uris.push(format!("file:///sdcard/{name}"));
                }
                say(&format!("answering {uris:?} (ordered: {})", r.is_ordered_broadcast()));
                r.set_result_code(Activity::RESULT_OK);
                let uris: std::rc::Rc<dyn kompoz::runtime::kt::KtObject> =
                    std::rc::Rc::new(kompoz::runtime::kt::MutableList::from_vec(uris));
                r.set_result_extras(Some(bundle_of(vec![(URIS.to_string(), Some(uris))])));
            });
            let last = BroadcastReceiver::from_fn(|r: &BroadcastReceiver, _: &Context, _: &Intent| {
                let found = r.get_result_extras(false).and_then(|e| e.get_string_array_list(URIS));
                say(&format!("the extras before me: {found:?}"));
                r.set_result_data(found.map(|u| u.join(",")));
            });
            ContextCompat::register_receiver_with_permission(
                &context,
                &nobody,
                &filter(20),
                Some("dev.kompozr.check.permission.NOBODY"),
                None,
                ContextCompat::RECEIVER_EXPORTED,
            );
            ContextCompat::register_receiver_with_permission(
                &context,
                &first,
                &filter(10),
                Some("android.permission.DUMP"),
                None,
                ContextCompat::RECEIVER_EXPORTED,
            );
            ContextCompat::register_receiver(&context, &last, &filter(0), ContextCompat::RECEIVER_EXPORTED);
            say("resumed: receivers registered");
            let context = context.clone();
            scope.on_pause_or_dispose(move |_| {
                for r in [&nobody, &first, &last] {
                    context.unregister_receiver(r);
                }
                say("paused: receivers unregistered");
            })
        },
    );
    // The selection changes after the receivers are registered: the answer is the state as it is then.
    LaunchedEffect((), {
        selection.set(vec!["file:///sdcard/a.txt".to_string(), "file:///sdcard/b.png".to_string()]);
    });
    if selection.get().len() == 2 {
        // (after the composition that gave the receiver the new selection: the xtask waits for this line)
        SideEffect(|| say("the selection changed"));
    }
    Text(format!("KompozR broadcast check: {} selected", selection.get().len()));
}
