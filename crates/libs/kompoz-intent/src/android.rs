//! The activities on Android: KompozIntents (a Kotlin object of this crate's `android/` module) starts an intent
//! (`Context.startActivity`, the app's activity else its application context) and resolves one
//! (`PackageManager.resolveActivity` and `queryIntentActivities`, `MATCH_DEFAULT_ONLY`). The intent crosses JNI as
//! [`wire`](crate::wire)'s bytes; the answer to a start as a text (`started`, `no activity`, `failed: …`), a
//! resolution as the wire's bytes.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::activities::StartActivityResult;

/// The start's answer KompozIntents gives as a text.
pub(crate) fn start_result(answer: &str) -> StartActivityResult {
    match answer {
        "started" => StartActivityResult::Started,
        "no activity" => StartActivityResult::NoActivity,
        other => StartActivityResult::Failed(other.strip_prefix("failed: ").unwrap_or(other).to_string()),
    }
}

#[cfg(target_os = "android")]
pub(crate) use java::load;

#[cfg(target_os = "android")]
mod java {
    use crate::activities::{IntentResolution, PlatformActivities, ResolvedActivity, StartActivityResult};
    use crate::intent::IntentData;
    use crate::wire;
    use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
    use kompoz_platform_sys::android::{log_error, thread_env};
    use std::sync::{Arc, OnceLock};

    struct Java {
        class: Global,
        start: MethodId,
        resolve: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped).
    unsafe impl Send for Java {}
    // SAFETY: as above; its method ids are plain identifiers.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();

    /// KompozIntents found (JNI_OnLoad); the activities set as the process's.
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/intent/KompozIntents")?;
            Some(Java {
                start: env.static_method(&class, c"startActivity", c"([B)[B")?,
                resolve: env.static_method(&class, c"resolveActivity", c"([B)[B")?,
                class: env.new_global(class.object())?,
            })
        })();
        let Some(java) = found else {
            log_error("kompoz: KompozIntents isn't there: no activities started by intent");
            return;
        };
        let _ = JAVA.set(java);
        crate::set_activities_backend(Some(Arc::new(AndroidActivities)));
    }

    struct AndroidActivities;

    impl AndroidActivities {
        /// KompozIntents' `method` called with `intent`'s bytes: the bytes it answers.
        fn call(&self, method: fn(&Java) -> MethodId, intent: &IntentData) -> Option<Vec<u8>> {
            let (env, java) = (thread_env()?, JAVA.get()?);
            let bytes = env.new_bytes(&wire::intent_bytes(intent))?;
            let answer = env.call_static_object(java.class.object(), method(java), &[jvalue::from(bytes.object())])?;
            env.bytes(answer.object())
        }

        fn resolved(&self, intent: &IntentData) -> (IntentResolution, Vec<ResolvedActivity>) {
            self.call(|j| j.resolve, intent)
                .and_then(|b| wire::read_resolution(&b))
                .unwrap_or((IntentResolution::None, Vec::new()))
        }
    }

    impl PlatformActivities for AndroidActivities {
        fn start_activity(&self, intent: &IntentData) -> StartActivityResult {
            match self.call(|j| j.start, intent) {
                Some(answer) => super::start_result(&String::from_utf8_lossy(&answer)),
                None => StartActivityResult::Failed("KompozIntents didn't answer".into()),
            }
        }

        fn resolve_activity(&self, intent: &IntentData) -> IntentResolution {
            self.resolved(intent).0
        }

        fn query_intent_activities(&self, intent: &IntentData) -> Vec<ResolvedActivity> {
            self.resolved(intent).1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_starts_answer_is_read() {
        assert_eq!(start_result("started"), StartActivityResult::Started);
        assert_eq!(start_result("no activity"), StartActivityResult::NoActivity);
        assert_eq!(
            start_result("failed: java.lang.SecurityException: Permission Denial"),
            StartActivityResult::Failed("java.lang.SecurityException: Permission Denial".into())
        );
    }
}
