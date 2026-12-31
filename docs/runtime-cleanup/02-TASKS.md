# 02 — Execution Checklist & Task Tracker (M0–M7)

Updated continuously across milestones so work can resume cleanly after any interruption.

## M0 — Baseline & Regression
- **M0-01** | P0 | `docs/runtime-cleanup/*`, `crates/ct-core/tests/runtime_cleanup_baseline.rs`
  - **Problem:** Need verified baseline metrics, audit validation, and regression tests before refactoring.
  - **Implementation:** Create `00..08` docs; add baseline regression tests for config compat (`forceDomRenderer`), v5→v9 migration, workspace isolation, and native sync/delivery.
  - **Acceptance:** `scripts/check.sh` PASS.
  - **Status:** `DONE` | **Commit:** M0 commit

## M1 — Dead Code Cleanup
- **M1-01** | P1 | `crates/ct-app/src/views/menu_general.rs`, `menu_actions.rs`, `crates/ct-core/src/config_types.rs`
  - **Problem:** `force_dom_renderer` UI & restart notice have no effect in GPUI.
  - **Implementation:** Remove UI toggle and restart notice; keep `force_dom_renderer` serde field in `AppConfig` for old TOML compat.
  - **Status:** `PENDING` | **Commit:** pending
- **M1-02** | P1 | `crates/ct-terminal-view/src/{view,view_input,view_mouse,session,lib}.rs`
  - **Problem:** `focus_terminal()`, `TerminalPaneView::pane_id()`, `on_focus`, `on_status_changed`, and `apply_pending_resize(force)` are unused.
  - **Implementation:** Remove unused wrappers/callbacks/parameter; narrow unnecessary public visibility.
  - **Status:** `PENDING` | **Commit:** pending
- **M1-03** | P2 | `crates/ct-context-mcp/src/tools.rs`, `crates/ct-context-mcp/Cargo.toml`
  - **Problem:** `AdapterSession::is_bound()` and `thiserror` dependency in `ct-context-mcp` are unused.
  - **Implementation:** Remove unused method and unused dependency; audit all crate manifests.
  - **Status:** `PENDING` | **Commit:** pending
- **M1-04** | P2 | `crates/ct-core/src/pty/{mod,tests}.rs`
  - **Problem:** `PtyManager` is only used in `pty/tests.rs`.
  - **Implementation:** Gate `PtyManager` under `#[cfg(test)]` (preserving all PTY process cleanup/busy/kill/reap tests).
  - **Status:** `PENDING` | **Commit:** pending
- **M1-05** | P2 | `spikes/gpui/`, `spikes/context/`, `Cargo.toml`, `docs/runtime-cleanup/06-REMOVED-COMPONENTS.md`
  - **Problem:** Completed G0/R7.0 spikes remain in working tree (55 files) with no production dependency.
  - **Implementation:** Preserve key spike findings (`docs/shared-context/SPIKE-R7.0-RESULTS.md` + `docs/runtime-cleanup/06-REMOVED-COMPONENTS.md`), remove `spikes/gpui` & `spikes/context` from working tree and `Cargo.toml` exclude list.
  - **Status:** `PENDING` | **Commit:** pending

## M2 — Decouple Runtime from MCP Lifecycle
- **M2-01** | P0 | `crates/ct-core/src/context/{host,host_managed,host_pairing}.rs`
  - **Problem:** `ensure_ipc_started()`, `open_pairing_window()`, and `register_managed_pane_authorized()` can start IPC when MCP is OFF.
  - **Implementation:** Write failing regression tests first; guard `ensure_ipc_started()`, `open_pairing_window()`, and managed pane registration on `is_mcp_enabled()`; clean up connections/pairing window on disable; default `mcp_enabled` to `false` for new runtime configs.
  - **Status:** `PENDING` | **Commit:** pending
- **M2-02** | P0 | `crates/ct-app/src/{app_context,views/context_actions,views/context_actions_sync,views/context_runtime_actions}.rs`, `crates/ct-core/src/config_types.rs`
  - **Problem:** Runtime agent registration fails if managed MCP registration fails; app polls pairing/connections when MCP OFF; MCP preference not persisted.
  - **Implementation:** Decouple `register_runtime_agent()` from managed pane registration; persist `mcp_enabled` (default `false`) in `SavedContextState`; skip pairing/connection polling when MCP OFF.
  - **Status:** `PENDING` | **Commit:** pending

