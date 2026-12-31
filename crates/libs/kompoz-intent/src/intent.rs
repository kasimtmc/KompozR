//! Android's `Intent` (a message to an app: its action, data and type, the package or the component it is limited
//! to, categories, flags and extras), `ComponentName` (an app's activity, service or receiver by its package and
//! class) and `IntentFilter` (what a receiver or an activity takes: actions, categories, data schemes and types, its
//! priority).

use kompoz_lifecycle::{Bundle, BundleGetters, BundleSetters};
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// An app's component — an activity, a service, a receiver — by its package and its class (Android's
/// `android.content.ComponentName`). The class is its full name (`com.example.viewer.ViewerActivity`).
///
/// Kotlin: `android.content.ComponentName`
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ComponentName {
    package_name: String,
    class_name: String,
}

impl ComponentName {
    /// The component of the class `class_name` in the package `package_name` (Android's `ComponentName(String,
    /// String)`). A class written as `.ViewerActivity` is the package's (`com.example.viewer.ViewerActivity`), as
    /// Android's manifests write it.
    ///
    /// Kotlin: `ComponentName(pkg: String, cls: String)`
    pub fn new(package_name: impl Into<String>, class_name: impl Into<String>) -> ComponentName {
        let package_name = package_name.into();
        let class_name = class_name.into();
        let class_name = if class_name.starts_with('.') { format!("{package_name}{class_name}") } else { class_name };
        ComponentName { package_name, class_name }
    }

    /// Its package (Android's `getPackageName()`).
    pub fn package_name(&self) -> String {
        self.package_name.clone()
    }

    /// Its class's full name (Android's `getClassName()`).
    pub fn class_name(&self) -> String {
        self.class_name.clone()
    }

    /// Its class's name short where it is in the package: `.ViewerActivity` (Android's `getShortClassName()`).
    pub fn short_class_name(&self) -> String {
        match self.class_name.strip_prefix(&self.package_name) {
            Some(rest) if rest.starts_with('.') => rest.to_string(),
            _ => self.class_name.clone(),
        }
    }

    /// `package/class` (Android's `flattenToString()`).
    pub fn flatten_to_string(&self) -> String {
        format!("{}/{}", self.package_name, self.class_name)
    }

    /// `package/.Class` where the class is in the package, else `package/class` (Android's
    /// `flattenToShortString()`).
    pub fn flatten_to_short_string(&self) -> String {
        format!("{}/{}", self.package_name, self.short_class_name())
    }

    /// The component `text` names, as [`flatten_to_string`](Self::flatten_to_string) or
    /// [`flatten_to_short_string`](Self::flatten_to_short_string) writes it (Android's `unflattenFromString`); none
    /// where it isn't `package/class`.
    ///
    /// Kotlin: `ComponentName.unflattenFromString(str: String): ComponentName?`
    pub fn unflatten_from_string(text: &str) -> Option<ComponentName> {
        let (package, class) = text.split_once('/')?;
        if package.is_empty() || class.is_empty() {
            return None;
        }
        Some(ComponentName::new(package, class))
    }
}

impl fmt::Display for ComponentName {
    /// As Android's `toString()` writes it: `ComponentInfo{package/class}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ComponentInfo{{{}}}", self.flatten_to_string())
    }
}

/// What an intent holds (a backend's: what crosses to and from the platform).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct IntentData {
    pub action: Option<String>,
    /// Its data's URI as text (Android's `getDataString()`).
    pub data: Option<String>,
    /// Its data's MIME type (Android's `getType()`).
    pub mime_type: Option<String>,
    pub package: Option<String>,
    /// The component it is for, which makes it explicit (Android's `getComponent()`).
    pub component: Option<ComponentName>,
    pub categories: Vec<String>,
    pub flags: i32,
    pub extras: Option<Bundle>,
}

/// A value an intent's extra can be ([`Intent::put_extra`], Android's `putExtra(String, …)` overloads): a string, a
/// whole number of 32 or 64 bits, a boolean, a number of 64 bits, a list of strings.
pub trait IntentExtra {
    /// Puts it in `extras` as `name`.
    fn put_in(self, extras: &Bundle, name: &str);
}

impl IntentExtra for &str {
    fn put_in(self, extras: &Bundle, name: &str) {
        extras.put_string(name, Some(self.to_string()));
    }
}

impl IntentExtra for String {
    fn put_in(self, extras: &Bundle, name: &str) {
        extras.put_string(name, Some(self));
    }
}

impl IntentExtra for &String {
    fn put_in(self, extras: &Bundle, name: &str) {
        extras.put_string(name, Some(self.clone()));
    }
}

impl IntentExtra for i32 {
    fn put_in(self, extras: &Bundle, name: &str) {
        extras.put_int(name, self);
    }
}

