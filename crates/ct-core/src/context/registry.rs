use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::context::error::ContextError;
use crate::context::identity::WorkspaceId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisteredWorkspace {
    pub id: WorkspaceId,
    pub profile_name: String,
    pub canonical_root: String,
    pub created_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct WorkspaceRegistryFile {
    version: u32,
    workspaces: Vec<RegisteredWorkspace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceLookupOutcome {
    Matched(RegisteredWorkspace),
    RelinkRequired {
        existing_id: WorkspaceId,
        previous_root: String,
        new_root: String,
    },
    Unregistered,
}

pub struct WorkspaceRegistry {
    base_dir: PathBuf,
}

impl WorkspaceRegistry {
    pub fn default_location() -> Result<Self, ContextError> {
        let root = dirs::data_local_dir()
            .ok_or_else(|| ContextError::invalid("local data dir unavailable"))?
            .join("ct-terminal")
            .join("contexts");
        Ok(Self { base_dir: root })
    }

    pub fn at_dir(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn db_path_for(&self, workspace_id: &WorkspaceId) -> PathBuf {
        self.base_dir
            .join(workspace_id.as_str())
            .join("context.sqlite")
    }

    pub fn lookup(
        &self,
        profile_name: &str,
        workspace_root: &str,
    ) -> Result<WorkspaceLookupOutcome, ContextError> {
        let canonical = canonicalize_root(workspace_root)?;
        let file = self.load_file()?;
        if let Some(ws) = file
            .workspaces
            .iter()
            .find(|w| w.canonical_root == canonical)
        {
            return Ok(WorkspaceLookupOutcome::Matched(ws.clone()));
        }
        if let Some(ws) = file
            .workspaces
            .iter()
            .find(|w| w.profile_name == profile_name)
        {
            return Ok(WorkspaceLookupOutcome::RelinkRequired {
                existing_id: ws.id.clone(),
                previous_root: ws.canonical_root.clone(),
                new_root: canonical,
            });
        }
        Ok(WorkspaceLookupOutcome::Unregistered)
    }

    pub fn register_or_resolve(
        &self,
        profile_name: &str,
        workspace_root: &str,
        now_ms: i64,
    ) -> Result<RegisteredWorkspace, ContextError> {
        let canonical = canonicalize_root(workspace_root)?;
        let mut file = self.load_file()?;
        if let Some(existing) = file
            .workspaces
            .iter_mut()
            .find(|w| w.canonical_root == canonical)
        {
            if existing.profile_name != profile_name {
                existing.profile_name = profile_name.to_string();
                let updated = existing.clone();
                self.save_file(&file)?;
                return Ok(updated);
            }
            return Ok(existing.clone());
        }
        if file
            .workspaces
            .iter()
            .any(|w| w.profile_name == profile_name)
        {
            return Err(ContextError::consent_required(
                "workspace root moved; explicit relink required",
            ));
        }
        let rec = RegisteredWorkspace {
            id: WorkspaceId::generate()?,
            profile_name: profile_name.to_string(),
            canonical_root: canonical,
            created_ms: now_ms,
        };
        file.workspaces.push(rec.clone());
        self.save_file(&file)?;
        Ok(rec)
    }

    pub fn confirm_relink(
        &self,
        workspace_id: &WorkspaceId,
        new_root: &str,
    ) -> Result<RegisteredWorkspace, ContextError> {
        let canonical = canonicalize_root(new_root)?;
        let mut file = self.load_file()?;
        let Some(rec) = file.workspaces.iter_mut().find(|w| &w.id == workspace_id) else {
            return Err(ContextError::not_found("workspace not registered"));
        };
        rec.canonical_root = canonical;
        let updated = rec.clone();
        self.save_file(&file)?;
        Ok(updated)
    }

    pub fn remove(&self, workspace_id: &WorkspaceId) -> Result<bool, ContextError> {
        let mut file = self.load_file()?;
        let before = file.workspaces.len();
        file.workspaces.retain(|w| &w.id != workspace_id);
        let removed = file.workspaces.len() != before;
        if removed {
            self.save_file(&file)?;
        }
        Ok(removed)
    }

    pub fn list(&self) -> Result<Vec<RegisteredWorkspace>, ContextError> {
        Ok(self.load_file()?.workspaces)
    }

    fn registry_path(&self) -> PathBuf {
        self.base_dir.join("registry.json")
    }

    fn load_file(&self) -> Result<WorkspaceRegistryFile, ContextError> {
        let path = self.registry_path();
        if !path.exists() {
            return Ok(WorkspaceRegistryFile {
                version: 1,
                workspaces: Vec::new(),
            });
        }
        let raw = fs::read_to_string(&path)
            .map_err(|_| ContextError::denied("failed to read workspace registry"))?;
        serde_json::from_str(&raw)
            .map_err(|_| ContextError::incompatible("corrupt workspace registry"))
    }

    fn save_file(&self, data: &WorkspaceRegistryFile) -> Result<(), ContextError> {
        ensure_private_dir(&self.base_dir)?;
        let path = self.registry_path();
        let nonce = crate::context::identity::generate_opaque_id("tmp", 6)?;
        let tmp = self.base_dir.join(format!("registry.{nonce}.tmp"));
        let json = serde_json::to_string_pretty(data)
            .map_err(|_| ContextError::invalid("registry encode failed"))?;
        write_private_file_atomic(&tmp, &path, json.as_bytes())
    }
}

pub fn ensure_private_dir(dir: &Path) -> Result<(), ContextError> {
    fs::create_dir_all(dir).map_err(|_| ContextError::denied("failed to create context dir"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|_| ContextError::denied("failed to set 0700 dir permissions"))?;
    }
    Ok(())
}

pub fn set_private_file_mode(path: &Path) -> Result<(), ContextError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|_| ContextError::denied("failed to set 0600 file permissions"))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub fn write_private_file_atomic(
    tmp: &Path,
    dest: &Path,
    bytes: &[u8],
) -> Result<(), ContextError> {
    let mut file = open_exclusive_private(tmp)?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| {
            if let Err(err) = fs::remove_file(tmp) {
                tracing::debug!(error = %err, "temp file cleanup failed");
            }
            ContextError::denied("atomic file write failed")
        })?;
    drop(file);
    fs::rename(tmp, dest).map_err(|_| {
        if let Err(err) = fs::remove_file(tmp) {
            tracing::debug!(error = %err, "temp file cleanup failed");
        }
        ContextError::denied("atomic rename failed")
    })
}

fn open_exclusive_private(path: &Path) -> Result<fs::File, ContextError> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
        .map_err(|_| ContextError::denied("failed to create exclusive file"))
}

