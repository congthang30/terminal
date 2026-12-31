use serde::{Deserialize, Serialize};

use crate::context::entry::EntryRef;
use crate::context::identity::ThreadId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextLevel {
    L0WorkspaceRules,
    L1ThreadSummary,
    L2RelevantContext,
    L3FullArtifact,
}

impl ContextLevel {
    pub const fn max_estimated_tokens(self) -> usize {
        match self {
            Self::L0WorkspaceRules => 256,
            Self::L1ThreadSummary => 512,
            Self::L2RelevantContext => 1024,
            Self::L3FullArtifact => 2048,
        }
    }

    pub const fn max_utf8_bytes(self) -> usize {
        self.max_estimated_tokens() * 4
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryItem {
    pub entry_ref: EntryRef,
    pub author: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadSummary {
    pub thread_id: ThreadId,
    pub thread_title: String,
    pub through_revision: i64,
    pub approved_requirements: Vec<SummaryItem>,
    pub decisions: Vec<SummaryItem>,
    pub completed_work: Vec<SummaryItem>,
    pub reported_files: Vec<String>,
    pub snapshot_verified_files: Vec<String>,
    pub test_results: Vec<String>,
    pub open_issues: Vec<SummaryItem>,
    pub blockers: Vec<String>,
    pub next_steps: Vec<String>,
    pub source_refs: Vec<EntryRef>,
    pub truncated: bool,
}

impl ThreadSummary {
    pub fn render_plain_text(&self, max_bytes: usize) -> (String, bool) {
        let mut buf = format!(
            "Thread: {} (through rev {})\n",
            self.thread_title, self.through_revision
        );
        append_items(&mut buf, "Requirements", &self.approved_requirements);
        append_items(&mut buf, "Decisions", &self.decisions);
        append_items(&mut buf, "Completed Work", &self.completed_work);
        append_lines(
            &mut buf,
            "Changed Files (Agent-Reported)",
            &self.reported_files,
        );
        append_lines(
            &mut buf,
            "Changed Files (Snapshot-Verified)",
            &self.snapshot_verified_files,
        );
        append_lines(&mut buf, "Test Results", &self.test_results);
        append_items(&mut buf, "Open Review / Issues", &self.open_issues);
        append_lines(&mut buf, "Blockers", &self.blockers);
        append_lines(&mut buf, "Next Steps", &self.next_steps);
        let refs: Vec<String> = self
            .source_refs
            .iter()
            .map(|r| format!("{}@v{}", r.id.as_str(), r.version))
            .collect();
        if !refs.is_empty() {
            buf.push_str(&format!("Sources: {}\n", refs.join(", ")));
        }
        truncate_to_budget_utf8(&buf, max_bytes)
    }
}

pub fn truncate_to_budget_utf8(text: &str, max_bytes: usize) -> (String, bool) {
    if text.len() <= max_bytes {
        return (text.to_string(), false);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_string(), true)
}

fn append_items(buf: &mut String, heading: &str, items: &[SummaryItem]) {
    if items.is_empty() {
        return;
    }
    buf.push_str(&format!("\n[{heading}]\n"));
    for it in items {
        buf.push_str(&format!(
            "- {} ({} · {}@v{})\n",
            it.title,
            it.author,
            it.entry_ref.id.as_str(),
            it.entry_ref.version
        ));
    }
}

fn append_lines(buf: &mut String, heading: &str, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    buf.push_str(&format!("\n[{heading}]\n"));
    for line in lines {
        buf.push_str(&format!("- {line}\n"));
    }
}
