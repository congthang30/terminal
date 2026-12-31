# Kiến trúc Shared State Runtime (R11–R29)

**Trạng thái:** Production-ready cho lõi Runtime (Linux Fedora 44 đã kiểm chứng); các giới hạn provider được ghi rõ trong `KNOWN-LIMITATIONS.md` và `PROVIDER-CAPABILITIES.md`.

## Sơ đồ kiến trúc tổng thể

```mermaid
flowchart TD
    UI[CT-Terminal GPUI App — 9 · Agents / Runtime] --> RT[SharedStateRuntime]
    CLI[Native AI CLIs: Agy / Codex / Claude / Gemini] --> ADAPTER[Native Provider Adapters & Runtime CLI]
    CLI -. optional .-> MCP[ct-context-mcp stdio Adapter]
    ADAPTER --> RT
    MCP --> RT
    RT --> WORKER[Per-Workspace Serialized ContextWorker]
    WORKER --> STORE[SQLite v9 Canonical Store — WAL + FTS5]
    RT --> BUS[Bounded RuntimeEventBus]
    STORE --> GRAPH[Context Graph R17]
    STORE --> RESOLVER[Bilingual Context Resolver R18]
    RESOLVER --> COMPILER[Context Compiler & Cache R19]
    COMPILER --> DELIVERY[Delivery & Audit R20/R23]
    STORE --> PROJ[.ct-context/ Derived Projections R24]
```

## Các ranh giới kiến trúc đã khóa

1. **`SharedStateRuntime` là trung tâm:** Sở hữu vòng đời workspace, `ContextWorker`, `RuntimeConfig` (hỗ trợ bật/tắt MCP độc lập), quản lý session, và `RuntimeHealthReport`.
2. **SQLite v9 per-workspace là nguồn chuẩn duy nhất:** Lưu `workspace`, `thread`, `grant_binding`, `entry`, `agent_registry`, `agent_instance`, `runtime_session`, `conversation`, `conversation_message`, `message_revision`, `capture_receipt`, `conversation_message_fts`, `runtime_event`, `runtime_checkpoint`, `failed_runtime_event`, `context_node`, `context_edge`, `context_delivery`, `context_acknowledgement`, `test_evidence`, `file_claim`, `agent_task`, `evidence_snapshot`.
3. **MCP là optional transport adapter:** Mọi nghiệp vụ và kiểm tra quyền đều nằm trong `ct-core::shared_runtime`. Khi `mcp_enabled = false`, toàn bộ capture, FTS5 search, Context Graph, Context Resolver, Context Compiler, Delivery CLI (`--runtime-capture` / `--runtime-deliver`), Event Replay, và `.ct-context/` projections vẫn hoạt động đầy đủ.
4. **Kiểm soát quyền tập trung (fail-closed):** `can_read_conversation_scope` và `load_reader_scope` được áp dụng trước khi lộ body, snippet, metadata, graph node, hay event delta.
5. **Derived Projections (`.ct-context/`):** Ghi atomic (tmp + `sync_all` + rename), kiểm tra symlink, giữ ownership marker (`<!-- ct-terminal:generated ... -->`), không bao giờ export hội thoại `private` hay lịch sử chat thô mặc định.
6. **Bảo toàn native terminal:** Không mô phỏng bàn phím vào PTY, không chặn GPUI UI thread (mọi thao tác SQLite/Git chạy trên `cx.background_executor()`), không làm rerender các terminal pane khi trạng thái Shared Memory thay đổi.