impl IntentExtra for i64 {
    fn put_in(self, extras: &Bundle, name: &str) {
        extras.put_long(name, self);
    }
}

impl IntentExtra for bool {
    fn put_in(self, extras: &Bundle, name: &str) {
        extras.put_boolean(name, self);
    }
}

impl IntentExtra for f64 {
    fn put_in(self, extras: &Bundle, name: &str) {
        extras.put_double(name, self);
    }
}

impl IntentExtra for Vec<String> {
    fn put_in(self, extras: &Bundle, name: &str) {
        extras.put_string_array(name, Some(self));
    }
}

impl IntentExtra for Bundle {
    fn put_in(self, extras: &Bundle, name: &str) {
        extras.put_bundle(name, Some(self));
    }
}

/// A message to an app (Android's `android.content.Intent`): its action, its data's URI and type, the package or the
/// component it is limited to, its categories, its flags and its extras. What a broadcast carries
/// (kompoz-broadcast's receivers get one) and what starts another app's activity ([`start_activity`]
/// (crate::start_activity)). A clone is the same object (Kotlin's reference).
///
/// Kotlin: `android.content.Intent`
#[derive(Clone, Default)]
pub struct Intent(Rc<RefCell<IntentData>>);

impl Intent {
    /// Shows the data to the user (`android.intent.action.VIEW`): a web page, a map's place, a file.
    pub const ACTION_VIEW: &'static str = "android.intent.action.VIEW";
    /// Edits the data (`android.intent.action.EDIT`).
    pub const ACTION_EDIT: &'static str = "android.intent.action.EDIT";
    /// Sends the extras' content to someone (`android.intent.action.SEND`: `EXTRA_TEXT`, `EXTRA_SUBJECT` …).
    pub const ACTION_SEND: &'static str = "android.intent.action.SEND";
    /// Sends a message to the data's address (`android.intent.action.SENDTO`: `mailto:`, `sms:`).
    pub const ACTION_SENDTO: &'static str = "android.intent.action.SENDTO";
    /// Dials the data's number, the user calling (`android.intent.action.DIAL`: `tel:`).
    pub const ACTION_DIAL: &'static str = "android.intent.action.DIAL";
    /// An app's entry point (`android.intent.action.MAIN`).
    pub const ACTION_MAIN: &'static str = "android.intent.action.MAIN";
    /// The web searched for `SearchManager.QUERY`'s extra (`android.intent.action.WEB_SEARCH`).
    pub const ACTION_WEB_SEARCH: &'static str = "android.intent.action.WEB_SEARCH";
    /// What an implicit intent started as an activity has (`android.intent.category.DEFAULT`; Android adds it).
    pub const CATEGORY_DEFAULT: &'static str = "android.intent.category.DEFAULT";
    /// Opened from a browser's link (`android.intent.category.BROWSABLE`).
    pub const CATEGORY_BROWSABLE: &'static str = "android.intent.category.BROWSABLE";
    /// Listed in the launcher (`android.intent.category.LAUNCHER`).
    pub const CATEGORY_LAUNCHER: &'static str = "android.intent.category.LAUNCHER";
    /// An app's home screen (`android.intent.category.HOME`).
    pub const CATEGORY_HOME: &'static str = "android.intent.category.HOME";
    /// The text `ACTION_SEND` sends (`android.intent.extra.TEXT`).
    pub const EXTRA_TEXT: &'static str = "android.intent.extra.TEXT";
    /// A message's subject (`android.intent.extra.SUBJECT`).
    pub const EXTRA_SUBJECT: &'static str = "android.intent.extra.SUBJECT";
    /// A message's addresses (`android.intent.extra.EMAIL`: an array of strings).
    pub const EXTRA_EMAIL: &'static str = "android.intent.extra.EMAIL";
    /// A chooser's or a message's title (`android.intent.extra.TITLE`).
    pub const EXTRA_TITLE: &'static str = "android.intent.extra.TITLE";
    /// The activity starts a task of its own (`FLAG_ACTIVITY_NEW_TASK`; [`start_activity`](crate::start_activity)
    /// always adds it).
    pub const FLAG_ACTIVITY_NEW_TASK: i32 = 0x1000_0000;
    /// The task's activities above it are closed (`FLAG_ACTIVITY_CLEAR_TOP`).
    pub const FLAG_ACTIVITY_CLEAR_TOP: i32 = 0x0400_0000;
    /// Not started again where it is already on top (`FLAG_ACTIVITY_SINGLE_TOP`).
    pub const FLAG_ACTIVITY_SINGLE_TOP: i32 = 0x2000_0000;
    /// Kept out of the task's history (`FLAG_ACTIVITY_NO_HISTORY`).
    pub const FLAG_ACTIVITY_NO_HISTORY: i32 = 0x4000_0000;
    /// A new task even where one of it is there (`FLAG_ACTIVITY_MULTIPLE_TASK`, with `NEW_TASK`).
    pub const FLAG_ACTIVITY_MULTIPLE_TASK: i32 = 0x0800_0000;
    /// Its task emptied first (`FLAG_ACTIVITY_CLEAR_TASK`, with `NEW_TASK`).
    pub const FLAG_ACTIVITY_CLEAR_TASK: i32 = 0x0000_8000;
    /// Out of the recent apps (`FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS`).
    pub const FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS: i32 = 0x0080_0000;
    /// Only an app that isn't a browser handles it, else nothing starts (`FLAG_ACTIVITY_REQUIRE_NON_BROWSER`,
    /// Android 11+).
    pub const FLAG_ACTIVITY_REQUIRE_NON_BROWSER: i32 = 0x0000_0400;
    /// Only the one app that handles it, never a chooser, else nothing starts (`FLAG_ACTIVITY_REQUIRE_DEFAULT`,
    /// Android 11+).
    pub const FLAG_ACTIVITY_REQUIRE_DEFAULT: i32 = 0x0000_0200;
    /// The app started may read the data's `content://` URI (`FLAG_GRANT_READ_URI_PERMISSION`).
    pub const FLAG_GRANT_READ_URI_PERMISSION: i32 = 0x0000_0001;
    /// The app started may write the data's `content://` URI (`FLAG_GRANT_WRITE_URI_PERMISSION`).
    pub const FLAG_GRANT_WRITE_URI_PERMISSION: i32 = 0x0000_0002;

