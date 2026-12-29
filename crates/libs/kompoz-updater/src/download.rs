//! A release's file downloaded: streamed into `<name>.part` in the updates' folder, hashed as it comes (both on the
//! coroutines' workers, a mebibyte at a time), its progress told, its length held to the release's `size`, its
//! SHA-256 compared with its SHA256SUMS line, then synced and renamed to its name. Cancelled with its coroutine (the
//! exchange stops, the `.part` is removed).

use crate::state::{ReleaseAsset, UpdateError};
use kompoz_crypto::sha256::Sha256;
use kompoz_http::{HttpClient, HttpHeaders};
use std::io::Write;
use std::path::{Path, PathBuf};

/// How much is gathered before it goes to the worker that writes and hashes it.
const BATCH: usize = 1 << 20;
/// How much is read from the body at a time.
const READ: usize = 64 << 10;

/// The `.part` file being written; removed unless the download finished (cancelled, failed).
struct Part {
    path: PathBuf,
    done: bool,
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.done {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// The file being written and its hash so far, handed to a worker and back.
struct Writing {
    file: std::fs::File,
    hash: Sha256,
}

/// `asset` downloaded by `client` into `dir` (made if needed) as its name: `expected` its SHA-256, `asset.size` its
/// length. `progress` is told the bytes so far (after each mebibyte, and at the end); `verifying` once all came,
/// before the digest is compared. The file's path.
pub(crate) async fn download(
    client: &HttpClient,
    asset: &ReleaseAsset,
    expected: [u8; 32],
    dir: &Path,
    progress: &dyn Fn(u64),
    verifying: &dyn Fn(),
) -> Result<PathBuf, UpdateError> {
    crate::sums::check_name(&asset.name).map_err(UpdateError::BadRelease)?;
    let target = dir.join(&asset.name);
    let mut part = Part { path: dir.join(format!("{}.part", asset.name)), done: false };
    let (dir_owned, part_path) = (dir.to_path_buf(), part.path.clone());
    let file = kompoz_coroutines::with_background(move || {
        std::fs::create_dir_all(&dir_owned)?;
        std::fs::File::create(&part_path)
    })
    .await
    .map_err(|e| storage(&part.path, e))?;
    let size = asset.size;
    let name = asset.name.clone();
    let path_for_errors = part.path.clone();
    let mut writing = Some(Writing { file, hash: Sha256::new() });
    let statement = client.prepare_get(&asset.url).apply(|r| {
        r.header(HttpHeaders::Accept, "application/octet-stream");
    });
    let received = statement
        .execute(|response| async move {
            if !(200..300).contains(&response.status.value) {
                let limited = crate::release::rate_limited(&response);
                return Ok(Err(limited.unwrap_or_else(|| crate::release::status_error(response))));
            }
            let mut channel = response.body_as_channel();
            let mut received = 0u64;
            let mut batch: Vec<u8> = Vec::with_capacity(BATCH);
            loop {
                let chunk = channel.read_available(READ).await?;
                let end = chunk.is_none();
                if let Some(chunk) = chunk {
                    received += chunk.len() as u64;
                    if received > size {
                        return Ok(Err(UpdateError::ChecksumMismatch { file: name }));
                    }
                    batch.extend_from_slice(&chunk);
                }
                if batch.len() >= BATCH || (end && !batch.is_empty()) {
                    let data = std::mem::replace(&mut batch, Vec::with_capacity(BATCH));
                    let mut w = writing.take().expect("the file");
                    let back = kompoz_coroutines::with_background(move || {
                        w.file.write_all(&data)?;
                        w.hash.update(&data);
                        Ok::<_, std::io::Error>(w)
                    })
                    .await;
                    match back {
                        Ok(w) => writing = Some(w),
                        Err(e) => return Ok(Err(storage(&path_for_errors, e))),
                    }
                    progress(received);
                }
                if end {
                    break;
                }
            }
            if received < size {
                return Ok(Err(UpdateError::Http(kompoz_http::HttpException::Io(format!(
                    "the download of {name} ended after {received} of its {size} bytes"
                )))));
            }
            Ok(Ok(writing.take().expect("the file")))
        })
        .await
        .map_err(UpdateError::Http)?;
    let Writing { file, hash } = received?;
    verifying();
    let digest = hash.digest();
    if digest != expected {
        return Err(UpdateError::ChecksumMismatch { file: asset.name.clone() });
    }
    let (from, to) = (part.path.clone(), target.clone());
    kompoz_coroutines::with_background(move || {
        close(file)?;
        std::fs::rename(&from, &to)
    })
    .await
    .map_err(|e| storage(&target, e))?;
    part.done = true;
    Ok(target)
}

/// `file` written through to the disk and closed (before its rename: Windows renames no open file).
fn close(file: std::fs::File) -> std::io::Result<()> {
    file.sync_all()
}

/// A file that couldn't be written.
fn storage(path: &Path, e: std::io::Error) -> UpdateError {
    kompoz_platform_sys::system::log(&format!("kompoz-updater: {}: {e}", path.display()));
    UpdateError::NotWritable(path.to_path_buf())
}
