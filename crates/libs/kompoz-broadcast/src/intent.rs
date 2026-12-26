//! Android's `Intent` (what a broadcast carries: its action, data, categories, flags and extras) and `IntentFilter`
//! (what a receiver is registered for: actions, categories, data schemes, its priority).

use kompoz_lifecycle::{Bundle, BundleGetters, BundleSetters};
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// What an intent holds (a backend's: what crosses to and from the platform).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct IntentData {
    pub action: Option<String>,
    /// Its data's URI as text (Android's `getDataString()`).
    pub data: Option<String>,
    pub package: Option<String>,
    pub categories: Vec<String>,
    pub flags: i32,
    pub extras: Option<Bundle>,
}

/// A message to the app, here what a broadcast carries (Android's `android.content.Intent`): its action, its data's
/// URI, its categories, its flags and its extras. A clone is the same object (Kotlin's reference).
///
/// Kotlin: `android.content.Intent`
#[derive(Clone, Default)]
pub struct Intent(Rc<RefCell<IntentData>>);

impl Intent {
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

    /// Sets its data's URI (Android's `setData(Uri.parse(uri))`).
    pub fn set_data_string(&self, uri: Option<String>) -> Intent {
        self.0.borrow_mut().data = uri;
        self.clone()
    }

    /// The scheme of its data's URI (Android's `getScheme()`: what is before the first `:`).
    pub fn scheme(&self) -> Option<String> {
        let data = self.0.borrow().data.clone()?;
        let (scheme, _) = data.split_once(':')?;
        let valid = scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        valid.then(|| scheme.to_string())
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

    /// Its flags (Android's `getFlags()`).
    pub fn flags(&self) -> i32 {
        self.0.borrow().flags
    }

    /// Sets its flags (Android's `setFlags`).
    pub fn set_flags(&self, flags: i32) -> Intent {
        self.0.borrow_mut().flags = flags;
        self.clone()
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

    /// Puts a string extra (Android's `putExtra(String, String)`).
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
    /// As Android's `toString()` writes it: `Intent { act=… dat=… cat=[…] flg=0x… pkg=… (has extras) }`.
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
        if d.flags != 0 {
            parts.push(format!("flg=0x{:x}", d.flags));
        }
        if let Some(p) = &d.package {
            parts.push(format!("pkg={p}"));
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
    pub priority: i32,
}

impl IntentFilterData {
    /// Whether `intent` passes it, as Android matches a broadcast to a receiver's filter: its action one of the
    /// filter's, each of its categories one of the filter's, and its data's scheme one of the filter's (an intent
    /// without data only where the filter names no scheme).
    pub fn matches(&self, intent: &IntentData) -> bool {
        let action = intent.action.as_ref().is_some_and(|a| self.actions.contains(a));
        let categories = intent.categories.iter().all(|c| self.categories.contains(c));
        let scheme = Intent::from_data(intent.clone()).scheme();
        let data = match (&intent.data, self.schemes.is_empty()) {
            (None, true) => true,
            (None, false) | (Some(_), true) => false,
            (Some(_), false) => scheme.is_some_and(|s| self.schemes.contains(&s)),
        };
        action && categories && data
    }
}

/// What a broadcast receiver is registered for (Android's `android.content.IntentFilter`): the actions, the
/// categories and the data schemes of the intents it takes, and its priority among the receivers of an ordered
/// broadcast (the higher first). A clone is the same object (Kotlin's reference).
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