    /// An empty intent (Android's `Intent()`).
    ///
    /// Kotlin: `Intent()`
    pub fn new() -> Intent {
        Intent::default()
    }

    /// An intent of `action` (Android's `Intent(String action)`).
    ///
    /// Kotlin: `Intent(action: String?)`
    pub fn with_action(action: Option<&str>) -> Intent {
        Intent::from_data(IntentData { action: action.map(str::to_string), ..IntentData::default() })
    }

    /// An intent of `action` on the data `uri` (Android's `Intent(String action, Uri uri)`).
    ///
    /// Kotlin: `Intent(action: String?, uri: String?)`
    pub fn with_action_and_data(action: Option<&str>, uri: Option<&str>) -> Intent {
        Intent::from_data(IntentData {
            action: action.map(str::to_string),
            data: uri.map(str::to_string),
            ..IntentData::default()
        })
    }

    /// An explicit intent for `component` alone (Android's `Intent().setComponent(component)`).
    pub fn for_component(component: ComponentName) -> Intent {
        Intent::from_data(IntentData { component: Some(component), ..IntentData::default() })
    }

    /// An intent of what `data` holds (a backend's).
    pub fn from_data(data: IntentData) -> Intent {
        Intent(Rc::new(RefCell::new(data)))
    }

    /// What it holds now (a copy; a backend's).
    pub fn to_data(&self) -> IntentData {
        self.0.borrow().clone()
    }

    /// Its action (Android's `getAction()`).
    pub fn action(&self) -> Option<String> {
        self.0.borrow().action.clone()
    }

    /// Sets its action (Android's `setAction`).
    pub fn set_action(&self, action: Option<String>) -> Intent {
        self.0.borrow_mut().action = action;
        self.clone()
    }

    /// Its data's URI as text (Android's `getDataString()`).
    pub fn data_string(&self) -> Option<String> {
        self.0.borrow().data.clone()
    }

    /// Sets its data's URI, its type taken away (Android's `setData(Uri.parse(uri))`, which clears the type: use
    /// [`set_data_and_type`](Self::set_data_and_type) for both).
    pub fn set_data_string(&self, uri: Option<String>) -> Intent {
        let mut d = self.0.borrow_mut();
        d.data = uri;
        d.mime_type = None;
        drop(d);
        self.clone()
    }

    /// Its data's MIME type (Android's `getType()`).
    pub fn get_type(&self) -> Option<String> {
        self.0.borrow().mime_type.clone()
    }

    /// Sets its data's MIME type, its data taken away (Android's `setType`, which clears the data: use
    /// [`set_data_and_type`](Self::set_data_and_type) for both).
    pub fn set_type(&self, mime_type: Option<String>) -> Intent {
        let mut d = self.0.borrow_mut();
        d.mime_type = mime_type;
        d.data = None;
        drop(d);
        self.clone()
    }

    /// Sets its data's URI and its MIME type (Android's `setDataAndType(Uri.parse(uri), type)`).
    pub fn set_data_and_type(&self, uri: Option<String>, mime_type: Option<String>) -> Intent {
        let mut d = self.0.borrow_mut();
        d.data = uri;
        d.mime_type = mime_type;
        drop(d);
        self.clone()
    }

