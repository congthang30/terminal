use rusqlite::OptionalExtension;

use crate::context::{AgentInstanceId, ContextError, ContextStore, MessageId, SessionId};

use super::decode::{parse_completion, parse_role};
use super::retrieval_types::{
    CapturedConversationMessage, ConversationMessagePage, MAX_CONVERSATION_PAGE_SIZE,
    ReadConversationInput,
};
use super::types::ConversationSharingScope;

impl ContextStore {
    pub fn read_conversation_messages(
        &self,
        input: ReadConversationInput,
    ) -> Result<ConversationMessagePage, ContextError> {
        validate_read_input(&input)?;
        let workspace_id = self.workspace_id();
        let access = load_conversation_access(self, &input)?;
        authorize_conversation_access(&access)?;
        load_conversation_page(self, workspace_id.as_str(), input, access.session_id)
    }
}

struct ConversationAccess {
    session_id: SessionId,
    owner_instance: AgentInstanceId,
    reader_instance: AgentInstanceId,
    conversation_scope: ConversationSharingScope,
    conversation_thread: Option<String>,
    reader_scope: String,
    reader_thread: Option<String>,
}

fn validate_read_input(input: &ReadConversationInput) -> Result<(), ContextError> {
    if input.limit == 0 || input.limit > MAX_CONVERSATION_PAGE_SIZE {
        return Err(ContextError::invalid(
            "conversation page limit is out of range",
        ));
    }
    if input.offset > i64::MAX as usize {
        return Err(ContextError::invalid(
            "conversation page offset is out of range",
        ));
    }
    Ok(())
}

fn load_conversation_access(
    store: &ContextStore,
    input: &ReadConversationInput,
) -> Result<ConversationAccess, ContextError> {
    let workspace = store.workspace_id().as_str();
    let row = store
        .conn
        .query_row(
            "SELECT c.session_id,s.instance_id,c.sharing_scope,c.thread_id,
                i.permission_scope_json,i.current_thread_id
         FROM conversation c JOIN runtime_session s ON s.session_id=c.session_id
         JOIN agent_instance i ON i.workspace_id=c.workspace_id
         WHERE c.workspace_id=?1 AND c.conversation_id=?2 AND c.deleted_ms IS NULL
           AND i.instance_id=?3",
            rusqlite::params![
                workspace,
                input.conversation_id.as_str(),
                input.requesting_instance_id.as_str()
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            },
        )
        .optional()
        .map_err(crate::context::error::map_sqlite_error)?;
    let Some((session, owner, shared, conversation_thread, permissions, reader_thread)) = row
    else {
        return Err(ContextError::denied(
            "conversation or requesting agent is unavailable",
        ));
    };
    let scope = ConversationSharingScope::parse(&shared)?;
    let reader_scope: String = serde_json::from_str(&permissions)
        .map_err(|_| ContextError::incompatible("stored agent permission scope invalid"))?;
    Ok(ConversationAccess {
        session_id: SessionId::parse(session)?,
        owner_instance: AgentInstanceId::parse(owner)?,
        reader_instance: input.requesting_instance_id.clone(),
        conversation_scope: scope,
        conversation_thread,
        reader_scope,
        reader_thread,
    })
}

pub(crate) fn can_read_conversation_scope(
    owner_instance: &str,
    reader_instance: &str,
    conversation_scope: ConversationSharingScope,
    conversation_thread: Option<&str>,
    reader_scope: &str,
    reader_thread: Option<&str>,
) -> bool {
    if owner_instance == reader_instance {
        return true;
    }
    match conversation_scope {
        ConversationSharingScope::Private | ConversationSharingScope::TaskShared => false,
        ConversationSharingScope::ThreadShared => {
            conversation_thread.is_some()
                && conversation_thread == reader_thread
                && matches!(
                    reader_scope,
                    "thread_shared" | "workspace_shared" | "full_conversation_shared"
                )
        }
        ConversationSharingScope::WorkspaceShared => {
            matches!(
                reader_scope,
                "workspace_shared" | "full_conversation_shared"
            )
        }
        ConversationSharingScope::FullConversationShared => {
            reader_scope == "full_conversation_shared"
        }
    }
}

fn authorize_conversation_access(access: &ConversationAccess) -> Result<(), ContextError> {
    if can_read_conversation_scope(
        access.owner_instance.as_str(),
        access.reader_instance.as_str(),
        access.conversation_scope,
        access.conversation_thread.as_deref(),
        access.reader_scope.as_str(),
        access.reader_thread.as_deref(),
    ) {
        Ok(())
    } else {
        Err(ContextError::denied(
            "agent permission does not allow conversation retrieval",
        ))
    }
}

fn load_conversation_page(
    store: &ContextStore,
    workspace_id: &str,
    input: ReadConversationInput,
    session_id: SessionId,
) -> Result<ConversationMessagePage, ContextError> {
    let total: i64 = store.conn.query_row(
        "SELECT COUNT(*) FROM conversation_message m JOIN conversation c ON c.conversation_id=m.conversation_id
         WHERE c.workspace_id=?1 AND c.conversation_id=?2 AND m.deleted_ms IS NULL",
        rusqlite::params![workspace_id, input.conversation_id.as_str()], |row| row.get(0),
    ).map_err(crate::context::error::map_sqlite_error)?;
    let mut statement = store
        .conn
        .prepare(
            "SELECT m.message_id,m.sequence_no,m.role,m.source_timestamp_ms,m.current_revision,
                r.body,r.completion_state
         FROM conversation_message m JOIN conversation c ON c.conversation_id=m.conversation_id
         JOIN message_revision r ON r.message_id=m.message_id AND r.revision_no=m.current_revision
         WHERE c.workspace_id=?1 AND c.conversation_id=?2 AND m.deleted_ms IS NULL
         ORDER BY m.sequence_no,m.message_id LIMIT ?3 OFFSET ?4",
        )
        .map_err(crate::context::error::map_sqlite_error)?;
    let rows = statement
        .query_map(
            rusqlite::params![
                workspace_id,
                input.conversation_id.as_str(),
                input.limit as i64,
                input.offset as i64
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            },
        )
        .map_err(crate::context::error::map_sqlite_error)?;
    let messages = rows.map(decode_message).collect::<Result<Vec<_>, _>>()?;
    Ok(ConversationMessagePage {
        conversation_id: input.conversation_id,
        session_id,
        total_messages: total as usize,
        offset: input.offset,
        messages,
    })
}

fn decode_message(
    row: rusqlite::Result<MessageRow>,
) -> Result<CapturedConversationMessage, ContextError> {
    let (message_id, sequence, role, source_timestamp, revision, body, completion) =
        row.map_err(crate::context::error::map_sqlite_error)?;
    Ok(CapturedConversationMessage {
        message_id: MessageId::parse(message_id)?,
        sequence,
        role: parse_role(&role)?,
        source_timestamp,
        revision,
        body,
        completion: parse_completion(&completion)?,
    })
}

type MessageRow = (String, i64, String, Option<i64>, i64, String, String);
