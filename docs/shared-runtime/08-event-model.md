# Mô hình durable event của Shared State Runtime

## Phạm vi R16

SQLite schema v8 có bảng `runtime_event` và API `append_runtime_event`. Conversation create và capture message ghi event metadata trong cùng transaction với canonical conversation row/revision. Event store không chứa body hội thoại; payload chỉ giữ reference, role, completion, method và revision.

```mermaid
sequenceDiagram
    participant S as Shared State Runtime
    participant DB as SQLite transaction
    S->>DB: insert conversation/message revision
    S->>DB: append event reference + workspace sequence
    DB-->>S: commit both records atomically
    S-->>S: return captured record
```

## Event envelope

Mỗi record có opaque `event_id`, workspace-local ordered `sequence_no`, aggregate ID/revision, actor/session, event type, schema version, timestamp, correlation/causation references, optional idempotency key, JSON payload và visibility. `BEGIN IMMEDIATE` bao quanh sequence allocation và event insertion; unique workspace sequence không cho hai writer cùng commit một revision.

`append_runtime_event` validate kích thước, JSON, references và secret patterns. Idempotency key replay với cùng event trả record đã lưu; cùng key nhưng payload/envelope khác trả conflict. Sequence bắt đầu từ 1 trong từng workspace.

## Conversation event

- `ConversationCreated` tham chiếu conversation/provider/scope.
- `UserMessageCaptured`, `AssistantMessagePartial`, `AssistantMessageCompleted` và `ToolSummaryCaptured` tham chiếu message ID, revision, role, completion và capture method.
- Conversation body chỉ ở `message_revision.body`; event payload không lặp nội dung.
- Event visibility lấy từ sharing scope của conversation để consumer có thể lọc trước khi materialize.

## Giới hạn còn lại

Hiện mới có selected conversation lifecycle events và generic append API. Chưa có projection rebuild/checkpoint/replay API, event schema upcaster, failed-event queue, retention/deletion compaction hay event bus subscriber. Các bảng `entry`, task, claim, evidence và permission cũ chưa emit vào runtime event store; chúng vẫn canonical theo model hiện tại. Do đó runtime event store chưa thay thế toàn bộ các bảng canonical cũ.

MCP chỉ có thể gọi runtime service khi adapter wiring được triển khai; event persistence không phụ thuộc MCP.
