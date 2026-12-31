use ct_core::config::workspace_session_slug;
use ct_core::context::{
    AuthorizationMode, GrantBinding, LiveConnectionRecord, ProviderId, ThreadId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneBadgePhase {
    Connecting,
    ReadOnly,
    ReadWrite,
    SingleDoc,
    Error,
}

pub fn format_pane_badge(thread_title: &str, phase: PaneBadgePhase) -> String {
    match phase {
        PaneBadgePhase::Connecting => format!("{thread_title} · Connecting…"),
        PaneBadgePhase::ReadOnly => format!("{thread_title} · RO"),
        PaneBadgePhase::ReadWrite => format!("{thread_title} · R/W"),
        PaneBadgePhase::SingleDoc => format!("{thread_title} · 1-Doc"),
        PaneBadgePhase::Error => format!("{thread_title} · Auth Error"),
    }
}

pub fn badge_phase_for_mode(mode: &AuthorizationMode) -> PaneBadgePhase {
    match mode {
        AuthorizationMode::ReadOnly => PaneBadgePhase::ReadOnly,
        AuthorizationMode::SingleDocument(_) => PaneBadgePhase::SingleDoc,
        AuthorizationMode::ExplicitUserThreadWrite | AuthorizationMode::ConversationBound(_) => {
            PaneBadgePhase::ReadWrite
        }
    }
}

pub fn extract_local_pane_id(workspace_root: &str, managed_key: &str) -> Option<String> {
    let prefix = format!("{}:", workspace_session_slug("ws", workspace_root));
    managed_key
        .strip_prefix(&prefix)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn parse_provider_filter(raw: Option<&str>) -> (Option<ProviderId>, bool) {
    match raw.map(str::trim) {
        None | Some("") => (None, false),
        Some("unknown") => (None, true),
        Some(other) => (ProviderId::parse(other).ok(), false),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EligibleHandoffTarget {
    pub principal: String,
    pub display_name: String,
    pub provider_label: String,
    pub status_label: String,
    pub scope_label: String,
}

pub fn eligible_handoff_targets_for_thread(
    thread_id: &ThreadId,
    grants: &[GrantBinding],
    connections: &[LiveConnectionRecord],
) -> Vec<EligibleHandoffTarget> {
    let mut out = Vec::new();
    for g in grants {
        if &g.thread_id != thread_id
            || g.scope.single_doc_ref.is_some()
            || g.scope.allowed_write_kinds.is_empty()
        {
            continue;
        }
        if out
            .iter()
            .any(|t: &EligibleHandoffTarget| t.principal == g.principal)
        {
            continue;
        }
        let live = connections
            .iter()
            .find(|c| c.grant_id.as_ref() == Some(&g.id) || c.principal == g.principal);
        let display_name = live
            .map(|c| c.author_label.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| g.principal.clone());
        let provider_label = live
            .and_then(|c| c.provider.as_ref())
            .map(|p| p.as_str().to_string())
            .unwrap_or_else(|| "unknown".into());
        let status_label = live
            .map(|c| c.status.label().to_string())
            .unwrap_or_else(|| "Awaiting connect".into());
        let scope_label = if g.conversation_key.is_some() {
            "Conv R/W".into()
        } else {
            "Thread R/W".into()
        };
        out.push(EligibleHandoffTarget {
            principal: g.principal.clone(),
            display_name,
            provider_label,
            status_label,
            scope_label,
        });
    }
    out
}

pub fn should_apply_thread_callback(
    cur_ws_epoch: u64,
    cb_ws_epoch: u64,
    cur_thread_epoch: u64,
    cb_thread_epoch: u64,
) -> bool {
    cur_ws_epoch == cb_ws_epoch && cur_thread_epoch == cb_thread_epoch
}

pub fn should_trigger_live_refresh(
    last_epoch: Option<&ct_core::context::StoreEpoch>,
    last_rev: i64,
    next_epoch: &ct_core::context::StoreEpoch,
    next_rev: i64,
) -> bool {
    next_rev != last_rev || last_epoch != Some(next_epoch)
}

#[cfg(test)]
#[path = "context_state_tests.rs"]
mod tests;
