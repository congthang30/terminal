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
use crate::shared_runtime::session_sync_parse::ParsedSessionMessage;
use crate::shared_runtime::sessions::{NativeIdentityStatus, StartSessionInput};

pub(crate) fn commit_synced_messages(
    store: &mut ContextStore,
    provider: &str,
    display_name: &str,
    native_sid: &str,
    msgs: &[ParsedSessionMessage],
    activity_ms: i64,
) -> usize {
    if msgs.is_empty() {
        return 0;
    }
    let Ok(provider_id) = ProviderId::parse(provider) else {
        return 0;
    };
    let hash = sha256_hex(format!("{provider}|{native_sid}").as_bytes());
    let short = &hash[..16];
    let (Ok(session_id), Ok(conv_id)) = (
        SessionId::parse(format!("ses_{provider}_{short}")),
        ConversationId::parse(format!("cv_{provider}_{short}")),
    ) else {
        return 0;
    };
    let (instance_id, agent_id, resolved_name) = resolve_sync_identity(
        store,
        provider,
        display_name,
        native_sid,
        &provider_id,
        &session_id,
        short,
    );

    if !ensure_sync_agent_and_session(
        store,
        provider,
        &resolved_name,
        native_sid,
        &provider_id,
        &agent_id,
        &instance_id,
        &session_id,
        activity_ms,
    ) {
        return 0;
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

    // Place the newest message at `activity_ms` so sorting by last_activity_at DESC picks the latest session.
    let base_ts = activity_ms.saturating_sub(msgs.len().saturating_sub(1) as i64);
    let mut batch_inputs = Vec::with_capacity(msgs.len());
    for (idx, msg) in msgs.iter().enumerate() {
        let Ok(mid) = MessageId::generate() else {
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
    if batch_inputs.len() > 1
        && let Ok(n) = store.capture_conversation_messages_batch(batch_inputs.clone())
    {
        return n;
    }
    let mut inserted = 0usize;
    for input in batch_inputs {
        if let Ok(rec) = store.capture_conversation_message(input)
            && !rec.was_duplicate
        {
            inserted += 1;
        }
    }
    inserted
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
    now_ms: i64,
) -> bool {
    if store.get_agent_instance(instance_id).is_err()
        && store
            .register_agent_instance(RegisterAgentInstance {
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
            .is_err()
    {
        return false;
    }
    match store.get_runtime_session(session_id) {
        Ok(existing) => {
            if existing.identity_status == NativeIdentityStatus::Rejected {
                return false;
            }
            if existing.ended_at.is_some() {
                if existing.identity_status != NativeIdentityStatus::Verified {
                    return false;
                }
                if !store
                    .reopen_verified_native_session(session_id, now_ms)
                    .unwrap_or(false)
                {
                    return false;
                }
            }
        }
        Err(_) => {
            if store
                .start_runtime_session(StartSessionInput {
                    session_id: session_id.clone(),
                    instance_id: instance_id.clone(),
                    provider_session_id: None,
                    terminal_id: format!("tui-{provider}"),
                    parent_session_id: None,
                    current_thread_id: None,
                    identity_status: NativeIdentityStatus::Unverified,
                    started_at: now_ms,
                })
                .is_err()
            {
                return false;
            }
            if store
                .verify_runtime_session(
                    session_id,
                    SessionVerificationEvidence {
                        provider_id: provider_id.clone(),
                        provider_session_id: native_sid.chars().take(240).collect(),
                        source_method: CaptureMethod::SessionFile,
                        verified_at: now_ms,
                    },
                )
                .is_err()
            {
                return false;
            }
        }
    }
    true
}
