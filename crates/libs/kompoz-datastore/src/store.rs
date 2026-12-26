//! The store: [`DataStore<T>`], its data's flow and its transactions (DataStore's `DataStoreImpl`, single-process).
//!
//! A store's data is cached once read: its state is not read yet, the data with its version, or the read's failure.
//! Its reads of the file and its read-modify-writes are serialized by its transaction lock; the file work runs on the
//! coroutines' workers (`Dispatchers.IO`), the transform in the caller's coroutine. A write's worker publishes the
//! new data and lets go of the lock itself, so a caller cancelled meanwhile leaves no store behind its file.

use crate::lock::{AsyncLock, LockGuard};
use crate::storage::Place;
use crate::{CorruptionHandler, DataMigration, DataStoreError, Serializer};
use kompoz_coroutines::{Flow, with_background};
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll, Waker};

/// What a store's data is as far as it knows.
enum Cached<T> {
    /// Not read yet.
    Unread,
    Data(T),
    /// The last read failed (a later collection or update reads again).
    Failed(DataStoreError),
}

struct CacheCell<T> {
    state: Cached<T>,
    /// Raised on each change of the state: what the data's collectors wait for.
    version: u64,
    waiters: Vec<Waker>,
}

/// A file producer (DataStore's `produceFile`), called as the store first reads or writes.
type ProduceFile = Box<dyn Fn() -> PathBuf + Send + Sync>;

/// What a file must be for the store (the preferences factory's extension), checked as it is claimed.
pub(crate) type FileCheck = fn(&std::path::Path) -> Result<(), DataStoreError>;

struct Inner<T> {
    id: u64,
    produce_file: ProduceFile,
    file_check: Option<FileCheck>,
    serializer: Box<dyn Serializer<T>>,
    corruption_handler: Option<Box<dyn CorruptionHandler<T>>>,
    /// The migrations not done yet (emptied once they ran).
    migrations: Mutex<Vec<Arc<dyn DataMigration<T>>>>,
    /// Its file, once claimed (released as the store goes).
    place: Mutex<Option<Arc<Place>>>,
    lock: AsyncLock,
    cache: Mutex<CacheCell<T>>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

kompoz_runtime::tls::thread_local! {
    /// Each store's data flow on this thread (a `Flow` is the thread's): the same flow each time it is asked for, so
    /// `collectAsState` keeps collecting it across recompositions. By the store's id; the flow holds the store weakly.
    static FLOWS: RefCell<HashMap<u64, Box<dyn Any>>> = RefCell::new(HashMap::new());
    /// The stores whose `updateData` transform runs on this thread now (DataStore's UpdatingDataContextElement).
    static UPDATING: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// A store of one value of `T` kept in a file (Jetpack DataStore's `DataStore<T>`): its data read through
/// [`data`](DataStore::data), a flow of the latest durably written value, and changed by
/// [`update_data`](DataStore::update_data), an atomic read-modify-write serialized with every other. The whole value
/// is written each time (no partial updates); each write is atomic and synced (ACID, as DataStore's).
///
/// Made by [`DataStoreFactory::create`] (a typed store), [`PreferenceDataStoreFactory::create`] and
/// [`preferences_data_store`] (preferences). **One store per file**: a second active store on a file is an error as
/// it first reads or writes ([`DataStoreError::IllegalState`]); keep a store as a singleton (what
/// [`preferences_data_store`] and [`data_store`] give). A store is active until its last clone is dropped (Kotlin's
/// store until its scope is cancelled). **One process**: a store doesn't see another process's writes to its file
/// (DataStore's `MultiProcessDataStoreFactory` isn't ported: desktop apps run one instance, `App::single_instance`).
///
/// Clones are the same store (shared by threads: it is `Send` and `Sync`).
///
/// [`PreferenceDataStoreFactory::create`]: crate::PreferenceDataStoreFactory::create
/// [`preferences_data_store`]: crate::preferences_data_store
/// [`data_store`]: crate::data_store
pub struct DataStore<T> {
    inner: Arc<Inner<T>>,
}

impl<T> Clone for DataStore<T> {
    fn clone(&self) -> Self {
        DataStore { inner: self.inner.clone() }
    }
}

/// The same store (Kotlin compares stores by identity).
impl<T> PartialEq for DataStore<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

impl<T> fmt::Debug for DataStore<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = self.inner.place.lock().unwrap_or_else(|e| e.into_inner());
        f.debug_struct("DataStore").field("file", &place.as_ref().map(|p| p.path.clone())).finish_non_exhaustive()
    }
}

