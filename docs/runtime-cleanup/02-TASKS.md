# 02 — Execution Checklist & Task Tracker (M0–M7)

| Task ID | Milestone | Priority | Status | Commit |
|---|---|---|---|---|
| `M0-01` | M0 — Baseline validation, docs & regression tests | P0 | **DONE** | `0f73da8` |
| `M1-01` | M1 — Remove `force_dom_renderer` UI & restart notice (keep TOML compat) | P1 | **DONE** | `a0fef6e` |
| `M1-02` | M1 — Remove dead `ct-terminal-view` wrappers/callbacks/param & narrow visibility | P1 | **DONE** | `a0fef6e` |
| `M1-03` | M1 — Remove `AdapterSession::is_bound()` & unused `thiserror` in `ct-context-mcp` | P2 | **DONE** | `a0fef6e` |
| `M1-04` | M1 — Gate test-only `PtyManager` under `#[cfg(test)]` | P2 | **DONE** | `a0fef6e` |
| `M1-05` | M1 — Archive `spikes/gpui` & `spikes/context` (preserve `SPIKE-R7.0-RESULTS.md`) | P2 | **DONE** | `a0fef6e` |
| `M2-01` | M2 — Guard `ensure_ipc_started`, `open_pairing_window`, `register_managed_pane_authorized` when MCP OFF | P0 | **DONE** | `ef8040d` |
| `M2-02` | M2 — Decouple `register_runtime_agent` from MCP, persist `mcpEnabled` (default OFF), skip pairing poll | P0 | **DONE** | `ef8040d` |
| `M3-01` | M3 — Split `ct-runtime` binary sharing CLI with `ct-context-mcp` compat fallback | P1 | **DONE** | `069e643` |
| `M3-02` | M3 — Update Linux/RPM/DEB/Arch/macOS/Windows packaging & CI | P1 | **DONE** | `069e643` |
| `M4-01` | M4 — Runtime-first Shared Context UI (`Conversations` default, Inspector selector, Conversation Index, Delivery Budget `--budget`, `Advanced` sub-tabs) | P1 | **DONE** | `9ed22bc` |
| `M5-01` | M5 — Multi-instance native session attribution, restored session tracking (`track_runtime_session`), orphan cleanup & batch capture | P1 | **DONE** | `74b4c80` |
| `M6-01` | M6 — Backend unwired/duplication consolidation matrix & wired maintenance | P2 | **DONE** | `553d1ea` |
| `M7-01` | M7 — Optional `mcp` Cargo feature flag & P0 `tools_runtime.rs` grant identity hardening | P0/P1 | **DONE** | `7750aee` |
