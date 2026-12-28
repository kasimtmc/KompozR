//! (stage 19) The app's own notifications on Android: KompozNotifications (a Kotlin object of this crate's `android/`
//! module) shows them through the framework's NotificationManager and runs the long jobs' foreground service;
//! POST_NOTIFICATIONS is asked as the app's other run-time permissions are (the core's `permissions_backend`); what a
//! notification is as it crosses JNI (its flags, its buttons in one byte array) is plain Rust, tested on every host. Its calls come from any thread (a job's updates from its own: attached to the VM).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::{Notification, NotificationImportance};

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

/// (stage 20) A notification's own picture as KompozNotifications' `notify` takes it (`setLargeIcon`): its pixels as
/// ARGB `int`s and its width (none: no picture).
pub fn large_icon(n: &Notification) -> Option<(Vec<i32>, i32)> {
    let p = crate::icon::Pixels::of_bitmap(n.large_icon.as_ref()?)?;
    Some((p.argb(), p.width))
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
pub(crate) use java::{load, notifications};

#[cfg(target_os = "android")]
mod java {
    use super::{encoded, importance_code, large_icon};
    use crate::{
        ForegroundServiceType, Notification, NotificationActionEvent, NotificationChannel,
        NotificationPermissionAnswer, PlatformNotifications,
    };
    use kompoz_platform_sys::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jint, jvalue, native};
    use kompoz_platform_sys::android::{env, guard, log_error, thread_env};
    use kompoz_ui::permissions::PermissionAnswer;
    use std::ffi::c_void;
    use std::sync::{Arc, OnceLock};

    /// KompozNotifications' class and its static methods.
    struct Java {
        class: Global,
        enabled: MethodId,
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

    /// KompozNotifications found and its natives registered (JNI_OnLoad, on the UI thread); what waited for the
    /// app (a button pressed before its library was loaded) told. Logged if it isn't there (no notifications then).
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/notifications/KompozNotifications")?;
            let m = |name: &std::ffi::CStr, signature: &std::ffi::CStr| env.static_method(&class, name, signature);
            let java = Java {
                enabled: m(c"enabled", c"()Z")?,
                create_channel: m(c"createChannel", c"([B[BI[B)V")?,
                notify: m(c"notify", c"(I[B[B[B[BIII[II)V")?,
                cancel: m(c"cancel", c"(I)V")?,
                start_job: m(c"startJob", c"(I[B[B[B[BIII[III)V")?,
                stop_job: m(c"stopJob", c"(I)V")?,
                class: env.new_global(class.object())?,
            };
            let natives = [
                native(c"nativeOnAction", c"(I[B)V", native_on_action as *mut c_void),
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
    pub(crate) fn notifications() -> Option<Arc<dyn PlatformNotifications>> {
        static ONE: OnceLock<Arc<AndroidNotifications>> = OnceLock::new();
        JAVA.get()?;
        Some(ONE.get_or_init(|| Arc::new(AndroidNotifications)).clone())
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        f(&thread_env()?, JAVA.get()?)
    }

    struct AndroidNotifications;

    /// `notify`'s or `startJob`'s arguments: id, title, text, channel, buttons, progress, max, flags, its own
    /// picture's pixels (null: none) and width.
    fn call_with(id: i32, n: &Notification, method: fn(&Java) -> MethodId, extra: Option<i32>) {
        with_java(|env, java| {
            let (actions, progress, max, flags) = encoded(n);
            let title = env.new_bytes(n.title.as_bytes())?;
            let text = env.new_bytes(n.message.as_bytes())?;
            let channel = env.new_bytes(n.channel_id.as_bytes())?;
            let actions = env.new_bytes(&actions)?;
            let (icon, icon_width) = match large_icon(n) {
                Some((argb, width)) => (Some(env.new_ints(&argb)?), width),
                None => (None, 0),
            };
            let mut args = vec![
                jvalue::from(id),
                jvalue::from(title.object()),
                jvalue::from(text.object()),
                jvalue::from(channel.object()),
                jvalue::from(actions.object()),
                jvalue::from(progress),
                jvalue::from(max),
                jvalue::from(flags),
                jvalue::from(icon.as_ref().map_or(JObject::null(), |i| i.object())),
                jvalue::from(icon_width),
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

        /// POST_NOTIFICATIONS asked as the app's other run-time permissions are (KompozPermissions' dialog, on
        /// Android 13+); the answer whether the app may notify then.
        fn request_permission(&self, answer: NotificationPermissionAnswer) {
            let Some(permissions) = kompoz_ui::permissions::permissions_backend() else {
                return answer.give(self.are_notifications_enabled());
            };
            let asked = vec![kompoz_ui::permissions::ManifestPermission::POST_NOTIFICATIONS.to_string()];
            permissions.request(
                &asked,
                PermissionAnswer::new(move |_| answer.give(AndroidNotifications.are_notifications_enabled())),
            );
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

    /// A notification's button pressed, or the notification clicked (`action` empty).
    extern "system" fn native_on_action(raw: *mut JNIEnv, _: JObject, id: jint, action: JObject) {
        guard("KompozNotifications.nativeOnAction", (), || {
            // SAFETY: the env of this native call.
            let env = unsafe { env(raw) };
            let action_id = env.utf8(action).unwrap_or_default();
            crate::deliver_notification_action(NotificationActionEvent { notification_id: id, action_id });
        });
    }

    /// The system stopped the foreground service (its time limit): the jobs cancelled.
    extern "system" fn native_on_timeout(_: *mut JNIEnv, _: JObject) {
        guard("KompozNotifications.nativeOnTimeout", (), crate::cancel_all_foreground_jobs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NotificationAction, NotificationProgress, NotificationType};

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

    /// (stage 20) A notification's own picture crosses JNI as ARGB `int`s and its width (`setLargeIcon`).
    #[test]
    fn a_large_icon_crosses_jni_as_argb() {
        let mut n = Notification::new("Ali", "Merhaba", NotificationType::None);
        assert_eq!(large_icon(&n), None);
        n.large_icon = kompoz_graphics::ImageBitmap::from_pixels(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 128]);
        assert_eq!(large_icon(&n), Some((vec![0xFFFF0000u32 as i32, 0x800000FFu32 as i32], 2)));
    }
}
