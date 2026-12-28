//! The desktop's notifications on macOS (stage 20 WP4c: moved here from the core platform): a tray icon's (the
//! KompozR library kompoz-tray's, Compose Desktop's `TrayState.sendNotification`, which AWT shows through the
//! Notification Center: [`notify_tray`]), and (stage 19) the app's own ([`notify_app`] …, this library's backend); the
//! center has one delegate for the process, the tray's and the app's notifications share it.
//!
//! An app run from its bundle (`*.app` whose Info.plist names a bundle identifier: what the Notification Center knows
//! apps by) sends them through UserNotifications' UNUserNotificationCenter: permission asked as the first is sent, or
//! as the app asks (alerts and sounds; those sent meanwhile wait for the answer; refused: none shown, said once in the
//! log — the user allows them in System Settings > Notifications), then each a request of its own — its title and
//! text, a sound for a warning or an error (the system's own icon for the app: the Notification Center shows the
//! app's icon, whatever the type). Shown while the app is in front too (the center's delegate asks for the banner,
//! else macOS shows only those of apps in the background); a tray icon's clicked is its tray icon's `on_action`
//! (told to the tray's handler, [`set_tray_click_handler`], from whichever thread the center tells it, as AWT's
//! TrayIcon tells a message's click).
//!
//! The app's own: each requested under `kompoz.<id>` (its id of the app's: a request under the same identifier
//! replaces the one delivered, an update or an ongoing one without a banner on macOS 12: the passive interruption
//! level), its buttons a category's actions (`kompoz.actions.<ids>`, the categories registered as they come), its
//! progress written under its text (the Notification Center draws no bar), taken away from the center by its
//! identifier; a button or the notification itself clicked told to the app (the library's handler, [`set_app_action_handler`], from the
//! center's thread). (stage 20) Its own picture (`large_icon`) is an attachment (a PNG written to the app's cache
//! directory, which the center moves into its store), shown beside its text; the app's icon is the bundle's, as
//! always.
//!
//! A bare program (`cargo run`, the tests, CI) has no bundle, and UNUserNotificationCenter refuses one (it raises an
//! Objective-C exception): there the notification is shown by AppleScript's `display notification` (an `osascript` of
//! its own, the Notification Center showing it as Script Editor's), with no click back to the app, no buttons, no
//! update (an app's notification is shown once, as it is first notified) and no taking away. The framework is loaded
//! only when it is used (it isn't on macOS before 10.14, which Rust's Intel target still runs on).

#![allow(unsafe_code)]

use crate::macos_script as desktop;
use crate::{Notification, NotificationType};
use block2::RcBlock;
use kompoz_platform::backend::macos as services;
use kompoz_platform_sys::system::log;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{AnyThread, define_class, msg_send, sel};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObjectProtocol, NSSet, NSString, NSUUID};
use std::collections::BTreeSet;
use std::ffi::CStr;
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The key of a notification's user info that names its tray icon.
const TRAY_KEY: &str = "kompoz.tray";
/// The key of an app's notification's user info that names its id.
const APP_KEY: &str = "kompoz.id";

/// UNNotificationDefaultActionIdentifier's value: the notification itself clicked (not one of its buttons, not
/// dismissed).
const DEFAULT_ACTION: &str = "com.apple.UNNotificationDefaultActionIdentifier";
/// UNNotificationDismissActionIdentifier's value: dismissed (told only for a category that asks).
const DISMISS_ACTION: &str = "com.apple.UNNotificationDismissActionIdentifier";

/// UNAuthorizationOptions: Sound (1 << 1) | Alert (1 << 2).
const AUTHORIZATION: usize = (1 << 1) | (1 << 2);

/// UNNotificationPresentationOptions for one shown while the app is in front: Sound (1 << 1), List (1 << 3) and
/// Banner (1 << 4) on macOS 11; Alert (1 << 2), what those two were before it, besides.
const PRESENTATION: usize = (1 << 1) | (1 << 2) | (1 << 3) | (1 << 4);

/// UNNotificationInterruptionLevel's passive (macOS 12): in the list, without a banner or a sound.
const PASSIVE: usize = 0;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What hears a tray icon's notification clicked (the tray's: its icon's id), from whichever thread the center
/// tells it.
static TRAY_CLICKS: Mutex<Option<fn(u64)>> = Mutex::new(None);

