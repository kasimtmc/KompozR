//! A change of modes and owners, of one file or of a folder's whole tree ([`change_permissions`]): on a worker
//! thread, its progress told on the coroutine's, cancelled when the progress's callback says so.

use crate::{Account, ModeEdit, PermissionsError};
use kompoz_runtime::KotlinProperties;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Waker;

/// What [`change_permissions`] changes: the mode of files and of folders (each its own edit: `a+rX` for both, or
/// `644` for files and `755` for folders, as a file manager's "apply to enclosed files" does), the owner and the
/// group, and whether a folder's tree is changed (its own entries, theirs, and so on) or the folder alone.
///
/// Kotlin: `PermissionChange()`, changed as `PermissionChange().withMode(ModeEdit.parse("a+rX").getOrThrow())`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, KotlinProperties)]
pub struct PermissionChange {
    /// The edit of files' modes (and of anything not a folder).
    pub files: ModeEdit,
    /// The edit of folders' modes.
    pub folders: ModeEdit,
    /// The owner given, if any.
    pub user: Option<Account>,
    /// The group given, if any.
    pub group: Option<Account>,
    /// Whether a folder's whole tree is changed, not the folder alone.
    pub recursive: bool,
}

/// [`PermissionChange::default`] as Kotlin writes it: `PermissionChange()`, nothing changed.
#[allow(non_snake_case)]
pub fn PermissionChange() -> PermissionChange {
    PermissionChange::default()
}

impl PermissionChange {
    /// This change with `edit` for files and folders alike.
    pub fn with_mode(self, edit: ModeEdit) -> PermissionChange {
        PermissionChange { files: edit.clone(), folders: edit, ..self }
    }

    /// This change with [`PermissionChange::files`] set.
    pub fn with_file_mode(self, files: ModeEdit) -> PermissionChange {
        PermissionChange { files, ..self }
    }

    /// This change with [`PermissionChange::folders`] set.
    pub fn with_folder_mode(self, folders: ModeEdit) -> PermissionChange {
        PermissionChange { folders, ..self }
    }

    /// This change with [`PermissionChange::user`] set.
    pub fn with_user(self, user: Account) -> PermissionChange {
        PermissionChange { user: Some(user), ..self }
    }

    /// This change with [`PermissionChange::group`] set.
    pub fn with_group(self, group: Account) -> PermissionChange {
        PermissionChange { group: Some(group), ..self }
    }

    /// This change with [`PermissionChange::recursive`] set.
    pub fn with_recursive(self, recursive: bool) -> PermissionChange {
        PermissionChange { recursive, ..self }
    }
}

/// How far [`change_permissions`] is: `done` of `total` entries, `path` the last one changed.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct ChangeProgress {
    pub done: u64,
    pub total: u64,
    pub path: PathBuf,
}

/// An entry [`change_permissions`] couldn't change, and why.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct ChangeFailure {
    pub path: PathBuf,
    pub error: PermissionsError,
}

/// What [`change_permissions`] did.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, KotlinProperties)]
pub struct ChangeReport {
    /// How many entries were changed (all asked of them).
    pub changed: u64,
    /// Those that couldn't be, each with why (the others were changed still, as `chmod -R` goes on).
    pub failures: Vec<ChangeFailure>,
    /// Whether the progress's callback stopped it before the end (what was changed until then stays so).
    pub cancelled: bool,
}

/// An entry of the tree: its path, whether it is a folder, whether it is a symbolic link (not followed below the top).
struct Entry {
    path: PathBuf,
    is_folder: bool,
    is_link: bool,
}

/// The entries `change` is applied to: `top` (followed where it is a link), then, where recursive, its folder's tree
/// (folders before what they hold; links not followed).
fn entries(top: &Path, recursive: bool) -> Result<Vec<Entry>, PermissionsError> {
    let meta = std::fs::metadata(top).map_err(|e| PermissionsError::of_io(&e, top))?;
    let mut out = vec![Entry { path: top.to_path_buf(), is_folder: meta.is_dir(), is_link: false }];
    if !(recursive && meta.is_dir()) {
        return Ok(out);
    }
    let mut next = 0;
    while next < out.len() {
        if out[next].is_folder && !out[next].is_link {
            // (a folder that can't be read is changed itself still; what is in it isn't seen)
            if let Ok(read) = std::fs::read_dir(&out[next].path) {
                let mut found: Vec<Entry> = read
                    .flatten()
                    .map(|e| {
                        let kind = e.file_type().ok();
                        Entry {
                            path: e.path(),
                            is_folder: kind.is_some_and(|k| k.is_dir()),
                            is_link: kind.is_some_and(|k| k.is_symlink()),
                        }
                    })
                    .collect();
                found.sort_by(|a, b| a.path.cmp(&b.path));
                out.extend(found);
            }
        }
        next += 1;
    }
    Ok(out)
}

