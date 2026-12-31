use serde::{Deserialize, Serialize};

use crate::context::ProviderId;
use crate::context::search_norm::fold_vietnamese_search;
use crate::shared_runtime::conversations::ConversationRole;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryIntent {
    ExactConversationQuote,
    LatestMessages,
    ContinueWork,
    ImplementFromAnalysis,
    ReviewChanges,
    ExplainDecision,
    CompareApproaches,
    GeneralSearch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeRangeHint {
    Latest,
    Today,
    Yesterday,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedUserQuery {
    pub raw_query: String,
    pub folded_query: String,
    pub intent: QueryIntent,
    pub referenced_provider: Option<ProviderId>,
    pub referenced_instance_label: Option<String>,
    pub requested_role: Option<ConversationRole>,
    pub requested_message_limit: usize,
    pub time_hint: TimeRangeHint,
    pub search_keywords: Vec<String>,
}

pub fn parse_user_query(raw: &str) -> ParsedUserQuery {
    let folded = fold_vietnamese_search(raw);
    let tokens: Vec<&str> = folded.split_whitespace().collect();
    let (referenced_provider, referenced_instance_label) = detect_provider_and_instance(&tokens);
    let requested_message_limit = detect_message_limit(&tokens);
    let time_hint = detect_time_hint(&folded);
    let requested_role = detect_role(&folded);
    let intent = detect_intent(&folded, referenced_provider.is_some(), requested_role);
    let search_keywords = extract_keywords(&tokens);
    ParsedUserQuery {
        raw_query: raw.trim().to_string(),
        folded_query: folded,
        intent,
        referenced_provider,
        referenced_instance_label,
        requested_role,
        requested_message_limit,
        time_hint,
        search_keywords,
    }
}

fn detect_provider_and_instance(tokens: &[&str]) -> (Option<ProviderId>, Option<String>) {
    let providers = [
        ("agy", "agy"),
        ("antigravity", "agy"),
        ("codex", "codex"),
        ("claude", "claude"),
        ("gemini", "gemini"),
    ];
    for (idx, tok) in tokens.iter().enumerate() {
        let clean = tok.trim_matches(|c: char| !c.is_alphanumeric());
        for (alias, canonical) in providers {
            if clean == alias {
                let provider = ProviderId::parse(canonical).ok();
                let next_num = tokens.get(idx + 1).and_then(|next| {
                    let c = next.trim_matches(|ch: char| !ch.is_ascii_digit());
                    if !c.is_empty() && c.len() <= 2 && c.chars().all(|ch| ch.is_ascii_digit()) {
                        Some(format!("{} {}", capitalize(canonical), pad_two(c)))
                    } else {
                        None
                    }
                });
                return (provider, next_num);
            }
        }
    }
    (None, None)
}

fn detect_message_limit(tokens: &[&str]) -> usize {
    for (idx, tok) in tokens.iter().enumerate() {
        if let Ok(n) = tok.parse::<usize>()
            && (1..=100).contains(&n)
            && tokens
                .get(idx + 1)
                .is_some_and(|next| matches!(*next, "tin" | "message" | "messages" | "cau" | "msg"))
        {
            return n;
        }
    }
    10
}

fn detect_time_hint(folded: &str) -> TimeRangeHint {
    if folded.contains("hom qua") || folded.contains("yesterday") {
        TimeRangeHint::Yesterday
    } else if folded.contains("hom nay") || folded.contains("today") {
        TimeRangeHint::Today
    } else if folded.contains("gan nhat")
        || folded.contains("vua ")
        || folded.contains("latest")
        || folded.contains("recent")
        || folded.contains("last ")
    {
        TimeRangeHint::Latest
    } else {
        TimeRangeHint::All
    }
}

fn detect_role(folded: &str) -> Option<ConversationRole> {
    if folded.contains("cau tao vua gui")
        || folded.contains("tao vua noi gi")
        || folded.contains("tao hoi")
        || folded.contains("user message")
        || folded.contains("my last message")
        || folded.contains("what did i ask")
        || folded.contains("what did i say")
    {
        Some(ConversationRole::User)
    } else if folded.contains("vua tra loi")
        || folded.contains("tra loi gi")
        || folded.contains("assistant response")
        || folded.contains("what did") && folded.contains("reply")
    {
        Some(ConversationRole::Assistant)
    } else {
        None
    }
}

fn detect_intent(
    folded: &str,
    has_provider: bool,
    requested_role: Option<ConversationRole>,
) -> QueryIntent {
    if folded.contains("trich nguyen van")
        || folded.contains("nguyen van")
        || folded.contains("exact")
        || folded.contains("quote")
        || folded.contains("doan chat")
        || folded.contains("vua noi gi")
        || folded.contains("vua tra loi")
        || folded.contains("tao hoi")
        || requested_role.is_some()
    {
        return QueryIntent::ExactConversationQuote;
    }
    if folded.contains("tin nhan gan nhat")
        || folded.contains("last ") && folded.contains("message")
    {
        return QueryIntent::LatestMessages;
    }
    if folded.contains("so sanh") || folded.contains("compare") {
        return QueryIntent::CompareApproaches;
    }
    if folded.contains("tai sao") || folded.contains("why did we") || folded.contains("quyet dinh")
    {
        return QueryIntent::ExplainDecision;
    }
    if folded.contains("review") || folded.contains("kiem tra code") {
        return QueryIntent::ReviewChanges;
    }
    if folded.contains("code theo")
        || folded.contains("trien khai theo")
        || folded.contains("implement")
        || folded.contains("fix loi")
    {
        return QueryIntent::ImplementFromAnalysis;
    }
    if folded.contains("tiep tuc") || folded.contains("continue") {
        return QueryIntent::ContinueWork;
    }
    if has_provider {
        QueryIntent::LatestMessages
    } else {
        QueryIntent::GeneralSearch
    }
}

fn extract_keywords(tokens: &[&str]) -> Vec<String> {
    const STOP_WORDS: &[&str] = &[
        "m", "may", "tao", "toi", "minh", "thay", "doan", "chat", "gan", "nhat", "cua", "voi",
        "khong", "hay", "trich", "nguyen", "van", "cau", "vua", "gui", "noi", "gi", "tra", "loi",
        "doc", "lai", "tin", "nhan", "hom", "qua", "nay", "tiep", "tuc", "phan", "dang", "lam",
        "theo", "the", "and", "for", "with", "what", "did", "say", "last", "recent", "from",
        "about", "agy", "codex", "claude", "gemini", "quote", "exact", "please", "can", "you",
        "see", "my",
    ];
    tokens
        .iter()
        .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-'))
        .filter(|t| t.len() >= 2 && !STOP_WORDS.contains(t))
        .take(12)
        .map(ToString::to_string)
        .collect()
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn pad_two(s: &str) -> String {
    if s.len() == 1 {
        format!("0{s}")
    } else {
        s.to_string()
    }
}
