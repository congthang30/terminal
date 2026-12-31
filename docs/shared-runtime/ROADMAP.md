# Lộ trình Shared State Runtime (R11–R29)

**Cập nhật:** 2026-12-31  
**Kiến trúc chuẩn:** `ct_core::shared_runtime::SharedStateRuntime` là lõi trung tâm; SQLite theo workspace (`PRAGMA user_version`) là nguồn chuẩn duy nhất; MCP (`ct-context-mcp`) là optional adapter; các file `.ct-context/` là derived projections.

## Thứ tự triển khai theo phụ thuộc

```mermaid
flowchart LR
    R11[R11 Provider Spike] --> R12[R12 Runtime Foundation]
    R12 --> R13[R13 Identity & Session]
    R13 --> R14[R14 Conversation Capture]
    R14 --> R15[R15 Exact Retrieval]
    R14 --> R16[R16 Durable Event Store]
    R15 --> P0[Early P0: TEST B MCP Off]
    R16 --> R17[R17 Context Graph]
    R15 --> R18[R18 Context Resolver]
    R17 --> R18
    R18 --> R19[R19 Context Compiler]
    R19 --> R20[R20 Native Provider Delivery]
    R20 --> P0
    R16 --> R21[R21 Realtime Sync]
    R17 --> R22[R22 Task & Conflict]
    R22 --> R23[R23 Verification & Git Evidence]
    R21 --> R24[R24 Context File Generator]
    R24 --> R25[R25 UI Integration]
    R15 --> R26[R26 Search & Perf]
    R25 --> R27[R27 Legacy Cleanup]
    R26 --> R28[R28 E2E & Benchmarks]
    R27 --> R28
    R28 --> R29[R29 Production Hardening]
```

## Tổng quan trạng thái các Milestone

| Milestone | Tên | Phụ thuộc | Trạng thái hiện tại |
| --- | --- | --- | --- |
| R11 | Native Provider Integration Spike | R7–R10 | PARTIAL (TEST A PASS; TEST B chờ R18–R20) |
| R12 | Shared State Runtime Foundation | R11 | PARTIAL (đã có `SharedStateRuntime`, cần hoàn thiện MCP-off, health, shutdown) |
| R13 | Agent Identity & Session Management | R12 | PARTIAL (đã có v6 CRUD cơ bản, cần verify/fork/revoke/list/orphan cleanup) |
| R14 | Full Conversation Capture | R13 | PARTIAL (đã có v7 engine, cần nối provider adapters & deletion/redaction) |
| R15 | Conversation Sync & Exact Retrieval | R14 | PARTIAL (đã có read by ID, cần latest/last-N/FTS/search/delete/filter) |
| R16 | Durable Event Store | R14–R15 | PARTIAL (đã có v8 append, cần checkpoints/replay/failed-events/rebuild) |
| R17 | Context Graph | R16 | NOT_STARTED |
| R18 | Automatic Context Retrieval (Resolver) | R15, R17 | NOT_STARTED |
| R19 | Context Compiler & Token Optimization | R18 | NOT_STARTED |
| R20 | Native Provider Delivery | R18–R19 | NOT_STARTED |
| Early P0 | Real Native Vertical Slice (TEST B, MCP off) | R12–R20 | NOT_STARTED |
| R21 | Realtime Incremental Synchronization | R16, R19 | NOT_STARTED |
| R22 | Task Coordination & Conflict Detection | R17, R21 | NOT_STARTED |
| R23 | Context Verification & Git Evidence | R22 | NOT_STARTED |
| R24 | Shared Context File Generator (`.ct-context/`) | R21, R23 | NOT_STARTED |
| R25 | UI & UX Integration | R15–R24 | NOT_STARTED |
| R26 | Search & Performance Optimization | R15, R17, R19 | NOT_STARTED |
| R27 | Legacy Architecture Removal & Clean Code | R20–R26 | NOT_STARTED |
| R28 | End-to-End Testing & Benchmarks | R11–R27 | NOT_STARTED |
| R29 | Production Hardening & Release | R28 | NOT_STARTED |