    /// The scheme of its data's URI (Android's `getScheme()`: what is before the first `:`).
    pub fn scheme(&self) -> Option<String> {
        scheme_of(self.0.borrow().data.as_deref()?)
    }

    /// The package it is limited to (Android's `getPackage()`).
    pub fn get_package(&self) -> Option<String> {
        self.0.borrow().package.clone()
    }

    /// Limits it to the app `package` (Android's `setPackage`).
    pub fn set_package(&self, package: Option<String>) -> Intent {
        self.0.borrow_mut().package = package;
        self.clone()
    }

    /// The component it is for (Android's `getComponent()`): none for an implicit intent, which the system resolves
    /// by its action, data and categories.
    pub fn component(&self) -> Option<ComponentName> {
        self.0.borrow().component.clone()
    }

    /// Makes it for the component `component` alone (Android's `setComponent`: an explicit intent).
    pub fn set_component(&self, component: Option<ComponentName>) -> Intent {
        self.0.borrow_mut().component = component;
        self.clone()
    }

    /// Makes it for the class `class_name` of the app `package_name` (Android's `setClassName(String, String)`).
    pub fn set_class_name(&self, package_name: &str, class_name: &str) -> Intent {
        self.set_component(Some(ComponentName::new(package_name, class_name)))
    }

    /// Its categories (Android's `getCategories()`: none when it has none).
    pub fn categories(&self) -> Option<Vec<String>> {
        let categories = self.0.borrow().categories.clone();
        (!categories.is_empty()).then_some(categories)
    }

    /// Whether it has `category` (Android's `hasCategory`).
    pub fn has_category(&self, category: &str) -> bool {
        self.0.borrow().categories.iter().any(|c| c == category)
    }

    /// Adds `category` (Android's `addCategory`).
    pub fn add_category(&self, category: &str) -> Intent {
        let mut d = self.0.borrow_mut();
        if !d.categories.iter().any(|c| c == category) {
            d.categories.push(category.to_string());
        }
        drop(d);
        self.clone()
    }

    /// Takes `category` away (Android's `removeCategory`).
    pub fn remove_category(&self, category: &str) {
        self.0.borrow_mut().categories.retain(|c| c != category);
    }

    /// Its flags (Android's `getFlags()`).
    pub fn flags(&self) -> i32 {
        self.0.borrow().flags
    }

    /// Sets its flags (Android's `setFlags`).
    pub fn set_flags(&self, flags: i32) -> Intent {
        self.0.borrow_mut().flags = flags;
        self.clone()
    }

    /// Adds `flags` to its own (Android's `addFlags`).
    pub fn add_flags(&self, flags: i32) -> Intent {
        self.0.borrow_mut().flags |= flags;
        self.clone()
    }

    /// Takes `flags` away from its own (Android's `removeFlags`).
    pub fn remove_flags(&self, flags: i32) {
        self.0.borrow_mut().flags &= !flags;
    }

    /// Its extras (Android's `getExtras()`: a copy; none when it has none).
    pub fn extras(&self) -> Option<Bundle> {
        self.0.borrow().extras.as_ref().map(|b| kompoz_lifecycle::saved_state_from(b, |_| {}))
    }

    /// Adds `extras`' values to its own (Android's `putExtras(Bundle)`).
    pub fn put_extras(&self, extras: &Bundle) -> Intent {
        self.extras_mut().put_all(extras);
        self.clone()
    }

    /// Takes the extra `name` away (Android's `removeExtra`).
    pub fn remove_extra(&self, name: &str) {
        if let Some(e) = &self.0.borrow().extras {
            e.remove(name);
        }
    }

    /// Puts the extra `name` (Android's `putExtra(String, …)`: a string, an `Int`, a `Long`, a `Boolean`, a
    /// `Double`, an array of strings, a bundle).
    ///
    /// ```text
    /// Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, "Hello").putExtra("count", 3)
    /// ```
    pub fn put_extra(&self, name: &str, value: impl IntentExtra) -> Intent {
        value.put_in(&self.extras_mut(), name);
        self.clone()
    }

    /// Puts a string extra (Android's `putExtra(String, String)`; none: the extra is null).
    pub fn put_string_extra(&self, name: &str, value: Option<String>) -> Intent {
        self.extras_mut().put_string(name, value);
        self.clone()
    }

    /// Puts a list of strings (Android's `putStringArrayListExtra`).
    pub fn put_string_array_list_extra(&self, name: &str, value: Option<Vec<String>>) -> Intent {
        self.extras_mut().put_string_array_list(name, value);
        self.clone()
    }

    fn extras_mut(&self) -> Bundle {
        self.0.borrow_mut().extras.get_or_insert_with(Bundle::new).clone()
    }

    fn with_extras<R>(&self, f: impl FnOnce(&Bundle) -> R) -> Option<R> {
        self.0.borrow().extras.as_ref().map(f)
    }

