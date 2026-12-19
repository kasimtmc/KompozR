//! The composition: a tree of groups (one per composable call; the call site plus the order among the parent's
//! calls is a group's identity), scopes that record what their bodies read, and smart recomposition — when a
//! state changes only the scopes that read it run again, and a scope whose arguments equal last time's is
//! skipped when its parent runs.
//!
//! A group's children are kept in call order. Composing a group again walks its old children alongside the new
//! calls: the next old child is taken if its key matches (the common case, no lookup), else the key is looked
//! up among those left; whatever is left at the end has left the composition.

use crate::context::{CompositionContext, ContextData, PausedComposition, Recomposer};
use crate::read::{DerivedDependency, observe_reads};
use crate::snapshot::{ObserverHandle, Snapshot, SnapshotApplyResult, StateKey};
use parking_lot::Mutex;
use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::panic::Location;
use std::rc::{Rc, Weak};
use std::sync::Arc;

mod composition;
mod groups;
mod leaving;
mod locals;
mod movable;
mod reads;
mod remember;
mod scopes;

pub use composition::*;

// ---------------------------------------------------------------------------------------------------------------
// Keys

pub(crate) fn mix_key(a: u64, b: u64) -> u64 {
    let mut h = a ^ (b.wrapping_add(0x9e3779b97f4a7c15).wrapping_add(a << 6).wrapping_add(a >> 2));
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33;
    h
}

/// FNV-1a: stable across runs and builds (saved state is found again by the keys made from it).
pub(crate) struct StableHasher(u64);

impl Default for StableHasher {
    fn default() -> Self {
        StableHasher(0xcbf29ce484222325)
    }
}

impl std::hash::Hasher for StableHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ *b as u64).wrapping_mul(0x100000001b3);
        }
    }
}

pub(crate) fn stable_hash<K: std::hash::Hash + ?Sized>(k: &K) -> u64 {
    let mut h = StableHasher::default();
    k.hash(&mut h);
    std::hash::Hasher::finish(&h)
}

/// A call site's key: the file, line and column.
pub(crate) fn key_of(site: &Location<'_>) -> u64 {
    let mut h = StableHasher::default();
    std::hash::Hasher::write(&mut h, site.file().as_bytes());
    mix_key(h.0, ((site.line() as u64) << 32) | site.column() as u64)
}

// ---------------------------------------------------------------------------------------------------------------
// Nodes

/// What a composable emits (a layout node): the composition keeps it in its group and tells it which nodes are
/// below it, in call order, whenever they change.
pub trait Node: Any {
    /// The nodes emitted below it (looking through the groups that emit none), in call order.
    fn set_children(&self, children: &[Rc<dyn Node>]);

    /// Its group is composed again for other content (Compose's `ComposeNodeLifecycleCallback.onReuse`: reusable
    /// content whose key changed, a reused composition): it is about to be updated as a new node would be.
    fn on_reuse(&self) {}

    /// Its content was deactivated (`onDeactivate`: a `ReusableContentHost` turned off, a composition
    /// deactivated): kept for reuse, told after the composition, in the order its group's values are forgotten.
    fn on_deactivate(&self) {}

    /// It left the composition for good (`onRelease`), told after the composition as its group's values are
    /// forgotten: the content it owns (a subcomposing layout's compositions) goes with it.
    fn on_release(&self) {}
}

// ---------------------------------------------------------------------------------------------------------------
// Groups and scopes

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct GroupId(u32);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct ScopeId(u32);

struct Slab<T> {
    items: Vec<Option<T>>,
    free: Vec<u32>,
}

impl<T> Default for Slab<T> {
    fn default() -> Self {
        Slab { items: Vec::new(), free: Vec::new() }
    }
}

