# Đồng bộ conversation và capture R14

## Trạng thái

R14 bổ sung schema v7 và API capture provider-independent trong Shared State Runtime. R15 thêm API đọc message page theo conversation ID với permission checks. R16 ghi selected conversation lifecycle references vào SQLite event store cùng transaction; event payload không chứa body. Hiện chưa có adapter native provider nào gọi capture API từ luồng CLI thật. Synthetic integration tests kiểm tra persistence/idempotency và direct core retrieval; kết quả đó không được tính là TEST B hay production provider support.

## Luồng dữ liệu hiện thực

```mermaid
sequenceDiagram
    participant P as Provider Adapter (chưa nối production)
    participant R as Shared State Runtime / ContextStore
    participant C as Codex Adapter (chưa nối production)
    participant DB as SQLite v7
    P->>R: CaptureMessageInput
    R->>R: validate identity, scope, secret patterns
    R->>DB: immediate transaction: message + revision + receipt
    DB-->>R: committed revision
    R-->>P: CapturedMessageRecord
    C->>R: ReadConversationInput + agent identity
    R->>R: workspace, owner, sharing scope, thread permission
    R->>DB: paginated current message revisions
    DB-->>R: exact message bodies
    R-->>C: ConversationMessagePage
```

Conversation thuộc một workspace, session và provider. Message có sequence ổn định theo conversation; body nằm trong `message_revision` để giữ các lần cập nhật partial/final/edit. `capture_receipt` dedupe theo provider + session + source event ID. Event replay cùng message/body/state trả cùng revision; reuse event ID với nội dung khác bị conflict.

## Completion và identity

- `partial` không đại diện completed response.
- Event final tạo revision mới cho cùng message ID.
- Message final không thể bị event đến trễ hạ về `partial` hoặc `interrupted`.
- `edited` và `superseded` là revision mới, không ghi đè body cũ.
- Session identity mặc định `unverified`. Conversation sharing ngoài `private` bị từ chối khi provider/session identity chưa được xác minh bằng adapter evidence.
- Capture giữ exact body/Unicode sau conservative secret scan. Nếu secret pattern xuất hiện, toàn event bị từ chối; dữ liệu không bị lặng lẽ cắt hoặc thay thế.

## Giới hạn hiện tại

- Chưa có API truy vấn lịch sử conversation dành cho Context Resolver; việc đó thuộc retrieval/sync milestone kế tiếp.
- `read_conversation_messages` hỗ trợ direct lookup theo ID, bounded page tối đa 100 và authorization theo owner instance hoặc sharing scope. Natural-language agent/session resolution thuộc R18.
- Core synthetic Agy→SQLite→Codex direct retrieval có thể chạy khi không có MCP adapter, nhưng chưa gọi provider adapter nào nên không được ghi là TEST B.
- Live native session file sync (`session_sync.rs`, `session_sync_parse.rs`, `session_sync_commit.rs`, `session_sync_fs.rs`) đã được nối production cho Agy, Codex và Claude với phân biệt multi-instance và batch capture có fallback; Gemini live session file sync vẫn ở trạng thái chưa nối.
- Không có bằng chứng nào ở đây cho việc giữ nguyên native TUI hoặc tự động inject context.
- Terminal output parsing vẫn disabled by default và không được coi là source of truth.
- Permission enforcement cho việc truy vấn shared conversation, retention và deletion cần hoàn thiện trước khi mở dữ liệu tới agent khác.

## Kiểm thử

`crates/ct-core/tests/conversation_capture.rs` dùng message tổng hợp để xác nhận exact Unicode text, partial → final revision, event idempotency, final-state guard, secret rejection và từ chối tạo shared conversation từ unverified session. `runtime_database_migration.rs` kiểm tra nâng schema tổng hợp mà không làm mất dữ liệu v5. Đây là storage/capture-engine tests, không phải native provider E2E.
