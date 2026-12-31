use serde::{Deserialize, Serialize};

use crate::context::error::ContextError;
use crate::context::identity::{EntryId, ProviderId, SeriesId, ThreadId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Requirement,
    Analysis,
    Implementation,
    Review,
    Fix,
    Test,
    Decision,
}

impl EntryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Requirement => "requirement",
            Self::Analysis => "analysis",
            Self::Implementation => "implementation",
            Self::Review => "review",
            Self::Fix => "fix",
            Self::Test => "test",
            Self::Decision => "decision",
        }
    }

    pub fn parse_str(raw: &str) -> Result<Self, ContextError> {
        match raw {
            "requirement" => Ok(Self::Requirement),
            "analysis" => Ok(Self::Analysis),
            "implementation" => Ok(Self::Implementation),
            "review" => Ok(Self::Review),
            "fix" => Ok(Self::Fix),
            "test" => Ok(Self::Test),
            "decision" => Ok(Self::Decision),
            _ => Err(ContextError::invalid("unknown entry kind")),
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Requirement,
            Self::Analysis,
            Self::Implementation,
            Self::Review,
            Self::Fix,
            Self::Test,
            Self::Decision,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntrySource {
    Manual,
    Tool,
    Hook,
    Snapshot,
}

impl EntrySource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Tool => "tool",
            Self::Hook => "hook",
            Self::Snapshot => "snapshot",
        }
    }

    pub fn parse_str(raw: &str) -> Result<Self, ContextError> {
        match raw {
            "manual" => Ok(Self::Manual),
            "tool" => Ok(Self::Tool),
            "hook" => Ok(Self::Hook),
            "snapshot" => Ok(Self::Snapshot),
            _ => Err(ContextError::invalid("unknown entry source")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    Effective,
    Superseded,
    Deleted,
}

impl Lifecycle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Effective => "effective",
            Self::Superseded => "superseded",
            Self::Deleted => "deleted",
        }
    }

    pub fn parse_str(raw: &str) -> Result<Self, ContextError> {
        match raw {
            "effective" => Ok(Self::Effective),
            "superseded" => Ok(Self::Superseded),
            "deleted" => Ok(Self::Deleted),
            _ => Err(ContextError::invalid("unknown lifecycle")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Valid,
    Potential,
    Stale,
}

impl Freshness {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Valid => "valid",
            Self::Potential => "potential",
            Self::Stale => "stale",
        }
    }

    pub fn parse_str(raw: &str) -> Result<Self, ContextError> {
        match raw {
            "valid" => Ok(Self::Valid),
            "potential" => Ok(Self::Potential),
            "stale" => Ok(Self::Stale),
            _ => Err(ContextError::invalid("unknown freshness")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStatus {
    Reported,
    Observed,
    Snapshot,
    Human,
}

impl VerificationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reported => "reported",
            Self::Observed => "observed",
            Self::Snapshot => "snapshot",
            Self::Human => "human",
        }
    }

    pub fn parse_str(raw: &str) -> Result<Self, ContextError> {
        match raw {
            "reported" => Ok(Self::Reported),
            "observed" => Ok(Self::Observed),
            "snapshot" => Ok(Self::Snapshot),
            "human" => Ok(Self::Human),
            _ => Err(ContextError::invalid("unknown verification status")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryRef {
    pub id: EntryId,
    pub version: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeAction {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileChange {
    pub file: String,
    pub action: FileChangeAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestSummary {
    pub passed: i32,
    pub failed: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<Vec<FileChange>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tests: Option<TestSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_issues: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_steps: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryMeta {
    #[serde(rename = "ref")]
    pub entry_ref: EntryRef,
    pub kind: EntryKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    pub author: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<ProviderId>,
    pub source: EntrySource,
    pub created_revision: i64,
    pub created_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_tokens: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_refs: Option<Vec<EntryRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<EntryRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub related_files: Option<Vec<String>>,
    pub verification_status: VerificationStatus,
    pub freshness: Freshness,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadRecord {
    pub id: ThreadId,
    pub title: String,
    pub archived: bool,
    pub last_changed_revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredEntryMetadata {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub tags: Vec<String>,
    pub task_id: Option<String>,
    pub provider: Option<ProviderId>,
    pub details: Option<EntryDetails>,
    pub estimated_tokens: i32,
    pub audience_principals: Option<Vec<String>>,
    pub owner_principal: String,
    pub related_files: Vec<String>,
    pub series: SeriesId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchResolution {
    Unique,
    Ambiguous,
    Empty,
    List,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishReceipt {
    #[serde(rename = "ref")]
    pub entry_ref: EntryRef,
    pub committed_revision: i64,
    pub replayed: bool,
}
