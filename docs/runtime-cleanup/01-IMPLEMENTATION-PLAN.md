# 01 — Implementation Plan (M0–M7)

## Approved Target Architecture

Implement Option 2 and advance to Option 3 (Runtime-first, MCP optional via feature flag):

- `ct-app` → `ct-terminal-view` + `ct-core::pty` + `ct-core::shared_runtime`
- `ct-runtime` binary → `--runtime-deliver`, `--runtime-capture` (shared implementation, no duplication)
- `ct-context-mcp` binary (optional via `mcp` Cargo feature, backward compatible) → MCP stdio, bootstrap, pairing, legacy hooks

## Milestone Sequence

1. **M0 — Baseline & Regression:** Validate audit findings against real code, establish `docs/runtime-cleanup/` suite, add baseline regression tests covering native sync, delivery, multi-instance, workspace isolation, v1–v9 migrations, and config/session compatibility.
2. **M1 — Dead Code Cleanup:** Remove `force_dom_renderer` UI & restart notice (keep TOML compat), remove `TerminalPaneView::focus_terminal()`, `TerminalPaneView::pane_id()`, unused `on_focus`/`on_status_changed`, unused `force` arg on `apply_pending_resize`, `AdapterSession::is_bound()`, unused `thiserror` in `ct-context-mcp`, move `PtyManager` to `#[cfg(test)]`, archive `spikes/gpui` & `spikes/context` (retaining summary docs).
3. **M2 — Decouple Runtime from MCP Lifecycle (P0):** Guard `ensure_ipc_started()`, `open_pairing_window()`, and managed pane registration on `is_mcp_enabled()`. Default MCP to OFF for new configs and persist `mcp_enabled` in `SavedContextState`. Decouple `register_runtime_agent()` from managed MCP registration so MCP failure never breaks Runtime. Skip pairing/connection polling when MCP OFF.
4. **M3 — Split `ct-runtime` Binary:** Add `ct-runtime` binary target sharing runtime CLI code with `ct-context-mcp` (compatibility fallback). Update `resolve_runtime_helper_bin()` and `app_context_restore.rs` to prefer `ct-runtime` with `ct-context-mcp` fallback. Update Linux/RPM/DEB/Arch/macOS/Windows packaging and GitHub Actions.
5. **M4 — Simplify Shared Context UI:** Redesign `9 · Agents → Shared Context` into `Conversations` (default), `Context Inspector` (with Agent Instance selector), `Sync & Health` (real sync status, Conversation Index rebuild, Default Delivery Budget), and `Advanced` (MCP Adapter, Manual Pairing, Shared Documents, Agent Handoff, File Claims, Auto Publish, Export & Projections). Hide Thread RO badge when MCP OFF; wire Default Delivery Budget to `--budget` in launch commands.
6. **M5 — Complete Native Session Runtime:** Improve multi-instance attribution when deterministic pane/session mapping exists (never guessing by display name or ambiguous data), wire `track_managed_session()` on restore, wire `cleanup_orphan_sessions()` on workspace enable/startup, surface last successful sync & sync errors (no silent swallowing), wire batch capture where appropriate while preserving idempotency/order/secret filtering.
7. **M6 — Backend Unwired & Duplication Cleanup:** Audit every listed backend component (Graph, EventBus, Cache, Checkpoints, Failed events, Scope/Delivery revisions, Session fork/reject/resume, Test Evidence, Git snapshot delta, Stale review, Claim expiration, Task cancellation, Message deletion, Delivery history/ack, Backup/restore, Legacy hook policy, FTS/Permission/Export/Task-Claim duplication) and apply WIRE / MERGE / REMOVE / KEEP OPTIONAL / KEEP COMPAT with full documentation.
8. **M7 — MCP Optional Feature & Final Consolidation:** Add `mcp` Cargo feature flag (default build includes `ct-terminal` + `ct-runtime`; MCP-enabled build includes `ct-context-mcp` & MCP server/pairing). Harden `tools_runtime.rs` identity & permission binding (no arbitrary caller identity or first-agent fallback) and reconcile tool discovery/exposure. Keep v1–v9 migrations intact with zero destructive drops. Run full final quality gate and write `08-CODEX-REVIEW-HANDOFF.md`.
