# 05 — Test Results Log

| Milestone | Commit | Key New/Targeted Tests | `scripts/check.sh` |
|---|---|---|---|
| Baseline | `5b5c84b` | All existing workspace tests | PASS |
| M0 | `0f73da8` | `runtime_cleanup_baseline` (2/2 PASS) | PASS |
| M1 | `a0fef6e` | All `ct-terminal-view`, `ct-core`, `ct-context-mcp`, `ct-app` tests | PASS |
| M2 | `ef8040d` | `runtime_mcp_lifecycle` (3/3 PASS) | PASS |
| M3 | `069e643` | `runtime_binary_parity` (1/1 PASS), `prefers_ct_runtime_and_falls_back_to_ct_context_mcp` (PASS) | PASS |
| M4 | `9ed22bc` | `builds_session_launch_commands_with_budget_and_preserves_plain_when_disabled` (PASS) | PASS |
| M5 | `74b4c80` | `runtime_session_sync_m5` (2/2 PASS) | PASS |
| M6 | `553d1ea` | Consolidation matrix + wired maintenance verified | PASS |
| M7 | `7750aee` | `runtime_tools_security` (1/1 PASS), `cargo check --no-default-features -p ct-context-mcp --bin ct-runtime` (PASS) | PASS |
| Final Gate | HEAD | `fmt`, `clippy --all-targets -D warnings`, `test --workspace --all-features`, `build --workspace --release`, `build --no-default-features --bin ct-runtime --release`, `scripts/check.sh` | PASS |
