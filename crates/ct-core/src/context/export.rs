use std::path::Path;

use crate::context::error::ContextError;
use crate::context::identity::{ThreadId, generate_opaque_id};
use crate::context::policy::Actor;
use crate::context::registry::{ensure_private_dir, write_private_file_atomic};
use crate::context::safety::sanitize_plain_text;
use crate::context::store::ContextStore;
use crate::context::store_read::ReadInput;
use crate::context::store_search::{MAX_SEARCH_LIMIT, SearchInput};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportResult {
    pub workspace_revision: i64,
    pub entry_count: usize,
    pub bytes_written: usize,
}

impl ContextStore {
    pub fn export_thread_markdown(
        &mut self,
        actor: &Actor,
        thread_id: &ThreadId,
        destination: &Path,
    ) -> Result<ExportResult, ContextError> {
        if !actor.is_human() {
            return Err(ContextError::denied(
                "only user actions may export markdown",
            ));
        }
        let Some(thread) = self.get_thread(thread_id)? else {
            return Err(ContextError::not_found("thread not found"));
        };
        let search = self.search(
            actor,
            thread_id,
            SearchInput {
                limit: Some(MAX_SEARCH_LIMIT),
                ..SearchInput::default()
            },
        )?;

        let mut md = String::new();
        md.push_str("# Shared Context Export: ");
        md.push_str(&sanitize_plain_text(&thread.title));
        md.push_str("\n\n");
        md.push_str(&format!(
            "- Thread ID: `{}`\n- Watermark Revision: `{}`\n- Export Type: One-way snapshot (SQLite remains Source of Truth)\n\n",
            thread.id.as_str(),
            search.watermark
        ));

        for item in &search.items {
            let read = self.read_historical(
                actor,
                ReadInput {
                    thread_id: thread_id.clone(),
                    entry_ref: item.entry_ref.clone(),
                    bytes: Some(8192),
                    cursor: None,
                },
            )?;
            let heading = read
                .meta
                .title
                .as_deref()
                .unwrap_or(read.meta.kind.as_str());
            md.push_str(&format!(
                "## {} (`{}@v{}`)\n\n",
                sanitize_plain_text(heading),
                read.meta.entry_ref.id.as_str(),
                read.meta.entry_ref.version
            ));
            md.push_str(&format!(
                "- Kind: `{}` | Author: `{}` | Source: `{}` | Freshness: `{}` | Verification: `{}` | Rev: `{}`\n\n",
                read.meta.kind.as_str(),
                sanitize_plain_text(&read.meta.author),
                read.meta.source.as_str(),
                read.meta.freshness.as_str(),
                read.meta.verification_status.as_str(),
                read.meta.created_revision
            ));
            md.push_str("```text\n");
            md.push_str(&sanitize_plain_text(&read.body));
            if !read.body.ends_with('\n') {
                md.push('\n');
            }
            md.push_str("```\n\n");
        }

        if let Some(parent) = destination.parent() {
            ensure_private_dir(parent)?;
        }
        let nonce = generate_opaque_id("exp", 6)?;
        let tmp = destination.with_extension(format!("{nonce}.tmp"));
        write_private_file_atomic(&tmp, destination, md.as_bytes())?;
        Ok(ExportResult {
            workspace_revision: search.watermark,
            entry_count: search.items.len(),
            bytes_written: md.len(),
        })
    }
}
