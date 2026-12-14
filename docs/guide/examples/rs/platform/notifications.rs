use kompoz::prelude::*;

// The job's work, on its own thread: its progress and text in the notification, stopped where it is cancelled.
fn copy(job: &ForegroundJobScope, files: i32) {
    let mut i = 0;
    while i < files && !job.is_cancelled() {
        job.set_progress(i, files);
        job.set_message(format!("File {} of {files}", i + 1));
        job.sleep(2); // (the copying of a file)
        i += 1;
    }
}

// Copies files as a long job: its progress in an ongoing notification (on Android a foreground service), with a
// Cancel button there. When it is done, a notification with two buttons; what the user presses comes back here.
#[kompozable]
pub fn Copier(files: i32) {
    let notifications = LocalNotificationManager.current();
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of("Idle".to_string()));
    NotificationActionHandler(|event| {
        status = if event.is_default() { "Opened".to_string() } else { format!("Pressed {}", event.action_id) };
    });
    Column(
        content = {
            Text(status);
            Button(
                on_click = {
                    let notifications = notifications.clone();
                    scope.launch({
                        notifications.request_permission().await;
                        let job = notifications.start_foreground_job(
                            1,
                            Notification("Copying", format!("{files} files")),
                            cancel_title = "Cancel".to_string(),
                            work = move |job| copy(job, files),
                        );
                        status = "Copying".to_string();
                        status = if job.join().await == ForegroundJobState::Completed {
                            let actions = vec![NotificationAction("open", "Open"), NotificationAction("undo", "Undo")];
                            notifications
                                .notify(2, Notification("Copied", format!("{files} files"), actions = actions));
                            "Copied".to_string()
                        } else {
                            "Cancelled".to_string()
                        };
                    });
                },
                content = { Text("Copy") },
            );
        },
    );
}
