//! Modes and owners read and changed for real on files of the test's own (a temporary folder, removed after): one
//! file, a folder's tree with its progress and a cancel, links inside left as they are; owners given within what the
//! user may (their own uid and group), refused where it needs root. On Windows (wine here) the read-only attribute
//! and the security descriptor's owner.

use kompoz_file_permissions::*;
use std::future::Future;
use std::path::PathBuf;
use std::task::{Context, Poll, Waker};

/// A temporary folder of the test's, removed as it is dropped (its modes given back first: a locked folder in it
/// would stop the removal).
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("kompoz-file-permissions-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
    fn file(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = unlock_all(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every entry under `dir` made writable again.
fn unlock_all(dir: &std::path::Path) -> std::io::Result<()> {
    let _ = set_read_only(dir, false);
    #[cfg(unix)]
    let _ = set_mode(dir, 0o755);
    if dir.is_dir() && !dir.is_symlink() {
        for e in std::fs::read_dir(dir)? {
            unlock_all(&e?.path())?;
        }
    }
    Ok(())
}

fn block_on<T>(f: impl Future<Output = T>) -> T {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..5000 {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("no answer");
}

#[test]
fn read_only_is_set_and_taken_away() {
    let s = Scratch::new("read-only");
    let f = s.file("a.txt", "a");
    assert!(!permissions_of(&f).unwrap().is_read_only);
    set_read_only(&f, true).unwrap();
    assert!(permissions_of(&f).unwrap().is_read_only);
    assert!(std::fs::metadata(&f).unwrap().permissions().readonly());
    set_read_only(&f, false).unwrap();
    assert!(!permissions_of(&f).unwrap().is_read_only);
    assert_eq!(permissions_of(s.path("none")), Err(PermissionsError::NotFound(s.path("none"))));
    assert_eq!(set_read_only(s.path("none"), true), Err(PermissionsError::NotFound(s.path("none"))));
}

#[cfg(unix)]
#[test]
fn modes_are_read_and_set() {
    let s = Scratch::new("modes");
    let f = s.file("a.sh", "#!/bin/sh\n");
    set_mode(&f, 0o640).unwrap();
    assert_eq!(permissions_of(&f).unwrap().mode, 0o640);
    assert_eq!(mode_to_string(permissions_of(&f).unwrap().mode), "rw-r-----");
    set_mode(&f, 0o100755).unwrap();
    assert_eq!(permissions_of(&f).unwrap().mode, 0o755, "the file type's bits aren't a mode's");
    set_read_only(&f, true).unwrap();
    assert_eq!(permissions_of(&f).unwrap().mode, 0o555, "every write bit taken away");
    set_read_only(&f, false).unwrap();
    assert_eq!(permissions_of(&f).unwrap().mode, 0o755, "the owner's given back");
    assert!(is_permissions_available(PermissionsFeature::Mode));
}

#[cfg(unix)]
#[test]
fn owners_are_read_with_their_names_and_given_within_the_users_rights() {
    use std::os::unix::fs::MetadataExt;
    let s = Scratch::new("owners");
    let f = s.file("a.txt", "a");
    let meta = std::fs::metadata(&f).unwrap();
    let (uid, gid) = (meta.uid(), meta.gid());
    let p = permissions_of(&f).unwrap();
    assert_eq!((p.user_id, p.group_id), (Some(uid), Some(gid)));
    let owner = owner_of(&f).unwrap();
    assert_eq!((owner.user_id, owner.group_id), (Some(uid), Some(gid)));
    assert_eq!(owner.user, user_name(uid));
    assert_eq!(owner.group, group_name(gid));
    assert_eq!((owner.user_sid, owner.group_sid), (None, None));
    assert_eq!(user_name(0).as_deref(), Some("root"));
    assert_eq!(user_id("root"), Some(0));
    assert_eq!(user_id("kompoz-no-such-user"), None);
    assert_eq!(group_id("kompoz-no-such-group"), None);
    if let Some(name) = &owner.user {
        assert_eq!(user_id(name), Some(uid), "a name and its id");
    }
    // (the user's own: always allowed)
    set_owner(&f, Some(Account::Id(uid)), Some(Account::Id(gid))).unwrap();
    if let Some(group) = &owner.group {
        set_owner(&f, None, Some(Account::Name(group.clone()))).unwrap();
    }
    assert_eq!(
        set_owner(&f, Some(Account::Name("kompoz-no-such-user".into())), None),
        Err(PermissionsError::NoSuchUser("kompoz-no-such-user".into()))
    );
    assert_eq!(
        set_owner(&f, None, Some(Account::Name("kompoz-no-such-group".into()))),
        Err(PermissionsError::NoSuchGroup("kompoz-no-such-group".into()))
    );
    if uid != 0 {
        assert_eq!(set_owner(&f, Some(Account::Id(0)), None), Err(PermissionsError::PermissionDenied(f.clone())));
    }
    assert_eq!(
        set_owner(s.path("none"), Some(Account::Id(uid)), None),
        Err(PermissionsError::NotFound(s.path("none")))
    );
}

#[cfg(unix)]
#[test]
fn a_folders_tree_is_changed_with_its_progress_links_left_as_they_are() {
    use std::os::unix::fs::MetadataExt;
    let s = Scratch::new("tree");
    let outside = s.file("outside.txt", "o");
    set_mode(&outside, 0o600).unwrap();
    let top = s.path("top");
    for rel in ["top/a.txt", "top/run.sh", "top/sub/b.txt", "top/sub/deeper/c.txt"] {
        let f = s.file(rel, "x");
        set_mode(&f, 0o600).unwrap();
    }
    set_mode(s.path("top/run.sh"), 0o700).unwrap();
    std::os::unix::fs::symlink(&outside, s.path("top/sub/to-outside")).unwrap();
    for dir in ["top", "top/sub", "top/sub/deeper"] {
        set_mode(s.path(dir), 0o700).unwrap();
    }
    let mut told = Vec::new();
    let change = PermissionChange().with_mode(ModeEdit::parse("go+rX").unwrap()).with_recursive(true);
    let report = block_on(change_permissions(&top, change, |p| {
        told.push((p.done, p.total));
        true
    }))
    .unwrap();
    assert_eq!(report.failures, []);
    assert!(!report.cancelled);
    assert_eq!(report.changed, 8, "3 folders, 4 files, the link (its owner left, nothing to do)");
    let mode = |rel: &str| permissions_of(s.path(rel)).unwrap().mode;
    assert_eq!((mode("top"), mode("top/sub"), mode("top/sub/deeper")), (0o755, 0o755, 0o755));
    assert_eq!((mode("top/a.txt"), mode("top/sub/deeper/c.txt")), (0o644, 0o644));
    assert_eq!(mode("top/run.sh"), 0o755, "X: a program executes");
    assert_eq!(mode("outside.txt"), 0o600, "a link's target isn't changed");
    assert_eq!(told.last(), Some(&(8, 8)), "the end is told");
    assert!(told.windows(2).all(|w| w[0].0 < w[1].0), "the latest as they come");

    // Files and folders with edits of their own; the folder alone where it isn't recursive.
    let change = PermissionChange().with_file_mode(ModeEdit::set(0o600)).with_folder_mode(ModeEdit::set(0o711));
    let report = block_on(change_permissions(&top, change.clone(), |_| true)).unwrap();
    assert_eq!((report.changed, mode("top"), mode("top/sub")), (1, 0o711, 0o755));
    let report = block_on(change_permissions(&top, change.with_recursive(true), |_| true)).unwrap();
    assert_eq!(report.changed, 8);
    assert_eq!((mode("top/sub"), mode("top/a.txt"), mode("top/run.sh")), (0o711, 0o600, 0o600));

    // The owner given to the tree (the user's own), the link's own changed, not its target's.
    let me = std::fs::metadata(&top).unwrap();
    let change =
        PermissionChange().with_user(Account::Id(me.uid())).with_group(Account::Id(me.gid())).with_recursive(true);
    let report = block_on(change_permissions(&top, change, |_| true)).unwrap();
    assert_eq!((report.changed, report.failures.len()), (8, 0));
    if me.uid() != 0 {
        let report = block_on(change_permissions(
            &top,
            PermissionChange().with_user(Account::Id(0)).with_recursive(true),
            |_| true,
        ))
        .unwrap();
        assert_eq!(report.changed, 0);
        assert_eq!(report.failures.len(), 8, "each refused, all tried");
        assert_eq!(report.failures[0].error, PermissionsError::PermissionDenied(top.clone()));
    }
}

#[cfg(unix)]
#[test]
fn a_change_stops_when_its_progress_says_so() {
    let s = Scratch::new("cancel");
    // (enough entries that the change is still going when its first progress is told)
    for i in 0..5000 {
        s.file(&format!("top/f{i:04}.txt"), "x");
    }
    let mut calls = 0;
    let change = PermissionChange().with_mode(ModeEdit::set(0o600)).with_recursive(true);
    let report = block_on(change_permissions(s.path("top"), change, |_| {
        calls += 1;
        false
    }))
    .unwrap();
    assert!(report.cancelled);
    assert_eq!(calls, 1, "told until it said stop");
    assert!(report.changed < 5001, "stopped before the end ({} changed)", report.changed);
}

#[test]
fn a_single_files_error_is_the_calls() {
    let s = Scratch::new("errors");
    let change = PermissionChange().with_mode(ModeEdit::set(0o600));
    assert_eq!(
        block_on(change_permissions(s.path("none"), change, |_| true)),
        Err(PermissionsError::NotFound(s.path("none")))
    );
    let report = block_on(change_permissions(s.file("a", "a"), PermissionChange(), |_| true)).unwrap();
    assert_eq!((report.changed, report.failures.len()), (1, 0), "nothing to change is done");
}

#[cfg(windows)]
#[test]
fn windows_modes_are_the_read_only_attribute_and_its_owner_the_descriptors() {
    let s = Scratch::new("windows");
    let f = s.file("a.txt", "a");
    assert!(!is_permissions_available(PermissionsFeature::Mode));
    assert!(is_permissions_available(PermissionsFeature::ReadOnly));
    assert_eq!(
        permissions_of(&f).unwrap(),
        FilePermissions { mode: 0o666, is_read_only: false, user_id: None, group_id: None }
    );
    assert_eq!(permissions_of(&s.0).unwrap().mode, 0o777);
    set_mode(&f, 0o444).unwrap();
    assert_eq!(
        permissions_of(&f).unwrap(),
        FilePermissions { mode: 0o444, is_read_only: true, user_id: None, group_id: None }
    );
    set_mode(&f, 0o644).unwrap();
    assert!(!permissions_of(&f).unwrap().is_read_only);
    // (a tree's edit changes the attribute by the owner's write bit)
    let report = block_on(change_permissions(
        &s.0,
        PermissionChange().with_mode(ModeEdit::parse("a-w").unwrap()).with_recursive(true),
        |_| true,
    ))
    .unwrap();
    assert_eq!(report.failures, []);
    assert!(permissions_of(&f).unwrap().is_read_only);
    set_read_only(&f, false).unwrap();
    let owner = owner_of(&f).unwrap();
    assert!(owner.user_sid.as_deref().is_some_and(|s| s.starts_with("S-1-")), "{owner:?}");
    assert_eq!((owner.user_id, owner.group_id), (None, None));
    assert_eq!(set_owner(&f, Some(Account::Id(1000)), None), Err(PermissionsError::Unsupported), "no uids on Windows");
    assert_eq!(
        set_owner(&f, Some(Account::Name("kompoz-no-such-user".into())), None),
        Err(PermissionsError::NoSuchUser("kompoz-no-such-user".into()))
    );
    assert_eq!(user_name(0), None);
}
