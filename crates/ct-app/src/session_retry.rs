use std::time::{Duration, Instant};

pub(crate) const MAX_AUTO_SAVE_RETRIES: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveSessionOutcome {
    Saved,
    SavedLocalGlobalPending,
    BlockedByRecovery,
    Failed,
}

pub(crate) fn manual_retry_notice(
    outcome: SaveSessionOutcome,
    workspace_name: &str,
) -> Option<String> {
    match outcome {
        SaveSessionOutcome::Saved => Some("Session saved.".to_string()),
        SaveSessionOutcome::SavedLocalGlobalPending => Some(format!(
            "Saved workspace '{workspace_name}', but global session.toml is still pending retry."
        )),
        SaveSessionOutcome::BlockedByRecovery => Some(format!(
            "Session autosave is paused in recovery mode for '{workspace_name}'; disk file was not overwritten."
        )),
        SaveSessionOutcome::Failed => None,
    }
}

pub(crate) fn active_retry_notice(next_wait: Option<Duration>, err: &str) -> String {
    match next_wait {
        Some(wait) => format!(
            "Session save failed (retrying in {}s): {err}",
            wait.as_secs()
        ),
        None => format!(
            "Session save paused after retries (Command Palette → Retry Save Session): {err}"
        ),
    }
}

pub(crate) fn global_retry_notice(
    workspace_name: &str,
    next_wait: Option<Duration>,
    err: &str,
) -> String {
    match next_wait {
        Some(wait) => format!(
            "Saved '{workspace_name}', but global session.toml failed (retrying in {}s): {err}",
            wait.as_secs()
        ),
        None => format!(
            "Saved '{workspace_name}', but global session.toml paused after retries (Command Palette → Retry Save Session): {err}"
        ),
    }
}

pub(crate) fn cached_exhausted_notice(workspace_name: &str, err: &str) -> String {
    format!(
        "Background autosave paused for '{workspace_name}' after retries (Command Palette → Retry Save Session): {err}"
    )
}

