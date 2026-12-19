//! (stage 19) KompozR's process runtime on Android: the native side started by the process rather than by an activity
//! — KompozRuntime's `ensureStarted(context)` (a Kotlin object of this crate's `android/` module), which the
//! activity, `KompozApplication`, `KompozService` and the notifications' receiver and service call — and the main
//! thread's work queue on its looper, for Rust work while no activity is there (a notification's button pressed with
//! the app closed, a service of the app's).
//!
//! What starting does, once per process, on the main thread: the asset reader (the APK's assets, `content://`
//! URIs), the cache and temporary directories, the working directory (the app's files), the media engines' context
//! (the application), the main thread's queue watched by its looper; then the app's process hook
//! ([`android_app!`](crate::android_app)'s `process = …`), where it registers its services ([`register_service`]) and
//! what handles its notifications' actions in the background
//! (`kompoz_ui::notifications::set_background_notification_action_handler`).
//!
//! The queue ([`run_on_main_thread`], [`spawn_on_main_thread`]) runs on the main thread between the looper's other
//! work, an activity there or not; before the runtime started, what is queued waits for it. A service of the app's is
//! a Kotlin class extending `KompozService` (declared in its manifest), its Rust side the [`BackgroundService`]
//! registered under that class's name.
//!
//! The queue and the services' commands are plain Rust, tested on every host.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Wake, Waker};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

type Job = Box<dyn FnOnce() + Send>;
type Task = Pin<Box<dyn Future<Output = ()> + Send>>;

/// A future spawned on the queue: polled there each time it is woken.
struct Spawned {
    future: Mutex<Option<Task>>,
    queue: Arc<MainQueue>,
    /// Woken while queued (polled once for any number of wakes).
    queued: AtomicBool,
}

impl Wake for Spawned {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        if !self.queued.swap(true, Ordering::AcqRel) {
            let me = self.clone();
            self.queue.push(Box::new(move || me.poll()));
        }
    }
}

impl Spawned {
    fn poll(self: Arc<Self>) {
        self.queued.store(false, Ordering::Release);
        let waker = Waker::from(self.clone());
        let mut slot = lock(&self.future);
        if let Some(future) = slot.as_mut()
            && future.as_mut().poll(&mut Context::from_waker(&waker)).is_ready()
        {
            *slot = None;
        }
    }
}

/// A queue of work for one thread: what any thread pushes, run by that thread as it is woken (`wake`: the platform's
/// way to wake it; none yet: it waits).
pub struct MainQueue {
    jobs: Mutex<VecDeque<Job>>,
    wake: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl MainQueue {
    pub const fn new() -> MainQueue {
        MainQueue { jobs: Mutex::new(VecDeque::new()), wake: Mutex::new(None) }
    }

    /// How the thread is woken (as it starts running the queue): woken at once if work waits.
    pub fn set_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        *lock(&self.wake) = Some(wake.clone());
        if !lock(&self.jobs).is_empty() {
            wake();
        }
    }

    /// `job` queued, the thread woken.
    pub fn push(&self, job: Job) {
        lock(&self.jobs).push_back(job);
        let wake = lock(&self.wake).clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    /// `future` polled on the thread until done.
    pub fn spawn(self: &Arc<Self>, future: impl Future<Output = ()> + Send + 'static) {
        let spawned = Arc::new(Spawned {
            future: Mutex::new(Some(Box::pin(future))),
            queue: self.clone(),
            queued: AtomicBool::new(false),
        });
        spawned.wake_by_ref();
    }

    /// What is queued now run (what it queues waits for the next wake): how many ran.
    pub fn run(&self) -> usize {
        let jobs: Vec<Job> = lock(&self.jobs).drain(..).collect();
        let n = jobs.len();
        for job in jobs {
            job();
        }
        n
    }
}

impl Default for MainQueue {
    fn default() -> Self {
        MainQueue::new()
    }
}

/// The main thread's queue.
fn main_queue() -> &'static Arc<MainQueue> {
    static QUEUE: std::sync::OnceLock<Arc<MainQueue>> = std::sync::OnceLock::new();
    QUEUE.get_or_init(|| Arc::new(MainQueue::new()))
}

