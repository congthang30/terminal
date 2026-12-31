# 22 — M12 Final Correctness Recovery Handoff

## 1. Metadata
- **Baseline commit:** `5b5c84b`
- **Previous M11 review commit:** `e554691`
- **Branch:** `refactor/runtime-consolidation`
- **M12 Commits:**
  1. `9aea00b` — `fix(m12-01,02): retain pending durable grant revocations for recovery without revoking newer generations and classify MessageDeleted in thread delta`
  2. `8d6135d` — `fix(m12-03): notify GPUI on NativeSyncStatus/error transitions and reconcile pending revocations in background poll`
  3. *(Docs commit)* — `docs(m12): add M12 final handoff and update PLAN.md changelog`

## 2. Đánh giá & Root Cause + Fix cho 3/3 hạng mục M12

### M12-01 (P1) — Durable Grant Revocation Recovery
- **Root Cause:** `unregister_managed_pane_cas` và `unregister_workspace_panes` drain `PaneGrantOwnership` khỏi `registry` và tăng `pane_generation` trước khi gọi `revoke_owned_grants(&drained)`. Khi SQLite tạm thời lỗi, danh sách `drained` bị drop mất nên không còn gì để retry sau khi DB phục hồi (`original_grant_active == true`).
- **Fix:**
  - Thêm `pending_revocations: Mutex<Vec<PaneGrantOwnership>>` vào `SharedStateRuntime` (`crates/ct-core/src/context/host.rs`).
  - Trong `crates/ct-core/src/context/host_cleanup.rs`: `revoke_owned_grants(&self, grants)` hợp nhất mọi `pending_revocations` cũ với `grants` mới (dedupe theo `grant_id`), thực hiện `revoke_grants_batch` theo từng workspace, và **giữ lại đúng những `PaneGrantOwnership` thuộc nhóm thất bại** vào `pending_revocations` để không bao giờ mất quyền cần thu hồi.
  - Thêm `pending_revocation_count()` và `reconcile_pending_revocations()` (gọi tự động trên background poll 2s trong `crates/ct-app/src/views/context_actions_sync.rs` khi `pending_revocation_count() > 0`, không block GPUI thread).
  - Vì `pending_revocations` giữ chính xác `GrantId` của generation cũ, CAS generation fencing giữ nguyên và retry/reconcile **tuyệt đối không revoke grant của generation mới**.
- **Regression Test (`crates/ct-core/tests/runtime_m11_revoke_error.rs`):**
  - `m12_01_durable_grant_revocation_recovers_after_db_outage_without_revoking_new_generation`: tạo `gid1` thật -> move DB & tạo dir chặn -> `first=false`, `pending=1` -> khôi phục đúng DB ban đầu -> tạo `gid2` (generation mới) -> `same_gen=false` -> `reconcile_pending_revocations()` -> `pending=0`, **`gid1` active = `false`**, **`gid2` active = `true`**; lặp lại kịch bản outage + recovery cho `unregister_workspace_panes("ws:")` -> `active_after_ws == 0`.

### M12-02 (P2) — `MessageDeleted` Thread Delta Ownership
- **Root Cause:** Producer `conversations/delete.rs` phát `MessageDeleted` với `session_id = None` và `correlation_id = conversation_id`, nhưng `is_conversation_event()` trong `sync.rs` thiếu `"MessageDeleted"`.
- **Audit toàn bộ `event_type:` trong `shared_runtime/`:** Đã đối chiếu tất cả producer (`ConversationCreated`, `ConversationDeleted`, `MessageDeleted`, `MessageBatchCaptured`, `UserMessageCaptured`, `AssistantMessageCompleted`, `AssistantMessagePartial`, `ToolSummaryCaptured`); không còn conversation/message event nào bị sót.
- **Fix:** Thêm `"MessageDeleted"` vào `is_conversation_event()` trong `crates/ct-core/src/shared_runtime/sync.rs`.
- **Regression Test (`crates/ct-core/tests/runtime_m11_revoke_error.rs`):**
  - `m12_02_message_deleted_and_conversation_deleted_respect_thread_and_visibility`: xác minh `WorkspaceShared` reader ở T1 nhận cả `MessageDeleted` & `ConversationDeleted`, T2 không rò rỉ, và `ThreadShared` reader không nhận `WorkspaceShared` deletion events.

### M12-03 (P2) — Sync & Health UI Invalidation
- **Root Cause:** `poll_live_sync_async` trong `context_actions_sync.rs` chỉ gọi `cx.notify()` khi `db_changed` hoặc `pending_pairs`/`live_connections`/`pairing_window_open` đổi, bỏ sót các chuyển trạng thái `NativeSyncStatus` / `last_sync_error` khi `inserted_messages == 0` và `revision` không đổi.
- **Fix:**
  - Tách `RuntimePanelState::apply_sync_report(sync_res, now_ms) -> (usize, bool)` trong `crates/ct-app/src/views/context_runtime_state.rs` trả về `(inserted_count, ui_changed)`.
  - Trong `crates/ct-app/src/views/context_actions_sync.rs`, gọi `cx.notify()` khi `changed || sync_ui_changed` (tránh vòng lặp render thừa khi trạng thái không đổi).
- **Regression Test (`context_runtime_state::tests::formats_all_four_native_sync_statuses_and_transitions_accurately`):**
  - Kiểm chứng chuyển trạng thái thực tế `Idle -> Failed -> Failed(no-op) -> Unavailable -> Idle -> Synced` với `inserted_messages == 0`, xác minh `ui_changed` chính xác và `last_sync_ms` thành công cuối cùng được bảo toàn qua `Failed` & `Unavailable`.

## 3. Verification Gate Results (tất cả PASS)
- `cargo fmt --all --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS**
- `cargo check --workspace --all-features`: **PASS**
- `cargo test --workspace --all-features`: **PASS** (**182 passed, 0 failed, 3 ignored**)
- `cargo build --workspace --release`: **PASS**
- `cargo build --no-default-features -p ct-context-mcp --bin ct-runtime --release`: **PASS**
- `scripts/check.sh` (mọi file `.rs` `<= 300` dòng): **PASS**
- `git diff --check 5b5c84b..HEAD`: **PASS**

## 4. Remaining Risks & NOT VERIFIED
- **DEFERRED (không thay đổi):** Full 4-crate compile-time MCP stripping (`ct-core`/`ct-app`), pure-runtime packaging, các M6 optional backends.
- **NOT VERIFIED:** Live native provider pilots mới tiêu tốn quota, native build/installer macOS/Windows, và live Wayland UI/IME desktop interaction.

## 5. Git Diff Commands cho Codex Review
```bash
git log --oneline e554691..HEAD
git diff e554691..HEAD
git diff --stat 5b5c84b..HEAD
git diff --check 5b5c84b..HEAD
```
