# Trạng thái thực thi Shared State Runtime (R11–R29)

**Cập nhật lần cuối:** 2026-12-31  
**Trạng thái tổng thể:** Hoàn tất triển khai, tích hợp, kiểm thử, benchmark và chuẩn hóa kiến trúc **R11–R29** trên lõi Shared State Runtime (`PRAGMA user_version = 9`).  
**Latest check:** `scripts/check.sh` PASS + `cargo build --workspace --release` PASS.

## Tóm tắt kết quả theo Milestone

| Milestone | Trạng thái | Ghi chú & Bằng chứng |
| --- | --- | --- |
| R11 — Native Provider Spike | **DONE** (TEST A PASS; TEST B PASS với Agy→Codex, Claude hook PASS / API credit blocked, Gemini UNVERIFIED) | `PROVIDER-CAPABILITIES.md` |
| R12 — Shared State Runtime Foundation | **DONE** | `SharedStateRuntime`, `RuntimeConfig` (MCP-off), `RuntimeHealthReport`, shutdown đóng sessions (`40f830a`) |
| R13 — Agent Identity & Session | **DONE** | Schema v6, verify/reject/fork/revoke/list/orphan cleanup (`40f830a`) |
| R14 — Full Conversation Capture | **DONE** | Schema v7 + v9 FTS5, batch capture, tombstone delete, secret scan (`40f830a`, `127b28d`) |
| R15 — Conversation Sync & Exact Retrieval | **DONE** | List/latest/last-N/by-ID/FTS5 Vietnamese search, centralized permissions (`40f830a`) |
| R16 — Durable Event Store | **DONE** | Schema v8 + v9 checkpoints/failed events/replay/projection rebuild (`40f830a`) |
| R17 — Context Graph | **DONE** | 19 node kinds, 18 edge kinds, bounded permissioned BFS, stale detection (`9912edf`) |
| R18 — Bilingual Context Resolver | **DONE** | Tiếng Việt/Anh, instance disambiguation (`Agy 01`/`02`), ambiguity candidates (`1481429`) |
| R19 — Context Compiler & Budgets | **DONE** | 1K/3K/8K/16K/Custom, trust boundary, mandatory constraints, revision cache (`1481429`) |
| R20 — Native Provider Delivery | **DONE** | Parsers (`agy 1.6.7`, `codex`, `claude`, `gemini`), `context_delivery`, MCP-free CLI, live TUI session sync (`session_sync.rs`) & session-only Codex/Claude launch bridge (`app_context_launch.rs`, sandbox `workspace-write` verified live) (`1481429`, `06eeb01`) |
| Early P0 — Native TEST B (MCP off) | **VERIFIED (Codex)** / **PARTIAL (Claude hook)** / **UNVERIFIED (Gemini)** | `PROVIDER-CAPABILITIES.md` |
| R21 — Realtime Incremental Sync | **DONE** | Bounded `RuntimeEventBus`, `get_workspace_delta`, freshness check (`d230442`) |
| R22 — Task Coordination & Conflicts | **DONE** | Lease expiry, overlapping claims, duplicate tasks, conflicting decisions (`d230442`) |
| R23 — Verification & Git Evidence | **DONE** | `test_evidence`, stale test invalidation, `context_acknowledgement` validation (`d230442`) |
| R24 — Shared Context File Generator | **DONE** | `.ct-context/` atomic, hash-skip, symlink-safe, ownership marker, zero private export (`d230442`) |
| R25 — UI & UX Integration | **DONE** | Tab `Runtime` trong `9 · Agents → Shared Context` (MCP toggle, budgets, conversations, inspector, health) (`bc37365`) |
| R26 — Search & Perf Optimization | **DONE** | 100k msgs: Exact P95 `0.08 ms`, FTS5 P95 `4.13 ms`, Compile P95 `5.59 ms`, Delta P95 `0.12 ms` (`127b28d`) |
| R27 — Legacy Removal & Clean Code | **DONE** | Zero `SharedContextHost`, zero `TODO`/`FIXME`, deduplicated scope/reader logic, thin MCP (`127b28d`) |
| R28 — End-to-End Tests (E2E-001..030) | **DONE** | `runtime_e2e_part1.rs`, `runtime_e2e_part2.rs`, `TEST-RESULTS.md` |
| R29 — Production Hardening & Release | **DONE** | Release build PASS, DB integrity verified, docs hoàn thiện (`ARCHITECTURE`, `MIGRATIONS`, `KNOWN-LIMITATIONS`, `PLAN.md`) |

## Không còn blocker nội bộ

Các hạng mục duy nhất ở trạng thái `BLOCKED` / `UNVERIFIED` thuộc môi trường bên ngoài:
- Tài khoản Claude API trên host hiện hết credit (`"Credit balance is too low"`).
- `gemini` CLI chưa cài trên host.
- Kiểm tra tương tác Wayland/IME và OS Windows/macOS cần môi trường thực tế tương ứng.