    /// Whether it has the extra `name` (Android's `hasExtra`).
    pub fn has_extra(&self, name: &str) -> bool {
        self.with_extras(|e| e.contains_key(name)).unwrap_or(false)
    }

    /// The string extra `name` (Android's `getStringExtra`).
    pub fn get_string_extra(&self, name: &str) -> Option<String> {
        self.with_extras(|e| e.get_string(name)).flatten()
    }

    /// The list of strings `name` (Android's `getStringArrayListExtra`).
    pub fn get_string_array_list_extra(&self, name: &str) -> Option<Vec<String>> {
        self.with_extras(|e| e.get_string_array_list(name)).flatten()
    }

    /// The array of strings `name` (Android's `getStringArrayExtra`).
    pub fn get_string_array_extra(&self, name: &str) -> Option<Vec<String>> {
        self.with_extras(|e| e.get_string_array(name)).flatten()
    }

    /// The number `name`, else `default_value` (Android's `getIntExtra`).
    pub fn get_int_extra(&self, name: &str, default_value: i32) -> i32 {
        self.with_extras(|e| e.read(|r| r.get_int_or_null(name))).flatten().unwrap_or(default_value)
    }

    /// The number `name`, else `default_value` (Android's `getLongExtra`).
    pub fn get_long_extra(&self, name: &str, default_value: i64) -> i64 {
        self.with_extras(|e| e.read(|r| r.get_long_or_null(name))).flatten().unwrap_or(default_value)
    }

    /// The number `name`, else `default_value` (Android's `getFloatExtra`).
    pub fn get_float_extra(&self, name: &str, default_value: f32) -> f32 {
        self.with_extras(|e| e.read(|r| r.get_float_or_null(name))).flatten().unwrap_or(default_value)
    }

    /// The number `name`, else `default_value` (Android's `getDoubleExtra`).
    pub fn get_double_extra(&self, name: &str, default_value: f64) -> f64 {
        self.with_extras(|e| e.read(|r| r.get_double_or_null(name))).flatten().unwrap_or(default_value)
    }

    /// The boolean `name`, else `default_value` (Android's `getBooleanExtra`).
    pub fn get_boolean_extra(&self, name: &str, default_value: bool) -> bool {
        self.with_extras(|e| e.read(|r| r.get_boolean_or_null(name))).flatten().unwrap_or(default_value)
    }

    /// The bundle `name` (Android's `getBundleExtra`: a copy).
    pub fn get_bundle_extra(&self, name: &str) -> Option<Bundle> {
        self.with_extras(|e| e.get_bundle(name)).flatten()
    }
}

/// The scheme of the URI `uri` (what is before the first `:`, a letter then letters, digits, `+`, `-` and `.`).
fn scheme_of(uri: &str) -> Option<String> {
    let (scheme, _) = uri.split_once(':')?;
    let valid = scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then(|| scheme.to_string())
}

impl PartialEq for Intent {
    /// Whether the two hold the same (their extras' contents compared).
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || *self.0.borrow() == *other.0.borrow()
    }
}

impl fmt::Debug for Intent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for Intent {
    /// As Android's `toString()` writes it: `Intent { act=… cat=[…] dat=… typ=… flg=0x… pkg=… cmp=… (has extras) }`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let d = self.0.borrow();
        let mut parts = Vec::new();
        if let Some(a) = &d.action {
            parts.push(format!("act={a}"));
        }
        if !d.categories.is_empty() {
            parts.push(format!("cat=[{}]", d.categories.join(",")));
        }
        if let Some(u) = &d.data {
            parts.push(format!("dat={u}"));
        }
        if let Some(t) = &d.mime_type {
            parts.push(format!("typ={t}"));
        }
        if d.flags != 0 {
            parts.push(format!("flg=0x{:x}", d.flags));
        }
        if let Some(p) = &d.package {
            parts.push(format!("pkg={p}"));
        }
        if let Some(c) = &d.component {
            parts.push(format!("cmp={}", c.flatten_to_short_string()));
        }
        if d.extras.is_some() {
            parts.push("(has extras)".to_string());
        }
        write!(f, "Intent {{ {} }}", parts.join(" "))
    }
}

/// What an intent filter holds (a backend's: what crosses to the platform).
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct IntentFilterData {
    pub actions: Vec<String>,
    pub categories: Vec<String>,
    pub schemes: Vec<String>,
    /// The MIME types of the data it takes (`image/png`, `image/*`, `*/*`).
    pub types: Vec<String>,
    pub priority: i32,
}

