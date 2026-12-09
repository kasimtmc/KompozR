//! compose-sonner's toasts and their state: [`Toast`], [`ToastId`], [`ToastType`], [`TextToastAction`],
//! [`ToasterState`] (shown, updated, dismissed; each toast's time run, paused and resumed) and [`ToasterDefaults`].

use crate::toaster::LocalToastContentColor;
use kompoz_coroutines::{CoroutineScope, Dispatcher, Job, delay, remember_coroutine_scope};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, CornerSize, Dp, ImageVector, RoundedCornerShape, Shape};
use kompoz_material_icons_core::Icons;
use kompoz_material3::{MaterialTheme, Text, VectorIcon};
use kompoz_runtime::kt::Duration;
use kompoz_runtime::{MutableState, kompozable, kompozable_block, named, never_equal_policy, remember};
use kompoz_text::TextStyle;
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Modifier};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::Arc;

// ---- Toast ---------------------------------------------------------------------------------------------------------

/// A toast's id (compose-sonner's `Any`): a number or a text; by default the time it was made (two made in one tick
/// still two).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ToastId {
    Number(i64),
    Text(String),
}

kompoz_runtime::tls::thread_local! {
    static LAST_ID: Cell<i64> = const { Cell::new(0) };
}

impl ToastId {
    /// A new one: the time now (ns), after the last one made.
    #[allow(clippy::new_without_default)]
    pub fn new() -> ToastId {
        let now = kompoz_runtime::clock::current_time_millis().saturating_mul(1_000_000);
        let id = LAST_ID.with(|last| {
            let id = now.max(last.get() + 1);
            last.set(id);
            id
        });
        ToastId::Number(id)
    }
}

impl fmt::Display for ToastId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ToastId::Number(n) => write!(f, "{n}"),
            ToastId::Text(t) => f.write_str(t),
        }
    }
}

impl From<i32> for ToastId {
    fn from(n: i32) -> ToastId {
        ToastId::Number(n as i64)
    }
}
impl From<i64> for ToastId {
    fn from(n: i64) -> ToastId {
        ToastId::Number(n)
    }
}
impl From<&str> for ToastId {
    fn from(t: &str) -> ToastId {
        ToastId::Text(t.to_string())
    }
}
impl From<String> for ToastId {
    fn from(t: String) -> ToastId {
        ToastId::Text(t)
    }
}

/// A toast's type (compose-sonner's `ToastType`): its icon and, with rich colors, its colors.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ToastType {
    #[default]
    Normal,
    Success,
    Info,
    Warning,
    Error,
}

/// A button in a toast (compose-sonner's `TextToastAction`): its text, and what a click does with the toast.
///
/// Kotlin: `TextToastAction(text: String, onClick: (Toast) -> Unit)`
#[derive(Clone)]
pub struct TextToastAction {
    pub text: String,
    pub on_click: Rc<dyn Fn(Toast)>,
}

/// compose-sonner's `TextToastAction(text, onClick)`.
pub fn TextToastAction(text: impl Into<String>, on_click: impl Fn(Toast) + 'static) -> TextToastAction {
    TextToastAction { text: text.into(), on_click: Rc::new(on_click) }
}

/// A toast (compose-sonner's `Toast`): its message, id, icon (one of one's own, for an icon slot), action, type and
/// how long it stays. Equal by what is shown of it (its action by its text).
#[derive(Clone)]
pub struct Toast {
    pub message: String,
    pub id: ToastId,
    pub icon: Option<ImageVector>,
    pub action: Option<TextToastAction>,
    pub r#type: ToastType,
    pub duration: Duration,
}

impl PartialEq for Toast {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.message == other.message
            && self.r#type == other.r#type
            && self.duration == other.duration
            && self.icon.is_some() == other.icon.is_some()
            && self.action.as_ref().map(|a| &a.text) == other.action.as_ref().map(|a| &a.text)
    }
}

impl fmt::Debug for Toast {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Toast(message={}, id={}, type={:?}, duration={})", self.message, self.id, self.r#type, self.duration)
    }
}

// ---- ToasterDefaults -----------------------------------------------------------------------------------------------

