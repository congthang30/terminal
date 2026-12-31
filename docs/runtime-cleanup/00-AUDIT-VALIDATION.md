# 00 — Audit Validation (M0)

**Baseline commit:** `5b5c84b`  
**Refactor branch:** `refactor/runtime-consolidation`  
**Date:** 2026-12-31  
**Audit source:** Codex Audit Report (`msg_831394aaee33328885ec7bc3`, 25 sections, 2,599 lines), retrieved via `--runtime-deliver` + workspace SQLite read-only verification and cross-checked directly against source code.

## 1. Baseline Measurements (Verified at `5b5c84b`)

| Crate / Dir | `src/` Files | `src/` LOC | `tests/` Files | `tests/` LOC |
|---|---:|---:|---:|---:|
| `ct-app` | 80 | 17,567 | 0 | 0 |
| `ct-terminal-view` | 13 | 2,356 | 0 | 0 |
| `ct-core` | 152 | 27,348 | 30 | 6,711 |
| `ct-context-mcp` | 15 | 2,495 | 15 | 3,331 |
| **Total Production/Tests** | **260** | **49,766** | **45** | **10,042** |
| `spikes/` (`gpui` + `context`) | 55 | — | — | — |

- `scripts/check.sh` on `5b5c84b`: **PASS** (`cargo fmt`, `clippy -D warnings`, `cargo test --workspace`, file length `<= 300`).

## 2. Verification of Every Codex Audit Finding

| Finding | Priority | Classification | Verified in Source | Notes / Exact Location |
|---|---|---|---|---|
| MCP OFF still starts Bootstrap IPC via `open_pairing_window` & `register_managed_pane_authorized` | P0 | `BUG / LEGACY_COUPLING` | ✅ Confirmed | `crates/ct-core/src/context/host.rs:88`, `host_pairing.rs:19`, `host_managed.rs:122` |
| `app_context.rs` couples `register_managed_pane` (`?`) before `register_runtime_agent` | P0 | `BUG / LEGACY_COUPLING` | ✅ Confirmed | `crates/ct-app/src/app_context.rs:225-233` |
| `context_actions_sync.rs` polls `list_pending_pairs`, `list_connections`, `is_pairing_window_open` even when MCP OFF | P1 | `LEGACY_OVERHEAD` | ✅ Confirmed | `crates/ct-app/src/views/context_actions_sync.rs:107-109`, `context_actions.rs:220-222` |
| 9 MCP Runtime handlers in `tools_runtime.rs` not in `tools/list`, and `resolve_caller_instance` allows display-name/first-agent fallback | P0 | `SECURITY / UNWIRED` | ✅ Confirmed | `crates/ct-context-mcp/src/tools_runtime.rs:10,50`, `tools.rs:95`, `server.rs:125` |
| `force_dom_renderer` UI toggle & restart notice have no GPUI effect | P1 | `DEAD_CODE` (UI), `MUST_KEEP_COMPAT` (TOML) | ✅ Confirmed | `crates/ct-app/src/views/menu_general.rs:52,194`, `menu_actions.rs:132`, `ct-core/src/config_types.rs:12` |
| `TerminalPaneView::focus_terminal()` & `pane_id()` have zero callers | P1 | `DEAD_CODE` | ✅ Confirmed | `crates/ct-terminal-view/src/view.rs:106,161` |
| `TerminalPaneCallbacks::on_focus` & `on_status_changed` never supplied by `ct-app` | P1 | `DEAD_CODE` | ✅ Confirmed | `crates/ct-terminal-view/src/view.rs:27,29`, `view_input.rs:152`, `view_mouse.rs:35` |
| `TerminalSession::apply_pending_resize(force)` always called with `false` | P2 | `DEAD_CODE` (param) | ✅ Confirmed | `crates/ct-terminal-view/src/session.rs:142,167`, `view.rs:202` |
| `AdapterSession::is_bound()` has zero callers | P2 | `DEAD_CODE` | ✅ Confirmed | `crates/ct-context-mcp/src/tools.rs:66` |
| `thiserror` in `crates/ct-context-mcp/Cargo.toml` unused | P2 | `DEAD_CODE` (dep) | ✅ Confirmed | `crates/ct-context-mcp/Cargo.toml:16` |
| `PtyManager` in `ct-core/src/pty/mod.rs` only used by `pty/tests.rs` | P2 | `TEST_ONLY_UNWIRED` | ✅ Confirmed | `crates/ct-core/src/pty/mod.rs:57`, `pty/tests.rs:64-200` |
| `spikes/gpui` (9 files) and `spikes/context` (46 files) excluded from workspace | P2 | `LEGACY_SUPERSEDED` | ✅ Confirmed | `Cargo.toml:9-12` |
| `ct-context-mcp` binary doubles as Runtime CLI (`--runtime-deliver`, `--runtime-capture`) | P1 | `ARCHITECTURE` | ✅ Confirmed | `crates/ct-context-mcp/src/main.rs:37`, `runtime_cli.rs`, `runtime_cli_deliver.rs` |
| Shared Context UI defaults to Timeline (Threads/Entries) instead of Conversations | P1 | `LEGACY_SUPERSEDED` | ✅ Confirmed | `crates/ct-app/src/views/context_render.rs`, `context_view.rs` |
| `Rebuild Index` calls `rebuild_search_index()` (Entry FTS) instead of `rebuild_conversation_search_index()` | P1 | `UX_BUG` | ✅ Confirmed | `crates/ct-app/src/views/context_actions_summary.rs:79` |
| Context Inspector defaults to `agents.first()` | P1 | `UX_BUG` | ✅ Confirmed | `crates/ct-app/src/views/context_runtime_actions.rs:31,220` |
| Token Budget UI only changes preview, not `--budget` passed to `--runtime-deliver` | P1 | `TEST_ONLY_UNWIRED` | ✅ Confirmed | `crates/ct-app/src/app_context_launch.rs`, `context_runtime_actions.rs` |
| Thread RO badge shown in `pane_tile.rs` even in native Runtime flow | P1 | `LEGACY_SUPERSEDED` | ✅ Confirmed | `crates/ct-app/src/pane_tile.rs`, `app_context.rs` |
| Native session sync maps all sessions per provider to `ag_<provider>_sync` | P1 | `RUNTIME_GAP` | ✅ Confirmed | `crates/ct-core/src/shared_runtime/session_sync_commit.rs:38` |
| Restored agent panes skip `track_managed_session()` and `cleanup_orphan_sessions()` has no prod caller | P1 | `RUNTIME_GAP` | ✅ Confirmed | `crates/ct-app/src/app_context_restore.rs`, `ct-core/src/shared_runtime/session_ops.rs:196` |
| Unwired R17–R26 backend APIs (Graph writer, EventBus, Cache, Checkpoints, Failed events, Test evidence, etc.) | P2 | `TEST_ONLY_UNWIRED` / `OPTIONAL_BY_DESIGN` | ✅ Confirmed | Audited individually in M6 |
| Migrations v1–v9 & TOML config/session formats | P0 | `MUST_KEEP_COMPAT` | ✅ Confirmed | Preserved without destructive drops |