pub(crate) fn aggregate_notices(notices: &[String]) -> Option<String> {
    (!notices.is_empty()).then(|| notices.join(" | "))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CachedRecoveryDecision {
    KeepCachedHealthy,
    ReloadRepairedFromDisk,
    KeepCachedProtected,
}

pub(crate) fn decide_cached_recovery(
    in_recovery: bool,
    disk_repaired: bool,
    cached_live_panes: usize,
) -> CachedRecoveryDecision {
    if !in_recovery {
        CachedRecoveryDecision::KeepCachedHealthy
    } else if disk_repaired && cached_live_panes == 0 {
        CachedRecoveryDecision::ReloadRepairedFromDisk
    } else {
        CachedRecoveryDecision::KeepCachedProtected
    }
}

pub(crate) fn next_retry_backoff(failures: u8) -> Option<Duration> {
    if failures == 0 || failures > MAX_AUTO_SAVE_RETRIES {
        None
    } else {
        Some(Duration::from_secs(1u64 << (failures - 1)))
    }
}

#[derive(Debug, Default, Clone)]
pub(crate) struct AutosaveRetryTracker {
    pub(crate) saved_seq: u64,
    pub(crate) failures: u8,
    pub(crate) failed_seq: u64,
    pub(crate) pending_retry: bool,
    pub(crate) in_flight: bool,
    pub(crate) retry_after: Option<Instant>,
}

impl AutosaveRetryTracker {
    pub(crate) fn should_attempt(&mut self, current_seq: u64, now: Instant) -> bool {
        if self.in_flight || (current_seq == self.saved_seq && !self.pending_retry) {
            return false;
        }
        if self.failures > 0 && current_seq != self.failed_seq {
            // New user edit arrived after failures/exhaustion: start a fresh retry cycle.
            self.failures = 0;
            self.retry_after = None;
        }
        if self.failures > MAX_AUTO_SAVE_RETRIES {
            return false;
        }
        self.retry_after.is_none_or(|at| now >= at)
    }

    pub(crate) fn record_success(&mut self, saved_seq: u64) {
        self.saved_seq = saved_seq;
        self.failures = 0;
        self.failed_seq = 0;
        self.pending_retry = false;
        self.retry_after = None;
    }

    pub(crate) fn record_failure(&mut self, attempted_seq: u64, now: Instant) -> Option<Duration> {
        if self.failed_seq != attempted_seq {
            self.failures = 0;
            self.failed_seq = attempted_seq;
        }
        self.pending_retry = true;
        self.failures = self.failures.saturating_add(1);
        let backoff = next_retry_backoff(self.failures);
        self.retry_after = backoff.map(|d| now + d);
        backoff
    }

    pub(crate) fn reset_for_manual_retry(&mut self) {
        self.failures = 0;
        self.retry_after = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_recovery_decision_protects_any_live_terminal_pane() {
        assert_eq!(
            decide_cached_recovery(false, true, 2),
            CachedRecoveryDecision::KeepCachedHealthy
        );
        // Only truly empty fallback (0 live panes) may auto-reload from repaired disk file.
        assert_eq!(
            decide_cached_recovery(true, true, 0),
            CachedRecoveryDecision::ReloadRepairedFromDisk
        );
        // Even an idle shell (1 live pane, 0 busy jobs) must never be auto-terminated.
        assert_eq!(
            decide_cached_recovery(true, true, 1),
            CachedRecoveryDecision::KeepCachedProtected
        );
        assert_eq!(
            decide_cached_recovery(true, false, 0),
            CachedRecoveryDecision::KeepCachedProtected
        );
    }

    #[test]
    fn next_retry_backoff_is_bounded() {
        let secs: Vec<_> = (0..=6)
            .map(|n| next_retry_backoff(n).map(|d| d.as_secs()))
            .collect();
        assert_eq!(
            secs,
            vec![None, Some(1), Some(2), Some(4), Some(8), Some(16), None]
        );
    }

    #[test]
    fn retry_exhausted_preserves_dirty_and_recovers_on_new_edit_or_manual_retry() {
        let mut tracker = AutosaveRetryTracker::default();
        let mut now = Instant::now();
        let mut failed_saves = 0u8;

        // Simulate 6 consecutive failed saves for edit seq=1 (1 initial + 5 retries).
        for _ in 0..10 {
            if tracker.should_attempt(1, now) {
                failed_saves += 1;
                if let Some(wait) = tracker.record_failure(1, now) {
                    now += wait;
                }
            }
        }
        assert_eq!(failed_saves, MAX_AUTO_SAVE_RETRIES + 1);
        assert!(!tracker.should_attempt(1, now + Duration::from_secs(3600)));
        // Dirty state is still preserved (saved_seq != 1).
        assert_eq!(tracker.saved_seq, 0);

        // A new user edit (seq=2) restarts the retry cycle and succeeds.
        assert!(tracker.should_attempt(2, now));
        tracker.record_success(2);
        assert_eq!(tracker.saved_seq, 2);
        assert!(!tracker.should_attempt(2, now));

        // Exhaust again on seq=3, then manual retry resets and succeeds.
        for _ in 0..=(MAX_AUTO_SAVE_RETRIES + 1) {
            if tracker.should_attempt(3, now)
                && let Some(wait) = tracker.record_failure(3, now)
            {
                now += wait;
            }
        }
        assert!(!tracker.should_attempt(3, now));
        tracker.reset_for_manual_retry();
        assert!(tracker.should_attempt(3, now));
        tracker.record_success(3);
        assert_eq!(tracker.saved_seq, 3);
    }

    #[test]
    fn explicit_failure_at_same_seq_still_retries_until_success() {
        let mut tracker = AutosaveRetryTracker::default();
        let t0 = Instant::now();
        tracker.record_success(1);
        assert!(!tracker.should_attempt(1, t0));

        // Explicit save (e.g. switch/manual) fails at same seq=1 -> must schedule retry.
        let wait = tracker.record_failure(1, t0).expect("first retry backoff");
        assert!(!tracker.should_attempt(1, t0));
        assert!(tracker.should_attempt(1, t0 + wait));

        // Succeeding clears pending_retry so no further redundant saves occur.
        tracker.record_success(1);
        assert!(!tracker.should_attempt(1, t0 + wait + Duration::from_secs(1)));
    }

    #[test]
    fn per_workspace_trackers_isolate_retry_state_across_workspace_switch() {
        let mut tracker_a = AutosaveRetryTracker::default();
        let mut tracker_b = AutosaveRetryTracker::default();
        let t0 = Instant::now();

        let wait_a = tracker_a
            .record_failure(1, t0)
            .expect("workspace A retry backoff");
        // Switching to B and saving B cleanly must NOT cancel A's pending retry.
        tracker_b.record_success(1);
        assert!(!tracker_b.should_attempt(1, t0 + wait_a));
        assert!(tracker_a.should_attempt(1, t0 + wait_a));
    }

    #[test]
    fn manual_retry_notice_never_claims_saved_when_blocked_by_recovery() {
        assert_eq!(
            manual_retry_notice(SaveSessionOutcome::Saved, "Beta").as_deref(),
            Some("Session saved.")
        );
        let recovery_msg =
            manual_retry_notice(SaveSessionOutcome::BlockedByRecovery, "Beta").unwrap();
        assert!(recovery_msg.contains("recovery mode"));
        assert!(!recovery_msg.contains("Session saved."));
        let global_pending =
            manual_retry_notice(SaveSessionOutcome::SavedLocalGlobalPending, "Beta").unwrap();
        assert!(global_pending.contains("session.toml"));
        assert!(!global_pending.contains("Session saved."));
        assert!(manual_retry_notice(SaveSessionOutcome::Failed, "Beta").is_none());
        let cached_msg = cached_exhausted_notice("Alpha", "disk full");
        assert!(cached_msg.contains("Alpha"));
        assert!(cached_msg.contains("Retry Save Session"));
        let global_exhausted = global_retry_notice(
            "Beta",
            None,
            "previous workspace session is still protected",
        );
        assert!(global_exhausted.contains("Beta"));
        assert!(global_exhausted.contains("paused after retries"));
        let combined = aggregate_notices(&[cached_msg, global_exhausted]).unwrap();
        assert!(combined.contains("Alpha"));
        assert!(combined.contains("Beta"));
    }

    #[test]
    fn in_flight_prevents_overlapping_writes_for_same_workspace() {
        let mut tracker = AutosaveRetryTracker::default();
        let now = Instant::now();
        assert!(tracker.should_attempt(1, now));
        tracker.in_flight = true;
        assert!(!tracker.should_attempt(1, now));
        assert!(!tracker.should_attempt(2, now));
        tracker.in_flight = false;
        assert!(tracker.should_attempt(2, now));
    }
}
