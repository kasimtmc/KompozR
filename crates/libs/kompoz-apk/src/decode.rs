//! KompozApk's answer, as it crosses JNI: texts each ended by a NUL — `ok`, the package name, the label, the
//! version's name (empty: none), the version code, the minimum and target SDK levels, then each permission — or one
//! text, `invalid` or what failed; the icon's PNG apart.

use crate::{ApkError, ApkInfo};

/// KompozApk's answer (and the icon's PNG, empty: none) as an APK's details.
pub fn decode_info(bytes: &[u8], icon: Vec<u8>) -> Result<ApkInfo, ApkError> {
    let text = String::from_utf8_lossy(bytes);
    let mut fields = text.split('\0');
    match fields.next() {
        Some("ok") => {}
        Some("invalid") => return Err(ApkError::Invalid),
        Some(why) if !why.is_empty() => return Err(ApkError::Failed(why.to_string())),
        _ => return Err(ApkError::Failed("the system didn't answer".into())),
    }
    let mut next = || fields.next().unwrap_or_default().to_string();
    let package_name = next();
    let label = next();
    let version_name = Some(next()).filter(|v| !v.is_empty());
    let number = |t: String| t.parse::<i64>().unwrap_or_default();
    let version_code = number(next());
    let min_sdk = number(next()) as i32;
    let target_sdk = number(next()) as i32;
    let permissions = fields.filter(|p| !p.is_empty()).map(String::from).collect();
    Ok(ApkInfo {
        package_name,
        label,
        version_name,
        version_code,
        min_sdk,
        target_sdk,
        permissions,
        icon: Some(icon).filter(|i| !i.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read() {
        let bytes = b"ok\0com.plyg.raf\0Raf\x00\x30.2.0\x0042\x0029\x0036\0android.permission.INTERNET\0android.permission.CAMERA\0";
        let info = decode_info(bytes, vec![0x89, b'P']).unwrap();
        assert_eq!(
            info,
            ApkInfo {
                package_name: "com.plyg.raf".into(),
                label: "Raf".into(),
                version_name: Some("0.2.0".into()),
                version_code: 42,
                min_sdk: 29,
                target_sdk: 36,
                permissions: vec!["android.permission.INTERNET".into(), "android.permission.CAMERA".into()],
                icon: Some(vec![0x89, b'P']),
            }
        );
        let bare = decode_info(b"ok\0a.b\0A\0\x001\x0021\x0021\0", Vec::new()).unwrap();
        assert_eq!((bare.version_name, bare.permissions.len(), bare.icon), (None, 0, None));
        assert_eq!(decode_info(b"invalid\0", Vec::new()), Err(ApkError::Invalid));
        assert_eq!(
            decode_info(b"java.io.IOException: x\0", Vec::new()),
            Err(ApkError::Failed("java.io.IOException: x".into()))
        );
        assert!(matches!(decode_info(b"", Vec::new()), Err(ApkError::Failed(_))));
    }
}
