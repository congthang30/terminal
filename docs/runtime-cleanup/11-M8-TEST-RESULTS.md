# 11 — M8 Test Results

| Test Suite / Check | Result | Coverage |
|---|---|---|
| `m8_p0_01_mcp_off_durably_revokes_sqlite_grants_and_does_not_revive_on_re_enable` | PASS | Durable SQLite revocation on MCP OFF + no revival on re-enable |
| `m8_p0_02_active_conversation_survives_24h_orphan_cleanup_and_resumes_safely` | PASS | `last_seen_at` update, >24h cleanup survival, verified session resume, rejected session stays blocked |
| `m8_p1_01_02_native_sync_never_hijacks_unverified_pane_session` | PASS | New unverified pane + old transcript -> zero hijack, distinct instance |
| `m8_p1_04_concurrent_mcp_off_and_ensure_ipc_leaves_ipc_stopped` | PASS | Concurrent `ensure_ipc_started` vs `set_mcp_enabled(false)` -> IPC stopped |
| `m8_p1_05_per_workspace_mcp_disable_preserves_other_workspace_ipc_and_grants` | PASS | Workspace A ON, B OFF -> B revoked, A grants & IPC intact |
| `m8_p1_03_production_managed_grant_registers_thread_only_agent_for_runtime_tools` | PASS | Production `register_managed_pane_cas` -> `AdapterSession` -> `conversation_get_latest` PASS |
| `cargo fmt --all --check` | PASS | Workspace formatting |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS | Zero warnings |
| `cargo check --workspace --all-features` | PASS | All features check |
| `cargo test --workspace --all-features` | PASS | Full workspace test suite |
| `cargo build --workspace --release` | PASS | Release binaries |
| `scripts/check.sh` | PASS | Full gate + file length `<= 300` |
| `git diff --check 5b5c84b..HEAD` | PASS | Zero whitespace errors |
