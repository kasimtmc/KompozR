//! (stage 19) The app's own notifications on Windows (the library's `PlatformNotifications`): toasts, through the
//! `windows` crate's WinRT bindings (Windows.UI.Notifications), with the app's AppUserModelID — its id, which the
//! platform gives the process as it starts (`SetCurrentProcessExplicitAppUserModelID`). An app that isn't packaged has
//! its id registered for toasts under the user's `Software\Classes\AppUserModelId\<id>` (its `DisplayName`: the app's
//! name, what the toast is signed with; (stage 20) its `IconUri`: the app's icon — its own, else its window's, else its
//! tray icon's: `kompoz_platform_sys::system::app_icon` — a PNG in the app's cache directory), as the Windows App SDK does for such apps; a packaged one (MSIX)
//! toasts as its package, with its package's logo. A notification's own picture (`large_icon`) is the toast's
//! `appLogoOverride`, a PNG in the app's cache directory.
//!
//! Each toast is tagged with the app's id of it (in the group `kompoz`): shown again under the same tag, it replaces
//! the one there; its title, text and progress are bound to its data ([`toast_xml`](super::toast_xml)), so that an
//! update changes them in place (`ToastNotifier::UpdateWithTagAndGroup`) without showing it again; a change of its
//! buttons shows it anew, without a popup. Its buttons and the toast itself activate the app in the foreground: their
//! arguments told to the app (`Activated`, while the app runs; a toast clicked after the app quit doesn't start it:
//! that would need a COM activator registered for it). Taken away from the Action Center through its history.
//!
//! Any thread: the process joins the multithreaded apartment as the first toast is shown (`CoIncrementMTAUsage`), and
//! the notifier is agile.

#![allow(unsafe_code)]

use crate::icon::{Pixels, cached_file, content_name};
use crate::toast_xml::{GROUP, ToastShape, bound_values, file_uri, parse_arguments, toast_xml};
use crate::{
    Notification, NotificationActionEvent, NotificationChannel, NotificationImportance, PlatformNotifications,
};
use ::windows::Data::Xml::Dom::XmlDocument;
use ::windows::Foundation::TypedEventHandler;
use ::windows::UI::Notifications::{
    NotificationData, NotificationSetting, NotificationUpdateResult, ToastActivatedEventArgs, ToastNotification,
    ToastNotificationManager, ToastNotifier,
};
use ::windows::Win32::System::Com::CoIncrementMTAUsage;
use ::windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use ::windows::core::{HSTRING, IInspectable, Interface, PCWSTR};
use kompoz_platform_sys::system::log;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

struct State {
    /// The toasts shown, by the app's id: their shape (what isn't bound) and the data's sequence number.
    shown: HashMap<i32, (ToastShape, u32)>,
    /// The quiet channels (Min, Low).
    quiet: Vec<String>,
    /// The app's icon registered as the AppUserModelID's `IconUri` (its file's name), unpackaged.
    icon: Option<String>,
}

/// The app's toasts.
pub struct Toasts {
    notifier: ToastNotifier,
    aumid: String,
    packaged: bool,
    state: Mutex<State>,
}

// SAFETY: ToastNotifier is agile (its metadata's `AgileAttribute`: the `windows` crate makes it Send for that, and its
// calls may come from any thread of the process); the rest is plain data under the mutex.
unsafe impl Sync for Toasts {}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The process's toasts (none where Windows has none for it: logged).
pub fn notifications() -> Option<Arc<dyn PlatformNotifications>> {
    static ONE: OnceLock<Option<Arc<Toasts>>> = OnceLock::new();
    ONE.get_or_init(|| match Toasts::new() {
        Ok(t) => Some(Arc::new(t)),
        Err(e) => {
            log(&format!("kompoz: no toasts here: {e}"));
            None
        }
    })
    .clone()
    .map(|t| t as Arc<dyn PlatformNotifications>)
}

/// Whether the process belongs to a package (MSIX).
fn is_packaged() -> bool {
    let mut length = 0u32;
    // SAFETY: the length asked for only (no buffer): APPMODEL_ERROR_NO_PACKAGE (15700) when not packaged.
    let error = unsafe { ::windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName(&mut length, None) };
    error.0 != 15700
}

/// The app's id registered for toasts under the user's classes, its display name the app's.
fn register(aumid: &str, name: &str) {
    register_value(aumid, "DisplayName", name);
}

/// A value of the app's id's registration (`DisplayName`, `IconUri`).
fn register_value(aumid: &str, value: &str, data: &str) {
    let key: Vec<u16> = format!("Software\\Classes\\AppUserModelId\\{aumid}").encode_utf16().chain([0]).collect();
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let data: Vec<u16> = data.encode_utf16().chain([0]).collect();
    // SAFETY: NUL-terminated wide strings; the data's size in bytes, its NUL included, as REG_SZ wants.
    let error = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            (data.len() * 2) as u32,
        )
    };
    if error.is_err() {
        log(&format!("kompoz: toasts: the AppUserModelID {aumid} couldn't be registered ({error:?})"));
    }
}

