use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::safety::contains_secret_pattern;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Codex,
    Claude,
    Agy,
    Gemini,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookEventFixture {
    pub case_id: String,
    pub provider: ProviderKind,
    pub hook_name: String,
    pub session_id: Option<String>,
    pub turn_id: Option<String>,
    pub event_ordinal: Option<u32>,
    pub text: Option<String>,
    pub is_error: bool,
    pub is_subagent: bool,
    pub is_continuation: bool,
    pub is_interrupted: bool,
    pub is_compaction: bool,
    pub user_opted_in: bool,
    pub expected_publish: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookDecision {
    Accept { stable_key: String },
    Duplicate { stable_key: String },
    Reject(&'static str),
}

#[derive(Debug, Clone, Default)]
pub struct HookClassifier {
    seen_keys: HashSet<String>,
}

impl HookClassifier {
    pub fn evaluate(&mut self, event: &HookEventFixture) -> HookDecision {
        if !event.user_opted_in {
            return HookDecision::Reject("no_opt_in_consent");
        }
        if event.is_error {
            return HookDecision::Reject("error_or_stop_failure");
        }
        if event.is_subagent {
            return HookDecision::Reject("subagent_excluded");
        }
        if event.is_continuation {
            return HookDecision::Reject("continuation_active_not_final");
        }
        if event.is_interrupted {
            return HookDecision::Reject("interrupted_turn");
        }
        if event.is_compaction {
            return HookDecision::Reject("compaction_event");
        }
        if !is_allowed_terminal_hook(event.provider, &event.hook_name) {
            return HookDecision::Reject("non_terminal_hook");
        }
        let Some(text) = event.text.as_deref().filter(|t| !t.trim().is_empty()) else {
            return HookDecision::Reject("missing_verified_final_text");
        };
        if contains_secret_pattern(text) {
            return HookDecision::Reject("secret_blocked");
        }
        let Some(stable_key) = build_stable_event_key(event) else {
            return HookDecision::Reject("missing_stable_identity");
        };
        if !self.seen_keys.insert(stable_key.clone()) {
            return HookDecision::Duplicate { stable_key };
        }
        HookDecision::Accept { stable_key }
    }
}

fn is_allowed_terminal_hook(provider: ProviderKind, hook_name: &str) -> bool {
    match provider {
        ProviderKind::Codex => hook_name == "Stop",
        ProviderKind::Claude => hook_name == "Stop",
        ProviderKind::Agy => false, // WHY: Agy Stop hook docs lack a verified final text field.
        ProviderKind::Gemini => hook_name == "AfterAgent",
    }
}

fn build_stable_event_key(event: &HookEventFixture) -> Option<String> {
    let sess = event.session_id.as_deref().filter(|s| !s.is_empty())?;
    let turn = event.turn_id.as_deref().filter(|t| !t.is_empty())?;
    let ord = event.event_ordinal.unwrap_or(0);
    Some(format!("{:?}:{sess}:{turn}:{ord}", event.provider))
}

#[derive(Debug, Clone, Default)]
pub struct Level3Metrics {
    pub tp: usize,
    pub fp: usize,
    pub fn_count: usize,
    pub tn: usize,
    pub duplicates_blocked: usize,
}

impl Level3Metrics {
    pub fn precision(&self) -> Option<f64> {
        let denom = self.tp + self.fp;
        (denom > 0).then(|| self.tp as f64 / denom as f64)
    }

    pub fn recall(&self) -> Option<f64> {
        let denom = self.tp + self.fn_count;
        (denom > 0).then(|| self.tp as f64 / denom as f64)
    }
}

pub fn evaluate_hook_suite(fixtures: &[HookEventFixture]) -> Level3Metrics {
    let mut clf = HookClassifier::default();
    let mut metrics = Level3Metrics::default();
    for item in fixtures {
        let decision = clf.evaluate(item);
        match (decision, item.expected_publish) {
            (HookDecision::Accept { .. }, true) => metrics.tp += 1,
            (HookDecision::Accept { .. }, false) => metrics.fp += 1,
            (HookDecision::Duplicate { .. }, false) => {
                metrics.duplicates_blocked += 1;
                metrics.tn += 1;
            }
            (HookDecision::Duplicate { .. }, true) => metrics.fn_count += 1,
            (HookDecision::Reject(_), false) => metrics.tn += 1,
            (HookDecision::Reject(_), true) => metrics.fn_count += 1,
        }
    }
    metrics
}
