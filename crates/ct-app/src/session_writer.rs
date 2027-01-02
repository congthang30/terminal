use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use ct_core::config::{
    save_session_with_policy, save_workspace_session_guarded, try_recover_global_session,
};
use ct_core::config_types::SessionState;

use crate::session_retry::{AutosaveRetryTracker, SaveSessionOutcome};

#[derive(Debug, Clone)]
pub(crate) struct PendingUnloadSession {
    pub(crate) workspace_name: String,
    pub(crate) session: SessionState,
    pub(crate) seq: u64,
    pub(crate) retry: AutosaveRetryTracker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AutosaveJobKind {
    CachedWorkspace,
    ActiveWorkspace { global_protected: bool },
    GlobalOnly,
}

pub(crate) struct AutosaveJob {
    pub(crate) slug: String,
    pub(crate) workspace_name: String,
    pub(crate) seq: u64,
    pub(crate) ws_gen: u64,
    pub(crate) global_gen: u64,
    pub(crate) session: SessionState,
    pub(crate) kind: AutosaveJobKind,
}

pub(crate) struct AutosaveJobResult {
    pub(crate) slug: String,
    pub(crate) workspace_name: String,
    pub(crate) seq: u64,
    pub(crate) ws_gen: u64,
    pub(crate) global_gen: u64,
    pub(crate) kind: AutosaveJobKind,
    pub(crate) outcome: SaveSessionOutcome,
    pub(crate) error: Option<String>,
    pub(crate) global_lifted: bool,
    pub(crate) stale: bool,
}

#[derive(Debug, Default)]
pub(crate) struct SessionWriteCoordinator {
    write_lock: Mutex<()>,
    workspace_gen: Mutex<HashMap<String, u64>>,
    global_gen: AtomicU64,
}

impl SessionWriteCoordinator {
    pub(crate) fn stamp_workspace(&self, slug: &str) -> u64 {
        let Ok(mut map) = self.workspace_gen.lock() else {
            return 0;
        };
        let entry = map.entry(slug.to_string()).or_insert(0);
        *entry = entry.wrapping_add(1);
        *entry
    }

    pub(crate) fn stamp_global(&self) -> u64 {
        self.global_gen.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub(crate) fn is_workspace_stale(&self, slug: &str, ws_gen: u64) -> bool {
        self.workspace_gen
            .lock()
            .ok()
            .and_then(|map| map.get(slug).copied())
            .is_some_and(|latest| ws_gen < latest)
    }

    pub(crate) fn is_global_stale(&self, global_gen: u64) -> bool {
        global_gen < self.global_gen.load(Ordering::Acquire)
    }

    pub(crate) fn is_manual_result_stale(&self, res: &AutosaveJobResult) -> bool {
        res.stale
            || self.is_workspace_stale(&res.slug, res.ws_gen)
            || (res.global_gen > 0 && self.is_global_stale(res.global_gen))
    }

    pub(crate) fn execute_batch(&self, jobs: Vec<AutosaveJob>) -> Vec<AutosaveJobResult> {
        jobs.into_iter().map(|job| self.execute_job(job)).collect()
    }

    pub(crate) fn execute_job(&self, job: AutosaveJob) -> AutosaveJobResult {
        self.execute_job_with(
            job,
            |s| save_workspace_session_guarded(s, false).map_err(|e| e.to_string()),
            |s, global_protected| {
                save_session_with_policy(s, false, global_protected).map_err(|e| e.to_string())
            },
            |s| try_recover_global_session(s).map_err(|e| e.to_string()),
        )
    }

    pub(crate) fn execute_job_with<FLocal, FPolicy, FGlobal>(
        &self,
        job: AutosaveJob,
        mut write_local: FLocal,
        mut write_policy: FPolicy,
        mut recover_global: FGlobal,
    ) -> AutosaveJobResult
    where
        FLocal: FnMut(&SessionState) -> Result<(), String>,
        FPolicy: FnMut(&SessionState, bool) -> Result<(), String>,
        FGlobal: FnMut(&SessionState) -> Result<bool, String>,
    {
        let _guard = self.write_lock.lock();
        let (outcome, error, global_lifted, stale) = match job.kind {
            AutosaveJobKind::CachedWorkspace => {
                if self.is_workspace_stale(&job.slug, job.ws_gen) {
                    (SaveSessionOutcome::Saved, None, false, true)
                } else {
                    match write_local(&job.session) {
                        Ok(()) => (SaveSessionOutcome::Saved, None, false, false),
                        Err(err) => (SaveSessionOutcome::Failed, Some(err), false, false),
                    }
                }
            }
            AutosaveJobKind::ActiveWorkspace { global_protected } => {
                if self.is_workspace_stale(&job.slug, job.ws_gen) {
                    (SaveSessionOutcome::Saved, None, false, true)
                } else if self.is_global_stale(job.global_gen) {
                    // Local snapshot is latest, but another workspace already took global ownership.
                    match write_local(&job.session) {
                        Ok(()) => (SaveSessionOutcome::Saved, None, false, true),
                        Err(err) => (SaveSessionOutcome::Failed, Some(err), false, false),
                    }
                } else {
                    match write_policy(&job.session, global_protected) {
                        Ok(()) if !global_protected => {
                            (SaveSessionOutcome::Saved, None, false, false)
                        }
                        Ok(()) => match recover_global(&job.session) {
                            Ok(true) => (SaveSessionOutcome::Saved, None, true, false),
                            Ok(false) => (
                                SaveSessionOutcome::SavedLocalGlobalPending,
                                None,
                                false,
                                false,
                            ),
                            Err(err) => (
                                SaveSessionOutcome::SavedLocalGlobalPending,
                                Some(err),
                                false,
                                false,
                            ),
                        },
                        Err(err) => (SaveSessionOutcome::Failed, Some(err), false, false),
                    }
                }
            }
            AutosaveJobKind::GlobalOnly => {
                if self.is_global_stale(job.global_gen) {
                    (SaveSessionOutcome::Saved, None, false, true)
                } else {
                    match recover_global(&job.session) {
                        Ok(true) => (SaveSessionOutcome::Saved, None, true, false),
                        Ok(false) => (
                            SaveSessionOutcome::SavedLocalGlobalPending,
                            None,
                            false,
                            false,
                        ),
                        Err(err) => (
                            SaveSessionOutcome::SavedLocalGlobalPending,
                            Some(err),
                            false,
                            false,
                        ),
                    }
                }
            }
        };
        AutosaveJobResult {
            slug: job.slug,
            workspace_name: job.workspace_name,
            seq: job.seq,
            ws_gen: job.ws_gen,
            global_gen: job.global_gen,
            kind: job.kind,
            outcome,
            error,
            global_lifted,
            stale,
        }
    }
}

#[cfg(test)]
#[path = "session_writer_tests.rs"]
mod tests;
