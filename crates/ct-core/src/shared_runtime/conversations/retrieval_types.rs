use serde::{Deserialize, Serialize};

use crate::context::{AgentInstanceId, ConversationId, SessionId};

use super::types::{ConversationRole, MessageCompletionState};

pub const MAX_CONVERSATION_PAGE_SIZE: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadConversationInput {
    pub conversation_id: ConversationId,
    pub requesting_instance_id: AgentInstanceId,
    pub offset: usize,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationMessagePage {
    pub conversation_id: ConversationId,
    pub session_id: SessionId,
    pub total_messages: usize,
    pub offset: usize,
    pub messages: Vec<CapturedConversationMessage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedConversationMessage {
    pub message_id: crate::context::MessageId,
    pub sequence: i64,
    pub role: ConversationRole,
    pub source_timestamp: Option<i64>,
    pub revision: i64,
    pub body: String,
    pub completion: MessageCompletionState,
}
