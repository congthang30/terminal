use crate::context::digest::sha256_hex;
use crate::context::{
    AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
};
use crate::shared_runtime::conversations::{
    CaptureConfidence, CaptureMessageInput, CaptureMethod, ConversationSharingScope,
    CreateConversationInput, MessageCompletionState,
};
use crate::shared_runtime::identity::{
    AgentPermissionScope, AgentRuntimeStatus, RegisterAgentInstance,
};
use crate::shared_runtime::session_ops::SessionVerificationEvidence;
use crate::shared_runtime::session_sync::NativeSyncReport;
use crate::shared_runtime::session_sync_parse::ParsedSessionMessage;
use crate::shared_runtime::sessions::{NativeIdentityStatus, StartSessionInput};

enum SessionEnsureOutcome {
    Ready,
    UnchangedEnded,
    Failed(String),
}

pub(crate) fn commit_synced_messages(
    store: &mut ContextStore,
    provider: &str,
    display_name: &str,
    native_sid: &str,
    msgs: &[ParsedSessionMessage],
    activity_ms: i64,
    report: &mut NativeSyncReport,
) {
    if msgs.is_empty() {
        return;
    }
    report.scanned_sessions += 1;
    let Ok(provider_id) = ProviderId::parse(provider) else {
        report.record_failure("invalid provider id".into());
        return;
    };
    let hash = sha256_hex(format!("{provider}|{native_sid}").as_bytes());
    let short = &hash[..16];
    let (Ok(session_id), Ok(conv_id)) = (
        SessionId::parse(format!("ses_{provider}_{short}")),
        ConversationId::parse(format!("cv_{provider}_{short}")),
    ) else {
        report.record_failure("invalid session or conversation id".into());
        return;
    };
    match store.conversation_was_deleted(&conv_id) {
        Ok(true) => return,
        Ok(false) => {}
        Err(err) => {
            report.record_failure(format!(
                "{provider} conversation lookup failed: {}",
                err.message
            ));
            return;
        }
    }
    let (instance_id, agent_id, resolved_name) = resolve_sync_identity(
        store,
        provider,
        display_name,
        native_sid,
        &provider_id,
        &session_id,
        short,
    );

    let event_ids: Vec<&str> = msgs.iter().map(|m| m.source_event_id.as_str()).collect();
    match ensure_sync_agent_and_session(
        store,
        provider,
        &resolved_name,
        native_sid,
        &provider_id,
        &agent_id,
        &instance_id,
        &session_id,
        &event_ids,
        activity_ms,
    ) {
        SessionEnsureOutcome::Ready => {}
        SessionEnsureOutcome::UnchangedEnded => {
            report.duplicate_messages += msgs.len();
            return;
        }
        SessionEnsureOutcome::Failed(reason) => {
            report.record_failure(reason);
            return;
        }
    }

    if let Err(err) = store.create_conversation(CreateConversationInput {
        conversation_id: conv_id.clone(),
        session_id,
        provider_conversation_id: Some(native_sid.chars().take(240).collect()),
        thread_id: None,
        sharing_scope: ConversationSharingScope::FullConversationShared,
        started_at: activity_ms.saturating_sub(msgs.len() as i64),
    }) {
        tracing::debug!(error = %err, "synced conversation create skipped (already exists)");
    }

    let base_ts = activity_ms.saturating_sub(msgs.len().saturating_sub(1) as i64);
    let mut batch_inputs = Vec::with_capacity(msgs.len());
    for (idx, msg) in msgs.iter().enumerate() {
        let Ok(mid) = MessageId::generate() else {
            report.record_failure("message id generation failed".into());
            continue;
        };
        let ts = base_ts.saturating_add(idx as i64);
        batch_inputs.push(CaptureMessageInput {
            message_id: mid,
            conversation_id: conv_id.clone(),
            role: msg.role,
            source_timestamp: Some(ts),
            source_event_id: msg.source_event_id.clone(),
            body: msg.body.clone(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::SessionFile,
            confidence: CaptureConfidence::Verified,
            captured_at: ts,
            agent_instance_id: Some(instance_id.clone()),
        });
    }
    if batch_inputs.len() > 1 {
        match store.capture_conversation_messages_batch(batch_inputs.clone()) {
            Ok(n) => {
                report.inserted_messages += n;
                report.duplicate_messages += batch_inputs.len().saturating_sub(n);
                return;
            }
            Err(err) => {
                tracing::debug!(error = %err, "batch capture fallback to per-message");
            }
        }
    }
    let mut had_error = false;
    for input in batch_inputs {
        match store.capture_conversation_message(input) {
            Ok(rec) if !rec.was_duplicate => report.inserted_messages += 1,
            Ok(_) => report.duplicate_messages += 1,
            Err(err) => {
                had_error = true;
                report.last_error = Some(format!("{:?}: {}", err.code, err.message));
            }
        }
    }
    if had_error {
        report.failed_sessions += 1;
    }
}

fn resolve_sync_identity(
    store: &ContextStore,
    provider: &str,
    fallback_prefix: &str,
    native_sid: &str,
    provider_id: &ProviderId,
    session_id: &SessionId,
    short: &str,
) -> (AgentInstanceId, AgentId, String) {
    if let Ok(existing) = store.get_runtime_session(session_id)
        && let Ok(agent_id) = AgentId::parse(format!("agent_{provider}_{short}"))
    {
        return (existing.instance_id, agent_id, fallback_prefix.to_string());
    }
    if let Ok(active_sessions) = store.list_runtime_sessions(true)
        && let Some(exact) = active_sessions.iter().find(|s| {
            &s.provider_id == provider_id && s.provider_session_id.as_deref() == Some(native_sid)
        })
        && let Ok(agent_id) = AgentId::parse(format!("agent_{provider}_{short}"))
    {
        return (
            exact.instance_id.clone(),
            agent_id,
            fallback_prefix.to_string(),
        );
    }
    let existing_count = store
        .list_agent_instances()
        .map(|list| {
            list.iter()
                .filter(|a| &a.provider_id == provider_id)
                .count()
        })
        .unwrap_or(0);
    let base_label = fallback_prefix
        .split_whitespace()
        .next()
        .unwrap_or(provider);
    let label = format!("{base_label} {:02}", existing_count + 1);
    let iid =
        AgentInstanceId::parse(format!("ag_{provider}_{short}")).unwrap_or_else(|_| unreachable!());
    let aid =
        AgentId::parse(format!("agent_{provider}_{short}")).unwrap_or_else(|_| unreachable!());
    (iid, aid, label)
}

#[allow(
    clippy::too_many_arguments,
    reason = "internal helper consolidating idempotent agent + verified session setup"
)]
fn ensure_sync_agent_and_session(
    store: &mut ContextStore,
    provider: &str,
    display_name: &str,
    native_sid: &str,
    provider_id: &ProviderId,
    agent_id: &AgentId,
    instance_id: &AgentInstanceId,
    session_id: &SessionId,
    event_ids: &[&str],
    now_ms: i64,
) -> SessionEnsureOutcome {
    if store.get_agent_instance(instance_id).is_err()
        && let Err(err) = store.register_agent_instance(RegisterAgentInstance {
            agent_id: agent_id.clone(),
            instance_id: instance_id.clone(),
            provider_id: provider_id.clone(),
            display_name: display_name.to_string(),
            terminal_id: format!("tui-{provider}"),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::FullConversationShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms,
        })
    {
        return SessionEnsureOutcome::Failed(format!("agent register failed: {}", err.message));
    }
    match store.get_runtime_session(session_id) {
        Ok(existing) => {
            if existing.identity_status == NativeIdentityStatus::Rejected {
                return SessionEnsureOutcome::Failed("session identity is rejected".into());
            }
            if existing.ended_at.is_some() {
                if existing.identity_status != NativeIdentityStatus::Verified {
                    return SessionEnsureOutcome::Failed("unverified ended session".into());
                }
                match store.has_unrecorded_session_events(provider_id, session_id, event_ids) {
                    Ok(false) => return SessionEnsureOutcome::UnchangedEnded,
                    Ok(true) => {
                        if !store
                            .reopen_verified_native_session(session_id, now_ms)
                            .unwrap_or(false)
                        {
                            return SessionEnsureOutcome::Failed(
                                "failed to resume verified session".into(),
                            );
                        }
                    }
                    Err(err) => {
                        return SessionEnsureOutcome::Failed(format!(
                            "receipt check failed: {}",
                            err.message
                        ));
                    }
                }
            }
        }
        Err(_) => {
            if let Err(err) = store.start_runtime_session(StartSessionInput {
                session_id: session_id.clone(),
                instance_id: instance_id.clone(),
                provider_session_id: None,
                terminal_id: format!("tui-{provider}"),
                parent_session_id: None,
                current_thread_id: None,
                identity_status: NativeIdentityStatus::Unverified,
                started_at: now_ms,
            }) {
                return SessionEnsureOutcome::Failed(format!(
                    "session start failed: {}",
                    err.message
                ));
            }
            if let Err(err) = store.verify_runtime_session(
                session_id,
                SessionVerificationEvidence {
                    provider_id: provider_id.clone(),
                    provider_session_id: native_sid.chars().take(240).collect(),
                    source_method: CaptureMethod::SessionFile,
                    verified_at: now_ms,
                },
            ) {
                return SessionEnsureOutcome::Failed(format!(
                    "session verify failed: {}",
                    err.message
                ));
            }
        }
    }
    SessionEnsureOutcome::Ready
}
