# Database Migrations & Recovery (Schema v1 → v9)

**Schema hiện tại:** `PRAGMA user_version = 9` (`crates/ct-core/src/context/schema.rs`).  
**Quy tắc bắt buộc:** Chỉ additive migrations trong `BEGIN IMMEDIATE` transaction; không bao giờ reset hay xóa dữ liệu người dùng; `ContextStore::open(..., StoreConfig::for_adapter)` không tự chạy migration.

## Lịch sử các phiên bản Schema

| Phiên bản | File DDL | Bảng / Index được thêm | Tương thích ngược |
| --- | --- | --- | --- |
| v1 | `schema_ddl.rs` | `workspace`, `thread`, `grant_binding`, `entry`, `link`, `receipt`, `change_notice` | Nền tảng R7.1 |
| v2 | `schema_ddl.rs` | `evidence_snapshot`, `file_claim` | Additive (R8.1) |
| v3 | `schema_ddl.rs` | `agent_task`, `task_attempt`, `task_event` | Additive (R8.2) |
| v4 | `schema_ddl.rs` | `entry_fts` (FTS5), `thread_summary_cache` + backfill | Additive (R10) |
| v5 | `schema_ddl.rs` | `auto_publish_policy` | Additive (R10.1) |
| v6 | `schema_ddl_runtime.rs` | `agent_registry`, `agent_instance`, `runtime_session` | Additive (R13) |
| v7 | `schema_ddl_conversation.rs` | `conversation`, `conversation_message`, `message_revision`, `capture_receipt` | Additive (R14) |
| v8 | `schema_ddl_event.rs` | `runtime_event` | Additive (R16) |
| v9 | `schema_ddl_v9.rs` | `conversation_message_fts` (FTS5 + backfill), `runtime_checkpoint`, `failed_runtime_event`, `context_node`, `context_edge`, `context_delivery`, `context_acknowledgement`, `test_evidence` + composite indexes | Additive (R14–R26) |

## Kiểm chứng Migration

- `crates/ct-core/tests/runtime_database_migration.rs` dựng DB tương thích v5 chứa dữ liệu lịch sử R7–R10, nâng cấp lên v9 trong transaction, kiểm chứng bảo toàn nguyên văn entry cũ, chạy `PRAGMA integrity_check = ok` và `pragma_foreign_key_check = 0`.
- `crates/ct-core/tests/runtime_database_recovery.rs` kiểm chứng mở lại DB ở chế độ adapter không chạy migration mà vẫn giữ nguyên `workspace_id`, `store_epoch` và nội dung cũ.

## Hướng dẫn Backup & Recovery

1. Trước khi nâng cấp production DB lớn, dùng SQLite Online Backup API (có sẵn trong `ct_core::context::maintenance`) để sao lưu bản sao nguyên vẹn.
2. Nếu DB bị hỏng trên ổ đĩa, `quarantine_corrupt_db` cô lập file lỗi và `restore_verified_backup` xác minh `integrity_check`, `foreign_key_check`, `workspace_id`, sau đó rotate `store_epoch` để làm mới toàn bộ cursor/cache cũ.
3. Nếu mở một DB có `user_version > 9` bằng binary cũ, hệ thống fail-closed với `ContextErrorCode::Incompatible` và không ghi đè dữ liệu.
4. Nếu FTS5 bị lệch, chạy `rebuild_conversation_search_index()` và `rebuild_search_index()` (hoặc nút `Rebuild Index` trong UI); các hội thoại đã xóa tombstone sẽ không bao giờ bị hồi sinh.
