//! File dialogs and `content://` files on Android (C++'s android_files.cpp): KompozFiles (a Kotlin class of this
//! crate's `android/` module, an activity of its manifest's) shows the system's document picker (its photo picker
//! for images and videos) and hands back what was chosen to [`native_on_result`]; the files it gives, `content://`
//! URIs, are read and written through its static methods (kompoz-filekit's `ContentFiles`, set as the library
//! loads), from any thread — a worker attached to the VM as it first calls, as the network's are. Texts cross as UTF-8
//! byte arrays, lists of them NUL-ended in one.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::app::VM;
use super::jni::{Env, Global, JNIEnv, JObject, MethodId, jlong, jvalue, native};
use super::log_error;
use super::natives::{env, guard};
use kompoz_filekit::{ContentFileInfo, ContentFiles, set_content_files};
use kompoz_ui::file_dialog::{FileDialogDone, FileDialogRequest, FileDialogResult};
use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// KompozFiles's class and its static methods.
struct Java {
    class: Global,
    show: MethodId,
    read: MethodId,
    write: MethodId,
    query: MethodId,
    children: MethodId,
    create: MethodId,
    remove: MethodId,
    persist: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads"),
// this one the process's for good (a static, never dropped); the method ids are plain identifiers.
unsafe impl Send for Java {}
// SAFETY: as above.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// The dialogs shown and not answered yet, by their ids.
static PENDING: Mutex<Option<HashMap<jlong, FileDialogDone>>> = Mutex::new(None);
static NEXT: AtomicI64 = AtomicI64::new(1);

/// KompozFiles found and its native registered (JNI_OnLoad, on the UI thread, where the app's classes are), the
/// content files set; logged if it isn't there (the dialogs then say why).
pub(super) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/KompozFiles")?;
        let s = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            show: s(c"show", c"(JII[BZI[B[B)V")?,
            read: s(c"read", c"([B)[B")?,
            write: s(c"write", c"([B[B)Z")?,
            query: s(c"query", c"([B)[B")?,
            children: s(c"children", c"([B)[B")?,
            create: s(c"create", c"([B[BZ)[B")?,
            remove: s(c"remove", c"([B)Z")?,
            persist: s(c"persist", c"([B)V")?,
            class: env.new_global(class.object())?,
        };
        let natives = [native(c"nativeOnResult", c"(J[B[B)V", native_on_result as *mut c_void)];
        env.register_natives(&class, &natives).then_some(java)
    })();
    let Some(java) = found else {
        log_error("kompoz: KompozFiles isn't there: no file dialogs, no content:// files");
        return;
    };
    let _ = JAVA.set(java);
    set_content_files(Some(ContentFiles {
        read: Arc::new(|uri| call_bytes(|j| j.read, &[uri.as_bytes()])),
        write: Arc::new(|uri, bytes| {
            with_java(|env, java| {
                let (u, b) = (env.new_bytes(uri.as_bytes())?, env.new_bytes(bytes)?);
                let args = [jvalue::from(u.object()), jvalue::from(b.object())];
                Some(env.call_static_boolean(java.class.object(), java.write, &args))
            })
            .unwrap_or(false)
        }),
        query: Arc::new(|uri| {
            let row = split(&call_bytes(|j| j.query, &[uri.as_bytes()])?);
            let [name, size, mime, modified, folder] = row.as_slice() else { return None };
            Some(ContentFileInfo {
                name: name.clone(),
                size: size.parse().unwrap_or(-1),
                mime_type: mime.clone(),
                last_modified: modified.parse().unwrap_or(0),
                directory: folder == "d",
            })
        }),
        children: Arc::new(|uri| {
            let list = split(&call_bytes(|j| j.children, &[uri.as_bytes()]).unwrap_or_default());
            list.as_chunks::<2>().0.iter().map(|[uri, name]| (uri.clone(), name.clone())).collect()
        }),
        create: Arc::new(|parent, name, directory| {
            with_java(|env, java| {
                let (p, n) = (env.new_bytes(parent.as_bytes())?, env.new_bytes(name.as_bytes())?);
                let args = [jvalue::from(p.object()), jvalue::from(n.object()), jvalue::from(directory)];
                let made = env.call_static_object(java.class.object(), java.create, &args)?;
                env.utf8(made.object())
            })
        }),
        remove: Arc::new(|uri| {
            with_java(|env, java| {
                let u = env.new_bytes(uri.as_bytes())?;
                Some(env.call_static_boolean(java.class.object(), java.remove, &[jvalue::from(u.object())]))
            })
            .unwrap_or(false)
        }),
        persist: Arc::new(|uri| {
            with_java(|env, java| {
                let u = env.new_bytes(uri.as_bytes())?;
                env.call_static_void(java.class.object(), java.persist, &[jvalue::from(u.object())]).then_some(())
            });
        }),
    }));
}