## M3 — Split `ct-runtime` Binary
- **M3-01** | P1 | `crates/ct-context-mcp/Cargo.toml`, `crates/ct-context-mcp/src/bin/ct-runtime.rs`, `crates/ct-app/src/{app_context_launch,app_context_restore}.rs`
  - **Problem:** Runtime CLI lives inside `ct-context-mcp` binary name.
  - **Implementation:** Add `ct-runtime` binary target sharing `runtime_cli*` modules; keep `ct-context-mcp` compat fallback; prefer `ct-runtime` in `resolve_runtime_helper_bin()` and canonicalize both in `app_context_restore.rs`.
  - **Status:** `PENDING` | **Commit:** pending
- **M3-02** | P1 | `scripts/build-*.sh`, `scripts/build-windows.ps1`, `packaging/**/*`, `.github/workflows/build.yml`
  - **Problem:** Packaging & CI only bundle `ct-context-mcp`.
  - **Implementation:** Bundle `ct-runtime` alongside `ct-terminal` (and `ct-context-mcp` when MCP enabled) across Linux/RPM/DEB/Arch/macOS/Windows packaging and CI.
  - **Status:** `PENDING` | **Commit:** pending

## M4 — Simplify Shared Context UI
- **M4-01** | P1 | `crates/ct-app/src/views/{context_view,context_render,context_runtime_*,context_actions_*,context_state}.rs`, `pane_tile.rs`, `app_context.rs`, `app_context_launch.rs`
  - **Problem:** Shared Context UI defaults to legacy Timeline/Threads, lacks Agent selector in Inspector, rebuilds Entry index instead of Conversation index, doesn't wire Delivery Budget to CLI, shows Thread RO badge when MCP OFF.
  - **Implementation:** Reorganize Shared Context into `Conversations` (default), `Context Inspector` (with Agent selector), `Sync & Health` (real sync status, Conversation Index rebuild, Default Delivery Budget), and `Advanced` (MCP Adapter, Manual Pairing, Shared Documents, Agent Handoff, File Claims, Auto Publish, Export & Projections). Hide Thread RO badge when MCP OFF; wire persisted Default Delivery Budget to `--budget`.
  - **Status:** `PENDING` | **Commit:** pending

## M5 — Complete Native Session Runtime
- **M5-01** | P1 | `crates/ct-core/src/shared_runtime/{session_sync*,session_ops.rs}`, `crates/ct-app/src/{app_context_restore.rs,views/context_actions_sync.rs}`
  - **Problem:** Multi-instance attribution collapses to `ag_<provider>_sync`; restored panes skip `track_managed_session()`; `cleanup_orphan_sessions()` unwired; sync errors silently dropped; batch capture unwired.
  - **Implementation:** Wire deterministic single-instance/session mapping (never guessing when ambiguous); wire `track_managed_session()` on restore; wire `cleanup_orphan_sessions()` on workspace enable; surface `last_sync_ms` and `last_sync_error` in UI; evaluate and wire batch capture while preserving idempotency/order/secret filtering.
  - **Status:** `PENDING` | **Commit:** pending

## M6 — Backend Unwired & Duplication Cleanup
- **M6-01** | P2 | `crates/ct-core/src/shared_runtime/*`, `crates/ct-core/src/context/*`
  - **Problem:** Multiple R13–R26 backend components have no production callers or have overlapping wrappers.
  - **Implementation:** Decide WIRE / MERGE / REMOVE / KEEP OPTIONAL / KEEP COMPAT for every component in the M6 checklist; implement safe wiring (e.g. claim expiration maintenance, failed event diagnostics, delivery revision updates, test evidence integration where valuable) and remove dead duplicates.
  - **Status:** `PENDING` | **Commit:** pending

## M7 — MCP Optional Feature & Final Consolidation
- **M7-01** | P1 | `crates/ct-context-mcp/Cargo.toml`, `crates/ct-context-mcp/src/{tools_runtime,tools,server,schema,lib,main}.rs`, `crates/ct-app/Cargo.toml`, `Cargo.toml`
  - **Problem:** MCP is not gated behind an optional feature flag; 9 `tools_runtime.rs` handlers are not in `tools/list` and `resolve_caller_instance()` allows untrusted identity selection.
  - **Implementation:** Add `mcp` feature flag so default build works cleanly with `ct-runtime` and MCP-enabled build works with `ct-context-mcp`. Harden `tools_runtime.rs` identity resolution to strictly bind to the authenticated connection/grant identity (never display name or first agent) and reconcile tool discovery. Run full final quality gate and write `08-CODEX-REVIEW-HANDOFF.md`.
  - **Status:** `PENDING` | **Commit:** pending
