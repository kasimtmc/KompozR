//! (stage 19) An app of a single instance: launched again while it runs, the new process hands its command line to
//! the one running and ends (the app asks for it as it starts: `App::single_instance`, or `application(single_instance
//! = true)`); the running one hears it as a [`SecondInstance`] through [`SecondInstanceHandler`] — its arguments, the
//! directory it was started in, and what lets the running app come to the front (the activation token of the
//! launch: Wayland's xdg-activation, X11's startup notification).
//!
//! The app's window comes to the front first (the main window; an app of windows' first one shown), with the launch's
//! token — good only now, as the user just asked for the app —, then the handlers hear it (another window brought
//! forward, a file opened, …). An address among the arguments (`scheme://…`) is also opened as a deep link, as the
//! first launch's are.
//!
//! How the launches find each other: on Linux a name on the session bus (the app's id, with the
//! `org.freedesktop.Application` interface, so that the desktop can activate it too), else an abstract Unix socket;
//! on macOS a Unix socket (a bundle opened again is the system's own: its reopen and its URLs come as a second
//! instance); on Windows a named mutex and a named pipe (the new process lets the running one take the foreground);
//! on Android the activity's new intents (its launch mode the app's manifest's: `singleTask` or `singleTop`). The web
//! has none (each tab is an app of its own). See docs/limits.md.
//!
//! (stage 20) The line with the core: the app's wish (`App::single_instance`), what a running app hears
//! ([`SecondInstance`], [`SecondInstanceHandler`]), the queue the platforms deliver launches to ([`deliver`]: Android's
//! new intents, macOS's reopen and URLs) and Android's and macOS's bundle's own ways are the core's; how a desktop's
//! launches find each other (the session bus, the sockets, the mutex and the pipe) is the KompozR library
//! kompoz-single-instance's, which sets the claim ([`set_single_instance_claim`]) as it registers. Without it a
//! desktop app that asks for a single instance runs as the first (the log says why).

use crate::HostHandle;
use kompoz_runtime::{
    DisposableEffect, KompozitionLocal, KotlinProperties, State, kompozable, on_dispose, remember_updated_state,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Mutex, RwLock};

/// What the claim of the app's id found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Claim {
    /// This is the first launch: it runs, and hears the later ones.
    First,
    /// Another runs: this launch was handed to it; this one ends.
    HandedOver,
}

/// (stage 20) How a desktop's launch claims the app's id (`app_id`) for itself (`launch`: what a running one is told
/// of it): the KompozR library kompoz-single-instance's. A first launch's later ones are [`deliver`]ed.
pub type SingleInstanceClaim = fn(app_id: &str, launch: &SecondInstance) -> Claim;

static CLAIM: RwLock<Option<SingleInstanceClaim>> = RwLock::new(None);

/// (stage 20) Sets how a launch claims the app's id (a library's, as it registers; none: no claim, the launch runs
/// as the first).
pub fn set_single_instance_claim(claim: Option<SingleInstanceClaim>) {
    *CLAIM.write().unwrap_or_else(|e| e.into_inner()) = claim;
}

/// How a launch claims the app's id, if a library set it.
pub fn single_instance_claim() -> Option<SingleInstanceClaim> {
    *CLAIM.read().unwrap_or_else(|e| e.into_inner())
}

/// The launches heard, until the app core takes them.
static INCOMING: Mutex<Vec<SecondInstance>> = Mutex::new(Vec::new());
/// The root host, woken as one comes.
static ROOT: Mutex<Option<HostHandle>> = Mutex::new(None);

/// The root host of the app (its core's, as it starts): woken as a launch comes; one heard before it was there is
/// taken at its first frame.
pub fn set_second_instance_root(root: HostHandle) {
    *ROOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(root);
}

/// A later launch heard (from any thread: a claim's listener, Android's new intents, macOS's reopen and URLs):
/// queued for the app core, its root host woken.
pub fn deliver(instance: SecondInstance) {
    INCOMING.lock().unwrap_or_else(|e| e.into_inner()).push(instance);
    let root = ROOT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(root) = root {
        root.wake();
    }
}

/// The launches heard since (the app core's, at each frame of its root).
pub fn take() -> Vec<SecondInstance> {
    std::mem::take(&mut *INCOMING.lock().unwrap_or_else(|e| e.into_inner()))
}

/// What keeps the tests that take the launches heard from taking each other's (this crate's and a library's).
#[doc(hidden)]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

/// A launch of the app while it ran (Electron's `second-instance`, Android's `onNewIntent`): what it was started with.
#[derive(Clone, PartialEq, Eq, Debug, Default, KotlinProperties)]
pub struct SecondInstance {
    /// Its command line, the program first (as `App`'s `args`); on Android the program's name, then the intent's
    /// data URI where it has one; on macOS the URLs the system opened the app with.
    pub args: Vec<String>,
    /// The directory it was started in (empty where the platform doesn't tell: Android, macOS's reopen).
    pub cwd: String,
    /// What lets the running app take the focus for it: the launch's xdg-activation token (Wayland) or startup
    /// notification id (X11), used by the next `to_front`; none where there is none or the platform needs none.
    pub activation_token: Option<String>,
}