impl<T> Drop for Inner<T> {
    fn drop(&mut self) {
        // (this thread's flow of it; another thread's is left, holding nothing: its store is gone)
        let id = self.id;
        let _ = FLOWS.try_with(|f| {
            if let Ok(mut f) = f.try_borrow_mut() {
                f.remove(&id);
            }
        });
    }
}

const NESTED_UPDATE_ERROR_MESSAGE: &str = "Calling updateData inside updateData on the same DataStore instance is not \
supported since updates made in the parent updateData call will not be visible to the nested updateData call. See \
https://issuetracker.google.com/issues/241760537 for details.";

impl<T: Clone + PartialEq + Send + Sync + 'static> DataStore<T> {
    pub(crate) fn new(
        serializer: Box<dyn Serializer<T>>,
        corruption_handler: Option<Box<dyn CorruptionHandler<T>>>,
        migrations: Vec<Arc<dyn DataMigration<T>>>,
        produce_file: ProduceFile,
        file_check: Option<FileCheck>,
    ) -> DataStore<T> {
        DataStore {
            inner: Arc::new(Inner {
                id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
                produce_file,
                file_check,
                serializer,
                corruption_handler,
                migrations: Mutex::new(migrations),
                place: Mutex::new(None),
                lock: AsyncLock::default(),
                cache: Mutex::new(CacheCell { state: Cached::Unread, version: 0, waiters: Vec::new() }),
            }),
        }
    }

    /// The latest durably written data, as a flow (DataStore's `data`): the data now — read from the file as it is
    /// first collected —, then each new value written. Collect it (`collect_as_state(initial)` in a composable: see
    /// the guide), or read one snapshot with `data().first().await`; don't keep a cache of it beside the store. The
    /// same flow each time on a thread (a composable's `collect_as_state` keeps collecting it).
    ///
    /// A read that fails throws (a panic, the Kotlin exception: `IOException`, `CorruptionException` without a
    /// corruption handler, `IllegalStateException` for a second store on the file), its object the
    /// [`DataStoreError`]: catch it with the flow's `catch { }` (`data().catch(|emit, e| async move {
    /// emit.emit(Preferences::default()).await })`). Collected again, it reads again.
    ///
    /// Kotlin: `data: Flow<T>`
    pub fn data(&self) -> Flow<T> {
        let id = self.inner.id;
        FLOWS.with(|flows| {
            let mut flows = flows.borrow_mut();
            if let Some(flow) = flows.get(&id).and_then(|f| f.downcast_ref::<Flow<T>>()) {
                return flow.clone();
            }
            let flow = data_flow(Arc::downgrade(&self.inner));
            flows.insert(id, Box::new(flow.clone()));
            flow
        })
    }

    /// The data changed by `transform` as one transaction (DataStore's `updateData`): the data now read (from the
    /// file, if it wasn't yet), `transform` run with it in this coroutine (it may suspend), its result written to
    /// the file — atomically, on a worker thread — unless it is equal to the data, then given here once it is
    /// durable (and the data flow has it). Transactions are serialized: one waits for those before it.
    ///
    /// A failure throws, as Kotlin's (a panic, the Kotlin exception — `IOException`, `CorruptionException`,
    /// `IllegalStateException` —, its object the [`DataStoreError`]); [`try_update_data`](DataStore::try_update_data)
    /// gives it as an error instead. A failed write leaves the data as it was; a panic of the transform (Kotlin's
    /// exception) aborts the transaction and goes on to the caller.
    ///
    /// Kotlin: `updateData(transform: suspend (t: T) -> T): T`
    pub async fn update_data<Fut: Future<Output = T>>(&self, transform: impl FnOnce(T) -> Fut) -> T {
        match self.try_update_data(transform).await {
            Ok(data) => data,
            Err(e) => e.throw(),
        }
    }

    /// [`update_data`](DataStore::update_data), its failure given as an error: [`DataStoreError::Io`] (the file
    /// couldn't be read or written: the data is as it was), [`Corruption`](DataStoreError::Corruption) (the file
    /// can't be read by the serializer, and the store has no corruption handler), or
    /// [`IllegalState`](DataStoreError::IllegalState) (a second store active on the file; a call inside its own
    /// transform, a deadlock otherwise, as DataStore's).
    pub async fn try_update_data<Fut: Future<Output = T>>(
        &self,
        transform: impl FnOnce(T) -> Fut,
    ) -> Result<T, DataStoreError> {
        let id = self.inner.id;
        if UPDATING.with(|u| u.borrow().contains(&id)) {
            return Err(DataStoreError::IllegalState(NESTED_UPDATE_ERROR_MESSAGE.into()));
        }
        let guard = self.inner.lock.lock().await;
        let current = self.read_locked().await?.0;
        let new = Updating { id, future: Box::pin(transform(current.clone())) }.await;
        if new == current {
            return Ok(new);
        }
        let (inner, value) = (self.inner.clone(), new.clone());
        with_background(move || inner.write_and_publish(value, guard)).await?;
        Ok(new)
    }

    /// The data and its version: the cache's, else read (under the lock).
    async fn read(&self) -> Result<(T, u64), DataStoreError> {
        if let Some(read) = self.inner.cached() {
            return Ok(read);
        }
        let _guard = self.inner.lock.lock().await;
        self.read_locked().await
    }

    /// The same, the lock held: the file read on a worker unless the data is cached.
    async fn read_locked(&self) -> Result<(T, u64), DataStoreError> {
        if let Some(read) = self.inner.cached() {
            return Ok(read);
        }
        let inner = self.inner.clone();
        with_background(move || inner.read_and_publish()).await
    }
}

