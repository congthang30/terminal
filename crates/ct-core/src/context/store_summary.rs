use std::collections::BTreeSet;

use crate::context::entry::{EntryKind, EntryRef, StoredEntryMetadata};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::handoff::TaskStatus;
use crate::context::identity::{EntryId, ThreadId};
use crate::context::policy::{Actor, is_visible_to_actor};
use crate::context::store::ContextStore;
use crate::context::store_grants::verify_actor_scope;
use crate::context::summary::{SummaryItem, ThreadSummary};

impl ContextStore {
    pub fn generate_thread_summary(
        &self,
        actor: &Actor,
        thread_id: &ThreadId,
    ) -> Result<ThreadSummary, ContextError> {
        let now_ms = self.now_ms();
        let (_ws, grant) = verify_actor_scope(&self.conn, actor, thread_id, now_ms, false)?;
        if let Some(ref g) = grant
            && (!g.scope.can_read_list
                || !g.scope.can_read_metadata
                || g.scope.single_doc_ref.is_some())
        {
            return Err(ContextError::denied("grant lacks summary read capability"));
        }
        let (thread_title, through_revision): (String, i64) = self
            .conn
            .query_row(
                "SELECT title, last_changed_revision FROM thread WHERE id=?1",
                rusqlite::params![thread_id.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| ContextError::not_found("thread not found"))?;
        if actor.is_human()
            && let Some(cached) = self.load_cached_summary(thread_id, through_revision)?
        {
            return Ok(cached);
        }
        let mut summary =
            self.build_summary_from_rows(actor, thread_id, thread_title, through_revision)?;
        self.append_snapshot_and_task_signals(actor, thread_id, &mut summary)?;
        if actor.is_human() {
            self.store_cached_summary(&summary, now_ms)?;
        }
        Ok(summary)
    }

    fn load_cached_summary(
        &self,
        thread_id: &ThreadId,
        expected_rev: i64,
    ) -> Result<Option<ThreadSummary>, ContextError> {
        let row: Option<(i64, String)> = match self.conn.query_row(
            "SELECT through_revision, summary_json FROM thread_summary_cache WHERE thread_id=?1",
            rusqlite::params![thread_id.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ) {
            Ok(v) => Some(v),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => return Err(map_sqlite_error(e)),
        };
        let Some((rev, json)) = row else {
            return Ok(None);
        };
        if rev != expected_rev {
            return Ok(None);
        }
        let parsed: ThreadSummary = serde_json::from_str(&json)
            .map_err(|_| ContextError::incompatible("corrupt summary cache"))?;
        Ok(Some(parsed))
    }

    fn store_cached_summary(
        &self,
        summary: &ThreadSummary,
        now_ms: i64,
    ) -> Result<(), ContextError> {
        let ids: Vec<&str> = summary.source_refs.iter().map(|r| r.id.as_str()).collect();
        let ids_json = serde_json::to_string(&ids)
            .map_err(|_| ContextError::invalid("summary ids encode failed"))?;
        let summary_json = serde_json::to_string(summary)
            .map_err(|_| ContextError::invalid("summary encode failed"))?;
        self.conn
            .execute(
                "INSERT INTO thread_summary_cache(
                   thread_id,through_revision,source_ids_json,summary_json,generated_ms
                 ) VALUES(?1,?2,?3,?4,?5)
                 ON CONFLICT(thread_id) DO UPDATE SET
                   through_revision=excluded.through_revision,
                   source_ids_json=excluded.source_ids_json,
                   summary_json=excluded.summary_json,
                   generated_ms=excluded.generated_ms",
                rusqlite::params![
                    summary.thread_id.as_str(),
                    summary.through_revision,
                    ids_json,
                    summary_json,
                    now_ms,
                ],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    fn build_summary_from_rows(
        &self,
        actor: &Actor,
        thread_id: &ThreadId,
        thread_title: String,
        through_revision: i64,
    ) -> Result<ThreadSummary, ContextError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,version,author,kind,metadata FROM entry
                 WHERE thread_id=?1 AND lifecycle='effective'
                 ORDER BY created_revision ASC, id ASC LIMIT 200",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![thread_id.as_str()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i32>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(map_sqlite_error)?;

        let mut summary = empty_summary(thread_id.clone(), thread_title, through_revision);
        let mut reported_set = BTreeSet::new();
        for item in rows {
            let (id_raw, ver, author, kind_raw, meta_json) = item.map_err(map_sqlite_error)?;
            let meta: StoredEntryMetadata = serde_json::from_str(&meta_json)
                .map_err(|_| ContextError::incompatible("corrupt metadata"))?;
            if !is_visible_to_actor(meta.audience_principals.as_deref(), actor) {
                continue;
            }
            push_summary_entry(
                &mut summary,
                &mut reported_set,
                EntryRef {
                    id: EntryId::parse(id_raw)?,
                    version: ver,
                },
                author,
                EntryKind::parse_str(&kind_raw)?,
                &meta,
            );
        }
        summary.reported_files = reported_set.into_iter().collect();
        Ok(summary)
    }

    fn append_snapshot_and_task_signals(
        &self,
        actor: &Actor,
        thread_id: &ThreadId,
        summary: &mut ThreadSummary,
    ) -> Result<(), ContextError> {
        let mut snap_files = BTreeSet::new();
        for snap in self.list_snapshots(thread_id)?.into_iter().take(5) {
            for f in &snap.files {
                snap_files.insert(format!("{} [{}]", f.path, snap.snapshot_id));
            }
            if let Some(ref te) = snap.test_evidence {
                summary.test_results.push(format!(
                    "[snapshot {}] `{}` exit={}",
                    snap.snapshot_id, te.command, te.exit_code
                ));
            }
        }
        summary.snapshot_verified_files = snap_files.into_iter().collect();
        for task in self.list_tasks(thread_id)?.into_iter().take(50) {
            if !actor.is_human()
                && task.target_principal != actor.principal()
                && task.source_principal != actor.principal()
            {
                continue;
            }
            match task.status {
                TaskStatus::Blocked | TaskStatus::Disputed => summary.blockers.push(format!(
                    "{} ({}) -> {}",
                    task.id,
                    task.status.as_str(),
                    task.description
                )),
                TaskStatus::Pending | TaskStatus::Accepted | TaskStatus::Working => {
                    summary.next_steps.push(format!(
                        "{} [{}] -> {}: {}",
                        task.id,
                        task.status.as_str(),
                        task.target_principal,
                        task.description
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn empty_summary(
    thread_id: ThreadId,
    thread_title: String,
    through_revision: i64,
) -> ThreadSummary {
    ThreadSummary {
        thread_id,
        thread_title,
        through_revision,
        approved_requirements: Vec::new(),
        decisions: Vec::new(),
        completed_work: Vec::new(),
        reported_files: Vec::new(),
        snapshot_verified_files: Vec::new(),
        test_results: Vec::new(),
        open_issues: Vec::new(),
        blockers: Vec::new(),
        next_steps: Vec::new(),
        source_refs: Vec::new(),
        truncated: false,
    }
}

fn push_summary_entry(
    summary: &mut ThreadSummary,
    reported_set: &mut BTreeSet<String>,
    entry_ref: EntryRef,
    author: String,
    kind: EntryKind,
    meta: &StoredEntryMetadata,
) {
    let title = meta
        .title
        .clone()
        .or_else(|| meta.summary.clone())
        .unwrap_or_else(|| format!("{} by {author}", kind.as_str()));
    let si = SummaryItem {
        entry_ref: entry_ref.clone(),
        author,
        title,
    };
    match kind {
        EntryKind::Requirement => summary.approved_requirements.push(si),
        EntryKind::Decision => summary.decisions.push(si),
        EntryKind::Implementation | EntryKind::Fix | EntryKind::Test => {
            summary.completed_work.push(si);
        }
        EntryKind::Review | EntryKind::Analysis => summary.open_issues.push(si),
    }
    for f in &meta.related_files {
        reported_set.insert(f.clone());
    }
    if let Some(ref details) = meta.details
        && let Some(ref tests) = details.tests
    {
        let cmd = tests.command.as_deref().unwrap_or("test");
        summary.test_results.push(format!(
            "[reported] `{cmd}`: {} passed, {} failed",
            tests.passed, tests.failed
        ));
    }
    summary.source_refs.push(entry_ref);
}
