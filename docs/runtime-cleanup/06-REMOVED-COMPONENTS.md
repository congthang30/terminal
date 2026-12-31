# 06 — Removed, Archived, & Consolidated Components

Tracks every removed dead symbol, dependency, archived spike, and consolidated backend decision across M1–M7.

## M1 — Dead Code & Spikes
- `crates/ct-app/src/views/menu_general.rs`: Removed dead `render_renderer_card` (`force_dom_renderer` UI toggle; GPUI renders natively via GPU). Preserved `force_dom_renderer` TOML field in `ct-core/src/config_types.rs` for backward compatibility.
- `crates/ct-app/src/views/menu_actions.rs`: Removed dead `force_dom_renderer` restart notice.
- `crates/ct-terminal-view/src/view.rs`, `view_input.rs`, `view_mouse.rs`: Removed unused `TerminalPaneView::focus_terminal()`, `TerminalPaneView::pane_id()`, `PaneEventCallback`, `TerminalPaneCallbacks::on_focus`, and `TerminalPaneCallbacks::on_status_changed`.
- `crates/ct-terminal-view/src/session.rs`: Removed unused `force: bool` parameter from `TerminalSession::apply_pending_resize()`.
- `crates/ct-terminal-view/src/lib.rs`: Narrowed internal modules (`canvas`, `input_encode`, `links`, `session`, `snapshot`) from `pub mod` to private `mod` and removed unused `TerminalSession`/`DrainResult` re-exports.
- `crates/ct-context-mcp/src/tools.rs`: Removed unused `AdapterSession::is_bound()`.
- `crates/ct-context-mcp/Cargo.toml`: Removed unused `thiserror.workspace = true` dependency.
- `crates/ct-core/src/pty/mod.rs`: Gated test-only `PtyManager` under `#[cfg(test)]` (preserving all PTY tests in `pty/tests.rs`).
- `spikes/gpui/` (9 files) & `spikes/context/` (46 files): Archived and removed from working tree and root `Cargo.toml` `exclude` list; preserved R7.0 spike results in `docs/shared-context/SPIKE-R7.0-RESULTS.md`.

## M6 — Backend Consolidation Decisions

Every unwired or overlapping backend component audited by Codex has an explicit disposition (`WIRE`, `MERGE`, `REMOVE`, `KEEP OPTIONAL`, `KEEP COMPAT`):

| Component | Disposition | Rationale & Production Status |
|---|---|---|
| `expire_stale_file_claims()` | **WIRE** | Wired into `SharedStateRuntime::enable_workspace()` (M5) to automatically expire stale advisory claims on workspace activation. |
| `cleanup_orphan_sessions()` | **WIRE** | Wired into `SharedStateRuntime::enable_workspace()` (M5) to close >24h stale sessions on workspace activation. |
| `capture_conversation_messages_batch()` | **WIRE** | Wired into `session_sync_commit.rs` (M5) with automatic fallback to per-message capture on duplicate/secret errors. |
| `rebuild_conversation_search_index()` | **WIRE** | Wired into `Sync & Health` UI (`Rebuild Conversation Index` button, M4), cleanly separated from `Rebuild Entry Index`. |
| `failed_runtime_event` (`record_failed_runtime_event`, `list_failed_runtime_events`) | **WIRE** | Unresolved count is surfaced in `RuntimeHealthReport` (`Sync & Health` UI); recorder & listing APIs retained for recovery diagnostics. |
| `update_agent_delivery_revisions()` | **KEEP OPTIONAL** | `record_context_delivery()` already updates `last_delivered_revision` & `last_seen_at` in-transaction; standalone helper retained for explicit ack revision updates. |
| Context Graph writer (`register_context_node`, `register_context_edge`) | **KEEP OPTIONAL** | Graph readers (`detect_stale_dependencies`, `list_authorized_nodes_by_kind`) are wired in `resolver`; writers remain explicit optional APIs so raw chat is never auto-promoted to accepted decisions. |
| `RuntimeEventBus` | **KEEP OPTIONAL** | Bounded in-process pub/sub tested in `runtime_r21_r24.rs`; kept optional while 2s file sync handles cross-process provider transcripts. |
| `ContextPackageCache` | **KEEP OPTIONAL** | In-memory revision-invalidated cache; `--runtime-deliver` is short-lived so kept optional for long-lived worker consumers. |
| `runtime_checkpoint` (`save_runtime_checkpoint`) | **KEEP OPTIONAL** | Durable cursor table for incremental projections/consumers; tested in `runtime_r12_r16.rs`. |
| `update_agent_permission_scope()` | **KEEP OPTIONAL** | Scope mutation API for revoking/restricting agent conversation access (tested in `runtime_r12_r16.rs`, `runtime_e2e_part1.rs`). |
| Session `fork`/`reject`/`resume` | **KEEP OPTIONAL** | Typed session lifecycle transitions ready for providers exposing fork/verification-rejection events; tested in `runtime_r12_r16.rs`, `runtime_e2e_part2.rs`. |
| `test_evidence` (`record_test_evidence`, `invalidate_stale_tests`, `list_test_evidence`) | **KEEP OPTIONAL** | Structured test verification table & MCP `evidence_get` reader; kept optional without auto-dumping raw task output. |
| Git snapshot delta & stale review (`compute_snapshot_delta`, `is_review_stale_against_snapshot`, `list_existing_worktrees`) | **KEEP OPTIONAL** | Read-only Git evidence analysis helpers (`R8.1`); `record_snapshot` / `list_snapshots` wired in `Advanced → Export & Projections`. |
| Task cancellation (`request_cancel_task`, `confirm_cancel_task`) | **KEEP OPTIONAL** | Two-phase cancellation state machine (`R8.2`); `confirm_cancel_task` wired in `Advanced → Agent Handoff`. |
| `delete_conversation_message()` | **KEEP OPTIONAL** | Single-message soft delete + FTS purge alongside `delete_conversation()` (wired in `Conversations` UI). |
| Delivery history & acknowledgement (`list_context_deliveries`, `record_context_acknowledgement`, `update_delivery_state`) | **KEEP OPTIONAL** | Audit & verification trail (`R20`/`R23`); `record_context_delivery()` is wired in `ct-runtime --runtime-deliver`. |
| Online backup & verified restore (`backup_to`, `restore_verified_backup`) | **KEEP COMPAT** | Critical SQLite recovery & epoch-rotating restore (`R7.1`). |
| Legacy hook policy creation (`issue_conversation_hook_grant`, `--ingest-hook`) | **KEEP COMPAT / OPTIONAL** | Isolated behind optional `mcp` Cargo feature in M7; hidden from default runtime flow. |
| Entry FTS vs Conversation FTS | **KEEP COMPAT** | Distinct corpora (`entry_fts` vs `conversation_message_fts`), sharing `search_norm.rs` Vietnamese normalization; now clearly separated in UI. |
| Permission check / Markdown export / Task & Claim overlap | **KEEP COMPAT** | `verify_actor_scope` (grant ACL) and `AgentPermissionScope` (conversation scope) enforce distinct trust boundaries; `agent_task` and `file_claim` are shared by `shared_runtime::coordination`. |