/// (stage 20 WP4c) `handler` hears a tray icon's notification clicked from now on (kompoz-tray's: the icon's
/// `on_action`), from whichever thread the center tells it.
pub fn set_tray_click_handler(handler: Option<fn(u64)>) {
    *lock(&TRAY_CLICKS) = handler;
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the delegate has no state and implements no Drop. The
    // center calls it on a queue of its own: what it does is thread-safe (a lock, the loop's wake, kompoz-ui's
    // delivery).
    #[unsafe(super(NSObject))]
    #[name = "KompozNotificationDelegate"]
    struct NotificationDelegate;

    impl NotificationDelegate {
        /// One of the app's notifications arriving while the app is in front: shown anyway (a banner, in the
        /// list, its sound).
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &AnyObject,
            _notification: &AnyObject,
            handler: &block2::DynBlock<dyn Fn(usize)>,
        ) {
            handler.call((PRESENTATION,));
        }

        /// One of the app's notifications answered: a tray icon's clicked, its action; the app's own, told.
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(&self, _center: &AnyObject, response: &AnyObject, handler: &block2::DynBlock<dyn Fn()>) {
            match answered(response) {
                Some(Answer::Tray(tray)) => {
                    if let Some(handler) = *lock(&TRAY_CLICKS) {
                        handler(tray);
                    }
                }
                Some(Answer::App(id, action)) => {
                    if let Some(handler) = *lock(&APP_ACTIONS) {
                        handler(id, action);
                    }
                }
                None => {}
            }
            handler.call(());
        }
    }

    // SAFETY: NSObject's protocol, nothing of its own.
    unsafe impl NSObjectProtocol for NotificationDelegate {}
);

impl NotificationDelegate {
    fn new() -> Retained<NotificationDelegate> {
        let this = NotificationDelegate::alloc().set_ivars(());
        // SAFETY: NSObject's `init` on a freshly allocated object with its (empty) ivars set.
        unsafe { msg_send![super(this), init] }
    }
}

/// What a response answers.
enum Answer {
    /// A tray icon's notification clicked.
    Tray(u64),
    /// The app's own notification: a button pressed, or it clicked.
    App(i32, String),
}

/// What the user did, as the user info of the notification a response answers says.
fn answered(response: &AnyObject) -> Option<Answer> {
    // SAFETY: UNNotificationResponse's `actionIdentifier` (an NSString) and `notification` (a UNNotification), its
    // request (a UNNotificationRequest), its content (a UNNotificationContent) and its user info (an NSDictionary).
    let (action, info) = unsafe {
        let action: Retained<NSString> = msg_send![response, actionIdentifier];
        let notification: Retained<AnyObject> = msg_send![response, notification];
        let request: Retained<AnyObject> = msg_send![&notification, request];
        let content: Retained<AnyObject> = msg_send![&request, content];
        let info: Retained<NSDictionary<AnyObject, AnyObject>> = msg_send![&content, userInfo];
        (action.to_string(), info)
    };
    let number = |key: &str| {
        let key = NSString::from_str(key);
        // SAFETY: NSDictionary's `objectForKey:` (an object or nil).
        let value: Option<Retained<AnyObject>> = unsafe { msg_send![&info, objectForKey: &*key] };
        value?.downcast_ref::<NSNumber>().map(|n| n.as_i64())
    };
    if let Some(id) = number(APP_KEY) {
        return match action.as_str() {
            DISMISS_ACTION => None,
            DEFAULT_ACTION => Some(Answer::App(id as i32, String::new())),
            _ => Some(Answer::App(id as i32, action)),
        };
    }
    (action == DEFAULT_ACTION).then(|| number(TRAY_KEY).map(|t| Answer::Tray(t as u64))).flatten()
}

/// How notifications are shown here: through the Notification Center (from a bundle), or by `osascript`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Center,
    Script,
}

/// What the user said to the app's notifications.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Permission {
    NotAsked,
    Asking,
    Allowed,
    Refused,
}

/// A notification to send (plain data: it may be sent from the thread the permission's answer comes on).
#[derive(Clone, Debug)]
enum Pending {
    /// A tray icon's.
    Tray { tray: u64, notification: Notification },
    /// The app's own, under `id`; `update`: one was shown under it; `picture`: its own picture's file (a PNG
    /// written for this request: the center moves it into its store).
    App { id: i32, notification: Notification, update: bool, picture: Option<std::path::PathBuf> },
}

/// The permission, and what waits for it (any thread).
struct Asked {
    permission: Permission,
    waiting: Vec<Pending>,
    /// The app's answers waited for.
    answers: Vec<Box<dyn FnOnce(bool) + Send>>,
    /// The answer last said in the log (each said once, until it changes).
    told: Option<bool>,
}