impl Toasts {
    fn new() -> ::windows::core::Result<Toasts> {
        // SAFETY: joins the process to the multithreaded apartment for good (the calls of threads without one).
        unsafe { CoIncrementMTAUsage()? };
        let packaged = is_packaged();
        let aumid = kompoz_platform_sys::system::app_id();
        let notifier = if packaged {
            ToastNotificationManager::CreateToastNotifier()?
        } else {
            register(&aumid, &kompoz_platform_sys::system::app_name());
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(aumid.as_str()))?
        };
        let state = State { shown: HashMap::new(), quiet: Vec::new(), icon: None };
        Ok(Toasts { notifier, aumid, packaged, state: Mutex::new(state) })
    }

    /// An unpackaged app's icon registered as its AppUserModelID's `IconUri` (the PNG of the app's icon: its own,
    /// else its window's, else its tray icon's; again where it changed), so that its toasts show it.
    fn register_icon(&self) {
        if self.packaged {
            return;
        }
        let Some(icon) = Pixels::app_icon() else { return };
        let name = format!("app-icon-{}", content_name(&icon));
        if lock(&self.state).icon.as_deref() == Some(name.as_str()) {
            return;
        }
        if let Some(path) = cached_file(&name, &icon.png()) {
            register_value(&self.aumid, "IconUri", &path.to_string_lossy());
            lock(&self.state).icon = Some(name);
        }
    }

    fn data(n: &Notification, sequence: u32) -> ::windows::core::Result<NotificationData> {
        let data = NotificationData::new()?;
        let values = data.Values()?;
        for (key, value) in bound_values(n) {
            values.Insert(&HSTRING::from(key), &HSTRING::from(value))?;
        }
        data.SetSequenceNumber(sequence)?;
        Ok(data)
    }

    fn show(&self, id: i32, n: &Notification) -> ::windows::core::Result<()> {
        let tag = HSTRING::from(id.to_string());
        let group = HSTRING::from(GROUP);
        let quiet = {
            let state = lock(&self.state);
            let channel = if n.channel_id.is_empty() { crate::DEFAULT_CHANNEL_ID } else { &n.channel_id };
            state.quiet.iter().any(|c| c == channel)
        };
        self.register_icon();
        let logo = n
            .large_icon
            .as_ref()
            .and_then(Pixels::of_bitmap)
            .and_then(|p| cached_file(&content_name(&p), &p.png()).map(|path| file_uri(&path.to_string_lossy())));
        let shape = ToastShape::of(n, quiet, logo);
        let before = lock(&self.state).shown.get(&id).cloned();
        if let Some((old, sequence)) = &before
            && *old == shape
        {
            let data = Self::data(n, sequence + 1)?;
            if self.notifier.UpdateWithTagAndGroup(&data, &tag, &group)? == NotificationUpdateResult::Succeeded {
                lock(&self.state).shown.insert(id, (shape, sequence + 1));
                return Ok(());
            }
        }
        let xml = XmlDocument::new()?;
        xml.LoadXml(&HSTRING::from(toast_xml(id, &shape)))?;
        let toast = ToastNotification::CreateToastNotification(&xml)?;
        toast.SetTag(&tag)?;
        toast.SetGroup(&group)?;
        toast.SetData(&Self::data(n, 1)?)?;
        // (shown again in place of one still there: no popup)
        toast.SetSuppressPopup(before.is_some())?;
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(|_, args| {
            if let Some(args) = args.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok())
                && let Some((notification_id, action_id)) = parse_arguments(&args.Arguments()?.to_string())
            {
                crate::deliver_notification_action(NotificationActionEvent { notification_id, action_id });
            }
            Ok(())
        }))?;
        self.notifier.Show(&toast)?;
        lock(&self.state).shown.insert(id, (shape, 1));
        Ok(())
    }

    fn remove(&self, id: i32) -> ::windows::core::Result<()> {
        lock(&self.state).shown.remove(&id);
        let history = ToastNotificationManager::History()?;
        let (tag, group) = (HSTRING::from(id.to_string()), HSTRING::from(GROUP));
        if self.packaged {
            history.RemoveGroupedTag(&tag, &group)
        } else {
            history.RemoveGroupedTagWithId(&tag, &group, &HSTRING::from(self.aumid.as_str()))
        }
    }
}

impl PlatformNotifications for Toasts {
    fn notify(&self, id: i32, notification: &Notification) {
        if let Err(e) = self.show(id, notification) {
            log(&format!("kompoz: a toast wasn't shown: {e}"));
        }
    }

    fn cancel(&self, id: i32) {
        if let Err(e) = self.remove(id) {
            log(&format!("kompoz: a toast wasn't taken away: {e}"));
        }
    }

    fn create_channel(&self, channel: &NotificationChannel) {
        let mut state = lock(&self.state);
        state.quiet.retain(|c| *c != channel.id);
        if matches!(channel.importance, NotificationImportance::Min | NotificationImportance::Low) {
            state.quiet.push(channel.id.clone());
        }
    }

    /// Whether the user lets the app toast (Settings > System > Notifications, its switch and the app's).
    fn are_notifications_enabled(&self) -> bool {
        self.notifier.Setting().is_ok_and(|s| s == NotificationSetting::Enabled)
    }
}
