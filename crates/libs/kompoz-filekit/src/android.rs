//! File dialogs and `content://` files on Android: KompozFiles (a Kotlin class of this
//! crate's `android/` module, an activity of its manifest's) shows the system's document picker (its photo picker
//! for images and videos) and hands back what was chosen to [`native_on_result`]; the files it gives, `content://`
//! URIs, are read and written through its static methods (kompoz-filekit's `ContentFiles`, set as the library
//! loads), from any thread — a worker attached to the VM as it first calls, as the network's are. Texts cross as Java
//! strings, lists of them as `String[]` (jni's UTF-16 helpers).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::file_dialog::{FileDialogDone, FileDialogRequest, FileDialogResult};
use crate::{ContentFileInfo, ContentFiles, set_content_files, set_media_scanner};
use kompoz_platform_sys::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jlong, jvalue, native};
use kompoz_platform_sys::android::{VM, env, guard, log_error};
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
    // (stage 21)
    open: MethodId,
    rename: MethodId,
    copy: MethodId,
    move_to: MethodId,
    parent: MethodId,
    scan: MethodId,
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
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/filekit/KompozFiles")?;
        let s = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            show: s(c"show", c"(JII[Ljava/lang/String;ZILjava/lang/String;Ljava/lang/String;)V")?,
            read: s(c"read", c"(Ljava/lang/String;)[B")?,
            write: s(c"write", c"(Ljava/lang/String;[B)Z")?,
            query: s(c"query", c"(Ljava/lang/String;)[Ljava/lang/String;")?,
            children: s(c"children", c"(Ljava/lang/String;)[Ljava/lang/String;")?,
            create: s(c"create", c"(Ljava/lang/String;Ljava/lang/String;Z)Ljava/lang/String;")?,
            remove: s(c"remove", c"(Ljava/lang/String;)Z")?,
            persist: s(c"persist", c"(Ljava/lang/String;)Ljava/lang/String;")?,
            open: s(c"open", c"(Ljava/lang/String;Ljava/lang/String;)I")?,
            rename: s(c"rename", c"(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;")?,
            copy: s(c"copy", c"(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;")?,
            move_to: s(c"move", c"(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;")?,
            parent: s(c"parent", c"(Ljava/lang/String;)Ljava/lang/String;")?,
            scan: s(c"scan", c"([Ljava/lang/String;)[Ljava/lang/String;")?,
            class: env.new_global(class.object())?,
        };
        let natives =
            [native(c"nativeOnResult", c"(J[Ljava/lang/String;Ljava/lang/String;)V", native_on_result as *mut c_void)];
        env.register_natives(&class, &natives).then_some(java)
    })();
    let Some(java) = found else {
        log_error("kompoz: KompozFiles isn't there: no file dialogs, no content:// files");
        return;
    };
    let _ = JAVA.set(java);
    set_content_files(Some(ContentFiles {
        read: Arc::new(|uri| call_with_uri(|j| j.read, uri, |env, bytes| env.bytes(bytes))),
        write: Arc::new(|uri, bytes| {
            with_java(|env, java| {
                let (u, b) = (env.new_string(uri)?, env.new_bytes(bytes)?);
                let args = [jvalue::from(u.object()), jvalue::from(b.object())];
                Some(env.call_static_boolean(java.class.object(), java.write, &args))
            })
            .unwrap_or(false)
        }),
        query: Arc::new(|uri| {
            let row = call_with_uri(|j| j.query, uri, |env, row| env.strings(row))?;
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
            let list = call_with_uri(|j| j.children, uri, |env, list| env.strings(list)).unwrap_or_default();
            list.as_chunks::<2>().0.iter().map(|[uri, name]| (uri.clone(), name.clone())).collect()
        }),
        create: Arc::new(|parent, name, directory| {
            with_java(|env, java| {
                let (p, n) = (env.new_string(parent)?, env.new_string(name)?);
                let args = [jvalue::from(p.object()), jvalue::from(n.object()), jvalue::from(directory)];
                let made = env.call_static_object(java.class.object(), java.create, &args)?;
                env.string(made.object())
            })
        }),
        remove: Arc::new(|uri| {
            with_java(|env, java| {
                let u = env.new_string(uri)?;
                Some(env.call_static_boolean(java.class.object(), java.remove, &[jvalue::from(u.object())]))
            })
            .unwrap_or(false)
        }),
        persist: Arc::new(|uri| {
            // (KompozFiles' `persist` throws nothing: null when kept, why not otherwise)
            let why = with_java(|env, java| {
                let u = env.new_string(uri)?;
                let answer = env.call_static_object(java.class.object(), java.persist, &[jvalue::from(u.object())]);
                Some(answer.and_then(|why| env.string(why.object())))
            });
            match why {
                Some(None) => Ok(()),
                Some(Some(why)) => Err(why),
                None => Err("KompozFiles isn't there".into()),
            }
        }),
        open: Arc::new(|uri, mode| {
            use std::os::fd::{FromRawFd, OwnedFd};
            let fd = with_java(|env, java| {
                let (u, m) = (env.new_string(uri)?, env.new_string(mode)?);
                let args = [jvalue::from(u.object()), jvalue::from(m.object())];
                env.call_static_int(java.class.object(), java.open, &args)
            })?;
            if fd < 0 {
                return None;
            }
            // SAFETY: KompozFiles.open detached the descriptor from its ParcelFileDescriptor (`detachFd`): it is open
            // and nobody else's, its closing ours.
            let fd = unsafe { OwnedFd::from_raw_fd(fd) };
            Some(std::fs::File::from(fd))
        }),
        rename: Arc::new(|uri, name| two_strings(|j| j.rename, uri, name)),
        copy: Arc::new(|uri, folder| two_strings(|j| j.copy, uri, folder)),
        move_to: Arc::new(|uri, folder| two_strings(|j| j.move_to, uri, folder)),
        parent: Arc::new(|uri| call_with_uri(|j| j.parent, uri, |env, folder| env.string(folder))),
    }));
    set_media_scanner(Some(Arc::new(|paths| {
        let found = with_java(|env, java| {
            let list = env.new_strings(paths)?;
            let uris = env.call_static_object(java.class.object(), java.scan, &[jvalue::from(list.object())])?;
            env.strings(uris.object())
        });
        // (an empty URI: not in the index)
        let mut found: Vec<Option<String>> =
            found.unwrap_or_default().into_iter().map(|u| (!u.is_empty()).then_some(u)).collect();
        found.resize(paths.len(), None);
        found
    })));
}