impl IntentFilterData {
    /// Whether `intent` passes it, as Android's `IntentFilter.match` has it: its action one of the filter's; its
    /// data as the filter's schemes and types take it (a filter of neither takes an intent of neither; a filter of
    /// schemes an intent of one of them; a filter of types without schemes an intent of one of those types without
    /// data or of a `content:` or `file:` URI; `image/*` and `*/*` match a type's subtypes); each of its categories
    /// one of the filter's.
    pub fn matches(&self, intent: &IntentData) -> bool {
        let action = intent.action.as_ref().is_some_and(|a| self.actions.contains(a));
        let categories = intent.categories.iter().all(|c| self.categories.contains(c));
        action && categories && self.matches_data(intent.data.as_deref(), intent.mime_type.as_deref())
    }

    /// Android's `matchData`, without authorities and paths.
    fn matches_data(&self, data: Option<&str>, mime_type: Option<&str>) -> bool {
        if self.schemes.is_empty() && self.types.is_empty() {
            return data.is_none() && mime_type.is_none();
        }
        let scheme = data.and_then(scheme_of);
        if !self.schemes.is_empty() {
            if !self.schemes.contains(&scheme.clone().unwrap_or_default()) {
                return false;
            }
        } else if scheme.as_deref().is_some_and(|s| !matches!(s, "content" | "file")) {
            return false;
        }
        match mime_type {
            None => self.types.is_empty(),
            Some(t) => !self.types.is_empty() && self.types.iter().any(|f| mime_types_match(f, t)),
        }
    }
}

/// Whether the filter's type `filter` takes the intent's type `intent` (Android's `findMimeType`): the same, or
/// either `*` / `*/*`, or one `major/*` of the other's major type.
fn mime_types_match(filter: &str, intent: &str) -> bool {
    let (filter, intent) = (filter.to_ascii_lowercase(), intent.to_ascii_lowercase());
    if filter == intent || matches!(filter.as_str(), "*" | "*/*") || matches!(intent.as_str(), "*" | "*/*") {
        return true;
    }
    let (Some((fm, fs)), Some((im, is))) = (filter.split_once('/'), intent.split_once('/')) else { return false };
    fm == im && (fs == "*" || is == "*")
}

/// What a broadcast receiver or an activity takes (Android's `android.content.IntentFilter`): the actions, the
/// categories, the data schemes and the data types of the intents it takes, and its priority among the receivers of
/// an ordered broadcast (the higher first). A clone is the same object (Kotlin's reference).
///
/// Kotlin: `android.content.IntentFilter`
#[derive(Clone, Default)]
pub struct IntentFilter(Rc<RefCell<IntentFilterData>>);

impl IntentFilter {
    /// A filter taking nothing yet (Android's `IntentFilter()`).
    ///
    /// Kotlin: `IntentFilter()`
    pub fn new() -> IntentFilter {
        IntentFilter::default()
    }

    /// A filter of `action` (Android's `IntentFilter(String action)`).
    ///
    /// Kotlin: `IntentFilter(action: String)`
    pub fn with_action(action: &str) -> IntentFilter {
        let filter = IntentFilter::new();
        filter.add_action(action);
        filter
    }

    /// A filter of what `data` holds (a backend's).
    pub fn from_data(data: IntentFilterData) -> IntentFilter {
        IntentFilter(Rc::new(RefCell::new(data)))
    }

    /// What it holds now (a copy; a backend's).
    pub fn to_data(&self) -> IntentFilterData {
        self.0.borrow().clone()
    }

    /// Adds `action` (Android's `addAction`).
    pub fn add_action(&self, action: &str) {
        let mut d = self.0.borrow_mut();
        if !d.actions.iter().any(|a| a == action) {
            d.actions.push(action.to_string());
        }
    }

    /// How many actions it has (Android's `countActions`).
    pub fn count_actions(&self) -> i32 {
        self.0.borrow().actions.len() as i32
    }

    /// Its action `index` (Android's `getAction`).
    ///
    /// # Panics
    /// `index` not one of its actions' (Java's IndexOutOfBoundsException).
    pub fn get_action(&self, index: i32) -> String {
        let d = self.0.borrow();
        match usize::try_from(index).ok().and_then(|i| d.actions.get(i)) {
            Some(a) => a.clone(),
            None => panic!("IndexOutOfBoundsException: Index {index} out of bounds for length {}", d.actions.len()),
        }
    }

    /// Whether it has `action` (Android's `hasAction`).
    pub fn has_action(&self, action: &str) -> bool {
        self.0.borrow().actions.iter().any(|a| a == action)
    }

    /// Whether an intent of `action` passes its actions (Android's `matchAction`).
    pub fn match_action(&self, action: Option<&str>) -> bool {
        action.is_some_and(|a| self.has_action(a))
    }

    /// Adds `category` (Android's `addCategory`).
    pub fn add_category(&self, category: &str) {
        let mut d = self.0.borrow_mut();
        if !d.categories.iter().any(|c| c == category) {
            d.categories.push(category.to_string());
        }
    }

