//! (stage 21) The trash on Android: KompozTrash (a Kotlin object of this crate's `android/` module) works MediaStore's
//! trash, Android 11's and later (API 30): a media file found by its path (`MediaStore.Files`, `DATA`), put in the
//! trash (`IS_TRASHED` set directly for the app's own files, `MediaStore.createTrashRequest` — the system asking the
//! user — for another app's), what the trash holds listed (`QUERY_ARG_MATCH_TRASHED`; each item's place from its
//! `DATA` without the `.trashed-<time>-` MediaStore put before its name, when it was put there thirty days before
//! its `DATE_EXPIRES`, its `SIZE`), restored (`createTrashRequest` with `false`) and deleted for good
//! (`createDeleteRequest`). How the lists and answers cross JNI is plain Rust, tested on every host.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::{TrashError, TrashItem};
use std::path::{Path, PathBuf};

/// KompozTrash's texts per item: its URI, its file's path in the trash (MediaStore's `DATA`), when MediaStore will
/// delete it (`DATE_EXPIRES`, seconds since 1970; or empty), its size (or empty).
pub const ITEM_FIELDS: usize = 4;

/// MediaStore's trash keeps an item this long before it deletes it (`DATE_EXPIRES` minus it: when it was put there).
pub const KEPT_MILLIS: i64 = 30 * 24 * 60 * 60 * 1000;

/// KompozTrash's list (per item [`ITEM_FIELDS`] texts, each ended by a NUL): each one's name and place as they were
/// (its file's name without MediaStore's `.trashed-<time>-`), when it was put there ([`KEPT_MILLIS`] before it goes).
pub fn decode_items(bytes: &[u8]) -> Vec<TrashItem> {
    let text = String::from_utf8_lossy(bytes);
    let fields: Vec<&str> = text.split('\0').collect();
    fields
        .as_chunks::<ITEM_FIELDS>()
        .0
        .iter()
        .map(|f| {
            let file = Path::new(f[1]);
            let name = original_name(&file.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()).to_string();
            TrashItem {
                id: f[0].to_string(),
                original_path: file.parent().filter(|_| !name.is_empty()).map(|p| p.join(&name)),
                name,
                deleted_at: f[2].parse::<i64>().ok().map(|s| s * 1000 - KEPT_MILLIS),
                size: f[3].parse().ok(),
                is_directory: false,
            }
        })
        .collect()
}

/// A trashed file's name as it was: MediaStore names it `.trashed-<when it goes>-<its name>` while in the trash.
pub fn original_name(trashed: &str) -> &str {
    let Some(rest) = trashed.strip_prefix(".trashed-") else { return trashed };
    match rest.split_once('-') {
        Some((digits, name)) if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => trashed,
    }
}

/// KompozTrash's answer (UTF-8): `ok`; `cancelled` (the user said no); `unsupported`; `no trash`, `not found` or
/// `no such item`, then a NUL and the path or URI; else what failed.
pub fn answer_of(text: &str) -> Result<(), TrashError> {
    let (word, about) = text.split_once('\0').unwrap_or((text, ""));
    match word {
        "ok" => Ok(()),
        "cancelled" => Err(TrashError::Cancelled),
        "no trash" => Err(TrashError::NoTrash(PathBuf::from(about))),
        "not found" => Err(TrashError::NotFound(PathBuf::from(about))),
        "no such item" => Err(TrashError::NoSuchItem(about.to_string())),
        "unsupported" => Err(TrashError::Unsupported),
        why => Err(TrashError::Failed(why.to_string())),
    }
}

/// Texts joined for KompozTrash, each ended by a NUL.
pub fn joined<S: AsRef<str>>(texts: &[S]) -> Vec<u8> {
    let mut out = Vec::new();
    for t in texts {
        out.extend_from_slice(t.as_ref().as_bytes());
        out.push(0);
    }
    out
}

#[cfg(target_os = "android")]
pub(crate) use java::load;

