//! (stage 19) The app's own notifications on Android: KompozNotifications (a Kotlin object of this crate's `android/`
//! module) shows them through the framework's NotificationManager, runs the long jobs' foreground service and asks for
//! POST_NOTIFICATIONS; what a notification is as it crosses JNI (its flags, its buttons in one byte array) is plain
//! Rust, tested on every host. Its calls come from any thread (a job's updates from its own: attached to the VM).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use kompoz_ui::notifications::NotificationImportance;
use kompoz_ui::window::Notification;

// KompozNotifications' flags of a notification.
pub const ONGOING: i32 = 1;
pub const HAS_PROGRESS: i32 = 2;
pub const INDETERMINATE: i32 = 4;

/// A notification as KompozNotifications' `notify` takes it besides its texts: its buttons (`id \0 title \0 …`), its
/// progress and maximum, its flags.
pub fn encoded(n: &Notification) -> (Vec<u8>, i32, i32, i32) {
    let mut actions = Vec::new();
    for a in &n.actions {
        for part in [&a.id, &a.title] {
            if !actions.is_empty() {
                actions.push(0);
            }
            actions.extend(part.replace('\0', " ").as_bytes());
        }
    }
    let mut flags = if n.ongoing { ONGOING } else { 0 };
    let (mut progress, mut max) = (0, 0);
    if let Some(p) = n.progress {
        flags |= HAS_PROGRESS;
        if p.indeterminate {
            flags |= INDETERMINATE;
        } else {
            (progress, max) = (p.progress.clamp(0, p.max.max(0)), p.max.max(0));
        }
    }
    (actions, progress, max, flags)
}

/// An importance as KompozNotifications' `createChannel` takes it (0: min to 3: high).
pub fn importance_code(importance: NotificationImportance) -> i32 {
    match importance {
        NotificationImportance::Min => 0,
        NotificationImportance::Low => 1,
        NotificationImportance::Default => 2,
        NotificationImportance::High => 3,
    }
}

#[cfg(target_os = "android")]
pub(super) use java::{load, notifications};