impl<T> Slab<T> {
    fn insert(&mut self, item: T) -> u32 {
        match self.free.pop() {
            Some(i) => {
                self.items[i as usize] = Some(item);
                i
            }
            None => {
                self.items.push(Some(item));
                (self.items.len() - 1) as u32
            }
        }
    }
    fn remove(&mut self, i: u32) -> T {
        let item = self.items[i as usize].take().expect("removed twice");
        self.free.push(i);
        item
    }
    fn get(&self, i: u32) -> &T {
        self.items[i as usize].as_ref().expect("gone")
    }
    fn get_mut(&mut self, i: u32) -> &mut T {
        self.items[i as usize].as_mut().expect("gone")
    }
    fn try_get(&self, i: u32) -> Option<&T> {
        self.items.get(i as usize).and_then(|x| x.as_ref())
    }
    fn try_get_mut(&mut self, i: u32) -> Option<&mut T> {
        self.items.get_mut(i as usize).and_then(|x| x.as_mut())
    }
}

/// What `remember` keeps in a group.
pub(crate) struct SlotValue {
    pub(crate) value: Box<dyn Any>,
    pub(crate) observer: Option<Observed>,
}

/// A remembered value's observer, and whether it was told it entered (else it is abandoned, not forgotten).
pub(crate) struct Observed {
    observer: Rc<dyn RememberObserver>,
    entered: Rc<std::cell::Cell<bool>>,
}

/// What a remembered value is told as it enters and leaves the composition (Compose's RememberObserver; see
/// [`remember_observer`](crate::remember_observer)). Both after the composition: what left forgotten first (in
/// the reverse of the order it was composed in), then what entered remembered (in order), before the side
/// effects. A remembered value's `Drop` runs where `on_forgotten` would. One remembered by a composition that
/// never got to enter (a paused composition cancelled, or disposed before it was applied) is told
/// `on_abandoned` instead of either.
pub trait RememberObserver: crate::kt::KtClassOf {
    fn on_remembered(&self) {}
    fn on_forgotten(&self) {}
    fn on_abandoned(&self) {}
}

/// A movable content's identity: its latest content and the group it is composed in (none while it isn't).
pub(crate) struct MovableData {
    pub(crate) content: RefCell<Option<Rc<dyn Fn()>>>,
    pub(crate) group: std::cell::Cell<Option<GroupId>>,
}

/// What a provider gives a local (Compose's ValueHolder): its value, and the key its readers are told under. A
/// dynamic local's provider keeps one holder and sets the value in it when it gives another (Compose's
/// DynamicValueHolder): whoever holds the holder (a layout node keeping the locals where it was composed) reads
/// the value as it is now, and whoever read it (a composable, a measure, a drawing) is told.
pub(crate) struct ValueHolder {
    pub(crate) key: StateKey,
    value: RefCell<Rc<dyn Any>>,
}

impl ValueHolder {
    pub(crate) fn new(value: Rc<dyn Any>) -> Rc<ValueHolder> {
        Rc::new(ValueHolder { key: StateKey::new(), value: RefCell::new(value) })
    }

    /// The value, the read told to whoever observes reads.
    pub(crate) fn read(&self) -> Rc<dyn Any> {
        crate::read::record_read(self.key);
        self.peek()
    }

    /// The value, read by no one.
    pub(crate) fn peek(&self) -> Rc<dyn Any> {
        self.value.borrow().clone()
    }

    /// Holds `value` from now on (the old one dropped outside the borrow).
    fn set(&self, value: Rc<dyn Any>) {
        let old = self.value.replace(value);
        drop(old);
    }
}

/// A value given to a composition local by a provider.
#[derive(Clone)]
pub(crate) struct Provided {
    /// Which local (its address).
    pub(crate) local: usize,
    pub(crate) holder: Rc<ValueHolder>,
    /// When two values are the same (the local's mutation policy).
    pub(crate) equals: Rc<dyn Fn(&dyn Any, &dyn Any) -> bool>,
    /// `provides_default`: only where nothing above provides one.
    pub(crate) if_missing: bool,
    /// A dynamic local's (Compose's compositionLocalOf): another value is set in the provider's holder; a static
    /// local's (staticCompositionLocalOf) comes in a holder of its own, and the scopes that read the old one (and
    /// the layouts that kept it) compose again.
    pub(crate) dynamic: bool,
    /// From a context provided again: the holder is the context's, shared (another one is a holder of its own).
    pub(crate) shared: bool,
}