/// `change` applied to one entry.
fn apply(entry: &Entry, change: &PermissionChange, owner: &Owner) -> Result<(), PermissionsError> {
    let edit = if entry.is_folder { &change.folders } else { &change.files };
    // (a link's own mode has no meaning: chmod -R leaves links as they are; its owner is its own, lchown's)
    if !edit.is_unchanged() && !entry.is_link {
        let meta = std::fs::metadata(&entry.path).map_err(|e| PermissionsError::of_io(&e, &entry.path))?;
        #[cfg(unix)]
        let mode = std::os::unix::fs::MetadataExt::mode(&meta);
        #[cfg(not(unix))]
        let mode = crate::permissions_of_metadata(&meta).mode;
        let new = edit.apply(mode, entry.is_folder) & 0o7777;
        if new != mode & 0o7777 {
            crate::set_mode(&entry.path, new)?;
        }
    }
    match owner {
        Owner::Keep => Ok(()),
        #[cfg(all(unix, not(target_os = "android")))]
        Owner::Ids(uid, gid) => crate::unix::chown(&entry.path, *uid, *gid, !entry.is_link),
        #[cfg(not(all(unix, not(target_os = "android"))))]
        Owner::Accounts => {
            if entry.is_link {
                return Ok(());
            }
            crate::set_owner(&entry.path, change.user.clone(), change.group.clone())
        }
    }
}

/// The owner a change gives, its names looked up once.
enum Owner {
    Keep,
    #[cfg(all(unix, not(target_os = "android")))]
    Ids(Option<u32>, Option<u32>),
    #[cfg(not(all(unix, not(target_os = "android"))))]
    Accounts,
}

/// The change done on the worker thread: `tell` given each entry's progress, `stop` asked between entries.
fn run(
    top: &Path,
    change: &PermissionChange,
    tell: &dyn Fn(ChangeProgress),
    stop: &AtomicBool,
) -> Result<ChangeReport, PermissionsError> {
    let owner = if change.user.is_none() && change.group.is_none() {
        Owner::Keep
    } else {
        #[cfg(all(unix, not(target_os = "android")))]
        {
            let (uid, gid) = crate::resolve_accounts(change.user.as_ref(), change.group.as_ref())?;
            Owner::Ids(uid, gid)
        }
        #[cfg(not(all(unix, not(target_os = "android"))))]
        {
            Owner::Accounts
        }
    };
    let all = entries(top, change.recursive)?;
    let total = all.len() as u64;
    let mut report = ChangeReport::default();
    for (i, entry) in all.iter().enumerate() {
        if stop.load(Ordering::Acquire) {
            report.cancelled = true;
            break;
        }
        match apply(entry, change, &owner) {
            Ok(()) => report.changed += 1,
            // (the top itself: its error is the call's, as a single change's is)
            Err(error) if i == 0 && total == 1 => return Err(error),
            Err(error) => report.failures.push(ChangeFailure { path: entry.path.clone(), error }),
        }
        tell(ChangeProgress { done: i as u64 + 1, total, path: entry.path.clone() });
    }
    Ok(report)
}

#[derive(Default)]
struct ProgressSlot {
    latest: Option<ChangeProgress>,
    waker: Option<Waker>,
}

/// Changes the modes and owners of the file or folder at `path` as `change` says — a folder's whole tree where it
/// is recursive (the top followed where it is a link; links inside not followed: their targets keep their modes,
/// the links themselves are given the owner) — on a worker thread; `on_progress` told on the coroutine's thread how
/// far it is (the latest as they come: not every entry is told), the change stopped where it gives `false`. An
/// entry that can't be changed is in the report's failures and the others are changed still; a single file's error
/// is the call's. Nothing to change is done at once.
///
/// ```text
/// val report = changePermissions(folder, PermissionChange().withMode(ModeEdit.parse("go-w").getOrThrow()).withRecursive(true)) {
///     progress = it.done.toFloat() / it.total
///     !cancelled
/// }.getOrThrow()
/// ```
///
/// Kotlin: `changePermissions(path: String, change: PermissionChange, onProgress: (ChangeProgress) -> Boolean): Result<ChangeReport>`
pub async fn change_permissions(
    path: impl Into<PathBuf>,
    change: PermissionChange,
    mut on_progress: impl FnMut(ChangeProgress) -> bool,
) -> Result<ChangeReport, PermissionsError> {
    if cfg!(not(any(unix, windows))) {
        return Err(PermissionsError::Unsupported);
    }
    let path: PathBuf = path.into();
    let slot = Arc::new(Mutex::new(ProgressSlot::default()));
    let stop = Arc::new(AtomicBool::new(false));
    let (theirs, their_stop) = (slot.clone(), stop.clone());
    let mut job = kompoz_coroutines::with_background(move || {
        let tell = |progress: ChangeProgress| {
            let waker = {
                let mut s = theirs.lock().unwrap_or_else(|e| e.into_inner());
                s.latest = Some(progress);
                s.waker.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        };
        run(&path, &change, &tell, &their_stop)
    });
    let mut tell = |cx: Option<&std::task::Context<'_>>| {
        let latest = {
            let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cx) = cx {
                s.waker = Some(cx.waker().clone());
            }
            s.latest.take()
        };
        if let Some(progress) = latest
            && !stop.load(Ordering::Acquire)
            && !on_progress(progress)
        {
            stop.store(true, Ordering::Release);
        }
    };
    std::future::poll_fn(|cx| {
        tell(Some(cx));
        match std::future::Future::poll(std::pin::Pin::new(&mut job), cx) {
            std::task::Poll::Ready(done) => {
                tell(None);
                std::task::Poll::Ready(done)
            }
            std::task::Poll::Pending => std::task::Poll::Pending,
        }
    })
    .await
}
