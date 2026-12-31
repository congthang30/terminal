# Ma trận năng lực Provider & Bằng chứng TEST A / TEST B

**Ngày kiểm chứng:** 2026-12-31  
**Host kiểm chứng:** Linux (Fedora 44, x86_64)  
**Nguyên tắc:** Không bịa capability; không suy luận TEST B từ TEST A; tách biệt kết quả kiểm chứng thực tế với giới hạn tài khoản/CLI bên ngoài.

## Thông tin CLI đã cài trên host

| Provider | Executable | Phiên bản | Cơ chế Capture tốt nhất | Cơ chế Delivery tốt nhất | Hỗ trợ chạy khi MCP tắt |
| --- | --- | --- | --- | --- | --- |
| Agy CLI | `/home/congthang/.local/bin/agy` | `1.6.7` | `--no-server --output-format stream-json` (`event: "init"`, `event: "result"` với `result.response`) | Local Helper (`--runtime-deliver`) / MCP optional | Có |
| Codex CLI | `/home/congthang/.local/bin/codex` | `0.179.0` | Native Hooks (`UserPromptSubmit`/`Stop`) hoặc `codex exec --json` | Local Helper (`AGENTS.md` + `--runtime-deliver`) hoặc Native Hook (khi được duyệt `/hooks` trong TUI) | Có (`[mcp_servers]` rỗng) |
| Claude Code | `/home/congthang/.local/bin/claude` | `2.1.348` | Native Hooks (`UserPromptSubmit`/`Stop`) hoặc `--output-format stream-json` | Automatic `UserPromptSubmit` hook (`--settings`, trả `additionalContext`) | Có (`--strict-mcp-config --mcp-config '{"mcpServers":{}}'`) |
| Gemini CLI | Không cài trong `PATH` | N/A | `BeforeAgent`/`AfterAgent` (theo docs, chưa kiểm chứng trên host này) | `BeforeAgent` `additionalContext` (theo docs, chưa kiểm chứng trên host này) | Chưa kiểm chứng trên host này |

## Kết quả TEST A vs TEST B

### TEST A (MCP Path: Agy → MCP → SQLite → MCP → Codex)
- **Kết quả:** `PASS` (có giới hạn — publish/read entry chủ động, không phải auto full-conversation sync).
- **Bằng chứng:** Commit `af53901`, `8220390`, `docs/shared-runtime/05-native-provider-spike.md`. Agy 1.6.7 publish 2 entry tổng hợp, Codex 0.179.0 đọc nguyên văn kể cả sau restart; file config toàn cục Agy được khôi phục nguyên byte (SHA-256 `bcaf48d84dec9fc3c4ed30ec7091cdaaf73ecb5acfa94ccd781d2bdb9bea18b9`).

### TEST B (New Shared Runtime Architecture, MCP COMPLETELY DISABLED)
Thực thi trên workspace cách ly, không sửa global config (`~/.codex`, `~/.claude`, `~/.gemini`), sử dụng UUID ngẫu nhiên không có trong prompt/env/file hướng dẫn:
- **UUID1 (Agy 01):** `aa8bd762-1aa9-4199-81e2-a5b36dd765a8`
- **UUID2 (Agy 02):** `515573cf-ab64-4ffc-8fdb-dc943742b07b`

Phân tách 5 mức kiểm chứng (A–E):

| Mức kiểm chứng | Agy 1.6.7 → Codex 0.179.0 (MCP tắt) | Agy 1.6.7 → Claude 2.1.348 (MCP tắt) | Bằng chứng thực tế |
| --- | --- | --- | --- |
| **A. Runtime lưu được message** | **PASS** | **PASS** | `agy --no-server --output-format stream-json --print="Hello CT-RUNTIME-<uuid>"` → `ct-context-mcp --runtime-capture` ghi cả user prompt và final assistant response vào SQLite v9. |
| **B. Runtime truy xuất chính xác** | **PASS** | **PASS** | `ct-context-mcp --runtime-deliver` giải câu tiếng Việt `"M thấy đoạn chat gần nhất của tao với Agy không? Hãy trích nguyên văn câu tao vừa gửi."` không cần MCP, lọc quyền trước khi trả dữ liệu. |
| **C. Provider chủ động yêu cầu ngữ cảnh** | **PASS** | **PASS** | Codex 0.179.0 với `[mcp_servers]` rỗng tự gọi local runtime helper qua `AGENTS.md` (không chứa UUID), ghi 4 bản ghi `context_delivery` (`local_helper`, `delivered`) trong SQLite. |
| **D. Provider tự động nhận ngữ cảnh (before-prompt hook)** | **PARTIAL** (trong `codex exec` headless: `.codex/hooks.json` chưa duyệt `/hooks` bị Codex chặn vì lý do bảo mật; fallback `local_helper` PASS) | **PASS** | Claude Code 2.1.348 với `--strict-mcp-config` tự động chạy `UserPromptSubmit` hook qua `--settings` tạm, ghi `DELIVERY_ROW ('dlv_1af743ecfe0964ddedfd', 'claude', 'before_prompt_hook', 'delivered', 210)`. |
| **E. Provider trả lời đúng nguyên văn UUID** | **PASS** (100% chính xác trên cả lần đầu, sau restart, phân biệt `Agy 01`/`Agy 02`, và chặn rò rỉ sau khi thu hồi quyền `private`) | **BLOCKED** (tài khoản API bên ngoài trả `"Credit balance is too low"`, không phải lỗi runtime) | Codex trả lời nguyên văn `> Hello CT-RUNTIME-aa8bd762-1aa9-4199-81e2-a5b36dd765a8` (lần 1 + restart), trả riêng `UUID2` khi hỏi `Agy 02` (`UUID1=0`), và từ chối (`UUID1=0, UUID2=0`) sau khi thu hồi quyền `private`. |

## Ma trận Capability cuối cùng theo Provider

| Provider | User Capture | Assistant Capture | Session Identity | Exact Retrieval | Automatic Delivery | MCP Disabled | Native E2E | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **Agy CLI 1.6.7** | PASS | PASS (`stream-json`) / UNSUPPORTED (Stop hook L3) | PASS (`conversation_id` từ `init`/`result`) | PASS | UNSUPPORTED (dùng Local Helper / MCP fallback) | PASS | PASS (source) | TEST A (`af53901`) + TEST B-v6 (`ct-test-b6`) |
| **Codex CLI 0.179.0** | PASS | PASS (`exec --json` / hooks) | PASS (`thread_id`/`session_id`) | PASS | PARTIAL (hook cần duyệt `/hooks` trong TUI; `local_helper` PASS) | PASS | PASS | TEST A + TEST B-v6 (`PATH2_HELPER1_EXACT_MATCH=1`, restart=1, Agy02=1, revoked=0) |
| **Claude Code 2.1.348** | PASS (parser + hook) | PASS (parser + hook) | PASS (`session_id`) | PASS | PASS (`UserPromptSubmit` hook đã chạy thật và ghi `context_delivery`) | PASS | BLOCKED (hết credit API ngoài) | TEST B-v3 (`dlv_1af743ecfe0964ddedfd`, `before_prompt_hook`, 210 tokens) |
| **Gemini CLI** | UNVERIFIED | UNVERIFIED | UNVERIFIED | PASS (core runtime) | UNVERIFIED | UNVERIFIED | UNVERIFIED | Không có binary `gemini` trong `PATH` trên host kiểm chứng |