struct Handlers {
    next: Cell<u64>,
    list: RefCell<Vec<(u64, Rc<dyn Fn(&SecondInstance)>)>>,
}

/// Where the app's second instances go (the root host's, [`LocalSecondInstances`]): to every handler composed, in the
/// order they came. Cheap to clone; equal when the same.
#[derive(Clone)]
pub struct SecondInstances(Rc<Handlers>);

impl SecondInstances {
    pub fn new() -> SecondInstances {
        SecondInstances(Rc::new(Handlers { next: Cell::new(1), list: RefCell::new(Vec::new()) }))
    }

    /// `instance` to every handler: whether there was one.
    pub fn deliver(&self, instance: &SecondInstance) -> bool {
        let handlers: Vec<_> = self.0.list.borrow().iter().map(|(_, h)| h.clone()).collect();
        for h in &handlers {
            h(instance);
        }
        !handlers.is_empty()
    }

    /// Adds `handler`; its id, to take it back.
    pub fn add_handler(&self, handler: Rc<dyn Fn(&SecondInstance)>) -> u64 {
        let id = self.0.next.get();
        self.0.next.set(id + 1);
        self.0.list.borrow_mut().push((id, handler));
        id
    }

    pub fn remove_handler(&self, id: u64) {
        self.0.list.borrow_mut().retain(|(i, _)| *i != id);
    }

    /// How many handlers there are.
    pub fn handler_count(&self) -> usize {
        self.0.list.borrow().len()
    }
}

impl Default for SecondInstances {
    fn default() -> Self {
        SecondInstances::new()
    }
}

impl PartialEq for SecondInstances {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Where the app's second instances go (the app's root host's: a window of the app sees the app's).
pub static LocalSecondInstances: KompozitionLocal<SecondInstances> = KompozitionLocal::new_static(SecondInstances::new);

/// Runs `on_second_instance` each time the app is launched again while it runs, while `enabled` (KompozR's: the app
/// asked to be a single instance as it started — `App::single_instance(true)`, `application(single_instance =
/// true)`; on Android each new intent of the activity; on macOS the app opened again, or with URLs). The latest
/// `on_second_instance` given. The app's window has come to the front already (with the launch's activation token);
/// another window brought forward with its state's `to_front` right then is the desktop's to allow.
///
/// ```no_run
/// # use kompoz_ui::single_instance::{SecondInstance, SecondInstanceHandler};
/// # use kompoz_runtime::kompozable;
/// #[kompozable]
/// fn OpenFiles(open: impl Fn(&[String]) + 'static) {
///     SecondInstanceHandler(on_second_instance = move |instance: SecondInstance| {
///         open(&instance.args[1..]);
///     });
/// }
/// ```
#[kompozable]
pub fn SecondInstanceHandler(#[default(true)] enabled: bool, on_second_instance: impl Fn(SecondInstance) + 'static) {
    let current: State<Rc<dyn Fn(SecondInstance)>> =
        remember_updated_state!(Rc::new(on_second_instance) as Rc<dyn Fn(SecondInstance)>);
    let instances = LocalSecondInstances.current();
    let i = instances.clone();
    DisposableEffect((instances, enabled), move || {
        let id = enabled.then(|| {
            let current = current.clone();
            i.add_handler(Rc::new(move |instance: &SecondInstance| (current.get())(instance.clone())))
        });
        let i = i.clone();
        on_dispose(move || {
            if let Some(id) = id {
                i.remove_handler(id);
            }
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Launches heard on other threads wait for the app core, in order.
    #[test]
    fn launches_wait_for_the_app_core() {
        let _serial = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        take();
        let a = SecondInstance { args: vec!["a".into()], ..Default::default() };
        let b = SecondInstance { args: vec!["b".into()], ..Default::default() };
        let a2 = a.clone();
        std::thread::spawn(move || deliver(a2)).join().unwrap();
        deliver(b.clone());
        assert_eq!(take(), vec![a, b]);
        assert!(take().is_empty());
    }

    /// Every handler hears an instance, in order; one taken back no longer does; none left: not delivered.
    #[test]
    fn handlers_hear_second_instances_in_order() {
        let instances = SecondInstances::new();
        let heard = Rc::new(RefCell::new(Vec::new()));
        let (a, b) = (heard.clone(), heard.clone());
        let first =
            instances.add_handler(Rc::new(move |i: &SecondInstance| a.borrow_mut().push(("a", i.args.clone()))));
        instances.add_handler(Rc::new(move |i: &SecondInstance| b.borrow_mut().push(("b", vec![i.cwd.clone()]))));
        let instance = SecondInstance {
            args: vec!["app".into(), "file.txt".into()],
            cwd: "/home".into(),
            activation_token: Some("token".into()),
        };
        assert!(instances.deliver(&instance));
        assert_eq!(
            *heard.borrow(),
            vec![("a", vec!["app".to_string(), "file.txt".to_string()]), ("b", vec!["/home".to_string()])]
        );
        instances.remove_handler(first);
        assert_eq!(instances.handler_count(), 1);
        assert!(SecondInstances::new() != instances);
        assert!(!SecondInstances::new().deliver(&instance));
    }
}