/// `f` run on the main thread (Android's UI thread), from any thread: after what is queued before it, between the
/// looper's other work, whether an activity is there or not. Before the runtime started, it waits for it.
pub fn run_on_main_thread(f: impl FnOnce() + Send + 'static) {
    main_queue().push(Box::new(f));
}

/// `future` run on the main thread until it is done (polled there each time it is woken), an activity there or not.
pub fn spawn_on_main_thread(future: impl Future<Output = ()> + Send + 'static) {
    main_queue().spawn(future);
}

static STARTED: AtomicBool = AtomicBool::new(false);

/// Whether the process's runtime started (KompozRuntime's `ensureStarted`).
pub fn is_started() -> bool {
    STARTED.load(Ordering::Acquire)
}

// ---- The app's services ----

/// How the system goes on with a service it stopped to free memory (`Service.START_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StartMode {
    /// Not started again (`START_NOT_STICKY`).
    #[default]
    NotSticky,
    /// Started again, without its command (`START_STICKY`).
    Sticky,
    /// Started again with its last command (`START_REDELIVER_INTENT`).
    RedeliverIntent,
}

impl StartMode {
    /// `Service.START_*`'s value.
    pub fn code(self) -> i32 {
        match self {
            StartMode::NotSticky => 2,
            StartMode::Sticky => 1,
            StartMode::RedeliverIntent => 3,
        }
    }
}

/// A command given to a service (`onStartCommand`'s intent): its action, its data URI, its extras that are texts,
/// numbers or booleans (as texts), and the start's id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServiceCommand {
    pub action: Option<String>,
    pub data: Option<String>,
    pub extras: Vec<(String, String)>,
    pub start_id: i32,
    /// The system started the service again (a sticky one), without its intent.
    pub restarted: bool,
}

