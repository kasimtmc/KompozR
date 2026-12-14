//! (stage 19) The storage volumes on Android: KompozStorageVolumes (a Kotlin object of this crate's `android/` module)
//! reads StorageManager's volumes and tells their changes (Android 11's StorageVolumeCallback, the media broadcasts
//! before it) on the main thread. How the list crosses JNI is plain Rust, tested on every host.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use kompoz_ui::storage_volumes::{StorageVolume, StorageVolumeKind, StorageVolumeState};

/// KompozStorageVolumes' texts per volume.
pub const FIELDS: usize = 9;

// Its flags.
pub const PRIMARY: i32 = 1;
pub const REMOVABLE: i32 = 2;
pub const EMULATED: i32 = 4;

fn state_of(code: i32) -> StorageVolumeState {
    use StorageVolumeState::*;
    [Mounted, MountedReadOnly, Unmounted, Checking, Ejecting, Removed, BadRemoval, Unmountable]
        .get(code.max(0) as usize)
        .copied()
        .unwrap_or(Unknown)
}

fn kind_of(code: i32) -> StorageVolumeKind {
    match code {
        0 => StorageVolumeKind::Internal,
        1 => StorageVolumeKind::SdCard,
        2 => StorageVolumeKind::Usb,
        _ => StorageVolumeKind::Other,
    }
}

/// KompozStorageVolumes' list (per volume [`FIELDS`] texts, each ended by a NUL), the primary first.
pub fn decode(bytes: &[u8]) -> Vec<StorageVolume> {
    let text = String::from_utf8_lossy(bytes);
    let fields: Vec<&str> = text.split('\0').collect();
    let mut volumes: Vec<StorageVolume> = fields
        .as_chunks::<FIELDS>()
        .0
        .iter()
        .map(|f| {
            let number = |s: &str| s.parse::<i64>().unwrap_or(0);
            let flags = number(f[4]) as i32;
            StorageVolume {
                id: f[0].to_string(),
                uuid: (!f[1].is_empty()).then(|| f[1].to_string()),
                description: f[2].to_string(),
                directory: (!f[3].is_empty()).then(|| f[3].to_string()),
                is_primary: flags & PRIMARY != 0,
                is_removable: flags & REMOVABLE != 0,
                is_emulated: flags & EMULATED != 0,
                state: state_of(number(f[5]) as i32),
                kind: kind_of(number(f[6]) as i32),
                file_system: String::new(),
                total_bytes: number(f[7]),
                free_bytes: number(f[8]),
            }
        })
        .collect();
    volumes.sort_by_key(|v| !v.is_primary);
    volumes
}

#[cfg(target_os = "android")]
pub(super) use java::load;

#[cfg(target_os = "android")]
mod java {
    use super::decode;
    use crate::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jvalue, native};
    use crate::android::log_error;
    use crate::android::natives::guard;
    use crate::android::network::thread_env;
    use kompoz_ui::storage_volumes::{PlatformStorageVolumes, StorageVolume, VolumeWatch, VolumesChanged};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    struct Java {
        class: Global,
        volumes: MethodId,
        watch: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped).
    unsafe impl Send for Java {}
    // SAFETY: as above; its method ids are plain identifiers.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();
    /// The watches on, by id.
    static WATCHES: Mutex<Vec<(u64, VolumesChanged)>> = Mutex::new(Vec::new());
    static NEXT: AtomicU64 = AtomicU64::new(1);

    /// KompozStorageVolumes found and its native registered (JNI_OnLoad); the volumes set as the process's.
    pub(in crate::android) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/KompozStorageVolumes")?;
            let java = Java {
                volumes: env.static_method(&class, c"volumes", c"()[B")?,
                watch: env.static_method(&class, c"watch", c"(Z)V")?,
                class: env.new_global(class.object())?,
            };
            let natives = [native(c"nativeOnChanged", c"()V", native_on_changed as *mut c_void)];
            env.register_natives(&class, &natives).then_some(java)
        })();
        let Some(java) = found else {
            log_error("kompoz: KompozStorageVolumes isn't there: no storage volumes");
            return;
        };
        let _ = JAVA.set(java);
        kompoz_ui::storage_volumes::set_storage_volumes_backend(Some(Arc::new(AndroidVolumes)));
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        f(&thread_env()?, JAVA.get()?)
    }

    fn set_watching(on: bool) {
        with_java(|env, java| env.call_static_void(java.class.object(), java.watch, &[jvalue::from(on)]).then_some(()));
    }

    struct AndroidVolumes;

    struct Watch(u64);

    impl VolumeWatch for Watch {}

    impl Drop for Watch {
        fn drop(&mut self) {
            let last = {
                let mut w = WATCHES.lock().unwrap_or_else(|e| e.into_inner());
                w.retain(|(id, _)| *id != self.0);
                w.is_empty()
            };
            if last {
                set_watching(false);
            }
        }
    }

    impl PlatformStorageVolumes for AndroidVolumes {
        fn volumes(&self) -> Vec<StorageVolume> {
            with_java(|env, java| {
                let list = env.call_static_object(java.class.object(), java.volumes, &[])?;
                env.bytes(list.object())
            })
            .map(|bytes| decode(&bytes))
            .unwrap_or_default()
        }

        fn watch(&self, changed: VolumesChanged) -> Option<Box<dyn VolumeWatch>> {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let first = {
                let mut w = WATCHES.lock().unwrap_or_else(|e| e.into_inner());
                w.push((id, changed));
                w.len() == 1
            };
            if first {
                set_watching(true);
            }
            Some(Box::new(Watch(id)))
        }
    }

    /// A volume's state changed (on the main thread).
    extern "system" fn native_on_changed(_: *mut JNIEnv, _: JObject) {
        guard("KompozStorageVolumes.nativeOnChanged", (), || {
            let watches: Vec<VolumesChanged> =
                WATCHES.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(_, w)| w.clone()).collect();
            for w in watches {
                w();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_crosses_jni_as_texts() {
        let bytes = "1234-ABCD\x001234-ABCD\0SanDisk SD card\0/storage/1234-ABCD\x002\x000\x001\x0064000\x001000\0\
                     primary\0\0Internal shared storage\0/storage/emulated/0\x005\x000\x000\x00128000\x0064000\0\
                     USB\0\0USB drive\0\x002\x005\x002\x000\x000\0"
            .as_bytes();
        let v = decode(bytes);
        assert_eq!(v.len(), 3);
        assert_eq!(
            (v[0].id.as_str(), v[0].is_primary, v[0].is_emulated, v[0].uuid.clone()),
            ("primary", true, true, None)
        );
        assert_eq!(v[0].directory.as_deref(), Some("/storage/emulated/0"));
        assert_eq!(
            (v[1].kind, v[1].is_removable, v[1].total_bytes, v[1].free_bytes),
            (StorageVolumeKind::SdCard, true, 64000, 1000)
        );
        assert_eq!(
            (v[2].kind, v[2].state, v[2].directory.clone()),
            (StorageVolumeKind::Usb, StorageVolumeState::Removed, None)
        );
        assert!(decode(b"").is_empty());
    }
}
