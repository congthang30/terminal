# Danh sách Task chi tiết R11–R29

**Quy ước trạng thái:** `NOT_STARTED` | `IN_PROGRESS` | `IMPLEMENTED` | `WIRED` | `TESTED` | `VERIFIED` | `PARTIAL` | `BLOCKED` | `UNSUPPORTED` | `DONE`

| Task ID | Milestone | Priority | Mục tiêu | Status | Bằng chứng / Commit |
| --- | --- | --- | --- | --- | --- |
| R11-01 | R11 | P0 | Kiểm toán kiến trúc & baseline R7–R10 | DONE | `aaa7aeb`, `b66d764` |
| R11-02 | R11 | P0 | TEST A (Agy → MCP → SQLite → MCP → Codex) | VERIFIED | `af53901`, `8220390` |
| R11-03 | R11 | P0 | TEST B (Agy → Runtime → SQLite → Codex/Claude, MCP tắt) | VERIFIED (Codex) / PARTIAL (Claude hook) / UNVERIFIED (Gemini) | `06eeb01`, `PROVIDER-CAPABILITIES.md` |
| R12-01 | R12 | P0 | `SharedStateRuntime` trung tâm, MCP-off, health, graceful shutdown | DONE | `ad2b9a9`, `04b98a0`, `40f830a` |
| R13-01 | R13 | P0 | Identity, multi-instance, session verify/fork/revoke/orphan cleanup | DONE | `0382e6c`, `85e3297`, `40f830a` |
| R14-01 | R14 | P0 | Full Conversation Capture, FTS5, batch write, tombstone delete | DONE | `c548a84`, `40f830a`, `127b28d` |
| R15-01 | R15 | P0 | Exact Retrieval đa chiều (latest/last-N/by-ID/FTS5) + permission check | DONE | `82ccc06`, `40f830a`, `127b28d` |
| R16-01 | R16 | P0 | Durable Event Store, checkpoints, replay, failed events, projection rebuild | DONE | `0ad8f2f`, `40f830a` |
| R17-01 | R17 | P0 | Context Graph (19 node kinds, 18 edge kinds, permissioned BFS, stale) | DONE | `9912edf`, `127b28d` |
| R18-01 | R18 | P0 | Bilingual Vietnamese/English Context Resolver & ambiguity detection | DONE | `1481429` |
| R19-01 | R19 | P0 | Context Compiler, token budgets (1K/3K/8K/16K/Custom), revision cache | DONE | `1481429` |
| R20-01 | R20 | P0 | Native Provider Adapters (`agy 1.6.7`, `codex`, `claude`, `gemini`) & MCP-free CLI | DONE | `1481429`, `06eeb01` |
| R21-01 | R21 | P1 | Realtime Incremental Sync (`RuntimeEventBus`, `get_workspace_delta`, freshness) | DONE | `d230442` |
| R22-01 | R22 | P1 | Task Coordination & Conflict Detection (claims, duplicate tasks, decisions) | DONE | `d230442` |
| R23-01 | R23 | P1 | Verification, Test Evidence (`test_evidence`) & Context Acknowledgements | DONE | `d230442` |
| R24-01 | R24 | P1 | Derived `.ct-context/` File Generator (atomic, symlink-safe, zero private) | DONE | `d230442` |
| R25-01 | R25 | P1 | UI Integration (`Runtime` sub-panel: settings, explorer, inspector, health) | DONE | `bc37365` |
| R26-01 | R26 | P1 | Performance optimization (FTS5 O(N log N), indexed retrieval) & 1k/10k/100k benchmarks | DONE | `127b28d`, `BENCHMARKS.md` |
| R27-01 | R27 | P1 | Legacy architecture removal, scope deduplication, thin MCP tools | DONE | `bc37365`, `127b28d`, `LEGACY-CLEANUP.md` |
| R28-01 | R28 | P0 | End-to-End Automated Test Suite (`E2E-001`..`E2E-030`) | DONE | `runtime_e2e_part1.rs`, `runtime_e2e_part2.rs`, `TEST-RESULTS.md` |
| R29-01 | R29 | P0 | Production Hardening, Release Build & Documentation | DONE | `scripts/check.sh`, `cargo build --workspace --release`, `PLAN.md` |
