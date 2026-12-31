# 14 — M9 Corrections Detail

## Commit 1 (`3bcb152`) — P0 Security & Per-Workspace MCP Isolation

### M9-01: Per-Workspace MCP Grant Isolation
- **Root Cause:** `host_managed.rs`, `host_pairing.rs`, và `app_context.rs` gọi `self.is_mcp_enabled()` (trả `true` nếu *bất kỳ* workspace nào đang bật MCP). Khi Workspace A bật MCP còn Workspace B tắt MCP, IPC vẫn chạy cho A nhưng B lại không bị chặn tạo managed grant hoặc mở pairing.
- **Fix:**
  - `crates/ct-core/src/context/host_managed.rs`: thay bằng `self.is_workspace_mcp_enabled(workspace_id)`.
  - `crates/ct-core/src/context/host_pairing.rs`: `open_pairing_window(workspace_id)` và `approve_pair_request()` kiểm tra `self.is_workspace_mcp_enabled(...)`.
  - `crates/ct-app/src/app_context.rs`: `register_managed_pane` và `open_pairing_window` chỉ chạy khi workspace hiện tại bật MCP.
- **Regression Test:** `crates/ct-core/tests/runtime_mcp_lifecycle.rs` (`m8_p1_05_per_workspace_mcp_disable_preserves_other_workspace_ipc_and_grants`) kiểm chứng Workspace A ON + Workspace B OFF -> `register_managed_pane_authorized(B)` trả `Err` và số grant của B là `0`, trong khi A vẫn hoạt động.

### M9-02: Full 9-Tool Runtime MCP Authorization Matrix
- **Root Cause:** `tools_runtime.rs` chỉ ràng buộc `agent_id` nhưng chưa chặn `SingleDocument` grant, chưa chặn `ReadOnly` grant trên `context_acknowledge`, chưa khóa `thread_id` theo `grant.thread_id`, và chưa xác minh `delivery_id` thuộc đúng `actor.instance_id`.
- **Fix:**
  - `crates/ct-core/src/context/store_grants.rs`: thêm `ContextStore::verify_active_grant(grant_id, actor, now_ms) -> Result<SessionGrant, ContextError>`.
  - `crates/ct-core/src/shared_runtime/agent_grant_sync.rs`: `register_grant_agent_instance(..., is_single_doc)` gán `PermissionScope::Private` cho `SingleDocument` grant và `PermissionScope::ThreadShared` cho thread grant.
  - `crates/ct-context-mcp/src/tools_runtime.rs`:
    - Mọi 9 runtime tool gọi `verify_active_grant()` trước khi thực thi.
    - Từ chối `GrantScope::SingleDocument` trên toàn bộ 9 runtime tools.
    - Từ chối `GrantMode::ReadOnly` trên `context_acknowledge` (write/mutation tool).
    - Kiểm tra ownership `delivery_id` trong `context_acknowledge` khớp `actor.instance_id`.
    - Pin `thread_id` vào `grant.thread_id` trên `context_list_conversations`, `context_resolve_context`, `context_compile_package`, và lọc `context_get_delta` theo thread/actor của grant.
- **Regression Test:** `crates/ct-context-mcp/tests/runtime_tools_security.rs` kiểm chứng cả `SingleDocument` (bị chặn toàn bộ 9 tool), `ReadOnly` (bị chặn `context_acknowledge`), cross-thread isolation, và `delivery_id` spoofing.

---

## Commit 2 (`a46ff6b`) — P1 Sync Accuracy, Orphan Non-Reopen & Batch Error Propagation

### M9-03: Real `NativeSyncReport` Wiring
- **Root Cause:** `session_sync_commit.rs` vẫn trả `usize`, nên `NativeSyncReport` có `scanned_sessions = 0`, `failed_sessions = 0`, `last_error = None` ngay cả khi có session lỗi.
- **Fix:**
  - `crates/ct-core/src/shared_runtime/session_sync_commit.rs` & `session_sync.rs`: truyền `&mut NativeSyncReport` để ghi nhận chính xác `scanned_sessions`, `inserted_messages`, `duplicate_messages`, `failed_sessions`, `last_error`.
  - `crates/ct-app/src/views/context_actions_sync.rs`: chỉ cập nhật `last_sync_ms` khi `rep.failed_sessions == 0`; khi `rep.failed_sessions > 0`, hiển thị `rep.last_error` trên `Sync & Health`.

### M9-06: Prevent Reopening Unchanged Ended/Orphan Sessions
- **Root Cause:** Khi một session đã bị đánh dấu `Ended` (ví dụ sau 24h orphan cleanup), lần poll native tiếp theo đọc lại file transcript cũ không đổi vẫn gọi `reopen_verified_native_session()`, khiến session `Ended` sống dậy sai thực tế.
- **Fix:**
  - `crates/ct-core/src/shared_runtime/session_ops.rs`: thêm `ContextStore::has_unrecorded_session_events(&self, provider_id, session_id, event_ids) -> Result<bool, ContextError>`.
  - `crates/ct-core/src/shared_runtime/session_sync_commit.rs`: thêm `SessionEnsureOutcome::UnchangedEnded`; nếu session đang `Ended` và `has_unrecorded_session_events(...) == Ok(false)`, bỏ qua không reopen và chỉ tính duplicate.
