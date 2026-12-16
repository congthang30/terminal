use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::AppError;

const MAX_PREVIEW_BYTES: usize = 512 * 1024;
const BINARY_PROBE_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_hidden: bool,
    pub size_bytes: u64,
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    pub path: String,
    pub size_bytes: u64,
    pub is_binary: bool,
    pub is_truncated: bool,
    pub content: String,
}

pub fn list_directory(
    workspace_root: &str,
    dir_path: &str,
    show_hidden: bool,
) -> Result<Vec<FileEntry>, AppError> {
    let target_dir = resolve_within_workspace(workspace_root, dir_path)?;
    if !target_dir.is_dir() {
        return Err(AppError::Validation(format!(
            "not a directory: {}",
            target_dir.display()
        )));
    }

    let read_dir = fs::read_dir(&target_dir).map_err(|err| {
        AppError::PtyIo(format!("failed to read {}: {err}", target_dir.display()))
    })?;

    let mut entries = Vec::new();
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_hidden = name.starts_with('.');
        if is_hidden && !show_hidden {
            continue;
        }
        let path = entry.path();
        let metadata = fs::metadata(&path).ok();
        let is_dir = metadata.as_ref().is_some_and(fs::Metadata::is_dir);
        let size_bytes = if is_dir {
            0
        } else {
            metadata.as_ref().map_or(0, fs::Metadata::len)
        };
        let extension = if is_dir {
            None
        } else {
            path.extension()
                .map(|ext| ext.to_string_lossy().to_lowercase())
        };
        entries.push(FileEntry {
            name,
            path: path.to_string_lossy().into_owned(),
            is_dir,
            is_hidden,
            size_bytes,
            extension,
        });
    }

    entries.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(entries)
}

pub fn read_file_preview(workspace_root: &str, file_path: &str) -> Result<FilePreview, AppError> {
    let target_file = resolve_within_workspace(workspace_root, file_path)?;
    if !target_file.is_file() {
        return Err(AppError::Validation(format!(
            "not a regular file: {}",
            target_file.display()
        )));
    }
    let metadata = fs::metadata(&target_file).map_err(|err| {
        AppError::PtyIo(format!("failed to stat {}: {err}", target_file.display()))
    })?;
    let size_bytes = metadata.len();

    let mut file = File::open(&target_file).map_err(|err| {
        AppError::PtyIo(format!("failed to open {}: {err}", target_file.display()))
    })?;
    let mut buffer = Vec::with_capacity(
        usize::try_from(size_bytes)
            .unwrap_or(0)
            .min(MAX_PREVIEW_BYTES),
    );
    let mut handle = file.by_ref().take((MAX_PREVIEW_BYTES + 1) as u64);
    handle
        .read_to_end(&mut buffer)
        .map_err(|err| AppError::PtyIo(format!("failed to read file: {err}")))?;

    let is_truncated = buffer.len() > MAX_PREVIEW_BYTES;
    if is_truncated {
        buffer.truncate(MAX_PREVIEW_BYTES);
    }

    let probe_len = buffer.len().min(BINARY_PROBE_BYTES);
    let is_binary = buffer[..probe_len].contains(&0);
    let content = if is_binary {
        String::new()
    } else {
        String::from_utf8_lossy(&buffer).into_owned()
    };

    Ok(FilePreview {
        path: target_file.to_string_lossy().into_owned(),
        size_bytes,
        is_binary,
        is_truncated,
        content,
    })
}

fn resolve_within_workspace(workspace_root: &str, candidate: &str) -> Result<PathBuf, AppError> {
    let root_canon = fs::canonicalize(Path::new(workspace_root)).map_err(|err| {
        AppError::Validation(format!("invalid workspace root {workspace_root}: {err}"))
    })?;
    let candidate_canon = fs::canonicalize(Path::new(candidate))
        .map_err(|err| AppError::Validation(format!("invalid path {candidate}: {err}")))?;
    if !candidate_canon.starts_with(&root_canon) {
        return Err(AppError::Validation(
            "path is outside the active workspace root".to_string(),
        ));
    }
    Ok(candidate_canon)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_workspace(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ct-terminal-files-{label}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sorts_directories_before_files_and_filters_hidden() {
        let root = make_temp_workspace("sort");
        fs::create_dir(root.join("zeta_dir")).unwrap();
        fs::create_dir(root.join("alpha_dir")).unwrap();
        fs::write(root.join("b.txt"), "hello").unwrap();
        fs::write(root.join("a.rs"), "fn main() {}").unwrap();
        fs::write(root.join(".env"), "SECRET=1").unwrap();

        let root_str = root.to_string_lossy().into_owned();
        let visible = list_directory(&root_str, &root_str, false).unwrap();
        let names: Vec<&str> = visible.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["alpha_dir", "zeta_dir", "a.rs", "b.txt"]);

        let with_hidden = list_directory(&root_str, &root_str, true).unwrap();
        assert!(with_hidden.iter().any(|entry| entry.name == ".env"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_traversal_and_detects_binary_files() {
        let root = make_temp_workspace("preview");
        let text_file = root.join("hello.txt");
        let bin_file = root.join("blob.bin");
        fs::write(&text_file, "line1\nline2").unwrap();
        fs::write(&bin_file, [0u8, 1, 2, 3]).unwrap();

        let root_str = root.to_string_lossy().into_owned();
        let text_prev = read_file_preview(&root_str, &text_file.to_string_lossy()).unwrap();
        assert!(!text_prev.is_binary);
        assert_eq!(text_prev.content, "line1\nline2");

        let bin_prev = read_file_preview(&root_str, &bin_file.to_string_lossy()).unwrap();
        assert!(bin_prev.is_binary);

        let escaped = root.join("..");
        let err = list_directory(&root_str, &escaped.to_string_lossy(), false).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        fs::remove_dir_all(&root).unwrap();
    }
}