impl Provided {
    /// Whether a layout keeping it has to be composed again to see another value (a static local's, a context's:
    /// their holders are replaced, not set).
    pub(crate) fn replaced_when_changed(&self) -> bool {
        !self.dynamic || self.shared
    }
}

struct Group {
    parent: Option<GroupId>,
    depth: u32,
    /// Its key under the parent (call site and occurrence).
    key: u64,
    /// Children in call order.
    children: Vec<GroupId>,
    slot: Option<SlotValue>,
    node: Option<Rc<dyn Node>>,
    /// The nodes it last told `node` were below it.
    node_children: Vec<*const ()>,
    scope: Option<ScopeId>,
    provided: Vec<Provided>,
    /// The cleanup a DisposableEffect registered.
    on_forget: Option<Box<dyn FnOnce()>>,
    /// When it was last called, among all calls.
    seq: u64,
    movable: Option<Rc<MovableData>>,
    /// The composition pass it was last called in.
    composed_in: u64,
    /// Matched while content was reused (its remembered values forgotten): the node it emits is told so
    /// ([`Node::on_reuse`]) before it is updated.
    reused: bool,
}

impl Group {
    fn new(parent: Option<GroupId>, depth: u32, key: u64) -> Group {
        Group {
            parent,
            depth,
            key,
            children: Vec::new(),
            slot: None,
            node: None,
            node_children: Vec::new(),
            scope: None,
            provided: Vec::new(),
            on_forget: None,
            seq: 0,
            movable: None,
            composed_in: 0,
            reused: false,
        }
    }
}

/// A restartable composable: its body (with what it takes), what the body read last time, and whether it has
/// to run again. A scope without a group observes reads for something else (a derived state): when one of them
/// changes it calls `on_invalidated` instead of recomposing.
struct Scope {
    group: Option<GroupId>,
    body: Option<Rc<dyn Fn(&dyn Any)>>,
    args: Option<Rc<dyn Any>>,
    on_invalidated: Option<Rc<dyn Fn()>>,
    /// States and composition locals read, each with its place among the key's readers.
    reads: Vec<(StateKey, u32)>,
    /// The derived states it read (made in a composition: their values kept), with the version of the value it
    /// read (Compose's `trackedDependencies`): a scope invalidated only by them runs again only if one changed.
    tracked: Vec<(StateKey, Weak<dyn DerivedDependency>, u64)>,
    invalid: bool,
    /// Invalid only if one of these derived states it read changed (Compose's conditional invalidation: an input
    /// of theirs written while composing); `None` while it is invalid unconditionally (or valid).
    invalid_for: Option<Vec<StateKey>>,
    /// Paused (or set) while content was being reused: its next run, on its own or called, is in reuse, its old
    /// content's values forgotten and its nodes reused.
    reuse_on_restart: bool,
}

/// Who read each key, in the order they did (a scope gone leaves a hole, filled in as they mount up: removal is
/// quick and the order stays).
#[derive(Default)]
struct Readers {
    scopes: Vec<Option<ScopeId>>,
    holes: u32,
}

/// A group being composed: its old children not matched yet, and the new ones so far.
struct Frame {
    group: GroupId,
    old: Vec<Option<GroupId>>,
    cursor: usize,
    /// Built at the first call whose key isn't the next old child's: key → index in `old`.
    lookup: Option<HashMap<u64, usize>>,
    /// How many times each call site was called so far.
    occurrences: Vec<(u64, u32)>,
    children: Vec<GroupId>,
}

/// How many scopes ran and were skipped.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct RecompositionStats {
    /// Frames that recomposed anything.
    pub recompositions: u64,
    pub scopes_run: u64,
    pub scopes_skipped: u64,
}

