# 04 — Compatibility & Migration Contract

## Database Schema (SQLite v1–v9)
- **All migrations v1–v9 are preserved untouched.**
- Zero `DROP TABLE` or destructive schema changes on production databases.
- Historical R7–R10 rows (`thread`, `entry`, `grant_binding`, `agent_task`, `file_claim`, `evidence_snapshot`, `receipt`, etc.) remain readable and intact across upgrades.
- Any future schema evolution must be an additive migration (v10+) inside a transaction with backup/rollback documentation.

## Config & Session Files (`~/.config/ct-terminal/`)
- `config.toml`: `forceDomRenderer` continues to deserialize harmlessly (`#[serde(default)]`) so older configs never fail to load, even after removing the dead GPUI UI toggle.
- `session.toml` & `sessions/<slug>.toml`: `SavedContextState` preserves `enabled`, `default_thread_id`, `pane_pins`, and adds backward-compatible defaulted fields (`mcp_enabled` defaulting to `false`, `delivery_budget` defaulting to `"standard"`).
- `app_context_restore.rs`: canonicalizes both `ct-runtime` and legacy `ct-context-mcp` startup commands on session restore.

## Binary & CLI Compatibility
- `ct-app` prefers sibling/PATH `ct-runtime` and falls back cleanly to `ct-context-mcp` if `ct-runtime` is absent.
- `ct-context-mcp --runtime-deliver` and `ct-context-mcp --runtime-capture` continue to work identically via shared implementation for existing scripts and provider configs.
