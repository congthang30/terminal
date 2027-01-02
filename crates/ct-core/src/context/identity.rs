use serde::{Deserialize, Serialize};

use crate::context::error::ContextError;

pub const MAX_ID_LEN: usize = 80;
pub const MAX_SAFE_INT: i64 = 9_007_199_254_740_991;

pub fn validate_id_str(raw: &str, label: &str) -> Result<(), ContextError> {
    if raw.is_empty() || raw.len() > MAX_ID_LEN {
        return Err(ContextError::invalid(format!(
            "{label} length out of range"
        )));
    }
    let valid = raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !valid {
        return Err(ContextError::invalid(format!(
            "{label} contains invalid characters"
        )));
    }
    Ok(())
}

pub fn generate_opaque_id(prefix: &str, byte_len: usize) -> Result<String, ContextError> {
    let mut buf = vec![0u8; byte_len];
    getrandom::fill(&mut buf).map_err(|_| ContextError::invalid("entropy source unavailable"))?;
    let mut out = String::with_capacity(prefix.len() + 1 + byte_len * 2);
    out.push_str(prefix);
    out.push('_');
    for byte in buf {
        out.push(hex_nibble(byte >> 4));
        out.push(hex_nibble(byte & 0x0f));
    }
    validate_id_str(&out, "generated_id")?;
    Ok(out)
}

pub fn generate_random_bytes<const N: usize>() -> Result<[u8; N], ContextError> {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).map_err(|_| ContextError::invalid("entropy source unavailable"))?;
    Ok(buf)
}

pub fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(hex_nibble(b >> 4));
        out.push(hex_nibble(b & 0x0f));
    }
    out
}

fn hex_nibble(v: u8) -> char {
    match v {
        0..=9 => (b'0' + v) as char,
        10..=15 => (b'a' + (v - 10)) as char,
        _ => '0',
    }
}

macro_rules! define_id_type {
    ($name:ident, $label:expr, $prefix:expr, $bytes:expr) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                let raw = String::deserialize(deserializer)?;
                Self::parse(raw).map_err(serde::de::Error::custom)
            }
        }

        impl $name {
            pub fn parse(raw: impl Into<String>) -> Result<Self, ContextError> {
                let s = raw.into();
                validate_id_str(&s, $label)?;
                Ok(Self(s))
            }

            pub fn generate() -> Result<Self, ContextError> {
                Ok(Self(generate_opaque_id($prefix, $bytes)?))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

define_id_type!(WorkspaceId, "workspace_id", "ws", 12);
define_id_type!(ContextSessionId, "context_session_id", "cses", 12);
define_id_type!(AppRunId, "app_run_id", "run", 12);
define_id_type!(WindowId, "window_id", "win", 8);
define_id_type!(AgentInstanceId, "agent_instance_id", "ag", 12);
define_id_type!(AgentId, "agent_id", "agent", 12);
define_id_type!(SessionId, "session_id", "ses", 12);
define_id_type!(ConversationId, "conversation_id", "cv", 12);
define_id_type!(MessageId, "message_id", "msg", 12);
define_id_type!(EventId, "event_id", "evt", 12);
define_id_type!(ConnectionId, "connection_id", "conn", 12);
define_id_type!(ConversationKey, "conversation_key", "conv", 16);
define_id_type!(ThreadId, "thread_id", "thr", 10);
define_id_type!(EntryId, "entry_id", "ent", 12);
define_id_type!(SeriesId, "series_id", "ser", 10);
define_id_type!(GrantId, "grant_id", "grt", 12);
define_id_type!(StoreEpoch, "store_epoch", "se", 12);
define_id_type!(OperationKey, "operation_key", "op", 16);
define_id_type!(ProviderId, "provider_id", "prv", 8);

impl ContextSessionId {
    pub fn default_session() -> Self {
        Self("cses_default".to_string())
    }

    pub fn is_default_session(&self) -> bool {
        self.0 == "cses_default"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaneGeneration(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceLevel {
    Exact,
    High,
    Ambiguous,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationIdentity {
    pub provider: ProviderId,
    pub profile_key: String,
    pub conversation_key: ConversationKey,
    pub level: EvidenceLevel,
}

impl ConversationIdentity {
    pub fn is_exact(&self) -> bool {
        self.level == EvidenceLevel::Exact
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_unique_valid_ids_and_rejects_bad_chars() {
        let a = WorkspaceId::generate();
        let b = WorkspaceId::generate();
        assert!(a.is_ok() && b.is_ok());
        assert_ne!(a.ok(), b.ok());
        assert!(WorkspaceId::parse("../escape").is_err());
        assert!(WorkspaceId::parse("").is_err());
        assert!(ThreadId::parse("hand_tracking-01").is_ok());
    }
}
