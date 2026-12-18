//! (stage 19) The app's notifications in Kotlin's syntax, over notifications of the test's (written down, not shown):
//! a channel made, a notification with buttons shown, updated in place and taken away, its buttons and clicks told to
//! the handler composed last (waiting while none is), the permission asked; a long job's progress, its Cancel button,
//! its end; (stage 19) a launched long job's progress over time, its cancellation where it waits.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::notifications::{
    FOREGROUND_JOB_CANCEL_ACTION, PlatformNotifications, RecordingNotifications, deliver_notification_action,
};
use kompoz::ui::platform::PlatformCallbacks;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

kompoz! {
    @Kompozable
    fun Inbox() {
        val notifications = LocalNotificationManager.current
        val scope = rememberCoroutineScope()
        var told by remember { mutableStateOf("") }
        var allowed by remember { mutableStateOf("?") }
        NotificationActionHandler { event ->
            told = if (event.isDefault()) "tıklandı ${event.notificationId}" else "${event.notificationId}:${event.actionId}"
        }
        Column {
            Text("söylenen: $told")
            Text("izin: $allowed · açık: ${notifications.areNotificationsEnabled()}")
            Button(onClick = {
                notifications.createNotificationChannel(NotificationChannel("mesajlar", "Mesajlar", NotificationImportance.High))
                notifications.notify(3, Notification("Ayşe", "Yarın görüşelim mi?", channelId = "mesajlar",
                    actions = listOf(NotificationAction("reply", "Yanıtla"), NotificationAction("later", "Sonra"))))
            }) { Text("Gönder") }
            Button(onClick = {
                notifications.notify(3, Notification("Ayşe", "2 ileti", channelId = "mesajlar",
                    progress = NotificationProgress(1, max = 2)))
            }) { Text("Güncelle") }
            Button(onClick = { notifications.cancel(3) }) { Text("Kaldır") }
            Button(onClick = { scope.launch { allowed = "${notifications.requestPermission()}" } }) { Text("İzin") }
        }
    }

    @Kompozable
    fun Copier(handled: Boolean) {
        val notifications = LocalNotificationManager.current
        val scope = rememberCoroutineScope()
        var job by remember { mutableStateOf<ForegroundJob?>(null) }
        var ended by remember { mutableStateOf("") }
        if (handled) NotificationActionHandler { event -> ended = "iç ${event.actionId}" }
        Column {
            Text("iş: ${job?.isActive() ?: false} · bitiş: $ended")
            Button(onClick = {
                val started = notifications.startForegroundJob(7, Notification("Kopyalanıyor", "Dosyalar"), cancelTitle = "İptal") {
                    var i = 0
                    while (i < 400 && !isCancelled()) {
                        setProgress(i, 400)
                        setMessage("dosya $i")
                        sleep(5)
                        i++
                    }
                }
                job = started
                scope.launch { ended = "${started.join()}" }
            }) { Text("Kopyala") }
            Button(onClick = { job?.cancel() }) { Text("Durdur") }
        }
    }

    @Kompozable
    fun Stepper() {
        val notifications = LocalNotificationManager.current
        val scope = rememberCoroutineScope()
        var ended by remember { mutableStateOf("") }
        Column {
            Text("adımlar bitiş: $ended")
            Button(onClick = {
                ended = ""
                val started = notifications.launchForegroundJob(8, Notification("Eşitleniyor", "Adımlar"), cancelTitle = "İptal") {
                    var i = 0
                    while (i < 10) {
                        setProgress(i, 10)
                        setMessage("adım $i")
                        delay(100)
                        i++
                    }
                    setProgress(10, 10)
                    setMessage("bitti")
                }
                scope.launch { ended = "${started.join()}" }
            }) { Text("Başlat") }
        }
    }
}

/// The test's platform: its notifications.
struct Device(Arc<RecordingNotifications>);

impl PlatformCallbacks for Device {
    fn notifications(&self) -> Option<Arc<dyn PlatformNotifications>> {
        Some(self.0.clone())
    }
}

fn rule_with(notifications: &Arc<RecordingNotifications>, content: impl Content + 'static) -> KompozTestRule {
    let rule = KompozTestRule::new(content);
    rule.host().set_callbacks(Rc::new(Device(notifications.clone())));
    rule.host().invalidate();
    rule.wait_for_idle();
    rule
}

