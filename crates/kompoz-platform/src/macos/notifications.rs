//! The desktop's notifications on macOS (`Platform::send_notification`; Compose Desktop's `TrayState.sendNotification`,
//! which AWT shows through the Notification Center).
//!
//! An app run from its bundle (`*.app` whose Info.plist names a bundle identifier: what the Notification Center knows
//! apps by) sends them through UserNotifications' UNUserNotificationCenter: permission asked as the first is sent
//! (alerts and sounds; those sent meanwhile wait for the answer; refused: none shown, said once in the log — the user
//! allows them in System Settings > Notifications), then each a request of its own — its title and text, a sound
//! for a warning or an error (the system's own icon for the app: the Notification Center shows the app's icon,
//! whatever the type), its tray icon's id in its user info. Shown while the app is in front too (the center's
//! delegate asks for the banner, else macOS shows only those of apps in the background); clicked, it is its tray
//! icon's `on_action` ([`Event::TrayAction`], as AWT's TrayIcon tells a message's click) — on the main thread as the
//! loop next wakes, from whichever thread the center tells it.
//!
//! A bare program (`cargo run`, the tests, CI) has no bundle, and UNUserNotificationCenter refuses one (it raises an
//! Objective-C exception): there the notification is shown by AppleScript's `display notification` (an `osascript` of
//! its own, the Notification Center showing it as Script Editor's), with no click back to the app. The framework is
//! loaded only when it is used (it isn't on macOS before 10.14, which Rust's Intel target still runs on).

#![allow(unsafe_code)]

use super::app::wake_loop;
use super::{desktop, services};
use crate::system::log;
use block2::RcBlock;
use kompoz_ui::window::{Notification, NotificationType};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{AnyThread, define_class, msg_send};
use objc2_foundation::{NSDictionary, NSNumber, NSObjectProtocol, NSString, NSUUID};
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// The key of a notification's user info that names its tray icon.
const TRAY_KEY: &str = "kompoz.tray";

/// UNNotificationDefaultActionIdentifier's value: the notification itself clicked (not one of its buttons, not
/// dismissed).
const DEFAULT_ACTION: &str = "com.apple.UNNotificationDefaultActionIdentifier";

/// UNAuthorizationOptions: Sound (1 << 1) | Alert (1 << 2).
const AUTHORIZATION: usize = (1 << 1) | (1 << 2);

/// UNNotificationPresentationOptions for one shown while the app is in front: Sound (1 << 1), List (1 << 3) and
/// Banner (1 << 4) on macOS 11; Alert (1 << 2), what those two were before it, besides.
const PRESENTATION: usize = (1 << 1) | (1 << 2) | (1 << 3) | (1 << 4);

