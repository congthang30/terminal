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
(Populated as M6 decisions are finalized.)