static ASKED: Mutex<Asked> =
    Mutex::new(Asked { permission: Permission::NotAsked, waiting: Vec::new(), answers: Vec::new(), told: None });

/// Ready from the start where the app runs from its bundle: the center's delegate set, so that a click on one of its
/// notifications still in the Notification Center from before reaches it (the library's start).
pub fn prepare() {
    if services::bundle_identifier().is_some() {
        way();
    }
}

/// (stage 20 WP4c) `notification`, sent through tray icon `tray` (kompoz-tray's `TrayState.sendNotification`): a
/// click on it told to the tray's handler ([`set_tray_click_handler`]).
pub fn notify_tray(tray: u64, notification: &Notification) {
    let pending = Pending::Tray { tray, notification: notification.clone() };
    match way() {
        Way::Script => show_by_script(notification),
        Way::Center => send_through_center(pending),
    }
}

/// The way, found as the first is sent (and said in the log): the center where there is a bundle and the framework
/// loads, its delegate set (kept for the process's life: the center keeps it weakly).
fn way() -> Way {
    static WAY: OnceLock<Way> = OnceLock::new();
    *WAY.get_or_init(|| {
        let way = match services::bundle_identifier() {
            Some(id) if !services::bundle_registered(&id) => {
                log(&format!(
                    "kompoz: macOS: the app's bundle ({id}) isn't known to Launch Services (open it once from Finder, \
                     or lsregister it): notifications shown by osascript"
                ));
                Way::Script
            }
            Some(id) if center_class().is_some() => {
                log(&format!("kompoz: macOS: notifications through the Notification Center ({id})"));
                Way::Center
            }
            Some(id) => {
                log(&format!("kompoz: macOS: no UserNotifications framework ({id}): notifications shown by osascript"));
                Way::Script
            }
            None => {
                log("kompoz: macOS: no app bundle: notifications shown by osascript (their clicks don't come back)");
                Way::Script
            }
        };
        if way == Way::Center
            && let Some(center) = center()
        {
            let delegate = NotificationDelegate::new();
            // SAFETY: UNUserNotificationCenter's delegate (an object answering its delegate's methods, kept weakly:
            // ours is kept for the process's life, its reference let go of below).
            let _: () = unsafe { msg_send![&center, setDelegate: &*delegate] };
            std::mem::forget(delegate);
        }
        way
    })
}

/// Sent at once where the user allowed them, kept for the answer where it is being asked; asked otherwise (the
/// first time, the user asked; after a refusal, the center answers at once — the user may have allowed them in
/// System Settings since).
fn send_through_center(pending: Pending) {
    let ask = {
        let mut asked = lock(&ASKED);
        match asked.permission {
            Permission::Allowed => {
                drop(asked);
                add_request(&pending);
                return;
            }
            Permission::Asking => {
                asked.waiting.push(pending);
                false
            }
            Permission::NotAsked | Permission::Refused => {
                asked.permission = Permission::Asking;
                asked.waiting.push(pending);
                true
            }
        }
    };
    if ask {
        ask_permission();
    }
}

/// UNUserNotificationCenter's class, its framework loaded the first time (none where the system has none).
fn center_class() -> Option<&'static AnyClass> {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        let path = c"/System/Library/Frameworks/UserNotifications.framework/UserNotifications";
        // SAFETY: a NUL-terminated path; the framework, once loaded, stays (it isn't closed).
        let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_GLOBAL) };
        if handle.is_null() {
            // SAFETY: dlerror's message (or null), a NUL-terminated string the loader keeps until its next call; read
            // at once.
            let why = unsafe {
                let why = libc::dlerror();
                if why.is_null() { String::new() } else { CStr::from_ptr(why).to_string_lossy().into_owned() }
            };
            log(&format!("kompoz: macOS: UserNotifications not loaded: {why}"));
        }
    });
    AnyClass::get(c"UNUserNotificationCenter")
}

/// The app's notification center (none without the framework; only asked from a bundle: a bare program's raises).
fn center() -> Option<Retained<AnyObject>> {
    let class = center_class()?;
    // SAFETY: UNUserNotificationCenter's `currentNotificationCenter` (the app's center), asked from an app bundle.
    Some(unsafe { msg_send![class, currentNotificationCenter] })
}

