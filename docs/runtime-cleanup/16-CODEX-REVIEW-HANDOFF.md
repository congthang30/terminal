# 16 — M9 Codex Re-Review Handoff

## 1. Metadata
- **Baseline commit:** `5b5c84b`
- **Previous M8 review commit:** `ca2d99f`
- **Branch:** `refactor/runtime-consolidation`
- **M9 Commits (theo thứ tự):**
  1. `3bcb152` — `fix(m9-p0): enforce per-workspace MCP grant isolation and full 9-tool runtime authorization matrix` (**M9-01**, **M9-02**)
  2. `a46ff6b` — `fix(m9-p1): wire real NativeSyncReport, prevent reopening unchanged orphan sessions, and propagate batch receipt SQLite errors` (**M9-03**, **M9-06**, **M9-08**)
  3. `c7ea8b4` — `fix(m9-p1): unify Explorer reader identity, add full async seq guards, and make MCP toggle non-blocking` (**M9-04**, **M9-05**, **M9-07**)
  4. *(Docs commit)* — `docs(m9): finalize M9 corrections and Codex re-review handoff` (**M9-09**)

## 2. Tóm tắt 9/9 hạng mục M9
- **M9-01 (P0):** Đã sửa `host_managed.rs`, `host_pairing.rs`, `app_context.rs` dùng `is_workspace_mcp_enabled(ws_id)` thay cho global `is_mcp_enabled()`.
- **M9-02 (P0):** Đã thêm `ContextStore::verify_active_grant()`, phân tách `Private`/`ThreadShared` trong `register_grant_agent_instance()`, và khóa đầy đủ 9 runtime MCP tools trong `tools_runtime.rs` (`SingleDocument` deny all 9, `ReadOnly` deny `context_acknowledge`, verify `delivery_id` ownership, pin `thread_id` theo `grant.thread_id`).
- **M9-03 (P1):** Đã nối `NativeSyncReport` thật qua `session_sync.rs` & `session_sync_commit.rs` và chỉ cập nhật `last_sync_ms` trong `context_actions_sync.rs` khi `failed_sessions == 0`.
- **M9-04 (P1):** Đã gắn Agent selector bar chung cho cả `Conversations` và `Context Inspector`, xóa toàn bộ fallback `agents.first()` và `owner_id`.
- **M9-05 (P1):** Đã thêm `runtime_refresh_seq` & `inspector_seq`, `select_agent()`/`invalidate_async_views()` clear selection và guard toàn bộ async callbacks.
- **M9-06 (P1):** Đã thêm `has_unrecorded_session_events()` & `SessionEnsureOutcome::UnchangedEnded` để không bao giờ reopen session đã `Ended` khi transcript cũ không có event mới.
- **M9-07 (P2):** Đã chuyển `toggle_mcp_adapter_mode()` sang `cx.background_executor().spawn(...)` kèm `is_mcp_toggling` & `workspace_epoch` guard.
- **M9-08 (P2):** Đã thay `.query_row(...).ok()` bằng `.query_row(...).optional().map_err(map_sqlite_error)?` trong `conversations/batch.rs`.
- **M9-09 (P2):** Đã tách rõ `DONE` vs `DEFERRED` (full 4-crate compile-time MCP stripping, M6 optional backends) và `NOT VERIFIED` (live provider quota runs, macOS/Windows native builds).

## 3. Vị trí Codex nên tập trung review kỹ
1. `crates/ct-core/src/context/host_managed.rs` & `host_pairing.rs` — kiểm tra mọi đường cấp grant/pairing đều dùng `is_workspace_mcp_enabled(ws_id)`.
2. `crates/ct-context-mcp/src/tools_runtime.rs` & `crates/ct-core/src/context/store_grants.rs` — kiểm tra ma trận 9 tool vs `GrantScope` (`SingleDocument`/`Thread`) & `GrantMode` (`ReadOnly`/`ReadWrite`).
3. `crates/ct-core/src/shared_runtime/session_sync_commit.rs` & `session_ops.rs` — kiểm tra logic `has_unrecorded_session_events()` và `NativeSyncReport`.
4. `crates/ct-app/src/views/context_runtime_actions.rs`, `context_runtime_state.rs`, `context_runtime_render.rs` — kiểm tra explicit reader identity, 3 seq guards, và non-blocking MCP toggle.

## 4. Lệnh Git diff cho Codex review
```bash
# Xem riêng các thay đổi M9 so với commit M8 (ca2d99f):
git log --oneline ca2d99f..HEAD
git diff ca2d99f..HEAD

# Xem toàn bộ thay đổi từ baseline 5b5c84b:
git diff --stat 5b5c84b..HEAD
git diff --check 5b5c84b..HEAD
```