/// compose-sonner's `ToasterDefaults`: the durations, the toasts' shape and elevation, the slots' defaults.
#[derive(Clone, Copy, Debug)]
pub struct ToasterDefaults;

impl ToasterDefaults {
    /// 2 s.
    pub const DurationShort: Duration = Duration::of_millis(2000);
    /// 4 s.
    pub const DurationDefault: Duration = Duration::of_millis(4000);
    /// 8 s.
    pub const DurationLong: Duration = Duration::of_millis(8000);
    /// 12 dp.
    pub const Elevation: Dp = Dp(12.0);

    /// A toast's shape: 8 dp corners.
    pub fn Shape() -> Arc<dyn Shape> {
        Arc::new(RoundedCornerShape(CornerSize::dp(Dp(8.0))))
    }

    /// The icon slot's default: the type's icon (none for `Normal`), 20 dp, in the toast's content color, said by
    /// the type's name ([`Strings`](kompoz_ui::strings::Strings)').
    ///
    /// Kotlin: `iconSlot(toast: Toast)`
    #[track_caller]
    pub fn icon_slot(&self, toast: &Toast) {
        let toast = toast.clone();
        kompozable_block!({
            IconSlot(toast);
        })
    }

    /// The message slot's default: the message in the theme's body medium, in the toast's content color.
    ///
    /// Kotlin: `messageSlot(toast: Toast)`
    #[track_caller]
    pub fn message_slot(&self, toast: &Toast) {
        let toast = toast.clone();
        kompozable_block!({
            MessageSlot(toast);
        })
    }

    /// The action slot's default: a [`TextToastAction`]'s button (white on black, 4 dp corners), none without one.
    ///
    /// Kotlin: `actionSlot(toast: Toast)`
    #[track_caller]
    pub fn action_slot(&self, toast: &Toast) {
        let toast = toast.clone();
        kompozable_block!({
            ActionSlot(toast);
        })
    }
}

#[kompozable]
fn IconSlot(toast: Toast) {
    let s = LocalStrings.current();
    let (icon, description) = match toast.r#type {
        ToastType::Normal => return,
        ToastType::Success => (Icons::Filled::CheckCircle(), s.success.clone()),
        ToastType::Info => (Icons::Filled::Info(), s.information.clone()),
        ToastType::Warning => (Icons::Filled::Warning(), s.warning.clone()),
        ToastType::Error => (Icons::Filled::Info(), s.error.clone()),
    };
    let tint = LocalToastContentColor.current();
    Box(
        modifier = Modifier.padding_sides(end = Dp(16.0)),
        content = move || {
            VectorIcon(icon.clone(), Some(description.clone()), modifier = Modifier.size(Dp(20.0)), tint = tint);
        },
    );
}

#[kompozable]
fn MessageSlot(toast: Toast) {
    let style = MaterialTheme::typography()
        .body_medium
        .merge(&TextStyle { color: LocalToastContentColor.current(), ..TextStyle::Default });
    Text(toast.message.clone(), style = style);
}

#[kompozable]
fn ActionSlot(toast: Toast) {
    let Some(action) = toast.action.clone() else { return };
    let label = action.text.clone();
    let style = MaterialTheme::typography().label_large.merge(&TextStyle { color: Color::White, ..TextStyle::Default });
    Row(
        modifier = Modifier
            .width_in(min = Dp(64.0))
            .background(Color::Black, Arc::new(RoundedCornerShape(CornerSize::dp(Dp(4.0)))))
            .clickable(move || (action.on_click)(toast.clone()))
            .padding_hv(horizontal = Dp(8.0), vertical = Dp(4.0)),
        horizontal_arrangement = Arrangement::Center,
        vertical_alignment = Alignment::CenterVertically,
        content = move || Text(label.clone(), style = style.clone()),
    );
}

// ---- ToasterState --------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Phase {
    Visible,
    Dismissing,
    Dismissed,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Item {
    pub(crate) toast: Toast,
    pub(crate) phase: Phase,
    /// How long it has been shown, its timer paused (ns).
    pub(crate) displayed: i64,
    /// The way it goes (swiped), as `ToastSwipeDirections`' mask.
    pub(crate) swiped_away: u8,
}

