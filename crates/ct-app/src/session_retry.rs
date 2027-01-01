use std::time::{Duration, Instant};

pub(crate) const MAX_AUTO_SAVE_RETRIES: u8 = 5;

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
    pub(crate) retry_after: Option<Instant>,
}

impl AutosaveRetryTracker {
    pub(crate) fn should_attempt(&mut self, current_seq: u64, now: Instant) -> bool {
        if current_seq == self.saved_seq {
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
        self.retry_after = None;
    }

    pub(crate) fn record_failure(&mut self, attempted_seq: u64, now: Instant) -> Option<Duration> {
        if self.failed_seq != attempted_seq {
            self.failures = 0;
            self.failed_seq = attempted_seq;
        }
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
        let secs: Vec<Option<u64>> = (0..=6)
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
}