#[cfg(target_os = "android")]
mod java {
    use super::{answer_of, decode_items, joined};
    use crate::{TrashBackend, TrashError, TrashFeature, TrashItem};
    use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
    use kompoz_platform_sys::android::{log_error, ndk::api_level, thread_env};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, OnceLock};

    struct Java {
        class: Global,
        trash: MethodId,
        items: MethodId,
        restore: MethodId,
        delete: MethodId,
        empty: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped).
    unsafe impl Send for Java {}
    // SAFETY: as above; its method ids are plain identifiers.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();

    /// KompozTrash found (JNI_OnLoad, where the app's classes are); the backend set as the process's.
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/trash/KompozTrash")?;
            Some(Java {
                trash: env.static_method(&class, c"moveToTrash", c"([B)[B")?,
                items: env.static_method(&class, c"items", c"()[B")?,
                restore: env.static_method(&class, c"restore", c"([B)[B")?,
                delete: env.static_method(&class, c"delete", c"([B)[B")?,
                empty: env.static_method(&class, c"empty", c"()[B")?,
                class: env.new_global(class.object())?,
            })
        })();
        let Some(java) = found else {
            log_error("kompoz: KompozTrash isn't there: no trash");
            return;
        };
        let _ = JAVA.set(java);
        crate::set_trash_backend(Some(Arc::new(MediaStoreTrash)));
    }

    /// A static method of KompozTrash taking byte arrays, its answer's bytes.
    fn call_bytes(method: impl Fn(&Java) -> MethodId, args: &[&[u8]]) -> Option<Vec<u8>> {
        let env = thread_env()?;
        let java = JAVA.get()?;
        let arrays: Vec<_> = args.iter().map(|a| env.new_bytes(a)).collect::<Option<_>>()?;
        let values: Vec<jvalue> = arrays.iter().map(|a| jvalue::from(a.object())).collect();
        let answer = env.call_static_object(java.class.object(), method(java), &values)?;
        env.bytes(answer.object())
    }

    fn answer(bytes: Option<Vec<u8>>) -> Result<(), TrashError> {
        let bytes = bytes.ok_or_else(|| TrashError::Failed("MediaStore didn't answer".into()))?;
        answer_of(&String::from_utf8_lossy(&bytes))
    }

    /// MediaStore's trash: Android 11's and later.
    fn there() -> Result<(), TrashError> {
        if api_level() >= 30 { Ok(()) } else { Err(TrashError::Unsupported) }
    }

    struct MediaStoreTrash;

    impl TrashBackend for MediaStoreTrash {
        fn is_available(&self, feature: TrashFeature) -> bool {
            // (it restores an item to its own place only)
            there().is_ok() && feature != TrashFeature::RestoreTo
        }

        fn move_to_trash(&self, paths: &[PathBuf]) -> Result<(), TrashError> {
            there()?;
            let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            answer(call_bytes(|j| j.trash, &[&joined(&paths)]))
        }

        fn items(&self) -> Result<Vec<TrashItem>, TrashError> {
            there()?;
            let bytes =
                call_bytes(|j| j.items, &[]).ok_or_else(|| TrashError::Failed("MediaStore didn't answer".into()))?;
            Ok(crate::latest_first(decode_items(&bytes)))
        }

        fn restore(&self, item: &TrashItem, to: Option<&Path>) -> Result<PathBuf, TrashError> {
            there()?;
            if to.is_some() {
                return Err(TrashError::Unsupported);
            }
            if let Some(place) = item.original_path.as_deref()
                && std::fs::symlink_metadata(place).is_ok()
            {
                return Err(TrashError::AlreadyExists(place.to_path_buf()));
            }
            answer(call_bytes(|j| j.restore, &[&joined(&[&item.id])]))?;
            item.original_path.clone().ok_or_else(|| TrashError::Failed("restored, its place unknown".into()))
        }

        fn delete_permanently(&self, items: &[TrashItem]) -> Result<(), TrashError> {
            there()?;
            let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
            answer(call_bytes(|j| j.delete, &[&joined(&ids)]))
        }

        fn empty(&self) -> Result<(), TrashError> {
            there()?;
            answer(call_bytes(|j| j.empty, &[]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mediastores_trash_crosses_jni_as_texts() {
        let bytes = joined(&[
            "content://media/external/images/media/12",
            "/storage/emulated/0/DCIM/.trashed-1769592000-kedi.jpg",
            "1769592000",
            "2048",
            "content://media/external/audio/media/7",
            "/storage/emulated/0/Music/şarkı.mp3",
            "",
            "",
        ]);
        let items = decode_items(&bytes);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "kedi.jpg");
        assert_eq!(items[0].original_path.as_deref(), Some(Path::new("/storage/emulated/0/DCIM/kedi.jpg")));
        assert_eq!(items[0].deleted_at, Some(1769592000 * 1000 - KEPT_MILLIS));
        assert_eq!((items[0].size, items[0].is_directory), (Some(2048), false));
        assert_eq!((items[1].name.as_str(), items[1].deleted_at, items[1].size), ("şarkı.mp3", None, None));
        assert!(decode_items(b"one\0two\0").is_empty(), "a part of an item: none");
    }

    #[test]
    fn a_trashed_files_name_is_its_own_again() {
        assert_eq!(original_name(".trashed-1769592000-kedi.jpg"), "kedi.jpg");
        assert_eq!(original_name(".trashed-1769592000-a-b.jpg"), "a-b.jpg");
        assert_eq!(original_name(".trashed-x-kedi.jpg"), ".trashed-x-kedi.jpg");
        assert_eq!(original_name("kedi.jpg"), "kedi.jpg");
    }

    #[test]
    fn answers_are_the_apis_errors() {
        assert_eq!(answer_of("ok"), Ok(()));
        assert_eq!(answer_of("cancelled"), Err(TrashError::Cancelled));
        assert_eq!(answer_of("no trash\0/sdcard/a.txt"), Err(TrashError::NoTrash("/sdcard/a.txt".into())));
        assert_eq!(answer_of("not found\0/sdcard/b"), Err(TrashError::NotFound("/sdcard/b".into())));
        assert_eq!(answer_of("no such item\0content://x/1"), Err(TrashError::NoSuchItem("content://x/1".into())));
        assert_eq!(answer_of("unsupported"), Err(TrashError::Unsupported));
        assert_eq!(answer_of("SecurityException: no"), Err(TrashError::Failed("SecurityException: no".into())));
    }
}