- **Regression Test:** `crates/ct-core/tests/runtime_m9_sync_corrections.rs` kiểm chứng cả M9-03 (`failed_sessions == 1`, `last_error.is_some()` trên session `Rejected`) và M9-06 (poll lại transcript không đổi giữ nguyên trạng thái `Ended`, chỉ reopen khi có event mới thực sự).

### M9-08: Propagate SQLite Errors in Batch Receipt Lookup
- **Root Cause:** `conversations/batch.rs` dùng `.query_row(...).ok()`, biến lỗi `SQLITE_BUSY` / `SQLITE_IOERR` / `SQLITE_CORRUPT` thành `None` thay vì trả lỗi.
- **Fix:** đổi sang `.query_row(...).optional().map_err(map_sqlite_error)?` trong `crates/ct-core/src/shared_runtime/conversations/batch.rs`.

---

## Commit 3 (`c7ea8b4`) — P1/P2 UI Reader Identity, Async Seq Guards & Non-Blocking MCP Toggle

### M9-04: Unified Explicit Explorer Reader Identity
- **Root Cause:** `refresh_runtime_panel_async` fallback sang `agents.first()`, còn `load_conversation_messages_async` fallback sang `owner_id`.
- **Fix:**
  - `crates/ct-app/src/views/context_runtime_detail.rs`: tách `render_agent_selector_row()`.
  - `crates/ct-app/src/views/context_runtime_render.rs`: hiển thị Agent selector ở cả `Conversations` (`View as agent:`) và `Context Inspector` (`Inspect as agent:`); bỏ truyền `owner_id` vào `load_conversation_messages_async`.
  - `crates/ct-app/src/views/context_runtime_actions.rs`: bỏ hoàn toàn fallback `agents.first()` và `owner_id`; chỉ dùng `selected_inspect_agent_id` hợp lệ.

### M9-05: Full Async Consistency Guards
- **Root Cause:** Đổi agent chưa invalidate in-flight conversation/refresh/inspector requests và chưa xóa `selected_conversation_id`.
- **Fix:**
  - `crates/ct-app/src/views/context_runtime_state.rs`: thêm `runtime_refresh_seq`, `inspector_seq`, `select_agent()`, `invalidate_async_views()`, và `should_apply_{refresh,conversation,inspector}()`.
  - `crates/ct-app/src/views/context_runtime_actions.rs`: gắn seq guard + `workspace_epoch` trên cả 3 async callbacks (`refresh_runtime_panel_async`, `load_conversation_messages_async`, `inspect_compiled_context_async`).
- **Regression Test:** unit test `switching_agent_invalidates_inflight_async_seqs_and_clears_selection` trong `context_runtime_state.rs`.

### M9-07: Non-Blocking GPUI MCP Toggle
- **Root Cause:** `toggle_mcp_adapter_mode()` gọi `set_workspace_mcp_enabled()` (blocking worker channel `rx.recv()`) trực tiếp trên GPUI UI thread.
- **Fix:** chuyển sang `cx.background_executor().spawn(...)` kèm `is_mcp_toggling` guard (chống double-click và hiện `"Updating MCP..."` trong `context_advanced_render.rs`) và `workspace_epoch` guard.

---

## M9-09: Trạng thái trung thực — DONE vs DEFERRED

- **DONE (đã hoàn thành và kiểm chứng đầy đủ):** M0–M5, M7 (optional `mcp` feature trên `ct-context-mcp` cho phép build `ct-runtime` không kèm MCP server, + khóa P0 9-tool runtime authorization), M8 (P0/P1/P2), và toàn bộ M9 (M9-01..M9-09).
- **DEFERRED (chủ động giữ ngoài phạm vi đợt này, không tuyên bố DONE):**
  1. **Full 4-crate compile-time MCP stripping (`ct-core` / `ct-app` `--no-default-features`):** Hiện tại feature `mcp` tách biên dịch ở crate `ct-context-mcp` (tạo pure `ct-runtime` 4.1 MiB). Việc feature-gate toàn bộ IPC/pairing UI & modules trong `ct-core`/`ct-app` ở compile-time đòi hỏi tách thêm crate/feature matrix lớn hơn, được ghi nhận là **DEFERRED** cho phase sau nếu cần. Ở runtime, mặc định MCP là **OFF** và không khởi chạy IPC/pairing/polling.
  2. **M6 optional backends chưa nối UI:** Các API optional trong `docs/runtime-cleanup/06-REMOVED-COMPONENTS.md` (Context Graph writer, RuntimeEventBus live push, ContextPackageCache UI, Test Evidence UI, Backup/Restore UI) giữ nguyên trạng thái `KEEP OPTIONAL` theo đúng quy tắc không tạo UI giả chỉ để tạo caller.
  3. **Live native provider pilots mới & đóng gói macOS/Windows:** Không tự chạy tiêu tốn quota provider bên ngoài; packaging macOS/Windows kiểm tra cấu trúc script nhưng không có máy macOS/Windows thật tại đây (`NOT VERIFIED` trên host Linux).
