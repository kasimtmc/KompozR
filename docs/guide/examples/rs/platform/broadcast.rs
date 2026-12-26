use kompoz::prelude::*;
use kompoz::ui::configuration::Context;

// A file manager's answer to another app's ordered broadcast: while the app is on screen (resumed), a receiver of
// FLUNG — only senders holding the permission reach it — answers there and then with the selected files' URIs.
#[kompozable]
pub fn FlingAnswer(selected: Vec<String>) {
    let context = LocalContext.current();
    let current_selected = remember_updated_state!(selected.clone());
    LifecycleResumeEffect(
        context.clone(),
        effects = move |scope: &LifecycleResumePauseEffectScope| {
            let current_selected = current_selected.clone();
            let receiver = BroadcastReceiver::from_fn(move |receiver: &BroadcastReceiver, _: &Context, _: &Intent| {
                receiver.set_result_code(Activity::RESULT_OK);
                let extras = Bundle::new();
                extras.put_string_array_list("com.plyg.airlink.extra.URIS", Some(current_selected.get()));
                receiver.set_result_extras(Some(extras));
            });
            ContextCompat::register_receiver_with_permission(
                &context,
                &receiver,
                &IntentFilter::with_action("com.plyg.airlink.action.FLUNG"),
                Some("com.plyg.permission.AIRLINK_API"),
                None,
                ContextCompat::RECEIVER_EXPORTED,
            );
            let context = context.clone();
            scope.on_pause_or_dispose(move |_| context.unregister_receiver(&receiver))
        },
    );
    Text(format!("{} selected", selected.len()));
}