/// The user asked (the first time; later answers come at once): what waits sent where they allowed it, dropped
/// where they didn't, the app's answers given; the answer said in the log (a refusal once, until they are allowed).
fn ask_permission() {
    let Some(center) = center() else {
        let answers = {
            let mut a = lock(&ASKED);
            a.permission = Permission::Refused;
            a.waiting.clear();
            std::mem::take(&mut a.answers)
        };
        answers.into_iter().for_each(|a| a(false));
        return;
    };
    let answered = RcBlock::new(move |granted: Bool, error: *mut AnyObject| {
        let granted = granted.as_bool();
        let (waiting, answers, tell) = {
            let mut a = lock(&ASKED);
            let tell = a.told != Some(granted);
            a.permission = if granted { Permission::Allowed } else { Permission::Refused };
            a.told = Some(granted);
            (std::mem::take(&mut a.waiting), std::mem::take(&mut a.answers), tell)
        };
        if granted {
            if tell {
                log("kompoz: macOS: notifications allowed");
            }
            for p in &waiting {
                add_request(p);
            }
        } else if tell {
            // SAFETY: an NSError or null, as the center's completion handler is given.
            let why = unsafe { error.as_ref() }.map(describe).unwrap_or_default();
            log(&format!(
                "kompoz: macOS: notifications not allowed (System Settings > Notifications){why}; {} not shown",
                waiting.len()
            ));
        }
        answers.into_iter().for_each(|a| a(granted));
    });
    // SAFETY: UNUserNotificationCenter's request for permission: its options, and a block taking (BOOL, NSError *)
    // that the center calls once, on a queue of its own (the block is copied by the center).
    let _: () =
        unsafe { msg_send![&center, requestAuthorizationWithOptions: AUTHORIZATION, completionHandler: &*answered] };
}

/// An error's description, after ": " (an NSError's `localizedDescription`).
fn describe(error: &AnyObject) -> String {
    // SAFETY: NSError's localized description (an NSString).
    let text: Retained<NSString> = unsafe { msg_send![error, localizedDescription] };
    format!(": {text}")
}

/// The identifier of the app's notification `id`.
fn identifier(id: i32) -> String {
    format!("kompoz.{id}")
}

/// A category's identifier for these buttons (none: no buttons).
pub fn category_identifier(actions: &[(String, String)]) -> Option<String> {
    if actions.is_empty() {
        return None;
    }
    let mut id = "kompoz.actions".to_string();
    for (action, title) in actions {
        id.push('.');
        id.extend(action.chars().chain(['=']).chain(title.chars()).map(|c| if c == '.' { '_' } else { c }));
    }
    Some(id)
}

/// The categories registered with the center (each set's buttons), by identifier.
static CATEGORIES: Mutex<BTreeSet<(String, Vec<(String, String)>)>> = Mutex::new(BTreeSet::new());

/// `actions`' category registered with the center (with every one registered before: the center takes them all at
/// once); its identifier.
fn category(center: &AnyObject, actions: &[(String, String)]) -> Option<String> {
    let identifier = category_identifier(actions)?;
    let all: Vec<(String, Vec<(String, String)>)> = {
        let mut categories = lock(&CATEGORIES);
        if !categories.insert((identifier.clone(), actions.to_vec())) {
            return Some(identifier);
        }
        categories.iter().cloned().collect()
    };
    let (Some(action_class), Some(category_class)) =
        (AnyClass::get(c"UNNotificationAction"), AnyClass::get(c"UNNotificationCategory"))
    else {
        return None;
    };
    // SAFETY: UNNotificationAction's `actionWithIdentifier:title:options:` (NSStrings, UNNotificationActionOptions:
    // none, the app told in the background), UNNotificationCategory's
    // `categoryWithIdentifier:actions:intentIdentifiers:options:` (an NSString, NSArrays, UNNotificationCategoryOptions:
    // none) and the center's `setNotificationCategories:` (an NSSet of them).
    unsafe {
        let made: Vec<Retained<AnyObject>> = all
            .iter()
            .map(|(id, actions)| {
                let buttons: Vec<Retained<AnyObject>> = actions
                    .iter()
                    .map(|(action, title)| {
                        let (a, t) = (NSString::from_str(action), NSString::from_str(title));
                        msg_send![action_class, actionWithIdentifier: &*a, title: &*t, options: 0usize]
                    })
                    .collect();
                let buttons = NSArray::from_retained_slice(&buttons);
                let intents = NSArray::<NSString>::new();
                let id = NSString::from_str(id);
                msg_send![category_class, categoryWithIdentifier: &*id, actions: &*buttons,
                          intentIdentifiers: &*intents, options: 0usize]
            })
            .collect();
        let set = NSSet::from_retained_slice(&made);
        let _: () = msg_send![center, setNotificationCategories: &*set];
    }
    Some(identifier)
}