/// The tray icons whose notifications were clicked, from whichever thread the center tells it, for the loop
/// (`take_clicked`).
static CLICKED: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// The tray icons whose notifications were clicked since (as the loop wakes: each an `Event::TrayAction`).
pub fn take_clicked() -> Vec<u64> {
    std::mem::take(&mut *CLICKED.lock().unwrap_or_else(|e| e.into_inner()))
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the delegate has no state and implements no Drop. The
    // center calls it on a queue of its own: what it does is thread-safe (a lock, the loop's wake).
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

        /// One of the app's notifications answered: clicked, its tray icon's action.
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(&self, _center: &AnyObject, response: &AnyObject, handler: &block2::DynBlock<dyn Fn()>) {
            if let Some(tray) = clicked_tray(response) {
                CLICKED.lock().unwrap_or_else(|e| e.into_inner()).push(tray);
                wake_loop();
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

/// The tray icon named by the user info of the notification a response answers, if it was clicked.
fn clicked_tray(response: &AnyObject) -> Option<u64> {
    // SAFETY: UNNotificationResponse's `actionIdentifier` (an NSString) and `notification` (a UNNotification), its
    // request (a UNNotificationRequest), its content (a UNNotificationContent) and its user info (an NSDictionary).
    unsafe {
        let action: Retained<NSString> = msg_send![response, actionIdentifier];
        if action.to_string() != DEFAULT_ACTION {
            return None;
        }
        let notification: Retained<AnyObject> = msg_send![response, notification];
        let request: Retained<AnyObject> = msg_send![&notification, request];
        let content: Retained<AnyObject> = msg_send![&request, content];
        let info: Retained<NSDictionary<AnyObject, AnyObject>> = msg_send![&content, userInfo];
        let key = NSString::from_str(TRAY_KEY);
        let value: Option<Retained<AnyObject>> = msg_send![&info, objectForKey: &*key];
        value?.downcast_ref::<NSNumber>().map(|n| n.as_u64())
    }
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
struct Pending {
    tray: u64,
    notification: Notification,
}

/// The permission, and what waits for it (any thread).
struct Asked {
    permission: Permission,
    waiting: Vec<Pending>,
    /// The answer last said in the log (each said once, until it changes).
    told: Option<bool>,
}

/// The platform's notifications (on the main thread; the permission's state shared with the center's threads).
pub struct Notifications {
    way: Cell<Option<Way>>,
    asked: Arc<Mutex<Asked>>,
    /// The center's delegate (the center keeps it weakly).
    delegate: RefCell<Option<Retained<NotificationDelegate>>>,
}

impl Default for Notifications {
    fn default() -> Self {
        Notifications {
            way: Cell::new(None),
            asked: Arc::new(Mutex::new(Asked { permission: Permission::NotAsked, waiting: Vec::new(), told: None })),
            delegate: RefCell::new(None),
        }
    }
}

impl Notifications {
    /// Ready from the start where the app runs from its bundle: the center's delegate set, so that a click on one of
    /// its notifications still in the Notification Center from before reaches it.
    pub fn prepare(&self) {
        if services::bundle_identifier().is_some() {
            self.way();
        }
    }

    /// `notification`, sent through tray icon `tray`.
    pub fn send(&self, tray: &crate::app::TrayIcon, notification: &Notification) {
        let pending = Pending { tray: tray.id, notification: notification.clone() };
        match self.way() {
            Way::Script => show_by_script(&pending.notification),
            Way::Center => self.send_through_center(pending),
        }
    }

    /// The way, found as the first is sent (and said in the log): the center where there is a bundle and the
    /// framework loads, its delegate set.
    fn way(&self) -> Way {
        if let Some(way) = self.way.get() {
            return way;
        }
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
            // ours is kept by `self.delegate` for as long as the platform lives).
            let _: () = unsafe { msg_send![&center, setDelegate: &*delegate] };
            *self.delegate.borrow_mut() = Some(delegate);
        }
        self.way.set(Some(way));
        way
    }

    /// Sent at once where the user allowed them, kept for the answer where it is being asked; asked otherwise (the
    /// first time, the user asked; after a refusal, the center answers at once — the user may have allowed them in
    /// System Settings since).
    fn send_through_center(&self, pending: Pending) {
        let ask = {
            let mut asked = self.asked.lock().unwrap_or_else(|e| e.into_inner());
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
            ask_permission(self.asked.clone());
        }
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
/// where they didn't; the answer said in the log (a refusal once, until they are allowed).
fn ask_permission(asked: Arc<Mutex<Asked>>) {
    let Some(center) = center() else { return };
    let answered = RcBlock::new(move |granted: Bool, error: *mut AnyObject| {
        let (waiting, tell) = {
            let mut a = asked.lock().unwrap_or_else(|e| e.into_inner());
            let granted = granted.as_bool();
            let tell = a.told != Some(granted);
            a.permission = if granted { Permission::Allowed } else { Permission::Refused };
            a.told = Some(granted);
            (std::mem::take(&mut a.waiting), tell)
        };
        if granted.as_bool() {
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

/// A notification request of its own added to the center (any thread: the center is thread-safe).
fn add_request(pending: &Pending) {
    let (Some(center), Some(content_class), Some(request_class)) =
        (center(), AnyClass::get(c"UNMutableNotificationContent"), AnyClass::get(c"UNNotificationRequest"))
    else {
        return;
    };
    let n = &pending.notification;
    let key = NSString::from_str(TRAY_KEY);
    let tray = NSNumber::new_u64(pending.tray);
    let info = NSDictionary::<NSString, AnyObject>::from_slices(&[&*key], &[tray.as_ref()]);
    let identifier = NSUUID::UUID().UUIDString();
    let failed = RcBlock::new(|error: *mut AnyObject| {
        // SAFETY: an NSError or null, as the center's completion handler is given.
        if let Some(error) = unsafe { error.as_ref() } {
            log(&format!("kompoz: macOS: the notification wasn't sent{}", describe(error)));
        }
    });
    // SAFETY: UNMutableNotificationContent's setters (NSStrings, a UNNotificationSound, an NSDictionary of property
    // list values), UNNotificationRequest's constructor (an identifier, the content, no trigger: at once) and the
    // center's `addNotificationRequest:withCompletionHandler:` (a block taking an NSError *, called once).
    unsafe {
        let content: Retained<AnyObject> = msg_send![content_class, new];
        let _: () = msg_send![&content, setTitle: &*NSString::from_str(&n.title)];
        let _: () = msg_send![&content, setBody: &*NSString::from_str(&n.message)];
        let _: () = msg_send![&content, setUserInfo: &*info];
        if matches!(n.r#type, NotificationType::Warning | NotificationType::Error)
            && let Some(sounds) = AnyClass::get(c"UNNotificationSound")
        {
            let sound: Retained<AnyObject> = msg_send![sounds, defaultSound];
            let _: () = msg_send![&content, setSound: &*sound];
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