fn click(rule: &KompozTestRule, text: &str) {
    rule.on_node_with_text(text).perform_click();
    rule.wait_for_idle();
}

/// Waits for `done` (a job's thread works meanwhile), the rule's frames going on: up to a minute, as a loaded CI
/// runner's sleeps run long (the job's 400 steps of 5 ms took over ten seconds on macOS's).
#[track_caller]
fn until(rule: &KompozTestRule, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(60), "waited too long");
        std::thread::sleep(Duration::from_millis(5));
        rule.wait_for_idle();
    }
}

fn shown_updated_and_taken_away() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| Inbox()));
    click(&rule, "Gönder"); // (a host without a platform: nothing)
    rule.on_node_with_text("izin: ? · açık: false").assert_exists();
    let device = Arc::new(RecordingNotifications::new());
    rule.host().set_callbacks(Rc::new(Device(device.clone())));
    rule.host().invalidate();
    rule.wait_for_idle();
    click(&rule, "Gönder");
    assert_eq!(device.take_log(), ["channel mesajlar", "notify 3 Ayşe"]);
    let shown = device.shown()[&3].clone();
    let titles: Vec<&str> = shown.actions.iter().map(|a| a.title.as_str()).collect();
    assert_eq!((shown.channel_id.as_str(), titles), ("mesajlar", vec!["Yanıtla", "Sonra"]));
    assert_eq!(device.channels()[0].importance, NotificationImportance::High);
    click(&rule, "Güncelle");
    let shown = device.shown()[&3].clone();
    assert_eq!((shown.message.as_str(), shown.message_with_progress().as_str()), ("2 ileti", "2 ileti\n50%"));
    click(&rule, "Kaldır");
    assert_eq!(device.take_log(), ["notify 3 Ayşe", "cancel 3"]);
    assert!(device.shown().is_empty());
}

fn actions_reach_the_last_handler() {
    let device = Arc::new(RecordingNotifications::new());
    let rule = rule_with(&device, kompozable_lambda!(|| Inbox()));
    // From another thread, as a platform's come.
    std::thread::spawn(|| {
        deliver_notification_action(NotificationActionEvent { notification_id: 3, action_id: "reply".into() })
    })
    .join()
    .unwrap();
    until(&rule, || rule.on_all_nodes_with_text("söylenen: 3:reply").fetch_semantics_nodes().len() == 1);
    deliver_notification_action(NotificationActionEvent { notification_id: 3, action_id: String::new() });
    until(&rule, || rule.on_all_nodes_with_text("söylenen: tıklandı 3").fetch_semantics_nodes().len() == 1);
    drop(rule);
    // None composed: it waits for one.
    deliver_notification_action(NotificationActionEvent { notification_id: 4, action_id: "later".into() });
    let rule = rule_with(&device, kompozable_lambda!(|| Inbox()));
    until(&rule, || rule.on_all_nodes_with_text("söylenen: 4:later").fetch_semantics_nodes().len() == 1);
}

fn the_permission_is_asked() {
    let device = Arc::new(RecordingNotifications::new());
    device.set_denied(true, false);
    let rule = rule_with(&device, kompozable_lambda!(|| Inbox()));
    rule.on_node_with_text("izin: ? · açık: false").assert_exists();
    click(&rule, "İzin");
    rule.host().invalidate();
    rule.wait_for_idle();
    rule.on_node_with_text("izin: true · açık: true").assert_exists();
    device.set_denied(true, true);
    click(&rule, "İzin");
    rule.on_node_with_text("izin: false · açık: false").assert_exists();
    assert_eq!(device.take_log(), ["permission", "permission"]);
}