    /// Whether it has `category` (Android's `hasCategory`).
    pub fn has_category(&self, category: &str) -> bool {
        self.0.borrow().categories.iter().any(|c| c == category)
    }

    /// How many categories it has (Android's `countCategories`).
    pub fn count_categories(&self) -> i32 {
        self.0.borrow().categories.len() as i32
    }

    /// Adds the data scheme `scheme` (Android's `addDataScheme`: `file`, `content`, `package`).
    pub fn add_data_scheme(&self, scheme: &str) {
        let mut d = self.0.borrow_mut();
        if !d.schemes.iter().any(|s| s == scheme) {
            d.schemes.push(scheme.to_string());
        }
    }

    /// Whether it has the data scheme `scheme` (Android's `hasDataScheme`).
    pub fn has_data_scheme(&self, scheme: &str) -> bool {
        self.0.borrow().schemes.iter().any(|s| s == scheme)
    }

    /// How many data schemes it has (Android's `countDataSchemes`).
    pub fn count_data_schemes(&self) -> i32 {
        self.0.borrow().schemes.len() as i32
    }

    /// Adds the data type `mime_type` (Android's `addDataType`: `image/png`, `image/*`, `*/*`).
    ///
    /// # Panics
    /// `mime_type` isn't `type/subtype` (Android's `MalformedMimeTypeException`).
    pub fn add_data_type(&self, mime_type: &str) {
        let valid = mime_type.split_once('/').is_some_and(|(t, s)| !t.is_empty() && !s.is_empty() && !s.contains('/'));
        if !valid && mime_type != "*" {
            panic!("MalformedMimeTypeException: {mime_type}");
        }
        let mut d = self.0.borrow_mut();
        if !d.types.iter().any(|t| t == mime_type) {
            d.types.push(mime_type.to_string());
        }
    }

    /// Whether it has the data type `mime_type` (Android's `hasDataType`: `image/*` has `image/png`).
    pub fn has_data_type(&self, mime_type: &str) -> bool {
        self.0.borrow().types.iter().any(|t| mime_types_match(t, mime_type))
    }

    /// How many data types it has (Android's `countDataTypes`).
    pub fn count_data_types(&self) -> i32 {
        self.0.borrow().types.len() as i32
    }

    /// Its priority among an ordered broadcast's receivers (Android's `getPriority`: the higher first; 0 unless set).
    pub fn priority(&self) -> i32 {
        self.0.borrow().priority
    }

    /// Sets its priority (Android's `setPriority`).
    pub fn set_priority(&self, priority: i32) {
        self.0.borrow_mut().priority = priority;
    }

    /// Whether `intent` passes it (see [`IntentFilterData::matches`]).
    pub fn matches(&self, intent: &Intent) -> bool {
        self.0.borrow().matches(&intent.0.borrow())
    }
}

impl PartialEq for IntentFilter {
    /// Whether the two take the same intents (their contents compared).
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || *self.0.borrow() == *other.0.borrow()
    }
}