impl<T: Clone + PartialEq + Send + Sync + 'static> Inner<T> {
    /// The cached data and its version, if it has been read.
    fn cached(&self) -> Option<(T, u64)> {
        let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        match &cache.state {
            Cached::Data(v) => Some((v.clone(), cache.version)),
            _ => None,
        }
    }

    /// The state from now on; its collectors woken. Its version.
    fn publish(&self, state: Cached<T>) -> u64 {
        let (waiters, version) = {
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            cache.state = state;
            cache.version += 1;
            (std::mem::take(&mut cache.waiters), cache.version)
        };
        for w in waiters {
            w.wake();
        }
        version
    }

    /// Its file, claimed as it is first needed (DataStore's storage connection, made lazily).
    fn place(&self) -> Result<Arc<Place>, DataStoreError> {
        let mut place = self.place.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = &*place {
            return Ok(p.clone());
        }
        let file = (self.produce_file)();
        if let Some(check) = self.file_check {
            check(&file)?;
        }
        let claimed = Arc::new(Place::claim(file)?);
        *place = Some(claimed.clone());
        Ok(claimed)
    }

    /// (On a worker, the lock held) The file read — its corruption handled, the migrations run —, the outcome
    /// published.
    fn read_and_publish(&self) -> Result<(T, u64), DataStoreError> {
        match self.initial_data() {
            Ok(data) => {
                let version = self.publish(Cached::Data(data.clone()));
                Ok((data, version))
            }
            Err(e) => {
                self.publish(Cached::Failed(e.clone()));
                Err(e)
            }
        }
    }

    fn initial_data(&self) -> Result<T, DataStoreError> {
        let place = self.place()?;
        let mut data = self.read_or_handle_corruption(&place)?;
        let migrations = self.migrations.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if !migrations.is_empty() {
            data = self.migrate(&place, data, &migrations)?;
            self.migrations.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        Ok(data)
    }

    /// The file's data; a corruption replaced by the handler's data (written, once the file is seen corrupted
    /// still), as DataStore's `readDataOrHandleCorruption`. If the handler's data can't be written, the corruption is
    /// the error, the write's failure suppressed in it.
    fn read_or_handle_corruption(&self, place: &Place) -> Result<T, DataStoreError> {
        let ex = match place.read(&*self.serializer) {
            Err(DataStoreError::Corruption(ex)) => ex,
            other => return other,
        };
        let Some(handler) = &self.corruption_handler else {
            return Err(DataStoreError::Corruption(ex));
        };
        let new_data = handler.handle_corruption(&ex)?;
        let replaced = match place.read(&*self.serializer) {
            Ok(data) => Ok(data),
            Err(DataStoreError::Corruption(_)) => place.write(&*self.serializer, &new_data).map(|()| new_data),
            Err(e) => Err(e),
        };
        replaced.map_err(|write_error| {
            let mut ex = ex;
            ex.add_suppressed(&write_error);
            DataStoreError::Corruption(ex)
        })
    }

    /// The migrations run on `data` (DataStore's `DataMigrationInitializer`): each that should, in order, the result
    /// written if it changed; then the clean-ups of those that ran, every one tried, the first failure the error.
    fn migrate(&self, place: &Place, data: T, migrations: &[Arc<dyn DataMigration<T>>]) -> Result<T, DataStoreError> {
        let mut ran = Vec::new();
        let mut migrated = data.clone();
        for m in migrations {
            if m.should_migrate(&migrated)? {
                ran.push(m.clone());
                migrated = m.migrate(migrated)?;
            }
        }
        if migrated != data {
            place.write(&*self.serializer, &migrated)?;
        }
        let mut failure = None;
        for m in ran {
            if let Err(e) = m.clean_up() {
                failure.get_or_insert(e);
            }
        }
        match failure {
            Some(e) => Err(e),
            None => Ok(migrated),
        }
    }

    /// (On a worker) `value` written, published if it was, the transaction's lock let go (after the publication: the
    /// next transaction reads the new data).
    fn write_and_publish(&self, value: T, guard: LockGuard) -> Result<(), DataStoreError> {
        let written = self.place().and_then(|place| place.write(&*self.serializer, &value));
        if written.is_ok() {
            self.publish(Cached::Data(value));
        }
        drop(guard);
        written
    }
}