pub(crate) struct ComposerState {
    groups: Slab<Group>,
    scopes: Slab<Scope>,
    frames: Vec<Frame>,
    locals: Vec<Provided>,
    after: Vec<Box<dyn FnOnce()>>,
    side: Vec<Box<dyn FnOnce()>>,
    /// What leaves the composition, told (in reverse) once it is over.
    forgets: Vec<Box<dyn FnOnce()>>,
    /// What leaves holding values of the app's, dropped after the forgets.
    garbage: Vec<Box<dyn Any>>,
    seq: u64,
    current_scope: Option<ScopeId>,
    readers: HashMap<StateKey, Readers>,
    invalid: Vec<ScopeId>,
    frame_scopes: Vec<ScopeId>,
    timed_scopes: Vec<(i64, ScopeId)>,
    /// Movable contents whose places left: waiting until the composition is over, one may be called further on.
    parked: Vec<GroupId>,
    /// The holders of dynamic locals its providers set: their readers here were invalidated as they were set, so
    /// their applied changes aren't taken again.
    set_holders: Vec<StateKey>,
    /// The derived states made here: they invalidate their readers here as they change, so the change they tell
    /// the apply observers (for their readers elsewhere) isn't taken again.
    derived_keys: HashSet<StateKey>,
    /// The readers a state written while composing had that the composition hadn't reached yet (Compose's
    /// imminent invalidations, its `observationsProcessed`): invalidated at once, composed in the same pass after
    /// the write, so the applied change isn't taken again for them.
    imminent: Vec<(StateKey, ScopeId)>,
    /// The derived states read here, by what they depend on, transitively (Compose's `derivedStates`): a write of
    /// one of those while composing invalidates the derived state's readers further on conditionally.
    derived_states: HashMap<StateKey, HashSet<StateKey>>,
    /// What each derived state read here depended on when it was last read (to replace it in `derived_states`).
    derived_dependencies: HashMap<StateKey, Vec<StateKey>>,
    pass: u64,
    frame_time: i64,
    stats: RecompositionStats,
    root: Option<GroupId>,
    composing: bool,
    /// How deep in reused content this composes (Compose's `reusing`): a group matched there has its
    /// remembered values forgotten, its scope run, its node reused.
    reusing: u32,
    /// Deactivated (its values forgotten, its groups and nodes kept for reuse): not recomposed until its
    /// content is set again with reuse.
    deactivated: bool,
    /// A paused composition of it is under way (set, not applied yet): what it composes is held until it is
    /// applied, and the recomposer leaves it alone.
    paused: bool,
    /// Its paused composition was cancelled: it is to be disposed of, not composed.
    cancelled: bool,
    /// While a paused composition resumes: whether to pause at the next restartable call.
    pausing: Option<Rc<dyn Fn() -> bool>>,
    /// The scopes paused in this resume (composed by the next).
    paused_scopes: Vec<ScopeId>,
}

/// One composition's state, shared by what refers to it (derived states, the scope handles).
pub(crate) struct Composer {
    pub(crate) state: RefCell<ComposerState>,
    /// What applied snapshots changed, from any thread: invalidated before the next recomposition.
    pending: Arc<Mutex<Vec<StateKey>>>,
    reader: Rc<dyn Fn(StateKey)>,
    /// Unique while the program runs (what a group of it is told apart from another composition's by).
    pub(crate) id: u64,
    /// The context it was made from (a child composition's: its parent's locals, key and recomposer).
    pub(crate) parent: Option<CompositionContext>,
    /// The contexts taken in it, which child compositions are made from (weakly: gone with their groups).
    pub(crate) contexts: RefCell<Vec<Weak<ContextData>>>,
    /// The recomposer it is registered with: its root composition's.
    pub(crate) recomposer: Rc<Recomposer>,
}

/// Where a composition was when it was taken ([`current_marker`](crate::__private::current_marker), Compose's
/// `Composer.currentMarker`): what [`end_to_marker`](crate::__private::end_to_marker) ends the groups opened since
/// down to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Marker {
    composer: u64,
    /// How many groups were open.
    depth: usize,
    scope: Option<ScopeId>,
    locals: usize,
    reusing: u32,
}

