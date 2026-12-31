use serde::{Deserialize, Serialize};

use crate::context::WorkspaceId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenBudgetPreset {
    Minimal,
    Standard,
    Extended,
    Deep,
    Custom(usize),
}

impl TokenBudgetPreset {
    pub fn token_limit(self) -> usize {
        match self {
            Self::Minimal => 1_000,
            Self::Standard => 3_000,
            Self::Extended => 8_000,
            Self::Deep => 16_000,
            Self::Custom(n) => n.clamp(256, 64_000),
        }
    }

    pub fn parse_label(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "minimal" | "1k" | "1000" => Self::Minimal,
            "standard" | "3k" | "3000" => Self::Standard,
            "extended" | "8k" | "8000" => Self::Extended,
            "deep" | "16k" | "16000" => Self::Deep,
            other => other.parse::<usize>().map_or(Self::Standard, Self::Custom),
        }
    }

    pub fn to_label(self) -> String {
        match self {
            Self::Minimal => "minimal".to_string(),
            Self::Standard => "standard".to_string(),
            Self::Extended => "extended".to_string(),
            Self::Deep => "deep".to_string(),
            Self::Custom(n) => n.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompiledSectionKind {
    SafetyBoundary,
    UserObjective,
    MandatoryConstraints,
    AcceptedDecisions,
    ExactConversationExcerpts,
    SearchExcerpts,
    RelatedContext,
    StaleWarnings,
    MissingInformation,
    SourceReferences,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledContextSection {
    pub kind: CompiledSectionKind,
    pub title: String,
    pub content: String,
    pub token_estimate: usize,
    pub is_mandatory: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledContextPackage {
    pub workspace_id: WorkspaceId,
    pub workspace_revision: i64,
    pub event_sequence: i64,
    pub budget_tokens: usize,
    pub estimated_tokens: usize,
    pub truncated: bool,
    pub sections: Vec<CompiledContextSection>,
    pub source_references: Vec<String>,
    pub missing_information: Vec<String>,
    pub rendered_text: String,
}

// Conservative UTF-8 token estimator documented for mixed Vietnamese/English/code (~3.2 chars/token).
pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    if chars == 0 {
        return 0;
    }
    chars.saturating_mul(10).div_ceil(32)
}