/// A transform's future, polled with its store marked as updating on this thread (DataStore's nested-update check).
struct Updating<F> {
    id: u64,
    future: Pin<Box<F>>,
}

impl<F: Future> Future for Updating<F> {
    type Output = F::Output;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        struct Unmark;
        impl Drop for Unmark {
            fn drop(&mut self) {
                UPDATING.with(|u| {
                    u.borrow_mut().pop();
                });
            }
        }
        let id = self.id;
        UPDATING.with(|u| u.borrow_mut().push(id));
        let _unmark = Unmark;
        self.future.as_mut().poll(cx)
    }
}

/// The data flow of the store `weak` is: the data now (read if it wasn't, read again if the last read failed), then
/// each new version; a failure thrown. The collector holds the store while it collects.
fn data_flow<T: Clone + PartialEq + Send + Sync + 'static>(weak: Weak<Inner<T>>) -> Flow<T> {
    kompoz_coroutines::flow(move |emit| {
        let weak = weak.clone();
        async move {
            let Some(inner) = weak.upgrade() else { return };
            let store = DataStore { inner };
            let (first, mut seen) = match store.read().await {
                Ok(read) => read,
                Err(e) => e.throw(),
            };
            emit.emit(first).await;
            loop {
                let next = std::future::poll_fn(|cx| {
                    let mut cache = store.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
                    if cache.version == seen {
                        cache.waiters.push(cx.waker().clone());
                        return Poll::Pending;
                    }
                    let version = cache.version;
                    Poll::Ready(match &cache.state {
                        Cached::Data(v) => Ok((v.clone(), version)),
                        Cached::Failed(e) => Err(e.clone()),
                        Cached::Unread => Err(DataStoreError::IllegalState("the store's data was dropped".into())),
                    })
                })
                .await;
                match next {
                    Ok((value, version)) => {
                        seen = version;
                        emit.emit(value).await;
                    }
                    Err(e) => e.throw(),
                }
            }
        }
    })
}
