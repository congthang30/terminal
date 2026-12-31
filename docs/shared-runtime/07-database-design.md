# Thiết kế database cho Shared State Runtime

**Schema hiện tại:** v8 (`ct-core/src/context/schema.rs`), R14 thêm conversation/message/revision/capture receipt; R16 thêm durable runtime event store.
**R12:** không thay đổi schema hay database người dùng; R13 v5→v6, R14 v6→v7 và R16 v7→v8 đều chỉ thêm bảng/index, giữ nguyên dữ liệu cũ.

## Nguồn chuẩn hiện tại

Mỗi workspace dùng một SQLite database tại `contexts/<opaque-workspace-id>/context.sqlite` qua `WorkspaceRegistry`. SQLite bật foreign keys, busy timeout và WAL khi SQLite runtime có WAL-reset fix được yêu cầu. `ContextStore` hiện là writer duy nhất ở mức API; các worker mở store theo workspace. `change_notice` và `workspace.current_revision` là revision/poll projection, chưa phải event store tổng quát.

| Bảng | Vai trò hiện tại | Trạng thái đích |
| --- | --- | --- |
| `workspace` | ID ổn định, epoch/chính sách, enabled, revision | Canonical, tái sử dụng |
| `thread`, `grant_binding` | Thread và permission binding | Canonical, chuẩn hóa khi agent/session model vào |
| `entry`, `link`, `receipt` | Shared entries, nguồn, version, phụ thuộc, idempotency | Canonical cho lịch sử R7–R10; giữ nguyên |
| `change_notice` | Incremental refresh cursor | Projection/revision notice; không coi là full event log |
| `evidence_snapshot`, `file_claim` | Git evidence và advisory file claims | Canonical facts, giữ và link về runtime entities |
| `agent_task`, `task_attempt`, `task_event` | Handoff/task state | Canonical task history; tích hợp runtime, không nhân bản |
| `thread_summary_cache`, `entry_fts` | Derived summary và lexical index | Có thể dựng lại; purge theo permission/deletion |
| `auto_publish_policy` | Explicit provider policy/consent | Canonical permission configuration, giữ đến khi thay model có migration |
| `agent_registry`, `agent_instance`, `runtime_session` | Provider-independent agent, instance và native-session identity | Canonical in v6; unknown identity remains `unverified` |
| `conversation`, `conversation_message`, `message_revision` | Exact captured conversation content, stable message order and immutable body revisions | Canonical in v7; raw body is stored once per revision |
| `capture_receipt` | Provider/session-scoped source event idempotency | Canonical capture receipt; no content duplication |
| `runtime_event` | Ordered workspace event references and state transitions | Canonical for selected runtime events; payload references message IDs and never duplicates conversation body |

Schema hiện tại có conversation/message storage, nhưng **chưa có provider adapter production nào** chứng minh automatic full transcript capture. Không được diễn giải `entry` hay `change_notice` thành transcript. `permission_scope_json` là metadata cấu hình của instance; quyền đọc/ghi thực tế vẫn do grant/policy hiện hành kiểm tra, không tự cấp quyền. Shared conversation creation từ chối session unverified; private synthetic capture được phép để kiểm tra persistence.

## Đích dữ liệu theo milestone

- R13: agent instance/native session identity và terminal mapping; phân biệt `provider_id`, `agent_id`, `instance_id`, `session_id`, `workspace_id`. Hạn chế khóa trùng nếu record hiện có làm cùng nhiệm vụ.
- R14: conversation/message và message revision với exact body, role, ordering, provider/session/workspace, source event ID, capture method/confidence và delivery state. Chỉ một canonical copy của nội dung; FTS/cache tham chiếu message ID.
- R14 implementation: `ContextStore::create_conversation` và `capture_conversation_message` nằm dưới `ct-core/src/shared_runtime/conversations/`; raw body giữ nguyên sau secret scan, mỗi revision lưu body một lần, duplicate event nhận lại receipt hiện có, và final không thể lùi về partial/interrupted.
- R16: durable event store chỉ cho state transitions cần replay. Conversation body không bị nhúng lặp trong event và entity row; event giữ reference/message ID và metadata cần thiết.
- R17+: graph edges trỏ tới canonical entity IDs. Relation không tự sao chép source text.

Các tên trên là candidate logical entities, chưa phải lệnh tạo toàn bộ bảng.

## Quy tắc migration

1. Nâng `PRAGMA user_version` tuần tự trong một `BEGIN IMMEDIATE` transaction; adapter không chạy migration.
2. Chỉ additive migration cho production data. Không `DROP`, reset hoặc recreate workspace DB; không đoán workspace identity từ tên hiển thị.
3. Tạo backup bằng SQLite Online Backup API trước migration có thay đổi dữ liệu; xác minh backup bằng `integrity_check`, `foreign_key_check`, workspace ID và revision.
4. Test từ schema v5 chứa historical rows: trước/sau phải giữ workspace ID/epoch, entries, links, receipts, tasks, evidence, claims, FTS behavior và grants; migration failure phải rollback nguyên schema và records.
5. Với DB không tương thích/phiên bản mới hơn, fail closed; không tạo database rỗng thay thế. Giữ DB gốc và backup cho recovery.
6. Nếu migration thành công nhưng app khởi động lỗi, recovery chỉ restore verified backup khi writer connections đã đóng; invalidate cache/grants/cursors nếu epoch bị rotate.

R13 v5→v6 migration chạy trong schema transaction hiện có; regression test dựng schema v5-compatible từ DB synthetic có historical entry, migrate lên v6, xác nhận exact entry, hai Codex instance và session state còn nguyên. R14 v6→v7 thêm các bảng conversation trong cùng migration transaction; R16 v7→v8 thêm event store. Chuỗi v5→v8 synthetic migration giữ exact historical entry và agent/session state. Native identity được khởi tạo unverified; API từ chối `verified` nếu adapter chưa cung cấp evidence path. Reopen cùng provider session ID chỉ qua API resume exact-match; app khởi tạo terminal session unverified trong workspace/thread được cấp quyền.