fn a_job_runs_with_its_progress_and_ends() {
    let device = Arc::new(RecordingNotifications::new());
    let handled = mutable_state_of(true);
    let h = handled.clone();
    let rule = rule_with(&device, kompozable_lambda!(move || Copier(h.get())));
    click(&rule, "Kopyala");
    let log = device.take_log();
    assert_eq!(log[0], "start 7 DataSync");
    let shown = device.shown()[&7].clone();
    assert!(shown.ongoing);
    assert_eq!(shown.actions[0].id, FOREGROUND_JOB_CANCEL_ACTION);
    assert_eq!(shown.actions[0].title, "İptal");
    // Its progress, a few times a second at most.
    until(&rule, || device.shown().get(&7).is_some_and(|n| n.progress.is_some_and(|p| p.progress > 0)));
    rule.on_node_with_text("iş: true · bitiş: ").assert_exists();
    // Its Cancel button, from the platform's thread: the job stops, its notification goes; the app isn't told.
    std::thread::spawn(|| {
        deliver_notification_action(NotificationActionEvent {
            notification_id: 7,
            action_id: FOREGROUND_JOB_CANCEL_ACTION.into(),
        })
    })
    .join()
    .unwrap();
    until(&rule, || rule.on_all_nodes_with_text("iş: false · bitiş: Cancelled").fetch_semantics_nodes().len() == 1);
    let log = device.take_log();
    assert_eq!(log.last().map(String::as_str), Some("stop 7"));
    let updates = log.iter().filter(|l| l.starts_with("notify 7")).count();
    assert!(updates <= 8, "{log:?}");
    assert!(device.shown().is_empty());

    // Run to its end, the app's own Durdur not pressed.
    handled.set(false);
    click(&rule, "Kopyala");
    until(&rule, || rule.on_all_nodes_with_text("iş: false · bitiş: Completed").fetch_semantics_nodes().len() == 1);
    assert_eq!(device.take_log().last().map(String::as_str), Some("stop 7"));
    // Cancelled by the app.
    click(&rule, "Kopyala");
    click(&rule, "Durdur");
    until(&rule, || rule.on_all_nodes_with_text("iş: false · bitiş: Cancelled").fetch_semantics_nodes().len() == 1);
}

/// The progress of the notification shown under `id` (-1: none).
fn progress(device: &RecordingNotifications, id: i32) -> i32 {
    device.shown().get(&id).and_then(|n| n.progress).map_or(-1, |p| p.progress)
}

fn a_launched_job_progresses_over_time_and_stops_where_it_waits() {
    let device = Arc::new(RecordingNotifications::new());
    let rule = rule_with(&device, kompozable_lambda!(|| Stepper()));
    rule.main_clock().set_auto_advance(false);
    click(&rule, "Başlat");
    assert_eq!(device.take_log(), ["start 8 DataSync", "notify 8 Eşitleniyor"]);
    // Its first step at once; the next ones as its delays run out, the UI going on meanwhile (its notification
    // updated a few times a second at most: the clock virtual, the interval real).
    assert_eq!(progress(&device, 8), 0);
    rule.main_clock().advance_time_by(250);
    rule.on_node_with_text("adımlar bitiş: ").assert_exists();
    std::thread::sleep(Duration::from_millis(300));
    rule.main_clock().advance_time_by(200);
    let now = progress(&device, 8);
    assert!((1..10).contains(&now), "{now}");
    // Cancelled from the platform's thread (its Cancel button): it stops where it waits, the rest not run.
    std::thread::spawn(|| {
        deliver_notification_action(NotificationActionEvent {
            notification_id: 8,
            action_id: FOREGROUND_JOB_CANCEL_ACTION.into(),
        })
    })
    .join()
    .unwrap();
    rule.main_clock().advance_time_by_frame();
    rule.wait_for_idle();
    rule.on_node_with_text("adımlar bitiş: Cancelled").assert_exists();
    let log = device.take_log();
    assert_eq!(log.last().map(String::as_str), Some("stop 8"), "{log:?}");
    assert!(device.shown().is_empty());

    // Run to its end: its last state shown as it ends, then taken away.
    click(&rule, "Başlat");
    rule.main_clock().advance_time_by(2000);
    rule.wait_for_idle();
    rule.on_node_with_text("adımlar bitiş: Completed").assert_exists();
    let log = device.take_log();
    assert_eq!(log[log.len() - 2..], ["notify 8 Eşitleniyor", "stop 8"], "{log:?}");
}

fn main() {
    common::run(&[
        ("shown_updated_and_taken_away", shown_updated_and_taken_away),
        ("actions_reach_the_last_handler", actions_reach_the_last_handler),
        ("the_permission_is_asked", the_permission_is_asked),
        ("a_job_runs_with_its_progress_and_ends", a_job_runs_with_its_progress_and_ends),
        (
            "a_launched_job_progresses_over_time_and_stops_where_it_waits",
            a_launched_job_progresses_over_time_and_stops_where_it_waits,
        ),
    ]);
}
