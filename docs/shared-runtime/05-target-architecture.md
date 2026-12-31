# Kiến trúc đích Shared State Runtime

**Trạng thái:** Đặc tả thực hiện R12–R29; cập nhật theo source sau mỗi milestone.  
**Quyết định khóa:** Shared State Runtime là trung tâm; MCP chỉ là optional adapter.

## Ranh giới kiến trúc

```mermaid
flowchart TD
    UI[CT-Terminal UI / CLI] --> APP[Application services]
    PROVIDER[Native provider adapters] --> APP
    MCP[MCP optional adapter] --> APP
    APP --> RUNTIME[Shared State Runtime]
    RUNTIME --> DOMAIN[Identity, sessions, conversations, permissions, retrieval]
    DOMAIN --> STORE[SQLite workspace store]
    DOMAIN --> OS[Git / filesystem / provider APIs]
    STORE --> PROJ[Derived indexes and optional context files]
```

`SharedStateRuntime` trong `ct-core` sẽ điều phối lifecycle và API provider-independent. SQLite theo workspace là nguồn chuẩn; FTS, cache, snapshots và context files là projection có thể dựng lại. MCP, UI và provider adapters không sở hữu business logic hay bản sao trạng thái chuẩn.

## Trình tự chuyển đổi

```mermaid
sequenceDiagram
    participant A as Provider adapter
    participant R as Shared State Runtime
    participant DB as SQLite
    participant C as Context Resolver
    A->>R: captured event + verified identity
    R->>DB: validate permission + persist once
    DB-->>R: committed revision
    A->>R: request context for current session
    R->>DB: resolve authorized exact messages and dependencies
    DB-->>C: bounded candidate records
    C-->>A: context package + revision + references
```

R12 đặt runtime API; R13 thêm identity/session mapping; R14 thêm exact conversation capture store; R15 thêm permissioned exact retrieval; R16 thêm selected durable state events. SQLite hiện ở schema v8 trên nhánh phát triển này. Provider event wiring và TEST B native E2E vẫn chưa được chứng minh; dữ liệu R7–R10 giữ nguyên.

## Nguyên tắc chuyển đổi

- Native PTY/TUI tiếp tục là terminal path; không dùng giả lập phím để tự inject context.
- Không tự publish session chưa xác minh hoặc ngoài permission scope.
- Partial provider output không trở thành assistant-final message.
- Mọi mutation bền vững đi qua runtime service và một transaction SQLite.
- MCP bị tắt thì provider adapter vẫn có thể gọi runtime; TEST B phải chứng minh điều này trước khi công bố full sync.
- R12 không thêm bảng trùng với `workspace` hay sao chép `entry`. Migration cho agent/session/message sẽ được thêm ở milestone sở hữu dữ liệu đó.

## Nguồn hiện hữu được tái sử dụng

- `ContextStore` (`crates/ct-core/src/context/store.rs`) giữ SQLite connection, quota và workspace state.
- `WorkspaceRegistry` giữ stable workspace ID và canonical-root relink behavior.
- `ContextWorker` giữ bounded off-UI database execution.
- `SharedStateRuntime` tiếp nhận trách nhiệm orchestration hiện do `SharedContextHost` mang tên cũ đảm nhiệm; bootstrap surface sẽ được tách thành adapter khi provider integration được chuyển.
