use std::path::Path;

use crate::context::error::ContextError;
use crate::context::identity::{ThreadId, generate_opaque_id};
use crate::context::policy::Actor;
use crate::context::registry::{ensure_private_dir, write_private_file_atomic};
use crate::context::safety::sanitize_plain_text;
use crate::context::store::ContextStore;
use crate::context::store_read::ReadInput;
use crate::context::store_search::{MAX_SEARCH_LIMIT, SearchInput};

const MAX_EXPORT_ENTRIES: usize = 500;
const MAX_READ_PAGES_PER_ENTRY: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportResult {
    pub workspace_revision: i64,
    pub entry_count: usize,
    pub bytes_written: usize,
    pub is_truncated: bool,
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
        let mut all_items = Vec::new();
        let mut cursor = None;
        let mut watermark: i64;
        let mut is_truncated = false;
        loop {
            let page = self.search(
                actor,
                thread_id,
                SearchInput {
                    limit: Some(MAX_SEARCH_LIMIT),
                    cursor,
                    ..SearchInput::default()
                },
            )?;
            watermark = page.watermark;
            for it in page.items {
                if all_items.len() >= MAX_EXPORT_ENTRIES {
                    is_truncated = true;
                    break;
                }
                all_items.push(it);
            }
            if is_truncated || page.next.is_none() {
                break;
            }
            cursor = page.next;
        }

        let mut md = String::new();
        md.push_str("# Shared Context Export: ");
        md.push_str(&sanitize_plain_text(&thread.title));
        md.push_str("\n\n");
        md.push_str(&format!(
            "- Thread ID: `{}`\n- Watermark Revision: `{}`\n- Entry Count: `{}`{}\n- Export Type: One-way snapshot (SQLite remains Source of Truth)\n\n",
            thread.id.as_str(),
            watermark,
            all_items.len(),
            if is_truncated { " (truncated)" } else { "" }
        ));

        for item in &all_items {
            let (meta, full_body, body_trunc) =
                self.read_full_historical_body(actor, thread_id, &item.entry_ref)?;
            if body_trunc {
                is_truncated = true;
            }
            let heading = meta.title.as_deref().unwrap_or(meta.kind.as_str());
            md.push_str(&format!(
                "## {} (`{}@v{}`)\n\n",
                sanitize_plain_text(heading),
                meta.entry_ref.id.as_str(),
                meta.entry_ref.version
            ));
            md.push_str(&format!(
                "- Kind: `{}` | Author: `{}` | Source: `{}` | Freshness: `{}` | Verification: `{}` | Rev: `{}`\n\n",
                meta.kind.as_str(),
                sanitize_plain_text(&meta.author),
                meta.source.as_str(),
                meta.freshness.as_str(),
                meta.verification_status.as_str(),
                meta.created_revision
            ));
            let safe_body = sanitize_plain_text(&full_body).replace("```", "``\u{200B}`");
            md.push_str("```text\n");
            md.push_str(&safe_body);
            if !safe_body.ends_with('\n') {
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
            workspace_revision: watermark,
            entry_count: all_items.len(),
            bytes_written: md.len(),
            is_truncated,
        })
    }

    fn read_full_historical_body(
        &mut self,
        actor: &Actor,
        thread_id: &ThreadId,
        entry_ref: &crate::context::entry::EntryRef,
    ) -> Result<(crate::context::entry::EntryMeta, String, bool), ContextError> {
        let mut cursor = None;
        let mut body = String::new();
        let mut meta_out = None;
        let mut truncated = false;
        for _ in 0..MAX_READ_PAGES_PER_ENTRY {
            let page = self.read_historical(
                actor,
                ReadInput {
                    thread_id: thread_id.clone(),
                    entry_ref: entry_ref.clone(),
                    bytes: Some(8192),
                    cursor,
                },
            )?;
            if meta_out.is_none() {
                meta_out = Some(page.meta);
            }
            body.push_str(&page.body);
            if page.next.is_none() {
                truncated = page.truncated;
                break;
            }
            cursor = page.next;
            truncated = true;
        }
        let meta = meta_out.ok_or_else(|| ContextError::not_found("entry not found"))?;
        Ok((meta, body, truncated))
    }
}