/// A group of a composition: where saveable positions are counted from (a registry's provider).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Boundary {
    pub(crate) composer: u64,
    pub(crate) group: GroupId,
}

crate::tls::thread_local! {
    static CURRENT: RefCell<Vec<Rc<Composer>>> = const { RefCell::new(Vec::new()) };
}

struct PopComposer;
impl Drop for PopComposer {
    fn drop(&mut self) {
        CURRENT.with(|c| c.borrow_mut().pop());
    }
}

fn with_current<R>(c: &Rc<Composer>, f: impl FnOnce() -> R) -> R {
    CURRENT.with(|s| s.borrow_mut().push(c.clone()));
    let _pop = PopComposer;
    f()
}

impl Composer {
    /// The composition this thread is composing.
    pub(crate) fn current() -> Option<Rc<Composer>> {
        CURRENT.with(|c| c.borrow().last().cloned())
    }

    /// The composition of id `id`, if this thread composes it now.
    fn composing(id: u64) -> Option<Rc<Composer>> {
        CURRENT.with(|c| c.borrow().iter().rev().find(|c| c.id == id).cloned())
    }

    #[track_caller]
    pub(crate) fn require() -> Rc<Composer> {
        Composer::current().expect("kompoz: a composable called outside of a composition")
    }

    fn new(parent: Option<CompositionContext>) -> Rc<Composer> {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let recomposer = parent.as_ref().map_or_else(|| Rc::new(Recomposer::default()), |p| p.0.recomposer.clone());
        Rc::new_cyclic(|weak: &Weak<Composer>| {
            let w = weak.clone();
            let reader: Rc<dyn Fn(StateKey)> = Rc::new(move |key| {
                if let Some(c) = w.upgrade() {
                    c.record_read(key);
                }
            });
            Composer {
                state: RefCell::new(ComposerState {
                    groups: Slab::default(),
                    scopes: Slab::default(),
                    frames: Vec::new(),
                    locals: Vec::new(),
                    after: Vec::new(),
                    side: Vec::new(),
                    forgets: Vec::new(),
                    garbage: Vec::new(),
                    seq: 0,
                    current_scope: None,
                    readers: HashMap::new(),
                    invalid: Vec::new(),
                    frame_scopes: Vec::new(),
                    timed_scopes: Vec::new(),
                    parked: Vec::new(),
                    set_holders: Vec::new(),
                    derived_keys: HashSet::new(),
                    imminent: Vec::new(),
                    derived_states: HashMap::new(),
                    derived_dependencies: HashMap::new(),
                    pass: 0,
                    frame_time: 0,
                    stats: RecompositionStats::default(),
                    root: None,
                    composing: false,
                    reusing: 0,
                    deactivated: false,
                    paused: false,
                    cancelled: false,
                    pausing: None,
                    paused_scopes: Vec::new(),
                }),
                pending: Arc::new(Mutex::new(Vec::new())),
                reader,
                id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                parent,
                contexts: RefCell::new(Vec::new()),
                recomposer,
            }
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Markers: what a jump out of a composable lambda ends (Compose's compiler API `currentMarker`/`endToMarker`)

/// Where the composition composing on this thread is (Compose's `Composer.currentMarker`), to end the groups opened
/// from now on with [`end_to_marker`] when a jump leaves them; none outside a composition (or outside its groups).
pub fn current_marker() -> Option<Marker> {
    let c = Composer::current()?;
    c.in_group().then(|| c.current_marker())
}

/// Ends the groups of `marker`'s composition opened since it was taken (Compose's `Composer.endToMarker`): where a
/// jump out of a lambda of a composable call (Kotlin's `return`, `break`, `continue`, `return@label` out of an inline
/// lambda: `Column { if (xs.isEmpty()) return … }`) lands, the calls it left never reached their ends. Each group
/// ends as at its own end (what it didn't call this time leaves the composition); a composition no longer composing
/// (or not this thread's) is left as it is.
pub fn end_to_marker(marker: Marker) {
    if let Some(c) = Composer::composing(marker.composer) {
        c.end_to_marker(marker);
    }
}