/// Detaches the thread it belongs to as that ends (one this module attached).
struct Attached;

impl Drop for Attached {
    fn drop(&mut self) {
        if let Some(vm) = VM.get() {
            vm.detach();
        }
    }
}

kompoz_runtime::tls::thread_local! {
    static ATTACHED: std::cell::RefCell<Option<Attached>> = const { std::cell::RefCell::new(None) };
}

/// `f` with this thread's env (attached first if it isn't: a worker's) and KompozFiles.
fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
    let java = JAVA.get()?;
    let vm = VM.get()?;
    let env = match vm.env() {
        Some(env) => env,
        None => {
            let env = vm.attach()?;
            ATTACHED.with(|a| *a.borrow_mut() = Some(Attached));
            env
        }
    };
    f(&env, java)
}

/// `KompozFiles.<method>(texts…)`'s byte array (none: null, or it failed).
fn call_bytes(method: fn(&Java) -> MethodId, args: &[&[u8]]) -> Option<Vec<u8>> {
    with_java(|env, java| {
        let locals: Vec<_> = args.iter().map(|a| env.new_bytes(a)).collect::<Option<_>>()?;
        let args: Vec<jvalue> = locals.iter().map(|l| jvalue::from(l.object())).collect();
        let result = env.call_static_object(java.class.object(), method(java), &args)?;
        env.bytes(result.object())
    })
}

/// NUL-ended texts, as KompozFiles writes lists.
fn split(bytes: &[u8]) -> Vec<String> {
    bytes.split(|b| *b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned()).collect()
}

/// NUL-ended texts.
fn joined(texts: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    for t in texts {
        out.extend_from_slice(t.as_bytes());
        out.push(0);
    }
    out
}

fn take(id: jlong) -> Option<FileDialogDone> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).as_mut()?.remove(&id)
}

/// The system's dialog over the app's activity (from the UI thread); `done` called (on the UI thread) with what it
/// gave.
pub(super) fn show(request: &FileDialogRequest, done: FileDialogDone) {
    if JAVA.get().is_none() {
        return done(FileDialogResult::failed("kompoz: dev.kompozr.KompozFiles isn't in the app"));
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id, done);
    let shown = with_java(|env, java| {
        let extensions = env.new_bytes(&joined(&request.r#type.extensions))?;
        let name = env.new_bytes(request.save_name().as_bytes())?;
        let initial = env.new_bytes(request.directory.as_bytes())?;
        let args = [
            jvalue::from(id),
            jvalue::from(request.kind as i32),
            jvalue::from(request.r#type.kind as i32),
            jvalue::from(extensions.object()),
            jvalue::from(request.multiple),
            jvalue::from(request.max_items.unwrap_or(0)),
            jvalue::from(name.object()),
            jvalue::from(initial.object()),
        ];
        env.call_static_void(java.class.object(), java.show, &args).then_some(())
    });
    if shown.is_none()
        && let Some(done) = take(id)
    {
        done(FileDialogResult::failed("kompoz: the file dialog couldn't be shown"));
    }
}

/// KompozFiles' answer: the URIs chosen (NUL-ended; none: closed without a choice), or why it couldn't be shown.
extern "system" fn native_on_result(raw: *mut JNIEnv, _: JObject, request: jlong, uris: JObject, error: JObject) {
    guard("KompozFiles.nativeOnResult", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let Some(done) = take(request) else { return };
        match env.utf8(error) {
            Some(why) => done(FileDialogResult::failed(why)),
            None => done(FileDialogResult::chosen(split(&env.bytes(uris).unwrap_or_default()))),
        }
    });
}