impl fmt::Debug for IntentFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0.borrow(), f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_component_is_written_and_read_as_android_does() {
        let c = ComponentName::new("com.example.viewer", ".ViewerActivity");
        assert_eq!(c.class_name(), "com.example.viewer.ViewerActivity");
        assert_eq!(c.short_class_name(), ".ViewerActivity");
        assert_eq!(c.flatten_to_short_string(), "com.example.viewer/.ViewerActivity");
        assert_eq!(c.flatten_to_string(), "com.example.viewer/com.example.viewer.ViewerActivity");
        assert_eq!(c.to_string(), "ComponentInfo{com.example.viewer/com.example.viewer.ViewerActivity}");
        assert_eq!(ComponentName::unflatten_from_string("com.example.viewer/.ViewerActivity"), Some(c.clone()));
        assert_eq!(ComponentName::unflatten_from_string(&c.flatten_to_string()), Some(c));
        let other = ComponentName::new("com.example.app", "org.lib.Shared");
        assert_eq!(other.flatten_to_short_string(), "com.example.app/org.lib.Shared");
        assert_eq!(ComponentName::unflatten_from_string("no-slash"), None);
        assert_eq!(ComponentName::unflatten_from_string("/x"), None);
    }

    #[test]
    fn data_and_type_clear_each_other_as_android_sets_them() {
        let i = Intent::with_action(Some(Intent::ACTION_VIEW));
        i.set_data_and_type(Some("content://x/1".into()), Some("image/png".into()));
        assert_eq!((i.data_string().as_deref(), i.get_type().as_deref()), (Some("content://x/1"), Some("image/png")));
        i.set_type(Some("text/plain".into()));
        assert_eq!((i.data_string(), i.get_type().as_deref()), (None, Some("text/plain")));
        i.set_data_string(Some("geo:0,0".into()));
        assert_eq!((i.data_string().as_deref(), i.get_type()), (Some("geo:0,0"), None));
        assert_eq!(i.scheme().as_deref(), Some("geo"));
    }

    #[test]
    fn extras_of_every_kind_and_flags_are_kept() {
        let i = Intent::with_action_and_data(Some(Intent::ACTION_SEND), None)
            .put_extra(Intent::EXTRA_TEXT, "Hello")
            .put_extra("count", 3)
            .put_extra("big", 1i64 << 40)
            .put_extra("ok", true)
            .put_extra("ratio", 0.5)
            .put_extra("names", vec!["a".to_string(), "b".to_string()])
            .add_flags(Intent::FLAG_ACTIVITY_CLEAR_TOP)
            .add_flags(Intent::FLAG_ACTIVITY_NEW_TASK);
        assert_eq!(i.get_string_extra(Intent::EXTRA_TEXT).as_deref(), Some("Hello"));
        assert_eq!(i.get_int_extra("count", 0), 3);
        assert_eq!(i.get_long_extra("big", 0), 1 << 40);
        assert!(i.get_boolean_extra("ok", false));
        assert_eq!(i.get_double_extra("ratio", 0.0), 0.5);
        assert_eq!(i.get_string_array_extra("names"), Some(vec!["a".to_string(), "b".to_string()]));
        assert_eq!(i.flags(), Intent::FLAG_ACTIVITY_CLEAR_TOP | Intent::FLAG_ACTIVITY_NEW_TASK);
        i.remove_flags(Intent::FLAG_ACTIVITY_CLEAR_TOP);
        assert_eq!(i.flags(), Intent::FLAG_ACTIVITY_NEW_TASK);
        let explicit = Intent::new().set_class_name("com.example.viewer", ".ViewerActivity");
        assert_eq!(
            explicit.to_string(),
            "Intent { cmp=com.example.viewer/.ViewerActivity }",
            "Android's toString() of an explicit intent"
        );
        assert_eq!(
            i.set_type(Some("text/plain".into())).to_string(),
            "Intent { act=android.intent.action.SEND typ=text/plain flg=0x10000000 (has extras) }"
        );
    }

    #[test]
    fn a_filter_takes_data_and_types_as_android_matches_them() {
        let view = |data: Option<&str>, t: Option<&str>| IntentData {
            action: Some(Intent::ACTION_VIEW.into()),
            data: data.map(Into::into),
            mime_type: t.map(Into::into),
            categories: vec![Intent::CATEGORY_DEFAULT.into()],
            ..IntentData::default()
        };
        let images = IntentFilter::with_action(Intent::ACTION_VIEW);
        images.add_category(Intent::CATEGORY_DEFAULT);
        images.add_data_type("image/*");
        let images = images.to_data();
        assert!(images.matches(&view(Some("content://p/1"), Some("image/png"))));
        assert!(images.matches(&view(None, Some("image/jpeg"))));
        assert!(images.matches(&view(Some("file:///a.png"), Some("IMAGE/PNG"))));
        assert!(images.matches(&view(Some("content://p/1"), Some("*/*"))), "any type asked: an image viewer too");
        assert!(!images.matches(&view(Some("https://x/a.png"), Some("image/png"))), "a scheme it doesn't name");
        assert!(!images.matches(&view(Some("content://p/1"), Some("text/plain"))));
        assert!(!images.matches(&view(Some("content://p/1"), None)), "no type: a filter of types takes it not");
        let web = IntentFilter::with_action(Intent::ACTION_VIEW);
        web.add_category(Intent::CATEGORY_DEFAULT);
        web.add_category(Intent::CATEGORY_BROWSABLE);
        web.add_data_scheme("https");
        let web = web.to_data();
        assert!(web.matches(&view(Some("https://example.org"), None)));
        assert!(!web.matches(&view(Some("https://example.org"), Some("text/html"))), "a type it doesn't name");
        assert!(!web.matches(&view(None, None)));
        let mut uncategorized = view(Some("https://example.org"), None);
        uncategorized.categories.push("com.example.OTHER".into());
        assert!(!web.matches(&uncategorized), "each of the intent's categories the filter's");
        let bare = IntentFilter::with_action(Intent::ACTION_VIEW);
        bare.add_category(Intent::CATEGORY_DEFAULT);
        assert!(bare.to_data().matches(&view(None, None)));
        assert!(!bare.to_data().matches(&view(Some("geo:0,0"), None)));
        let f = IntentFilter::new();
        f.add_data_type("image/*");
        assert!(f.has_data_type("image/png") && !f.has_data_type("text/plain"));
        assert_eq!(f.count_data_types(), 1);
    }

    #[test]
    #[should_panic(expected = "MalformedMimeTypeException: png")]
    fn a_type_without_its_subtype_is_refused() {
        IntentFilter::new().add_data_type("png");
    }
}
