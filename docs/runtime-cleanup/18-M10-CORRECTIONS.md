# 18 — M10 Corrections Detail

## Commit 1 (`1d72634`) — M10-01: Provider Sync Error Reporting
- **Files:** `crates/ct-core/src/shared_runtime/session_sync.rs`, `session_sync_fs.rs`, `shared_runtime.rs`, `crates/ct-core/tests/runtime_m9_sync_corrections.rs`.
- **Changes:**
  - Thêm `NativeSyncStatus::{Unavailable, Idle, Synced, Failed}` và `available_providers: usize` trên `NativeSyncReport`.
  - `read_tail_utf8` đổi từ `Option<String>` sang `Result<String, std::io::Error>` để phân biệt `NotFound` với lỗi đọc thực tế.
  - `query_agy_matched_conversations()` báo lỗi tường minh khi `open`, `prepare`, `query_map`, `row`, hoặc `serde_json::from_str(&uris_json)` thất bại (không log body/secret).
  - `sync_codex_workspace` & `sync_claude_workspace` báo lỗi khi thư mục/file transcript tồn tại nhưng đọc thất bại.
- **Regression Test:** `m10_01_corrupted_provider_db_reports_failure_while_missing_providers_report_unavailable` tái hiện chính xác corrupted Agy DB của Codex (`failed_sessions >= 1`, `status() == Failed`), malformed `workspace_uris` JSON (`Failed`), và máy không cài provider (`Unavailable`, `failed_sessions == 0`).

## Commit 2 (`7ce7aec`) — M10-02, M10-04, M10-05: Canonical Delta, 9/9 Auth Matrix & Delivery→Ack E2E
- **Files:** `crates/ct-core/src/shared_runtime/sync.rs`, `delivery.rs`, `crates/ct-context-mcp/src/lib.rs`, `tools_runtime.rs`, `tools_runtime_ctx.rs`, `crates/ct-context-mcp/tests/runtime_m10_delta.rs`, `runtime_m10_auth_delta_e2e.rs`.
- **M10-02:**
  - Thêm `ContextStore::get_workspace_delta_for_thread(inst, Some(&tid), after_sequence, limit)` trong `ct-core/src/shared_runtime/sync.rs`.
  - Xóa hoàn toàn `payload_json.contains(tid_str)` trong `ct-context-mcp`.
  - Xác định thread canonical qua bảng SQLite (`conversation.thread_id`, `agent_task.thread_id`, `context_entry.thread_id`, `runtime_session.current_thread_id`) TRƯỚC khi phân trang `limit` và tính `has_more`/`to_sequence`.
- **M10-05:**
  - Thêm `ContextStore::get_context_delivery(&self, delivery_id: &str)` trong `delivery.rs` (truy vấn trực tiếp theo `(workspace_id, delivery_id)`, bỏ giới hạn 200 bản ghi).
  - `handle_context_get` gọi `record_context_delivery(DeliveryMethod::McpRetrieval)` và gắn `"delivery_id"` vào response JSON.
  - `handle_context_acknowledge` xác minh trực tiếp `delivery.instance_id == grant.instance_id` và `delivery.context_revision == context_revision`, sau đó ghi acknowledgement và cập nhật `DeliveryState::Acknowledged`.
- **M10-04:**
  - `runtime_m10_delta.rs`: xác minh 2 agent cùng thread (`Agy T1` → `Codex T1`), 1 agent khác thread (`Claude T2`), phân trang nhiều page không rò rỉ T2.
  - `runtime_m10_auth_delta_e2e.rs`: kiểm tra đủ **9/9 tools** với argument hợp lệ cho `SingleDocument`, assert chính xác JSON error `code == "DENIED"` (không chỉ `isError == true`), phủ `Metadata-only`, `ReadOnly`, `ReadWrite`, `context_get -> delivery_id -> context_acknowledge` positive E2E, revision mismatch, `Expired`, `Policy epoch mismatch`, và `Revoked`.

## Commit 3 (`b9ef23b`) — M10-03 & M10-06: Concurrent MCP Lifecycle & Replay Benchmark
- **Files:** `crates/ct-core/src/context/host_managed.rs`, `host_pairing.rs`, `crates/ct-core/tests/runtime_mcp_lifecycle.rs`, `crates/ct-core/tests/runtime_m9_sync_corrections.rs`.
- **M10-03:**
  - Áp dụng thứ tự lock acyclic: `lifecycle_lock` → `binding_lock` → leaf locks (`registry` / `workers` / `ipc_server`).
  - `register_managed_pane_authorized` (khi `workspace_auth.is_some()`), `open_pairing_window`, và `approve_pending_pair_with_policy` giữ `lifecycle_lock` xuyên suốt bước kiểm tra `is_workspace_mcp_enabled` + cấp SQLite grant + cập nhật registry.
  - Thêm deterministic concurrency test `m10_03_concurrent_grant_issuance_vs_workspace_disable_never_leaves_active_grant` dùng `std::sync::Barrier` (12 vòng đua song song, zero `sleep`) chứng minh Workspace B luôn có `0` active grant sau disable trong khi Workspace A không bị ảnh hưởng.
- **M10-06:**
  - Thêm release benchmark `m10_06_benchmark_incremental_batch_replay_duplicate_ratios` đo chính xác 0%/90%/99%/100% duplicate.
