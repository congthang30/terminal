# Kết quả baseline

**Ngày chạy:** 2026-12-31  
**Source:** baseline bắt đầu tại `HEAD 7f79e5e` cộng hai MCP edits có trước audit; đã reconcile theo quyết định protocol và commit `b66d764`.  
**Mục tiêu:** chạy checks hiện có trước implementation. Không có source implementation nào bị sửa trong audit.

## Môi trường

- OS/container: Linux, user `congthang` (UID 1000), filesystem workspace nằm dưới `/run/media/...`.
- Rust workspace: edition 2024, resolver 3; crate versions exact-pinned trong `Cargo.toml`.
- Build target mặc định tại `.cargo/config.toml` và `scripts/check.sh`: `/home/congthang/.cache/ct-terminal/target`, không ghi được từ sandbox.
- Lần chạy đầy đủ dùng `CARGO_TARGET_DIR=/tmp/ct-terminal-audit-target`.
- Native CLI versions: `codex-cli 0.179.0`, `Claude Code 2.1.348`, `agy 1.6.7`; `gemini` không có trên PATH. Chỉ version/help được kiểm tra.

## Commands

| Command | Kết quả | Chi tiết |
| --- | --- | --- |
| `scripts/check.sh` | **FAIL (sandbox)** | Mặc định không mở được Cargo lock dưới `/home/congthang/.cache/...`: filesystem read-only. |
| `CARGO_TARGET_DIR=/tmp/ct-terminal-audit-target scripts/check.sh` (trước fix) | **FAIL (tests)** | `cargo fmt --all --check` PASS; `cargo clippy --workspace --all-targets -- -D warnings` PASS; `stdio_security` mismatch với hai MCP edits tồn tại trước audit. |
| Unix socket probe bằng Python trong sandbox | **DENIED bởi sandbox** | `socket.bind(AF_UNIX)` trả `PermissionError: [Errno 1] Operation not permitted`. |
| `CARGO_TARGET_DIR=/tmp/ct-terminal-audit-target scripts/check.sh` sau fix | **PASS** | fmt, clippy, file length qua; 134 tests pass, 0 fail, 1 ignored. Chạy ngoài sandbox để test UDS bind được. |
| `CARGO_TARGET_DIR=/tmp/ct-terminal-audit-target cargo build --workspace` | **PASS** | Workspace dev build hoàn tất sau MCP changes. |
| Release `cargo build --workspace --release` | **NOT RUN** | Không tạo benchmark/release artifact mới. |

## Test failure trước reconcile

Test fail: `crates/ct-context-mcp/tests/stdio_security.rs::protocol_guards_manual_pairing_secret_blocking_and_oversized_frame`.

- Existing assertion mong lỗi JSON-RPC `-32602` khi initialize với protocol version không hỗ trợ.
- `server.rs` chọn `LATEST_PROTOCOL` thay thế, nên assertion nhận `null` tại `error.code`.
- `stdio_protocol_consistency.rs` có test xác nhận behavior fallback.
- Sau đó người dùng chọn giữ fallback và commit `b66d764` đồng bộ security test cùng coverage field thiếu/type-invalid. Finding đã đóng.

## Các bước qua trước điểm dừng

- Rust formatting check qua.
- Clippy toàn workspace/all targets qua, không warning.
- 10 unit tests của `ct-app` qua.
- Các integration test trước `stdio_security` qua, gồm `stdio_auth_policy`, `stdio_collab_mcp`, `stdio_e2e`, `stdio_grant_replacement`, `stdio_hook_ingest`, `stdio_hook_policy`, `stdio_production_path`, `stdio_protocol_consistency`, `stdio_provider_attribution`, `stdio_r10_2_e2e`, `stdio_r10_2_privacy`, `stdio_recovery`, `stdio_review_regressions`; các test đã chạy ở các target đó đều pass.
- Sau fix: toàn bộ crate suites pass; benchmark 10k bị ignored theo thiết kế.

## Performance / benchmark

Không đo mới trong Phase Zero. Các số `16.5x`/10k và số cũ khác trong `PLAN.md`/changelog là số được ghi lịch sử; không tái sử dụng như baseline chạy ngày audit. Không có dữ liệu mới P50/P95/P99, concurrency hoặc memory.

## Native provider pilot

R11 đã thực hiện một spike có giới hạn bằng CLI thật và dữ liệu tổng hợp; chi tiết ở `05-native-provider-spike.md`. Agy CLI `1.6.7` chỉ dùng global MCP config trong lần chạy này; thao tác thay đổi config bị chặn và không sửa được cấu hình. Codex CLI `0.179.0` nhận session-only MCP override nhưng tool call cần approval tương tác. Chưa xác minh Agy → SQLite → Codex, không có full conversation capture, và không có benchmark native-provider. R11 Native Provider Spike còn `BLOCKED`.

## Baseline conclusion

Baseline sau reconcile xanh. Contract được chọn: fallback unsupported string version về latest supported; field thiếu mặc định latest; invalid type trả `-32602`. Không có security assertion nào bị bỏ hoặc nới lỏng.
