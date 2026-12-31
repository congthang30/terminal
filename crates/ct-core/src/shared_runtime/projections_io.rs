use std::fs;
use std::io::Write;
use std::path::Path;

use crate::context::digest::sha256_hex;
use crate::context::error::ContextError;
use crate::context::identity::generate_opaque_id;

pub const GENERATED_HEADER_PREFIX: &str = "<!-- ct-terminal:generated ";

pub(crate) fn write_projection_md(
    path: &Path,
    rev: i64,
    body: &str,
    max_bytes: usize,
    written: &mut usize,
    skipped: &mut usize,
) -> Result<(), ContextError> {
    let hash = sha256_hex(body.as_bytes());
    let full = format!(
        "{GENERATED_HEADER_PREFIX}rev={rev} sha256={} -->\n{body}",
        &hash[..16]
    );
    write_atomic_checked(path, full.as_bytes(), true, max_bytes, written, skipped)
}

pub(crate) fn write_atomic_checked(
    dest: &Path,
    bytes: &[u8],
    require_marker: bool,
    max_bytes: usize,
    written: &mut usize,
    skipped: &mut usize,
) -> Result<(), ContextError> {
    reject_symlink(dest)?;
    let capped = if bytes.len() > max_bytes {
        &bytes[..max_bytes]
    } else {
        bytes
    };
    if dest.exists() {
        let existing = fs::read(dest)
            .map_err(|_| ContextError::denied("failed reading existing projection file"))?;
        if require_marker && !existing.starts_with(GENERATED_HEADER_PREFIX.as_bytes()) {
            return Err(ContextError::denied(
                "refusing to overwrite user-managed file without generated marker",
            ));
        }
        if existing == capped {
            *skipped += 1;
            return Ok(());
        }
    }
    let parent = dest
        .parent()
        .ok_or_else(|| ContextError::invalid("projection path has no parent"))?;
    let nonce = generate_opaque_id("proj", 6)?;
    let tmp = parent.join(format!(".{nonce}.tmp"));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|_| ContextError::denied("failed creating projection temp file"))?;
    if file
        .write_all(capped)
        .and_then(|()| file.sync_all())
        .is_err()
    {
        if let Err(err) = fs::remove_file(&tmp) {
            tracing::debug!(error = %err, "projection temp cleanup failed");
        }
        return Err(ContextError::denied("failed writing projection file"));
    }
    drop(file);
    if fs::rename(&tmp, dest).is_err() {
        if let Err(err) = fs::remove_file(&tmp) {
            tracing::debug!(error = %err, "projection temp cleanup failed");
        }
        return Err(ContextError::denied("failed renaming projection file"));
    }
    *written += 1;
    Ok(())
}

pub(crate) fn reject_symlink(path: &Path) -> Result<(), ContextError> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(ContextError::denied(
            "refusing to write projection through symlink",
        ));
    }
    Ok(())
}