struct Timer {
    id: ToastId,
    job: Job,
    start: i64,
}

pub(crate) struct ToasterData {
    pub(crate) toasts: MutableState<Vec<Item>>,
    on_dismissed: RefCell<Option<Rc<dyn Fn(&Toast)>>>,
    scope: RefCell<Option<CoroutineScope>>,
    clock: RefCell<Option<Dispatcher>>,
    timers: RefCell<Vec<Timer>>,
    me: Weak<ToasterData>,
}

impl ToasterData {
    fn now(&self) -> i64 {
        self.clock.borrow().as_ref().map_or(0, |d| d.now())
    }

    fn index_of(&self, id: &ToastId) -> Option<usize> {
        self.toasts.peek_with(|all| all.iter().position(|i| &i.toast.id == id))
    }

    pub(crate) fn update(&self, id: &ToastId, change: impl Fn(&mut Item)) {
        let mut all = self.toasts.peek();
        for item in all.iter_mut().filter(|i| &i.toast.id == id) {
            change(item);
        }
        self.toasts.set(all);
    }

    /// Its time from where it was: dismissing it once its duration is over.
    fn start(&self, toast: &Toast, displayed: i64) {
        self.stop(&toast.id, false);
        let Some(scope) = self.scope.borrow().clone() else { return };
        let left = (toast.duration.in_whole_nanoseconds().saturating_sub(displayed)).max(0);
        let (me, id) = (self.me.clone(), toast.id.clone());
        let job = scope.launch(async move {
            delay(std::time::Duration::from_nanos(left as u64)).await;
            if let Some(d) = me.upgrade() {
                d.timers.borrow_mut().retain(|t| t.id != id);
                d.update(&id, |item| {
                    if item.phase == Phase::Visible {
                        item.phase = Phase::Dismissing;
                    }
                });
            }
        });
        self.timers.borrow_mut().push(Timer { id: toast.id.clone(), job, start: self.now() });
    }

    /// Its time stopped, what has run of it kept (`keep` false: forgotten).
    fn stop(&self, id: &ToastId, keep: bool) {
        let timer = {
            let mut timers = self.timers.borrow_mut();
            let Some(at) = timers.iter().position(|t| &t.id == id) else { return };
            timers.remove(at)
        };
        timer.job.cancel();
        if keep {
            let ran = (self.now() - timer.start).max(0);
            self.update(id, |item| item.displayed += ran);
        }
    }

    pub(crate) fn pause(&self, id: &ToastId) {
        self.stop(id, true);
    }

    pub(crate) fn resume(&self, id: &ToastId) {
        if self.timers.borrow().iter().any(|t| &t.id == id) {
            return;
        }
        let Some(i) = self.index_of(id) else { return };
        let item = self.toasts.peek_with(|all| all[i].clone());
        if item.phase != Phase::Visible || item.displayed >= item.toast.duration.in_whole_nanoseconds() {
            return;
        }
        self.start(&item.toast, item.displayed);
    }

    pub(crate) fn dismiss(&self, id: &ToastId) {
        self.update(id, |item| {
            if item.phase == Phase::Visible {
                item.phase = Phase::Dismissing;
            }
        });
        self.stop(id, false);
    }

    /// Gone from the screen: told, and the list emptied once all are.
    pub(crate) fn mark_dismissed(&self, id: &ToastId) {
        let Some(i) = self.index_of(id) else { return };
        let item = self.toasts.peek_with(|all| all[i].clone());
        if item.phase == Phase::Dismissed {
            return;
        }
        self.update(id, |item| item.phase = Phase::Dismissed);
        self.stop(id, false);
        let told = self.on_dismissed.borrow().clone();
        if let Some(told) = told {
            told(&item.toast);
        }
        if self.toasts.peek_with(|all| all.iter().all(|i| i.phase == Phase::Dismissed)) {
            self.toasts.set(Vec::new());
        }
    }
}