impl ServiceCommand {
    /// The extra `key`'s text.
    pub fn extra(&self, key: &str) -> Option<&str> {
        self.extras.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// KompozService's extras as they cross JNI: `key \0 value \0 …`.
pub fn decode_extras(bytes: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(bytes);
    let parts: Vec<&str> = text.split('\0').collect();
    parts.as_chunks::<2>().0.iter().map(|[k, v]| (k.to_string(), v.to_string())).collect()
}

/// A service of the app's, its Rust side: the Kotlin class extending KompozService (in the app's manifest) runs it on
/// the main thread, from its creation to its destruction. Each method has a default.
pub trait BackgroundService {
    /// The service made (`onCreate`).
    fn on_create(&mut self, service: &ServiceHandle) {
        let _ = service;
    }

    /// A command for it (`onStartCommand`); what the system does if it stops the service to free memory.
    fn on_start_command(&mut self, service: &ServiceHandle, command: ServiceCommand) -> StartMode {
        let _ = (service, command);
        StartMode::NotSticky
    }

    /// A foreground service's time ran out (Android 15's `onTimeout`): by default it stops.
    fn on_timeout(&mut self, service: &ServiceHandle, start_id: i32) {
        let _ = start_id;
        service.stop_self();
    }

    /// The service going (`onDestroy`).
    fn on_destroy(&mut self) {}
}

type ServiceFactory = Arc<dyn Fn() -> Box<dyn BackgroundService> + Send + Sync>;

static FACTORIES: Mutex<Vec<(String, ServiceFactory)>> = Mutex::new(Vec::new());

/// The service of the Kotlin class `class_name` (its full name: `com.example.SyncService`, extending KompozService)
/// made by `make` each time the system makes it. Registered in the app's process hook (`android_app!`'s
/// `process = …`), before the system can start it.
pub fn register_service(
    class_name: impl Into<String>,
    make: impl Fn() -> Box<dyn BackgroundService> + Send + Sync + 'static,
) {
    let class_name = class_name.into();
    let mut factories = lock(&FACTORIES);
    factories.retain(|(c, _)| *c != class_name);
    factories.push((class_name, Arc::new(make)));
}

fn factory(class_name: &str) -> Option<ServiceFactory> {
    lock(&FACTORIES).iter().find(|(c, _)| c == class_name).map(|(_, f)| f.clone())
}

/// A running service, as its Rust side is given it: its class, and stopping it.
pub struct ServiceHandle {
    class_name: String,
    #[cfg(target_os = "android")]
    object: super::jni::Global,
}

impl ServiceHandle {
    /// Its Kotlin class's name.
    pub fn class_name(&self) -> &str {
        &self.class_name
    }

    /// The service stopped (`stopSelf()`).
    pub fn stop_self(&self) {
        #[cfg(target_os = "android")]
        java::stop(&self.object, None);
    }

    /// The service stopped if `start_id` is its last start (`stopSelfResult`): whether it was.
    pub fn stop_self_result(&self, start_id: i32) -> bool {
        #[cfg(target_os = "android")]
        return java::stop(&self.object, Some(start_id));
        #[cfg(not(target_os = "android"))]
        {
            let _ = start_id;
            false
        }
    }
}

/// The services running, by their handles' numbers.
struct Running {
    id: i64,
    handle: ServiceHandle,
    service: Box<dyn BackgroundService>,
}

kompoz_runtime::tls::thread_local! {
    static SERVICES: std::cell::RefCell<Vec<Running>> = const { std::cell::RefCell::new(Vec::new()) };
}

static NEXT_SERVICE: AtomicU64 = AtomicU64::new(1);

/// The service of `handle`'s class made and told it was (0 and a log: none registered under that name).
fn create_service(handle: ServiceHandle) -> i64 {
    let Some(make) = factory(&handle.class_name) else {
        crate::system::log(&format!(
            "kompoz: no BackgroundService is registered for {} (kompoz_platform::android::runtime::register_service \
             in android_app!'s process hook): the service does nothing",
            handle.class_name
        ));
        return 0;
    };
    let mut service = make();
    service.on_create(&handle);
    let id = NEXT_SERVICE.fetch_add(1, Ordering::Relaxed) as i64;
    SERVICES.with(|s| s.borrow_mut().push(Running { id, handle, service }));
    id
}

/// `f` on the running service `id` (taken out meanwhile: it may start or stop others).
fn with_service<R>(id: i64, f: impl FnOnce(&mut dyn BackgroundService, &ServiceHandle) -> R) -> Option<R> {
    let mut running = SERVICES.with(|s| {
        let mut s = s.borrow_mut();
        let i = s.iter().position(|r| r.id == id)?;
        Some(s.remove(i))
    })?;
    let r = f(running.service.as_mut(), &running.handle);
    SERVICES.with(|s| s.borrow_mut().push(running));
    Some(r)
}

fn start_command(id: i64, command: ServiceCommand) -> i32 {
    with_service(id, |s, h| s.on_start_command(h, command)).unwrap_or_default().code()
}

fn timeout(id: i64, start_id: i32) {
    with_service(id, |s, h| s.on_timeout(h, start_id));
}

fn destroy_service(id: i64) {
    let running = SERVICES.with(|s| {
        let mut s = s.borrow_mut();
        let i = s.iter().position(|r| r.id == id)?;
        Some(s.remove(i))
    });
    if let Some(mut running) = running {
        running.service.on_destroy();
    }
}

#[cfg(target_os = "android")]
pub(super) use java::{load, start};

#[cfg(target_os = "android")]
mod java {
    use super::*;
    use crate::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jint, jlong, jvalue, native};
    use crate::android::natives::{env, guard};
    use crate::android::ndk::{Assets, Looper};
    use crate::android::{log_error, network::thread_env};
    use crate::system::{set_asset_reader, set_cache_directory};
    use crate::unix::sys;
    use std::ffi::{c_int, c_void};
    use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
    use std::path::PathBuf;
    use std::sync::OnceLock;

    /// The app's process hook (`android_app!`'s `process = …`).
    pub(in crate::android) static PROCESS: OnceLock<fn()> = OnceLock::new();

    /// KompozService's methods.
    struct Java {
        stop: MethodId,
        stop_result: MethodId,
    }

    // SAFETY: plain method ids, valid on every thread.
    unsafe impl Send for Java {}
    // SAFETY: as above.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();

    /// What the runtime keeps for the process's life (the main thread's): the queue's eventfd and its looper watch,
    /// the asset manager the reader reads.
    struct Kept {
        _looper: Looper,
        _wake: Arc<OwnedFd>,
        _assets: Option<Global>,
    }

    kompoz_runtime::tls::thread_local! {
        static KEPT: std::cell::RefCell<Option<Kept>> = const { std::cell::RefCell::new(None) };
    }

    /// KompozRuntime's and KompozService's natives registered (JNI_OnLoad, on the thread loading the library); the
    /// process hook kept.
    pub(in crate::android) fn load(env: &Env<'_>, process: Option<fn()>) -> bool {
        if let Some(process) = process {
            let _ = PROCESS.set(process);
        }
        let runtime = env.find_class(c"dev/kompozr/KompozRuntime").is_some_and(|class| {
            env.register_natives(
                &class,
                &[native(
                    c"nativeStart",
                    c"(Landroid/content/Context;Landroid/content/res/AssetManager;[B[B[B)V",
                    native_start as *mut c_void,
                )],
            )
        });
        let service = (|| {
            let class = env.find_class(c"dev/kompozr/KompozService")?;
            let java = Java {
                stop: env.method(&class, c"stopSelf", c"()V")?,
                stop_result: env.method(&class, c"stopSelfResult", c"(I)Z")?,
            };
            let natives = [
                native(c"nativeCreate", c"([B)J", native_service_create as *mut c_void),
                native(c"nativeStartCommand", c"(J[B[B[BIZ)I", native_service_command as *mut c_void),
                native(c"nativeTimeout", c"(JI)V", native_service_timeout as *mut c_void),
                native(c"nativeDestroy", c"(J)V", native_service_destroy as *mut c_void),
            ];
            env.register_natives(&class, &natives).then_some(java)
        })();
        match service {
            Some(java) => {
                let _ = JAVA.set(java);
            }
            None => log_error("kompoz: KompozService isn't there: no services of the app's"),
        }
        runtime
    }

    /// The service stopped (`stopSelf`, or `stopSelfResult(startId)`).
    pub(super) fn stop(object: &Global, start_id: Option<i32>) -> bool {
        let (Some(env), Some(java)) = (thread_env(), JAVA.get()) else { return false };
        match start_id {
            None => env.call_void(object.object(), java.stop, &[]),
            Some(id) => env.call_boolean(object.object(), java.stop_result, &[jvalue::from(id)]),
        }
    }

    fn path(env: &Env<'_>, bytes: JObject) -> Option<PathBuf> {
        env.utf8(bytes).filter(|p| !p.is_empty()).map(PathBuf::from)
    }

    /// The process's runtime started (once; on the main thread): what an app needs whether an activity is there or
    /// not, then the app's process hook.
    pub(in crate::android) fn start(
        env: &Env<'_>,
        context: JObject,
        assets: JObject,
        files_dir: PathBuf,
        cache_dir: PathBuf,
    ) {
        if STARTED.swap(true, Ordering::AcqRel) {
            return;
        }
        // (The app's id: its package name, what Android knows it by — the process's program is app_process64,
        // which `app_id()` fell back to. The secret store's default service, a later launch's first argument.)
        let package = env
            .class_of(context)
            .and_then(|class| env.method(&class, c"getPackageName", c"()Ljava/lang/String;"))
            .and_then(|method| env.call_object(context, method, &[]))
            .and_then(|name| env.string(name.object()));
        match package {
            Some(package) => crate::system::set_app_id(Some(&package)),
            None => log_error("kompoz: the app's package name couldn't be read: its id is the program's name"),
        }
        // The APK's assets, where a path isn't a file (a `content://` URI's bytes from its provider).
        let assets_ref = env.new_global(assets);
        // (the MediaCodec engine's `asset:///` media: read through the same manager)
        crate::android::mediacodec::set_assets(env, assets);
        if let Some(reader) = Assets::from_java(env, assets) {
            set_asset_reader(Some(Box::new(move |path| {
                if path.starts_with("content://") {
                    crate::android::network::read_content(path)
                } else {
                    reader.read(path)
                }
            })));
        }
        set_cache_directory(Some(cache_dir.clone()));
        // (temporary files in the app's cache: a resource written out for its URI, a video's)
        kompoz_runtime::environment::set_temp_dir(Some(cache_dir));
        // (the media players' and the media session's context: the application)
        crate::android::media_player::attach(env, context);
        crate::android::media_session::attach(env, context);
        let _ = std::fs::create_dir_all(&files_dir);
        let _ = std::env::set_current_dir(&files_dir);
        // The main thread's queue, its eventfd watched by the looper.
        match (sys::eventfd(), Looper::for_thread()) {
            (Ok(fd), Some(mut looper)) => {
                let fd = Arc::new(fd);
                if looper.watch(fd.as_raw_fd(), on_queue, 0) {
                    let writer = fd.clone();
                    main_queue().set_wake(Arc::new(move || {
                        let _ = sys::eventfd_write(writer.as_fd(), 1);
                    }));
                } else {
                    log_error("kompoz: the main looper refused the runtime's queue");
                }
                KEPT.with(|k| *k.borrow_mut() = Some(Kept { _looper: looper, _wake: fd, _assets: assets_ref }));
            }
            _ => log_error("kompoz: the runtime's queue couldn't be made (no eventfd or no looper on this thread)"),
        }
        // (stage 20: the KompozR libraries' start hooks, with the app's context, before the app's process hook — once
        // per process whichever entry started the runtime: kompoz_platform_sys::library)
        kompoz_platform_sys::library::start_libraries(kompoz_platform_sys::library::Start::android(
            env.raw().cast(),
            context.raw().cast(),
        ));
        if let Some(process) = PROCESS.get() {
            process();
        }
    }

    /// The queue's eventfd readable: what is queued run.
    unsafe extern "C" fn on_queue(fd: c_int, _events: c_int, _data: *mut c_void) -> c_int {
        guard("the runtime's queue", 1, || {
            // SAFETY: the queue's eventfd, open for the process's life (KEPT); borrowed for this read only.
            let _ = sys::eventfd_read(unsafe { BorrowedFd::borrow_raw(fd) });
            main_queue().run();
            1
        })
    }

    /// `KompozRuntime.nativeStart(context, assets, filesDir, externalFilesDir, cacheDir)`.
    extern "system" fn native_start(
        raw: *mut JNIEnv,
        _: JObject,
        context: JObject,
        assets: JObject,
        files: JObject,
        external_files: JObject,
        cache: JObject,
    ) {
        guard("KompozRuntime.nativeStart", (), || {
            // SAFETY: a native method's env.
            let env = unsafe { env(raw) };
            let Some(files_dir) = path(&env, files) else { return };
            let cache_dir = path(&env, cache).unwrap_or_else(|| files_dir.join("cache"));
            let _ = external_files; // (the app's options read there are the activity's)
            start(&env, context, assets, files_dir, cache_dir);
        })
    }

    /// `KompozService.nativeCreate(className): Long`: its Rust side made (0: none registered).
    extern "system" fn native_service_create(raw: *mut JNIEnv, service: JObject, class_name: JObject) -> jlong {
        guard("KompozService.nativeCreate", 0, || {
            // SAFETY: a native method's env.
            let env = unsafe { env(raw) };
            let Some(object) = env.new_global(service) else { return 0 };
            let class_name = env.utf8(class_name).unwrap_or_default();
            create_service(ServiceHandle { class_name, object })
        })
    }

    /// `KompozService.nativeStartCommand(id, action, data, extras, startId, restarted): Int`.
    extern "system" fn native_service_command(
        raw: *mut JNIEnv,
        _: JObject,
        id: jlong,
        action: JObject,
        data: JObject,
        extras: JObject,
        start_id: jint,
        restarted: u8,
    ) -> jint {
        guard("KompozService.nativeStartCommand", StartMode::NotSticky.code(), || {
            // SAFETY: a native method's env.
            let env = unsafe { env(raw) };
            let command = ServiceCommand {
                action: env.utf8(action),
                data: env.utf8(data),
                extras: decode_extras(&env.bytes(extras).unwrap_or_default()),
                start_id,
                restarted: restarted != 0,
            };
            start_command(id, command)
        })
    }

    /// `KompozService.nativeTimeout(id, startId)`.
    extern "system" fn native_service_timeout(_: *mut JNIEnv, _: JObject, id: jlong, start_id: jint) {
        guard("KompozService.nativeTimeout", (), || timeout(id, start_id));
    }

    /// `KompozService.nativeDestroy(id)`.
    extern "system" fn native_service_destroy(_: *mut JNIEnv, _: JObject, id: jlong) {
        guard("KompozService.nativeDestroy", (), || destroy_service(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::Poll;

    #[test]
    fn the_queue_runs_its_work_and_futures_on_its_thread() {
        let queue = Arc::new(MainQueue::new());
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        queue.push(Box::new(move || lock(&l).push("before the wake")));
        let woken = Arc::new(AtomicU64::new(0));
        let w = woken.clone();
        queue.set_wake(Arc::new(move || {
            w.fetch_add(1, Ordering::Relaxed);
        }));
        assert_eq!(woken.load(Ordering::Relaxed), 1, "work waiting: woken as the thread starts running it");
        assert_eq!(queue.run(), 1);
        // A future woken from elsewhere: polled again on the queue.
        let (sender, receiver) = std::sync::mpsc::channel::<Waker>();
        let l = log.clone();
        let mut waited = false;
        queue.spawn(std::future::poll_fn(move |cx| {
            if waited {
                lock(&l).push("done");
                return Poll::Ready(());
            }
            waited = true;
            let _ = sender.send(cx.waker().clone());
            Poll::Pending
        }));
        assert_eq!(queue.run(), 1);
        let waker = receiver.recv().unwrap();
        waker.wake_by_ref();
        waker.wake();
        assert_eq!(queue.run(), 1, "two wakes, one poll");
        assert_eq!(*lock(&log), ["before the wake", "done"]);
        assert_eq!(queue.run(), 0);
    }

    // (a service's handle holds its Java object on Android: made here only where there is none)
    #[cfg(not(target_os = "android"))]
    struct Counting(Arc<Mutex<Vec<String>>>);

    #[cfg(not(target_os = "android"))]
    impl BackgroundService for Counting {
        fn on_create(&mut self, service: &ServiceHandle) {
            lock(&self.0).push(format!("created {}", service.class_name()));
        }
        fn on_start_command(&mut self, _: &ServiceHandle, command: ServiceCommand) -> StartMode {
            lock(&self.0).push(format!("{:?} {:?}", command.action, command.extra("n")));
            StartMode::RedeliverIntent
        }
        fn on_destroy(&mut self) {
            lock(&self.0).push("destroyed".into());
        }
    }

    #[test]
    #[cfg(not(target_os = "android"))]
    fn a_service_runs_from_its_creation_to_its_destruction() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        register_service("com.example.Sync", move || Box::new(Counting(l.clone())));
        assert_eq!(create_service(ServiceHandle { class_name: "com.example.None".into() }), 0);
        let id = create_service(ServiceHandle { class_name: "com.example.Sync".into() });
        assert_ne!(id, 0);
        let extras = decode_extras(b"n\x0042\x00name\x00x\x00");
        assert_eq!(extras, [("n".to_string(), "42".to_string()), ("name".to_string(), "x".to_string())]);
        let command = ServiceCommand { action: Some("sync".into()), extras, start_id: 1, ..Default::default() };
        assert_eq!(start_command(id, command), 3);
        destroy_service(id);
        assert_eq!(start_command(id, ServiceCommand::default()), StartMode::NotSticky.code(), "gone: the default");
        assert_eq!(*lock(&log), ["created com.example.Sync", "Some(\"sync\") Some(\"42\")", "destroyed"]);
    }
}
