//! What a store is made of besides its file: its [`Serializer`] (the format), its corruption handler, its migrations.

use crate::{CorruptionException, DataStoreError};
use std::io::{Read, Write};
use std::sync::Arc;

/// The format a typed store keeps its data in (DataStore's `Serializer<T>`): the data when there is no file, and the
/// data read from and written to the file's bytes. Its calls are made on a worker thread (Kotlin's `Dispatchers.IO`),
/// never the UI thread, one at a time for a store; they may block. `T` must be immutable as DataStore's: a value
/// handed out is never changed in place (Rust's ownership keeps it so).
///
/// Bytes it can't read are a [`CorruptionException`] (what the store's corruption handler replaces); a failure of the
/// stream itself an [`Io`](DataStoreError::Io) error.
pub trait Serializer<T>: Send + Sync + 'static {
    /// The data when there is no file (Kotlin's `defaultValue`).
    fn default_value(&self) -> T;

    /// The data the file's bytes are (Kotlin's `readFrom(input)`); a corruption if they aren't the format's.
    fn read_from(&self, input: &mut dyn Read) -> Result<T, DataStoreError>;

    /// `t` written as the format's bytes (Kotlin's `writeTo(t, output)`); the store makes the write atomic (a scratch
    /// file synced, then renamed over the file).
    fn write_to(&self, t: &T, output: &mut dyn Write) -> Result<(), DataStoreError>;
}

/// What recovers a store from a corrupted file (DataStore's `CorruptionHandler<T>`): the data to write in its place,
/// or an error (the read then fails with it). Called on the store's worker; it must not use the store (a deadlock, as
/// DataStore says).
pub trait CorruptionHandler<T>: Send + Sync {
    /// The data to replace the corrupted file's with (Kotlin's `handleCorruption(ex)`).
    fn handle_corruption(&self, ex: &CorruptionException) -> Result<T, DataStoreError>;
}

/// A corruption handler that replaces the file's data with what `produce_new_data` gives (DataStore's
/// `ReplaceFileCorruptionHandler`): the corruption is swallowed once the new data is written (a good place to log
/// it); if writing it fails, the corruption is the error, the write's failure suppressed in it. Clones are the same
/// handler.
pub struct ReplaceFileCorruptionHandler<T> {
    produce_new_data: Arc<dyn Fn(&CorruptionException) -> T + Send + Sync>,
}

impl<T> ReplaceFileCorruptionHandler<T> {
    /// A handler giving `produce_new_data`'s data for a corrupted file (`ReplaceFileCorruptionHandler {
    /// emptyPreferences() }`).
    ///
    /// Kotlin: `ReplaceFileCorruptionHandler(produceNewData: (CorruptionException) -> T)`
    pub fn new(produce_new_data: impl Fn(&CorruptionException) -> T + Send + Sync + 'static) -> Self {
        ReplaceFileCorruptionHandler { produce_new_data: Arc::new(produce_new_data) }
    }
}

impl<T> Clone for ReplaceFileCorruptionHandler<T> {
    fn clone(&self) -> Self {
        ReplaceFileCorruptionHandler { produce_new_data: self.produce_new_data.clone() }
    }
}

impl<T> CorruptionHandler<T> for ReplaceFileCorruptionHandler<T> {
    fn handle_corruption(&self, ex: &CorruptionException) -> Result<T, DataStoreError> {
        Ok((self.produce_new_data)(ex))
    }
}

impl<T> std::fmt::Debug for ReplaceFileCorruptionHandler<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReplaceFileCorruptionHandler")
    }
}

/// A change of the stored data's shape done once, before the store gives its data (DataStore's `DataMigration<T>`):
/// an old format's keys renamed, the settings of another file moved in. A store runs its migrations as it first
/// reads its file — each whose [`should_migrate`](DataMigration::should_migrate) says so, in order, the data written
/// if they changed it —, then every [`clean_up`](DataMigration::clean_up) of those that ran (the old data deleted).
/// A failure fails that read; the migrations run again on the next one (each may run more than once: a migration
/// must take data it already migrated). Called on the store's worker thread; they may block.
pub trait DataMigration<T>: Send + Sync {
    /// Whether the data needs this migration (Kotlin's `shouldMigrate(currentData)`): false once it is done.
    fn should_migrate(&self, current_data: &T) -> Result<bool, DataStoreError>;

    /// The data migrated (Kotlin's `migrate(currentData)`).
    fn migrate(&self, current_data: T) -> Result<T, DataStoreError>;

    /// What the migration leaves behind removed, once every migration's data is written (Kotlin's `cleanUp()`).
    fn clean_up(&self) -> Result<(), DataStoreError>;
}