/// A notification request of its own added to the center (any thread: the center is thread-safe).
fn add_request(pending: &Pending) {
    let (Some(center), Some(content_class), Some(request_class)) =
        (center(), AnyClass::get(c"UNMutableNotificationContent"), AnyClass::get(c"UNNotificationRequest"))
    else {
        return;
    };
    let (n, key, value, identifier) = match pending {
        Pending::Tray { tray, notification } => {
            (notification, TRAY_KEY, NSNumber::new_u64(*tray), NSUUID::UUID().UUIDString())
        }
        Pending::App { id, notification, .. } => {
            (notification, APP_KEY, NSNumber::new_i32(*id), NSString::from_str(&identifier(*id)))
        }
    };
    let key = NSString::from_str(key);
    let info = NSDictionary::<NSString, AnyObject>::from_slices(&[&*key], &[value.as_ref()]);
    let (body, category, quiet) = match pending {
        Pending::Tray { .. } => (n.message.clone(), None, false),
        Pending::App { update, .. } => {
            let buttons: Vec<(String, String)> = n
                .actions
                .iter()
                .map(|a| {
                    let title = if a.title.is_empty() && a.id == "dev.kompozr.cancel" { "Cancel" } else { &a.title };
                    (a.id.clone(), title.to_string())
                })
                .collect();
            (n.message_with_progress(), category(&center, &buttons), *update || n.ongoing)
        }
    };
    let failed = RcBlock::new(|error: *mut AnyObject| {
        // SAFETY: an NSError or null, as the center's completion handler is given.
        if let Some(error) = unsafe { error.as_ref() } {
            log(&format!("kompoz: macOS: the notification wasn't sent{}", describe(error)));
        }
    });
    // SAFETY: UNMutableNotificationContent's setters (NSStrings, a UNNotificationSound, an NSDictionary of property
    // list values, macOS 12's interruption level where it answers it, an NSArray of UNNotificationAttachments made by
    // `attachmentWithIdentifier:URL:options:error:` from an NSString, a file NSURL, no options and no error out:
    // nil where the file isn't one), UNNotificationRequest's constructor (an
    // identifier, the content, no trigger: at once) and the center's `addNotificationRequest:withCompletionHandler:`
    // (a block taking an NSError *, called once).
    unsafe {
        let content: Retained<AnyObject> = msg_send![content_class, new];
        let _: () = msg_send![&content, setTitle: &*NSString::from_str(&n.title)];
        let _: () = msg_send![&content, setBody: &*NSString::from_str(&body)];
        let _: () = msg_send![&content, setUserInfo: &*info];
        if let Some(category) = &category {
            let _: () = msg_send![&content, setCategoryIdentifier: &*NSString::from_str(category)];
        }
        let level: bool = msg_send![&content, respondsToSelector: sel!(setInterruptionLevel:)];
        if quiet && level {
            let _: () = msg_send![&content, setInterruptionLevel: PASSIVE];
        }
        if !quiet
            && matches!(n.r#type, NotificationType::Warning | NotificationType::Error)
            && let Some(sounds) = AnyClass::get(c"UNNotificationSound")
        {
            let sound: Retained<AnyObject> = msg_send![sounds, defaultSound];
            let _: () = msg_send![&content, setSound: &*sound];
        }
        if let Pending::App { picture: Some(path), .. } = pending
            && let (Some(urls), Some(attachments)) =
                (AnyClass::get(c"NSURL"), AnyClass::get(c"UNNotificationAttachment"))
        {
            let path = NSString::from_str(&path.to_string_lossy());
            let url: Option<Retained<AnyObject>> = msg_send![urls, fileURLWithPath: &*path];
            let no_options: Option<&AnyObject> = None;
            let no_error: *mut *mut AnyObject = std::ptr::null_mut();
            let attachment: Option<Retained<AnyObject>> = match &url {
                Some(url) => msg_send![
                    attachments,
                    attachmentWithIdentifier: &*NSString::from_str("kompoz.picture"),
                    URL: &**url,
                    options: no_options,
                    error: no_error
                ],
                None => None,
            };
            match attachment {
                Some(attachment) => {
                    let list = NSArray::from_retained_slice(&[attachment]);
                    let _: () = msg_send![&content, setAttachments: &*list];
                }
                None => log("kompoz: macOS: the notification's picture couldn't be attached"),
            }
        }
        let none: Option<&AnyObject> = None;
        let request: Retained<AnyObject> =
            msg_send![request_class, requestWithIdentifier: &*identifier, content: &*content, trigger: none];
        let _: () = msg_send![&center, addNotificationRequest: &*request, withCompletionHandler: &*failed];
    }
}

/// `notification` shown by AppleScript's `display notification` (a bare program's way), the program not waited for
/// (a thread of its own says in the log if it failed).
fn show_by_script(notification: &Notification) {
    let script = desktop::notification_script(notification);
    let child = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(&script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    match child {
        Ok(child) => {
            std::thread::spawn(move || {
                if let Ok(out) = child.wait_with_output()
                    && !out.status.success()
                {
                    let why = String::from_utf8_lossy(&out.stderr);
                    log(&format!("kompoz: macOS: osascript couldn't show the notification: {}", why.trim()));
                }
            });
        }
        Err(e) => log(&format!("kompoz: macOS: osascript couldn't run: {e}")),
    }
}

// ---- The app's own (stage 19; stage 20: kompoz-notifications' backend through these) ----

/// What tells the library a button pressed or an app's notification clicked (its id, the button's; empty: clicked).
static APP_ACTIONS: Mutex<Option<fn(i32, String)>> = Mutex::new(None);

/// The ids of the app's shown (an update is one of them: no banner; by osascript: not shown again).
static SHOWN: Mutex<BTreeSet<i32>> = Mutex::new(BTreeSet::new());

/// Where a button pressed or an app's notification clicked goes (kompoz-notifications' delivery), from the center's
/// thread.
pub fn set_app_action_handler(handler: Option<fn(i32, String)>) {
    *lock(&APP_ACTIONS) = handler;
}

/// The app's `notification` shown under `id` (a request under the same identifier replaces the one delivered).
pub fn notify_app(id: i32, notification: &Notification) {
    let update = !lock(&SHOWN).insert(id);
    match way() {
        Way::Script if !update => {
            let mut shown = notification.clone();
            shown.message = notification.message_with_progress();
            show_by_script(&shown);
        }
        Way::Script => {}
        Way::Center => {
            let picture = notification.large_icon.as_ref().and_then(crate::icon::Pixels::of_bitmap).and_then(|p| {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                crate::icon::cached_file(&format!("attachment-{}-{n}", crate::icon::content_name(&p)), &p.png())
            });
            send_through_center(Pending::App { id, notification: notification.clone(), update, picture })
        }
    }
}

/// The app's notification shown under `id` taken away from the center.
pub fn cancel_app(id: i32) {
    lock(&SHOWN).remove(&id);
    if way() != Way::Center {
        return;
    }
    let Some(center) = center() else { return };
    lock(&ASKED).waiting.retain(|p| !matches!(p, Pending::App { id: i, .. } if *i == id));
    let ids = NSArray::from_retained_slice(&[NSString::from_str(&identifier(id))]);
    // SAFETY: the center's `removeDeliveredNotificationsWithIdentifiers:` and
    // `removePendingNotificationRequestsWithIdentifiers:` (an NSArray of NSStrings).
    unsafe {
        let _: () = msg_send![&center, removeDeliveredNotificationsWithIdentifiers: &*ids];
        let _: () = msg_send![&center, removePendingNotificationRequestsWithIdentifiers: &*ids];
    }
}

/// Whether the user allowed them, as the center last said (from a bare program: osascript's, always).
pub fn app_notifications_enabled() -> bool {
    way() == Way::Script || lock(&ASKED).permission == Permission::Allowed
}

/// The center's question (asked once; later its answer at once), `answer` given whether the user allows them.
pub fn request_app_permission(answer: Box<dyn FnOnce(bool) + Send>) {
    if way() == Way::Script {
        answer(true);
        return;
    }
    let ask = {
        let mut asked = lock(&ASKED);
        asked.answers.push(answer);
        let ask = asked.permission != Permission::Asking;
        if ask {
            asked.permission = Permission::Asking;
        }
        ask
    };
    if ask {
        ask_permission();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_are_named_by_their_buttons() {
        assert_eq!(category_identifier(&[]), None);
        let buttons = [("open".to_string(), "Aç".to_string()), ("dev.kompozr.cancel".to_string(), "İptal".to_string())];
        assert_eq!(category_identifier(&buttons).as_deref(), Some("kompoz.actions.open=Aç.dev_kompozr_cancel=İptal"));
    }
}
