//! The content picker over a backend of the test's own (as on a host: no activity), in one test: the request read
//! as it crosses JNI, its MIME types matched, the files given back (a missing one refused), no backend.

use kompoz_content_picker::*;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[test]
fn a_request_crosses_jni() {
    let r = decode_request(b"get\x001\x000\0image/*\0application/pdf\0").unwrap();
    assert_eq!(r.kind, ContentRequestKind::GetContent);
    assert_eq!((r.allow_multiple, r.local_only), (true, false));
    assert_eq!(r.mime_types, ["image/*", "application/pdf"]);
    assert!(r.accepts("image/png") && r.accepts("IMAGE/JPEG") && r.accepts("application/pdf"));
    assert!(!r.accepts("video/mp4") && !r.accepts("application/zip"));
    let any = decode_request(b"open\x000\x001\0").unwrap();
    assert_eq!(
        (any.kind, any.local_only, any.mime_types.clone()),
        (ContentRequestKind::OpenDocument, true, vec!["*/*".to_string()])
    );
    assert!(any.accepts("anything/at-all"));
    assert_eq!(decode_request(b""), None);
    assert_eq!(decode_request(b"view\0"), None);
}

/// The activity's request as the device would give it; what was given back kept.
struct Fake(Mutex<Vec<String>>);

impl ContentPickerBackend for Fake {
    fn request(&self) -> Option<ContentRequest> {
        decode_request(b"get\x000\x000\0text/plain\0")
    }

    fn finish(&self, files: &[PathBuf]) -> Result<(), ContentPickerError> {
        self.0.lock().unwrap().push(format!("finish {}", files.len()));
        Ok(())
    }

    fn cancel(&self) -> Result<(), ContentPickerError> {
        self.0.lock().unwrap().push("cancel".into());
        Err(ContentPickerError::NoRequest)
    }
}

#[test]
fn a_request_is_answered_through_the_platforms_backend() {
    assert!(!is_content_picker_available());
    assert_eq!(content_request(), None);
    assert_eq!(finish_content_request::<PathBuf>(&[]), Err(ContentPickerError::Unsupported));
    assert_eq!(cancel_content_request(), Err(ContentPickerError::Unsupported));

    let fake = Arc::new(Fake(Mutex::new(Vec::new())));
    set_content_picker_backend(Some(fake.clone()));
    assert!(is_content_picker_available());
    assert!(content_request().unwrap().accepts("text/plain"));
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-content-picker");
    std::fs::create_dir_all(&dir).unwrap();
    let note = dir.join("note.txt");
    std::fs::write(&note, b"hi").unwrap();
    assert_eq!(finish_content_request(std::slice::from_ref(&note)), Ok(()));
    let missing = dir.join("missing.txt");
    assert_eq!(finish_content_request(&[note, missing.clone()]), Err(ContentPickerError::NotFound(missing)));
    assert_eq!(cancel_content_request(), Err(ContentPickerError::NoRequest));
    assert_eq!(*fake.0.lock().unwrap(), ["finish 1", "cancel"]);
    set_content_picker_backend(None);
}
