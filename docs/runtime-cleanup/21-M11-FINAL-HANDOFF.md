# 21 — M11 Final Delta Correctness & Cleanup Handoff

## 1. Metadata
- **Baseline commit:** `5b5c84b`
- **Previous M10 review commit:** `69a0a71`
- **Branch:** `refactor/runtime-consolidation`
- **M11 Commits:**
  1. `fee9043` — `fix(m11-01,02,03,06): filter visibility in SQL before LIMIT, fix v9 Task/Entry SQL & message event ownership, remove duplicate ack update`
  2. `fdb8656` — `fix(m11-04,05): restore grant revocation error handling and wire NativeSyncStatus into Sync & Health UI`
  3. *(Docs commit)* — `docs(m11): add M11 final handoff and update PLAN.md changelog`

## 2. Đánh giá & Root Cause + Fix cho 6/6 hạng mục M11

| Task | Mức độ | Root Cause (xác nhận từ Codex M10 Review) | Fix đã triển khai | Regression Test | Commit |
| --- | --- | --- | --- | --- | --- |
| **M11-01** | **P1** | `read_runtime_events_since()` áp SQL `LIMIT ?3` trước khi lọc visibility bằng Rust, nên 40 event `FullConversationShared` đứng trước làm `limit=2` trả về `0` event và `has_more=false`. | Đưa `AND visibility IN (...)` vào SQL `WHERE` TRƯỚC `ORDER BY sequence_no ASC LIMIT ?N` trong `crates/ct-core/src/shared_runtime/event_replay.rs` (trả rỗng ngay nếu `Some([])`). | `runtime_m11_delta_corrections.rs` (40 T2 flood events trước T1, kiểm tra đủ `limit = 1, 2, 10, 32, 50, 100, 200` ghép trang khớp 100%). | `fee9043` |
| **M11-02** | **P1** | `sync.rs` truy vấn sai schema v9 (`agent_task.workspace_id`/`task_id` và bảng `context_entry`). | Sửa đúng schema v9: `SELECT thread_id FROM agent_task WHERE id=?1` và `SELECT thread_id FROM entry WHERE id=?1`; bỏ fallback `correlation_id == tid_str`, fail closed `Ok(false)`. | `runtime_m11_delta_corrections.rs` (tạo thật `entry` qua `publish()` và `agent_task` qua `create_task_draft()`, thực thi trực tiếp cả hai nhánh SQL trên v9). | `fee9043` |
| **M11-03** | **P1** | `sync.rs` chỉ match prefix `Conversation`/`Message`, bỏ sót `UserMessageCaptured`, `AssistantMessageCompleted`, `AssistantMessagePartial`, `ToolSummaryCaptured` khi `runtime_session.current_thread_id` là `NULL`. | Thêm `is_conversation_event()` liệt kê đúng toàn bộ 7 event type của producer và resolve canonical qua `conversation.thread_id`. | `runtime_m11_delta_corrections.rs` (tạo session T1 với `current_thread_id: None` + User/Assistant messages -> trả đủ tất cả message events). | `fee9043` |
| **M11-04** | **P1** | M10 vô tình đổi error handling của `revoke_owned_grants(&drained)` trong `host_pairing.rs` thành `drop(...)`. | Khôi phục `match`/`if let Err(err)` với `tracing::warn!`; `unregister_managed_pane_cas` trả về `false` nếu durable SQLite revocation thất bại. | `runtime_m11_revoke_error.rs` (tắt worker + chặn DB path -> `unregister_managed_pane_cas` trả về `false`). | `fdb8656` |
| **M11-05** | **P2** | UI `Sync & Health` chưa dùng `NativeSyncStatus`, vẫn ghi `Last successful sync` cả khi `Unavailable`. | Thêm `last_sync_status: Option<NativeSyncStatus>` & `format_sync_status_line()` vào `RuntimePanelState`, nối vào `context_actions_sync.rs` & `context_runtime_render.rs` (chỉ cập nhật `last_sync_ms` khi `Synced`/`Idle`, giữ nguyên `last_sync_ms` cũ khi `Failed`, không stamp khi `Unavailable`). | `context_runtime_state::tests::formats_all_four_native_sync_statuses_accurately` (phủ đủ 4 trạng thái). | `fdb8656` |
| **M11-06** | **P2** | `tools_runtime_ctx.rs` gọi thừa `update_delivery_state(..., Acknowledged)` dù `record_context_acknowledgement()` đã cập nhật trong transaction core. | Xóa lời gọi thừa `update_delivery_state()` trong `crates/ct-context-mcp/src/tools_runtime_ctx.rs`, giữ duy nhất 1 transaction authoritative trong core. | `runtime_m10_auth_delta_e2e.rs` (`context_get -> delivery_id -> context_acknowledge` PASS, SQLite state == `Acknowledged`). | `fee9043` |

## 3. Quality Gate Results (tất cả PASS)
- `cargo fmt --all --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS**
- `cargo check --workspace --all-features`: **PASS**
- `cargo test --workspace --all-features`: **PASS** (**181 passed, 0 failed, 3 ignored**)
- `cargo build --workspace --release`: **PASS**
- `cargo build --no-default-features -p ct-context-mcp --bin ct-runtime --release`: **PASS**
- `scripts/check.sh` (mọi file `.rs` `<= 300` dòng): **PASS**
- `git diff --check 5b5c84b..HEAD`: **PASS**

## 4. Remaining Risks & Deferred Scope (không thay đổi)
- **DEFERRED:** Full 4-crate compile-time MCP stripping (`ct-core`/`ct-app`), pure-runtime packaging, các M6 optional backends (`RuntimeEventBus`, `ContextPackageCache`, Graph producer, Test Evidence UI, Git snapshot delta UI).
- **NOT VERIFIED:** Live native provider pilots mới tiêu tốn quota, native build/installer macOS/Windows, và live Wayland UI/IME desktop interaction.

## 5. Git Diff Commands cho Codex Final Review
```bash
git log --oneline 69a0a71..HEAD
git diff 69a0a71..HEAD
git diff --stat 5b5c84b..HEAD
git diff --check 5b5c84b..HEAD
```
