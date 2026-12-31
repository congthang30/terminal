use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::store::ContextStore;
use crate::shared_runtime::projections_io::{
    reject_symlink, write_atomic_checked, write_projection_md,
};

pub const DEFAULT_MAX_PROJECTION_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectionConfig {
    pub output_dir: PathBuf,
    pub max_file_bytes: usize,
    pub include_threads: bool,
}

impl ProjectionConfig {
    pub fn for_workspace_root(workspace_root: &Path) -> Self {
        Self {
            output_dir: workspace_root.join(".ct-context"),
            max_file_bytes: DEFAULT_MAX_PROJECTION_BYTES,
            include_threads: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectionRunReport {
    pub workspace_revision: i64,
    pub files_written: usize,
    pub files_skipped_unchanged: usize,
    pub files_removed: usize,
}

// Derived projections ONLY: SQLite remains canonical. Private conversations are NEVER exported.
pub fn generate_shared_context_projections(
    store: &ContextStore,
    config: &ProjectionConfig,
) -> Result<ProjectionRunReport, ContextError> {
    reject_symlink(&config.output_dir)?;
    fs::create_dir_all(&config.output_dir)
        .map_err(|_| ContextError::denied("failed creating .ct-context directory"))?;

    let ws = store.workspace_state()?;
    let rev = ws.current_revision;
    let max_bytes = config.max_file_bytes.clamp(1024, 512 * 1024);
    let mut written = 0usize;
    let mut skipped = 0usize;

    let agents = store.list_agent_instances()?;
    let threads = store.list_threads(false)?;
    let event_seq = store.latest_runtime_event_sequence()?;

    let workspace_md = format!(
        "# Workspace Shared Context\n\n- Workspace ID: `{}`\n- Revision: `{}`\n- Event Sequence: `{}`\n- Enabled: `{}`\n- Source of Truth: SQLite (derived projection; private conversations excluded).\n",
        ws.id.as_str(),
        rev,
        event_seq,
        ws.enabled
    );
    write_projection_md(
        &config.output_dir.join("WORKSPACE.md"),
        rev,
        &workspace_md,
        max_bytes,
        &mut written,
        &mut skipped,
    )?;
    let active_md = format!(
        "# Active State\n\n- Active threads: {}\n- Registered agents: {}\n- Revision: {}\n",
        threads.len(),
        agents.len(),
        rev
    );
    write_projection_md(
        &config.output_dir.join("ACTIVE.md"),
        rev,
        &active_md,
        max_bytes,
        &mut written,
        &mut skipped,
    )?;
    let mut agents_md = String::from("# Agents\n\n");
    for a in &agents {
        agents_md.push_str(&format!(
            "- **{}** (`{}` / `{}`) — status: `{}` | scope: `{}` | delivered_rev: `{}`\n",
            a.display_name,
            a.provider_id.as_str(),
            a.instance_id.as_str(),
            a.runtime_status.as_str(),
            a.permission_scope.as_str(),
            a.last_delivered_revision
        ));
    }
    write_projection_md(
        &config.output_dir.join("AGENTS.md"),
        rev,
        &agents_md,
        max_bytes,
        &mut written,
        &mut skipped,
    )?;
    let decisions_md = build_decisions_md(store)?;
    write_projection_md(
        &config.output_dir.join("DECISIONS.md"),
        rev,
        &decisions_md,
        max_bytes,
        &mut written,
        &mut skipped,
    )?;
    let tasks_md = build_tasks_md(store)?;
    write_projection_md(
        &config.output_dir.join("TASKS.md"),
        rev,
        &tasks_md,
        max_bytes,
        &mut written,
        &mut skipped,
    )?;
    let activity_md = format!(
        "# Recent Runtime Activity\n\n- Workspace Revision: `{rev}`\n- Latest Event Sequence: `{event_seq}`\n"
    );
    write_projection_md(
        &config.output_dir.join("ACTIVITY.md"),
        rev,
        &activity_md,
        max_bytes,
        &mut written,
        &mut skipped,
    )?;

    let index_json = serde_json::to_string_pretty(&json!({
        "generated_by": "ct-terminal",
        "workspace_id": ws.id.as_str(),
        "workspace_revision": rev,
        "event_sequence": event_seq,
        "thread_ids": threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        "agent_count": agents.len(),
        "private_conversations_exported": false,
    }))
    .unwrap_or_else(|_| "{}".into());
    write_atomic_checked(
        &config.output_dir.join("INDEX.json"),
        index_json.as_bytes(),
        false,
        max_bytes,
        &mut written,
        &mut skipped,
    )?;

    let removed = if config.include_threads {
        write_thread_projections(
            &config.output_dir,
            &threads,
            rev,
            max_bytes,
            &mut written,
            &mut skipped,
        )?
    } else {
        0
    };

    Ok(ProjectionRunReport {
        workspace_revision: rev,
        files_written: written,
        files_skipped_unchanged: skipped,
        files_removed: removed,
    })
}

fn write_thread_projections(
    output_dir: &Path,
    threads: &[crate::context::ThreadRecord],
    rev: i64,
    max_bytes: usize,
    written: &mut usize,
    skipped: &mut usize,
) -> Result<usize, ContextError> {
    let threads_dir = output_dir.join("threads");
    reject_symlink(&threads_dir)?;
    fs::create_dir_all(&threads_dir)
        .map_err(|_| ContextError::denied("failed creating threads projection dir"))?;
    let active_ids: HashSet<&str> = threads.iter().map(|t| t.id.as_str()).collect();
    for t in threads {
        let tdir = threads_dir.join(t.id.as_str());
        reject_symlink(&tdir)?;
        fs::create_dir_all(&tdir)
            .map_err(|_| ContextError::denied("failed creating thread projection dir"))?;
        let ctx_md = format!(
            "# Thread: {}\n\n- Thread ID: `{}`\n- Workspace Revision: `{rev}`\n",
            t.title,
            t.id.as_str()
        );
        write_projection_md(
            &tdir.join("CONTEXT.md"),
            rev,
            &ctx_md,
            max_bytes,
            written,
            skipped,
        )?;
        let refs_json = serde_json::to_string_pretty(&json!({
            "thread_id": t.id.as_str(),
            "title": t.title,
            "workspace_revision": rev,
        }))
        .unwrap_or_else(|_| "{}".into());
        write_atomic_checked(
            &tdir.join("REFERENCES.json"),
            refs_json.as_bytes(),
            false,
            max_bytes,
            written,
            skipped,
        )?;
    }
    let mut removed = 0usize;
    if let Ok(entries) = fs::read_dir(&threads_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !active_ids.contains(name.as_str())
                && entry.path().is_dir()
                && fs::remove_dir_all(entry.path()).is_ok()
            {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

fn build_decisions_md(store: &ContextStore) -> Result<String, ContextError> {
    let mut stmt = store
        .conn
        .prepare(
            "SELECT ref_id,title,invalidated_ms FROM context_node
             WHERE workspace_id=?1 AND node_kind='decision' AND visibility IN ('workspace_shared','full_conversation_shared')
             ORDER BY created_ms DESC LIMIT 50",
        )
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map([store.workspace_id().as_str()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        })
        .map_err(map_sqlite_error)?;
    let mut out = String::from("# Decisions\n\n");
    for row in rows {
        let (ref_id, title, inv) = row.map_err(map_sqlite_error)?;
        let status = if inv.is_some() {
            "superseded"
        } else {
            "active"
        };
        out.push_str(&format!("- `{ref_id}` ({status}): {title}\n"));
    }
    Ok(out)
}

fn build_tasks_md(store: &ContextStore) -> Result<String, ContextError> {
    let mut stmt = store
        .conn
        .prepare(
            "SELECT id,description,status,priority FROM agent_task
             ORDER BY updated_revision DESC LIMIT 50",
        )
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })
        .map_err(map_sqlite_error)?;
    let mut out = String::from("# Tasks\n\n");
    for row in rows {
        let (id, desc, status, priority) = row.map_err(map_sqlite_error)?;
        out.push_str(&format!("- `{id}` [{status} | {priority}]: {desc}\n"));
    }
    Ok(out)
}
