# Lộ trình Shared State Runtime (R11–R29)

**Cập nhật:** 2026-12-31  
**Kiến trúc chuẩn:** `ct_core::shared_runtime::SharedStateRuntime` là lõi trung tâm; SQLite theo workspace (`PRAGMA user_version = 9`) là nguồn chuẩn duy nhất; MCP (`ct-context-mcp`) là optional adapter; các file `.ct-context/` là derived projections.

## Tổng quan trạng thái các Milestone

| Milestone | Tên | Trạng thái |
| --- | --- | --- |
| R11 | Native Provider Integration Spike | DONE (TEST A PASS; TEST B PASS Agy→Codex, Claude hook PASS / API credit blocked, Gemini UNVERIFIED) |
| R12 | Shared State Runtime Foundation | DONE |
| R13 | Agent Identity & Session Management | DONE |
| R14 | Full Conversation Capture | DONE |
| R15 | Conversation Sync & Exact Retrieval | DONE |
| R16 | Durable Event Store | DONE |
| R17 | Context Graph | DONE |
| R18 | Automatic Context Retrieval (Resolver) | DONE |
| R19 | Context Compiler & Token Optimization | DONE |
| R20 | Native Provider Delivery | DONE |
| Early P0 | Real Native Vertical Slice (TEST B, MCP off) | VERIFIED (Agy→Codex PASS; Claude hook PASS / credit blocked; Gemini UNVERIFIED) |
| R21 | Realtime Incremental Synchronization | DONE |
| R22 | Task Coordination & Conflict Detection | DONE |
| R23 | Context Verification & Git Evidence | DONE |
| R24 | Shared Context File Generator (`.ct-context/`) | DONE |
| R25 | UI & UX Integration | DONE |
| R26 | Search & Performance Optimization | DONE |
| R27 | Legacy Architecture Removal & Clean Code | DONE |
| R28 | End-to-End Testing & Benchmarks | DONE |
| R29 | Production Hardening & Release | DONE |