#[cfg(target_os = "android")]
mod java {
    use super::{encoded, importance_code};
    use crate::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jboolean, jint, jlong, jvalue, native};
    use crate::android::log_error;
    use crate::android::natives::{env, guard};
    use crate::android::network::thread_env;
    use kompoz_ui::notifications::{
        ForegroundServiceType, NotificationActionEvent, NotificationChannel, NotificationPermissionAnswer,
        PlatformNotifications,
    };
    use kompoz_ui::window::Notification;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    /// KompozNotifications' class and its static methods.
    struct Java {
        class: Global,
        enabled: MethodId,
        request_permission: MethodId,
        create_channel: MethodId,
        notify: MethodId,
        cancel: MethodId,
        start_job: MethodId,
        stop_job: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped), so no thread deletes it while another
    // uses it.
    unsafe impl Send for Java {}
    // SAFETY: as above; its method ids are plain identifiers.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();
    /// The permission's answers waited for, by request.
    static ASKED: Mutex<Vec<(jlong, NotificationPermissionAnswer)>> = Mutex::new(Vec::new());
    static NEXT: AtomicI64 = AtomicI64::new(1);

    /// KompozNotifications found and its natives registered (JNI_OnLoad, on the UI thread); what waited for the
    /// app (a button pressed before its library was loaded) told. Logged if it isn't there (no notifications then).
    pub(in crate::android) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/KompozNotifications")?;
            let m = |name: &std::ffi::CStr, signature: &std::ffi::CStr| env.static_method(&class, name, signature);
            let java = Java {
                enabled: m(c"enabled", c"()Z")?,
                request_permission: m(c"requestPermission", c"(J)V")?,
                create_channel: m(c"createChannel", c"([B[BI[B)V")?,
                notify: m(c"notify", c"(I[B[B[B[BIII)V")?,
                cancel: m(c"cancel", c"(I)V")?,
                start_job: m(c"startJob", c"(I[B[B[B[BIIII)V")?,
                stop_job: m(c"stopJob", c"(I)V")?,
                class: env.new_global(class.object())?,
            };
            let natives = [
                native(c"nativeOnAction", c"(I[B)V", native_on_action as *mut c_void),
                native(c"nativeOnPermission", c"(JZ)V", native_on_permission as *mut c_void),
                native(c"nativeOnTimeout", c"()V", native_on_timeout as *mut c_void),
            ];
            let attached = m(c"attached", c"()V")?;
            env.register_natives(&class, &natives).then_some((java, attached))
        })();
        let Some((java, attached)) = found else {
            log_error("kompoz: KompozNotifications isn't there: no notifications");
            return;
        };
        let _ = JAVA.set(java);
        if let Some(java) = JAVA.get() {
            env.call_static_void(java.class.object(), attached, &[]);
        }
    }

    /// The app's notifications (none without KompozNotifications).
    pub(in crate::android) fn notifications() -> Option<Arc<dyn PlatformNotifications>> {
        static ONE: OnceLock<Arc<AndroidNotifications>> = OnceLock::new();
        JAVA.get()?;
        Some(ONE.get_or_init(|| Arc::new(AndroidNotifications)).clone())
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        f(&thread_env()?, JAVA.get()?)
    }

    struct AndroidNotifications;

    /// `notify`'s or `startJob`'s arguments: id, title, text, channel, buttons, progress, max, flags.
    fn call_with(id: i32, n: &Notification, method: fn(&Java) -> MethodId, extra: Option<i32>) {
        with_java(|env, java| {
            let (actions, progress, max, flags) = encoded(n);
            let title = env.new_bytes(n.title.as_bytes())?;
            let text = env.new_bytes(n.message.as_bytes())?;
            let channel = env.new_bytes(n.channel_id.as_bytes())?;
            let actions = env.new_bytes(&actions)?;
            let mut args = vec![
                jvalue::from(id),
                jvalue::from(title.object()),
                jvalue::from(text.object()),
                jvalue::from(channel.object()),
                jvalue::from(actions.object()),
                jvalue::from(progress),
                jvalue::from(max),
                jvalue::from(flags),
            ];
            args.extend(extra.map(jvalue::from));
            env.call_static_void(java.class.object(), method(java), &args).then_some(())
        });
    }

    impl PlatformNotifications for AndroidNotifications {
        fn notify(&self, id: i32, notification: &Notification) {
            call_with(id, notification, |j| j.notify, None);
        }

        fn cancel(&self, id: i32) {
            with_java(|env, java| {
                env.call_static_void(java.class.object(), java.cancel, &[jvalue::from(id)]).then_some(())
            });
        }

        fn create_channel(&self, channel: &NotificationChannel) {
            with_java(|env, java| {
                let id = env.new_bytes(channel.id.as_bytes())?;
                let name = env.new_bytes(channel.name.as_bytes())?;
                let description = env.new_bytes(channel.description.as_bytes())?;
                let args = [
                    jvalue::from(id.object()),
                    jvalue::from(name.object()),
                    jvalue::from(importance_code(channel.importance)),
                    jvalue::from(description.object()),
                ];
                env.call_static_void(java.class.object(), java.create_channel, &args).then_some(())
            });
        }

        fn are_notifications_enabled(&self) -> bool {
            with_java(|env, java| Some(env.call_static_boolean(java.class.object(), java.enabled, &[])))
                .unwrap_or(false)
        }

        fn request_permission(&self, answer: NotificationPermissionAnswer) {
            let request = NEXT.fetch_add(1, Ordering::Relaxed);
            ASKED.lock().unwrap_or_else(|e| e.into_inner()).push((request, answer));
            let asked = with_java(|env, java| {
                env.call_static_void(java.class.object(), java.request_permission, &[jvalue::from(request)])
                    .then_some(())
            });
            if asked.is_none() {
                drop(take(request)); // (answers no)
            }
        }

        fn start_foreground(&self, id: i32, notification: &Notification, service_type: ForegroundServiceType) {
            let kind = match service_type {
                ForegroundServiceType::DataSync => 0,
                ForegroundServiceType::ShortService => 1,
            };
            call_with(id, notification, |j| j.start_job, Some(kind));
        }

        fn stop_foreground(&self, id: i32) {
            with_java(|env, java| {
                env.call_static_void(java.class.object(), java.stop_job, &[jvalue::from(id)]).then_some(())
            });
        }
    }

    fn take(request: jlong) -> Option<NotificationPermissionAnswer> {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let at = asked.iter().position(|(r, _)| *r == request)?;
        Some(asked.remove(at).1)
    }

    /// A notification's button pressed, or the notification clicked (`action` empty).
    extern "system" fn native_on_action(raw: *mut JNIEnv, _: JObject, id: jint, action: JObject) {
        guard("KompozNotifications.nativeOnAction", (), || {
            // SAFETY: the env of this native call.
            let env = unsafe { env(raw) };
            let action_id = env.utf8(action).unwrap_or_default();
            kompoz_ui::notifications::deliver_notification_action(NotificationActionEvent {
                notification_id: id,
                action_id,
            });
        });
    }

    /// The permission's answer.
    extern "system" fn native_on_permission(_: *mut JNIEnv, _: JObject, request: jlong, granted: jboolean) {
        guard("KompozNotifications.nativeOnPermission", (), || {
            if let Some(answer) = take(request) {
                answer.give(granted != 0);
            }
        });
    }

    /// The system stopped the foreground service (its time limit): the jobs cancelled.
    extern "system" fn native_on_timeout(_: *mut JNIEnv, _: JObject) {
        guard("KompozNotifications.nativeOnTimeout", (), kompoz_ui::notifications::cancel_all_foreground_jobs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_ui::notifications::{NotificationAction, NotificationProgress};
    use kompoz_ui::window::NotificationType;

    #[test]
    fn a_notification_crosses_jni_as_bytes_and_flags() {
        let mut n = Notification::new("Kopyalanıyor", "a.txt", NotificationType::None);
        assert_eq!(encoded(&n), (vec![], 0, 0, 0));
        n.actions = vec![
            NotificationAction { id: "open".into(), title: "Aç".into() },
            NotificationAction { id: "dev.kompozr.cancel".into(), title: String::new() },
        ];
        n.progress = Some(NotificationProgress { progress: 30, max: 20, indeterminate: false });
        n.ongoing = true;
        let (actions, progress, max, flags) = encoded(&n);
        assert_eq!(actions, "open\0Aç\0dev.kompozr.cancel\0".as_bytes());
        assert_eq!((progress, max, flags), (20, 20, ONGOING | HAS_PROGRESS));
        n.progress = Some(NotificationProgress { progress: 0, max: 0, indeterminate: true });
        assert_eq!(encoded(&n).3, ONGOING | HAS_PROGRESS | INDETERMINATE);
        assert_eq!(importance_code(NotificationImportance::High), 3);
    }
}