/// The toasts shown (compose-sonner's `ToasterState`): shown, updated (the same id) and dismissed from anywhere;
/// observable. Equal only to itself (a clone of it).
#[derive(Clone)]
pub struct ToasterState {
    pub(crate) data: Rc<ToasterData>,
}

impl PartialEq for ToasterState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

#[named]
impl ToasterState {
    /// Shows a toast of `message` (compose-sonner's `show`): one of the same id shown is updated, shown again, its
    /// time going on from where it was. The toast is given back.
    ///
    /// Kotlin: `show(message: Any, id: Any = …, icon: Any? = null, action: Any? = null, type: ToastType = ToastType.Normal, duration: Duration = ToasterDefaults.DurationDefault): Toast`
    pub fn show(
        &self,
        message: impl Into<String>,
        #[default(ToastId::new())] id: ToastId,
        #[default(None)] icon: Option<ImageVector>,
        #[default(None)] action: Option<TextToastAction>,
        #[default(ToastType::Normal)] r#type: ToastType,
        #[default(ToasterDefaults::DurationDefault)] duration: Duration,
    ) -> Toast {
        let toast = Toast { message: message.into(), id, icon, action, r#type, duration };
        self.show_toast(toast.clone());
        toast
    }

    /// Shows `toast` (compose-sonner's `show(toast)`).
    ///
    /// Kotlin: `show(toast: Toast)`
    pub fn show_toast(&self, toast: Toast) {
        let d = &self.data;
        if let Some(i) = d.index_of(&toast.id) {
            let shown = d.toasts.peek_with(|all| all[i].displayed);
            let t = toast.clone();
            d.update(&toast.id, move |item| {
                item.toast = t.clone();
                item.phase = Phase::Visible;
            });
            d.start(&toast, shown);
            return;
        }
        let mut all = d.toasts.peek();
        all.push(Item { toast: toast.clone(), phase: Phase::Visible, displayed: 0, swiped_away: 0 });
        d.toasts.set(all);
        d.start(&toast, 0);
    }

    /// Dismisses `toast` (compose-sonner's `dismiss(toast)`).
    pub fn dismiss(&self, toast: &Toast) {
        self.data.dismiss(&toast.id);
    }

    /// Dismisses the toast of `id` (compose-sonner's `dismiss(id)`).
    ///
    /// Kotlin: `dismiss(id: Any)`
    pub fn dismiss_id(&self, id: impl Into<ToastId>) {
        self.data.dismiss(&id.into());
    }

    /// Dismisses them all (compose-sonner's `dismissAll`).
    pub fn dismiss_all(&self) {
        let ids: Vec<ToastId> = self.data.toasts.peek_with(|all| all.iter().map(|i| i.toast.id.clone()).collect());
        for id in &ids {
            self.data.dismiss(id);
        }
    }

    /// The toasts it holds now (shown, going, gone not yet emptied), observable.
    pub fn toasts(&self) -> Vec<Toast> {
        self.data.toasts.get().into_iter().filter(|i| i.phase != Phase::Dismissed).map(|i| i.toast).collect()
    }
}

/// A toaster's state, kept across compositions (compose-sonner's `rememberToasterState`): `on_toast_dismissed` told
/// each toast gone.
///
/// Kotlin: `rememberToasterState(onToastDismissed: ((Toast) -> Unit)? = null): ToasterState`
#[kompozable]
pub fn remember_toaster_state(#[default(None)] on_toast_dismissed: Option<Rc<dyn Fn(&Toast)>>) -> ToasterState {
    let scope = remember_coroutine_scope();
    let state = remember(|| ToasterState {
        data: Rc::new_cyclic(|me| ToasterData {
            toasts: MutableState::new_confined(Vec::new(), never_equal_policy()),
            on_dismissed: RefCell::new(None),
            scope: RefCell::new(None),
            clock: RefCell::new(None),
            timers: RefCell::new(Vec::new()),
            me: me.clone(),
        }),
    });
    *state.data.scope.borrow_mut() = Some(scope);
    *state.data.clock.borrow_mut() = Some(Dispatcher::main());
    *state.data.on_dismissed.borrow_mut() = on_toast_dismissed;
    state
}
