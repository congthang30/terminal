# Trạng thái thực thi Shared State Runtime (R11–R29)

**Cập nhật lần cuối:** 2026-12-31  
**Milestone đang hoạt động:** R12–R16 Foundation Completion → R17–R20 → Early P0 (TEST B)  
**Latest check:** `scripts/check.sh` PASS (baseline trước khi bắt đầu batch mới; tất cả test workspace xanh, file length <= 300).

## Đã xác minh thực tế từ repository & Git

- `b66d764`: MCP protocol version negotiation fallback — VERIFIED.
- `aaa7aeb`: Phase Zero architecture audit — DONE.
- `af53901`, `8220390`: R11 TEST A (Agy 1.6.7 → MCP → SQLite → Codex 0.179.0) — VERIFIED; TEST B chưa chạy.
- `ad2b9a9`, `04b98a0`: R12 `SharedStateRuntime` facade & reopen preservation — PARTIAL (chưa tách hoàn toàn chế độ MCP-off, chưa có health diagnostics, shutdown chưa tự động end tracked sessions).
- `0382e6c`, `85e3297`: R13 `agent_registry` / `agent_instance` / `runtime_session` (schema v6) — PARTIAL (thiếu verify/fork/revoke/list/orphan cleanup và lifecycle events).
- `c548a84`: R14 Conversation Capture Engine (schema v7) — PARTIAL (thiếu conversation FTS5, delete tombstone, và kết nối native provider adapter).
- `82ccc06`: R15 Exact Retrieval API — PARTIAL (mới có `read_conversation_messages` theo conversation_id; thiếu latest/last-N/filter/search/delete).
- `0ad8f2f`: R16 Durable Event Store (schema v8) — PARTIAL (mới có `append_runtime_event`; thiếu checkpoints, replay, failed events, projection rebuild).

## Môi trường Provider đã xác minh trên host

- `agy`: `/home/congthang/.local/bin/agy` — version `1.6.7` (hỗ trợ `--no-server`, `--print`, `--output-format stream-json`, `--settings`).
- `codex`: `/home/congthang/.local/bin/codex` — version `0.179.0` (hỗ trợ `exec --json`, `-c` overrides, native hooks).
- `claude`: `/home/congthang/.local/bin/claude` — version `2.1.348` (hỗ trợ `--print`, `--output-format stream-json`, `--settings`, `--append-system-prompt`, `--strict-mcp-config`).
- `gemini`: Không cài đặt trong `PATH` (trạng thái `UNVERIFIED` cho live native CLI trên host này).

## Bước tiếp theo ngay lập tức

1. Hoàn thiện R12–R16 + Schema v9 (FTS5 conversation search, checkpoints, failed events, Context Graph, delivery/acknowledgement, test evidence).
2. Triển khai R17 Context Graph, R18 Bilingual Context Resolver, R19 Context Compiler, R20 Native Provider Adapters + Runtime CLI (không cần MCP).
3. Chạy thực tế Early P0 TEST B với `agy 1.6.7` và `codex 0.179.0` khi MCP bị tắt.
4. Tiếp tục R21–R29 theo đúng thứ tự phụ thuộc.
