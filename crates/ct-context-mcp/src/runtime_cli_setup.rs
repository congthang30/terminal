use std::process::ExitCode;

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ConversationId, ProviderId, SessionId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureMethod, ConversationSharingScope,
    CreateConversationInput, NativeIdentityStatus, RegisterAgentInstance,
    SessionVerificationEvidence, StartSessionInput,
};

use crate::runtime_cli::flag_val;

pub(crate) fn parse_scope(raw: Option<&str>) -> AgentPermissionScope {
    match raw {
        Some("private") => AgentPermissionScope::Private,
        Some("thread_shared") => AgentPermissionScope::ThreadShared,
        Some("workspace_shared") => AgentPermissionScope::WorkspaceShared,
        _ => AgentPermissionScope::FullConversationShared,
    }
}

pub(crate) fn ensure_agent_registered(
    store: &mut ContextStore,
    instance_id: &AgentInstanceId,
    provider_id: &ProviderId,
    display_name: String,
    terminal_id: String,
    scope: AgentPermissionScope,
    now_ms: i64,
) -> Result<(), ExitCode> {
    if store.get_agent_instance(instance_id).is_ok() {
        return Ok(());
    }
    let agent_id = AgentId::parse(format!("agent_{}", instance_id.as_str()))
        .or_else(|_| AgentId::generate())
        .map_err(|_| ExitCode::from(1))?;
    store
        .register_agent_instance(RegisterAgentInstance {
            agent_id,
            instance_id: instance_id.clone(),
            provider_id: provider_id.clone(),
            display_name,
            terminal_id,
            capabilities: Vec::new(),
            permission_scope: scope,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms,
        })
        .map_err(|e| {
            eprintln!("register agent failed: {e}");
            ExitCode::from(1)
        })?;
    Ok(())
}

pub(crate) fn ensure_session(
    store: &mut ContextStore,
    args: &[String],
    instance_id: &AgentInstanceId,
    provider_id: &ProviderId,
    parsed_sid: Option<String>,
    now_ms: i64,
) -> Result<SessionId, ExitCode> {
    let session_id = flag_val(args, "--session-id")
        .and_then(|s| SessionId::parse(s).ok())
        .map_or_else(|| SessionId::generate().map_err(|_| ExitCode::from(1)), Ok)?;
    if store.get_runtime_session(&session_id).is_ok() {
        return Ok(session_id);
    }
    let native_sid = parsed_sid
        .or_else(|| flag_val(args, "--provider-session-id"))
        .unwrap_or_else(|| format!("native_{}", session_id.as_str()));
    store
        .start_runtime_session(StartSessionInput {
            session_id: session_id.clone(),
            instance_id: instance_id.clone(),
            provider_session_id: None,
            terminal_id: "cli-runtime".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: now_ms,
        })
        .map_err(|e| {
            eprintln!("start session failed: {e}");
            ExitCode::from(1)
        })?;
    store
        .verify_runtime_session(
            &session_id,
            SessionVerificationEvidence {
                provider_id: provider_id.clone(),
                provider_session_id: native_sid,
                source_method: CaptureMethod::StructuredStream,
                verified_at: now_ms,
            },
        )
        .map_err(|e| {
            eprintln!("verify session failed: {e}");
            ExitCode::from(1)
        })?;
    Ok(session_id)
}

pub(crate) fn ensure_conversation(
    store: &mut ContextStore,
    args: &[String],
    session_id: &SessionId,
    scope: AgentPermissionScope,
    now_ms: i64,
) -> Result<ConversationId, ExitCode> {
    let conv_id = flag_val(args, "--conversation-id")
        .and_then(|s| ConversationId::parse(s).ok())
        .map_or_else(
            || ConversationId::generate().map_err(|_| ExitCode::from(1)),
            Ok,
        )?;
    let conv_scope = match scope {
        AgentPermissionScope::Private => ConversationSharingScope::Private,
        AgentPermissionScope::TaskShared => ConversationSharingScope::TaskShared,
        AgentPermissionScope::ThreadShared => ConversationSharingScope::ThreadShared,
        AgentPermissionScope::WorkspaceShared => ConversationSharingScope::WorkspaceShared,
        AgentPermissionScope::FullConversationShared => {
            ConversationSharingScope::FullConversationShared
        }
    };
    if let Err(err) = store.create_conversation(CreateConversationInput {
        conversation_id: conv_id.clone(),
        session_id: session_id.clone(),
        provider_conversation_id: flag_val(args, "--provider-conversation-id"),
        thread_id: None,
        sharing_scope: conv_scope,
        started_at: now_ms,
    }) {
        tracing::debug!(error = %err, "create_conversation skipped (already exists or rejected)");
    }
    Ok(conv_id)
}
