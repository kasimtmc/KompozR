//! The APK library over a backend of the test's own (as on a host: no PackageManager), in one test: the answer read
//! through the backend, a missing file, no backend.

use kompoz_apk::{ApkBackend, ApkError, ApkInfo, apk_info, decode_info, is_apk_available, set_apk_backend};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// KompozApk's answer for any file, as the device would give it; the sizes asked for kept.
struct Fake(Mutex<Vec<Option<u32>>>);

impl ApkBackend for Fake {
    fn info(&self, _: &Path, icon_size: Option<u32>) -> Result<ApkInfo, ApkError> {
        self.0.lock().unwrap().push(icon_size);
        decode_info(b"ok\0com.example.notes\0Notes\x001.2\x007\x0029\x0036\0android.permission.INTERNET\0", vec![1])
    }
}

#[test]
fn an_apk_is_read_through_the_platforms_reader() {
    assert!(!is_apk_available());
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-apk");
    std::fs::create_dir_all(&dir).unwrap();
    let apk = dir.join("notes.apk");
    std::fs::write(&apk, b"PK").unwrap();
    assert_eq!(apk_info(&apk, Some(96)), Err(ApkError::Unsupported));

    let fake = Arc::new(Fake(Mutex::new(Vec::new())));
    set_apk_backend(Some(fake.clone()));
    assert!(is_apk_available());
    let info = apk_info(&apk, Some(96)).unwrap();
    assert_eq!((info.package_name.as_str(), info.label.as_str(), info.version_code), ("com.example.notes", "Notes", 7));
    assert_eq!(info.permissions, ["android.permission.INTERNET"]);
    assert!(matches!(apk_info(dir.join("missing.apk"), None), Err(ApkError::NotFound(_))));
    assert_eq!(*fake.0.lock().unwrap(), [Some(96)], "a missing file isn't asked about");
    set_apk_backend(None);
}

/// The install, with the feature: no installer on a host.
#[cfg(feature = "install")]
#[test]
fn no_installer_on_a_host() {
    let apk = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-apk-install.apk");
    std::fs::write(&apk, b"PK").unwrap();
    let mut future = std::pin::pin!(kompoz_apk::install_apk(&apk, |_| {}));
    let waker = std::task::Waker::noop();
    let answer = future.as_mut().poll(&mut std::task::Context::from_waker(waker));
    assert_eq!(answer, std::task::Poll::Ready(Err(kompoz_apk::InstallError::Unsupported)));
}