/// `KompozFiles.<method>(a, b)`'s string (none: null, or it failed).
fn two_strings(method: fn(&Java) -> MethodId, a: &str, b: &str) -> Option<String> {
    with_java(|env, java| {
        let (a, b) = (env.new_string(a)?, env.new_string(b)?);
        let args = [jvalue::from(a.object()), jvalue::from(b.object())];
        let answer = env.call_static_object(java.class.object(), method(java), &args)?;
        env.string(answer.object())
    })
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

/// `KompozFiles.<method>(uri)`'s object read by `read` (none: null, or it failed).
fn call_with_uri<R>(
    method: fn(&Java) -> MethodId,
    uri: &str,
    read: impl FnOnce(&Env<'static>, JObject) -> Option<R>,
) -> Option<R> {
    with_java(|env, java| {
        let u = env.new_string(uri)?;
        let result = env.call_static_object(java.class.object(), method(java), &[jvalue::from(u.object())])?;
        read(env, result.object())
    })
}

fn take(id: jlong) -> Option<FileDialogDone> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).as_mut()?.remove(&id)
}

/// The system's dialog over the app's activity (from the UI thread); `done` called (on the UI thread) with what it
/// gave.
pub(crate) fn show(request: &FileDialogRequest, done: FileDialogDone) {
    if JAVA.get().is_none() {
        return done(FileDialogResult::failed("kompoz: dev.kompozr.filekit.KompozFiles isn't in the app"));
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id, done);
    let shown = with_java(|env, java| {
        let extensions = env.new_strings(&request.r#type.extensions)?;
        let name = env.new_string(&request.save_name())?;
        let initial = env.new_string(&request.directory)?;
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

/// KompozFiles' answer: the URIs chosen (none: closed without a choice), or why it couldn't be shown.
extern "system" fn native_on_result(raw: *mut JNIEnv, _: JObject, request: jlong, uris: JObject, error: JObject) {
    guard("KompozFiles.nativeOnResult", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let Some(done) = take(request) else { return };
        match env.string(error) {
            Some(why) => done(FileDialogResult::failed(why)),
            None => done(FileDialogResult::chosen(env.strings(uris).unwrap_or_default())),
        }
    });
}