fn canonicalize_root(raw: &str) -> Result<String, ContextError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ContextError::invalid("workspace root cannot be empty"));
    }
    let path = Path::new(trimmed);
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Ok(resolved.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_keeps_id_and_move_requires_explicit_relink() {
        let tmp = tempfile::tempdir().ok();
        let Some(tmp) = tmp else {
            return;
        };
        let ws_a = tmp.path().join("project_a");
        let ws_b = tmp.path().join("project_b");
        assert!(fs::create_dir_all(&ws_a).is_ok());
        assert!(fs::create_dir_all(&ws_b).is_ok());

        let reg = WorkspaceRegistry::at_dir(tmp.path().join("ctx"));
        let first = reg.register_or_resolve("MN-MOCAP", &ws_a.to_string_lossy(), 100);
        assert!(first.is_ok());
        let first = match first {
            Ok(v) => v,
            Err(_) => return,
        };
        let renamed = reg.register_or_resolve("MN-MOCAP-v2", &ws_a.to_string_lossy(), 200);
        assert_eq!(renamed.ok().map(|w| w.id), Some(first.id.clone()));

        let moved = reg.register_or_resolve("MN-MOCAP-v2", &ws_b.to_string_lossy(), 300);
        assert!(moved.is_err());
        assert_eq!(
            moved.err().map(|e| e.code),
            Some(crate::context::error::ContextErrorCode::ConsentRequired)
        );
        let relinked = reg.confirm_relink(&first.id, &ws_b.to_string_lossy());
        assert!(relinked.is_ok());
    }
}
