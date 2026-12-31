# 15 — M9 Test Results & Final Verification Gate

Thực thi ngày `2026-12-31` trên branch `refactor/runtime-consolidation` tại commit `c7ea8b4` (trước docs commit).

## Final Verification Gate

| Lệnh kiểm tra | Kết quả | Chi tiết |
| --- | --- | --- |
| `cargo fmt --all --check` | **PASS** | 0 diff |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings |
| `cargo check --workspace --all-features` | **PASS** | Toàn bộ 4 crates sạch |
| `cargo test --workspace --all-features` | **PASS** | **174 passed, 0 failed, 2 ignored** (2 benchmarks) |
| `cargo build --workspace --release` | **PASS** | `ct-app` (58M), `ct-context-mcp` (5.6M) |
| `cargo build --no-default-features -p ct-context-mcp --bin ct-runtime --release` | **PASS** | `ct-runtime` (4.1M, pure runtime không kèm MCP server) |
| `scripts/check.sh` | **PASS** | `cargo fmt`, `clippy -D warnings`, `cargo test`, mọi file `.rs` `<= 300` dòng |
| `git diff --check 5b5c84b..HEAD` | **PASS** | 0 trailing whitespace / conflict markers |

## Các bài test hồi quy M9 mới / mở rộng

| Test target | Tên test | Hạng mục xác minh | Kết quả |
| --- | --- | --- | --- |
| `ct-core::runtime_mcp_lifecycle` | `m8_p1_05_per_workspace_mcp_disable_preserves_other_workspace_ipc_and_grants` | **M9-01:** Workspace A ON, Workspace B OFF -> `register_managed_pane_authorized(B)` bị từ chối, grant count B = 0, A giữ nguyên. | **PASS** |
| `ct-context-mcp::runtime_tools_security` | `m7_runtime_mcp_tools_bind_strictly_to_authenticated_grant_and_block_impersonation` & `m8_p1_03_production_managed_grant_registers_thread_only_agent_for_runtime_tools` | **M9-02:** `SingleDocument` bị chặn cả 9 tool, `ReadOnly` bị chặn `context_acknowledge`, cross-thread & `delivery_id` spoofing bị chặn. | **PASS** |
| `ct-core::runtime_m9_sync_corrections` | `m9_03_and_m9_06_sync_report_tracks_failures_and_never_reopens_unchanged_ended_session` | **M9-03 + M9-06:** `NativeSyncReport` đếm đúng `scanned_sessions`/`inserted_messages`/`duplicate_messages`/`failed_sessions`/`last_error`, và session `Ended` không bị reopen khi poll lại transcript cũ không đổi. | **PASS** |
| `ct-app` unit test | `views::context_runtime_state::tests::switching_agent_invalidates_inflight_async_seqs_and_clears_selection` | **M9-04 + M9-05:** Đổi agent tăng cả 3 seq (`refresh`/`conversation`/`inspector`), xóa selection/messages/preview và loại bỏ callback cũ. | **PASS** |

## Phần NOT VERIFIED (ghi rõ lý do)
- **Live native provider pilots mới (`claude` / `codex` / `agy` / `gemini`):** Không chạy thêm để tránh tiêu tốn quota ngoài phạm vi ủy quyền; regression tests dùng fixture/SQLite thật.
- **macOS & Windows binary build/packaging:** Môi trường hiện tại là Linux; workflow/script đã cập nhật `ct-runtime` nhưng chưa chạy native build trên runner macOS/Windows.
