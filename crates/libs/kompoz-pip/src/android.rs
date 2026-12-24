//! Android's picture-in-picture: the library's Kotlin half (`dev.kompozr.pip.KompozPip`, its Gradle module
//! :kompoz-pip) given the parameters as [`crate::encoding`] encodes them — the core's `ActivityPip`.

use crate::encoding::encode_params;
use kompoz_lifecycle::PictureInPictureParams;
use kompoz_platform_sys::android::jni::{Env, Global, MethodId, Vm, jvalue};
use kompoz_platform_sys::android::{VM, log_error};
use std::cell::OnceCell;

/// KompozPip's class and its static methods.
struct Java {
    class: Global,
    enter: MethodId,
    set_params: MethodId,
    max_actions: MethodId,
}

kompoz_runtime::tls::thread_local! {
    // (the UI thread's: the library loads and the activity is asked there)
    static JAVA: OnceCell<Java> = const { OnceCell::new() };
}

/// KompozPip found (JNI_OnLoad); logged if it isn't there (the activity's picture-in-picture refused then).
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/pip/KompozPip")?;
        Some(Java {
            enter: env.static_method(&class, c"enter", c"([B)Z")?,
            set_params: env.static_method(&class, c"setParams", c"([B)V")?,
            max_actions: env.static_method(&class, c"maxActions", c"()I")?,
            class: env.new_global(class.object())?,
        })
    })();
    match found {
        Some(java) => JAVA.with(|j| drop(j.set(java))),
        None => log_error("kompoz: KompozPip isn't there (its module, :kompoz-pip): no picture-in-picture"),
    }
}

fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
    let env = VM.get().and_then(Vm::env)?;
    JAVA.with(|j| f(&env, j.get()?))
}

/// Picture-in-picture entered with `params`: whether the system did.
fn enter(params: &PictureInPictureParams) -> bool {
    let bytes = encode_params(params);
    with_java(|env, java| {
        let array = env.new_bytes(&bytes)?;
        Some(env.call_static_boolean(java.class.object(), java.enter, &[jvalue::from(array.object())]))
    })
    .unwrap_or(false)
}

/// The activity's picture-in-picture parameters from now on.
fn set_params(params: &PictureInPictureParams) {
    let bytes = encode_params(params);
    with_java(|env, java| {
        let array = env.new_bytes(&bytes)?;
        env.call_static_void(java.class.object(), java.set_params, &[jvalue::from(array.object())]).then_some(())
    });
}

/// How many actions the system's window shows.
fn max_actions() -> i32 {
    with_java(|env, java| env.call_static_int(java.class.object(), java.max_actions, &[])).unwrap_or(0)
}

/// The core's hook of them.
pub(crate) fn activity() -> kompoz_platform::ActivityPip {
    kompoz_platform::ActivityPip { enter, set_params, max_actions }
}
