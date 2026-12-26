//! What goes wrong: DataStore's `IOException` and `CorruptionException` (a subclass of it), and the
//! `IllegalStateException`s of its rules (two stores on one file, an update inside an update).

use std::fmt;
use std::rc::Rc;

/// The file's content couldn't be read as the serializer's data: unparseable, of another format (DataStore's
/// `CorruptionException`, an `IOException`). What a [`Serializer`](crate::Serializer) gives for bytes it can't read;
/// a store's corruption handler ([`ReplaceFileCorruptionHandler`](crate::ReplaceFileCorruptionHandler)) replaces
/// the file's data on it. A transient failure of the disk or a permission is no corruption: an
/// [`Io`](DataStoreError::Io) error.
///
/// Kotlin: `CorruptionException(message: String, cause: Throwable? = null)`
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CorruptionException {
    message: String,
    cause: Option<String>,
    suppressed: Vec<String>,
}

impl CorruptionException {
    /// A corruption said in `message`, `cause` what found it (a parser's error), if anything.
    pub fn new(message: impl Into<String>, cause: Option<String>) -> CorruptionException {
        CorruptionException { message: message.into(), cause, suppressed: Vec::new() }
    }

    /// What it says.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// What found it (a parser's error), in words.
    pub fn cause(&self) -> Option<&str> {
        self.cause.as_deref()
    }

    /// What failed as the corruption was handled (Kotlin's suppressed exceptions: the handler's data couldn't be
    /// written), in words: the corruption itself is the error then, as DataStore's is.
    pub fn suppressed(&self) -> &[String] {
        &self.suppressed
    }

    pub(crate) fn add_suppressed(&mut self, e: &DataStoreError) {
        self.suppressed.push(e.to_string());
    }
}

impl fmt::Display for CorruptionException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(cause) = &self.cause {
            write!(f, " ({cause})")?;
        }
        for s in &self.suppressed {
            write!(f, "; suppressed: {s}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CorruptionException {}

/// Why a store couldn't read or write its data: what DataStore throws, as a value. [`DataStore::update_data`]
/// gives it; the [`data`](crate::DataStore::data) flow throws it as the Kotlin exception it is (`IOException`,
/// `CorruptionException`, `IllegalStateException`: a Kotlin `catch`, the flow's `catch { }`, and
/// `kompoz_runtime::kt::catching_async`'s `Throwable::downcast::<DataStoreError>()` take it).
///
/// [`DataStore::update_data`]: crate::DataStore::update_data
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DataStoreError {
    /// Reading or writing the file failed (Kotlin's `IOException`): the disk, a permission, a directory that can't be
    /// made. The file, and what the system said.
    Io { message: String, kind: std::io::ErrorKind },
    /// The file's content isn't the serializer's data (Kotlin's `CorruptionException`), and no handler replaced it.
    Corruption(CorruptionException),
    /// One of DataStore's rules broken (Kotlin's `IllegalStateException`): two stores active on one file,
    /// `updateData` called inside an `updateData` of the same store, a preferences file without its extension.
    IllegalState(String),
}

impl DataStoreError {
    /// An I/O error of `what` (the file, the step), as the system said it.
    pub fn io(what: &str, e: &std::io::Error) -> DataStoreError {
        DataStoreError::Io { message: format!("{what}: {e}"), kind: e.kind() }
    }

    /// Whether it is a corruption ([`Corruption`](DataStoreError::Corruption); Kotlin's `is CorruptionException`).
    pub fn is_corruption(&self) -> bool {
        matches!(self, DataStoreError::Corruption(_))
    }

    /// Whether it is an `IOException` in Kotlin's terms: an I/O error or a corruption (Kotlin's `is IOException`, what
    /// DataStore's samples catch).
    pub fn is_io_exception(&self) -> bool {
        !matches!(self, DataStoreError::IllegalState(_))
    }

    /// Its Kotlin exception's class.
    pub fn kotlin_class(&self) -> &'static str {
        match self {
            DataStoreError::Io { .. } => "IOException",
            DataStoreError::Corruption(_) => "CorruptionException",
            DataStoreError::IllegalState(_) => "IllegalStateException",
        }
    }

    /// Thrown as its Kotlin exception (a panic the Kotlin syntax's `catch`, a flow's `catch { }` and
    /// `kompoz_runtime::kt::catching` take back as it, this error its object): what the data flow does with it.
    pub fn throw(self) -> ! {
        let base = match self {
            DataStoreError::IllegalState(_) => "IllegalStateException",
            _ => "IOException",
        };
        let class = self.kotlin_class();
        let message = self.to_string();
        kompoz_runtime::kt::throw(kompoz_runtime::kt::Throwable::of_object(
            class,
            base,
            Some(message),
            None,
            Rc::new(self),
        ))
    }
}

impl fmt::Display for DataStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataStoreError::Io { message, .. } => f.write_str(message),
            DataStoreError::Corruption(c) => c.fmt(f),
            DataStoreError::IllegalState(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for DataStoreError {}

impl From<CorruptionException> for DataStoreError {
    fn from(c: CorruptionException) -> DataStoreError {
        DataStoreError::Corruption(c)
    }
}
