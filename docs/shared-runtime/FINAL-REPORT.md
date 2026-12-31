# BÁO CÁO TỔNG KẾT ĐẦY ĐỦ — NÂNG CẤP CT-TERMINAL (R11–R29)

**Ngày lập báo cáo:** 2026-12-31  
**Phạm vi:** Di chuyển kiến trúc từ Shared Context v1–v5 (MCP-centric, R7–R10) sang **Shared State Runtime (SQLite v9 canonical, MCP-optional, R11–R29)**.  
**Tổng thay đổi từ `origin/main` (`7f79e5e..0191043`):** `19` commits, `138` files changed, `+13,529` / `-247` lines, **`0` crate dependency bên thứ ba mới thêm**.

---

## 1. Tổng quan kiến trúc trước và sau nâng cấp

### Trước nâng cấp (R7–R10)
- `SharedContextHost` làm đầu mối bootstrap UDS IPC và quản lý `ContextWorker` theo workspace.
- SQLite v1–v5 chỉ lưu thread documents (`entry`, `link`, `receipt`, `change_notice`, `evidence_snapshot`, `file_claim`, `agent_task`, `entry_fts`, `auto_publish_policy`).
- Chưa có mô hình `agent_registry` / `agent_instance` / `runtime_session` bền vững; chưa có bảng `conversation` / `conversation_message` / `message_revision` / `conversation_message_fts`; chưa có `runtime_event` store tổng quát; chưa có Context Graph, Context Resolver, Context Compiler, hay đường Delivery không phụ thuộc MCP.
- Mọi chia sẻ liên agent phụ thuộc chặt vào MCP adapter (`ct-context-mcp`).

### Sau nâng cấp (R11–R29)
- **`SharedStateRuntime` là trung tâm (`ct_core::shared_runtime::SharedStateRuntime`):** Sở hữu `RuntimeConfig` (hỗ trợ chạy đầy đủ khi `mcp_enabled = false`), `ContextWorker` nối tiếp per-workspace, `RuntimeHealthReport`, `RuntimeEventBus` (bounded channel), quản lý vòng đời session và graceful shutdown tự động kết thúc toàn bộ tracked sessions.
- **SQLite v9 per-workspace là nguồn chuẩn duy nhất:** WAL + `synchronous=FULL` + `foreign_keys=ON` + `temp_store=MEMORY` + cache 16 MiB + `wal_autocheckpoint=1000`.
- **Pipeline đầy đủ không phụ thuộc MCP:**
  `Native CLI / Adapter → Session Resolver → Secret Filter → Conversation Capture Engine → SQLite v9 + FTS5 + Durable Event → Bilingual Context Resolver (R18) → Context Graph (R17) → Context Compiler & Cache (R19) → Provider Delivery & Audit (R20/R23)`.
- **MCP (`ct-context-mcp`) chỉ là optional adapter mỏng:** Giữ tương thích ngược tuyệt đối hợp đồng 7 tools cũ + thêm handler `tools_runtime.rs` uỷ quyền về `ContextStore` + bổ sung chế độ CLI không cần MCP (`--runtime-capture`, `--runtime-deliver`).
- **`.ct-context/` là derived projections tùy chọn:** Ghi atomic, hash-skip, chặn symlink, bảo vệ file do người dùng quản lý bằng ownership marker, tuyệt đối không export hội thoại `private`.
- **Native PTY / GPUI Terminal giữ nguyên 100%:** Không inject keystroke giả vào PTY, không chặn UI thread, không rerender terminal panes khi trạng thái Shared Memory đổi.

---

## 2. Trạng thái từng Milestone R11–R29

| Milestone | Tên | Trạng thái | Ghi chú thực tế |
| --- | --- | --- | --- |
| **R11** | Native Provider Integration Spike | **DONE** | TEST A PASS (`af53901`, `8220390`); TEST B PASS cho `Agy 1.6.7 → Codex 0.179.0` (MCP tắt), `Claude 2.1.348` automatic hook PASS / API credit blocked, `Gemini` UNVERIFIED. |
| **R12** | Shared State Runtime Foundation | **DONE** | `SharedStateRuntime`, `RuntimeConfig` (MCP-off), `RuntimeHealthReport`, graceful shutdown kết thúc sessions (`ad2b9a9`, `04b98a0`, `40f830a`). |
| **R13** | Agent Identity & Session Management | **DONE** | Schema v6, multi-instance separation (`Codex 01`/`02`, `Agy 01`/`02`), `verify_runtime_session`, `reject_runtime_session`, `fork_runtime_session`, `update_agent_permission_scope`, `cleanup_orphan_sessions` (`0382e6c`, `85e3297`, `40f830a`). |
| **R14** | Full Conversation Capture | **DONE (core + CLI)** | Schema v7 + v9 `conversation_message_fts`, `capture_conversation_message`, `capture_conversation_messages_batch`, secret scan fail-closed, final-state guard, tombstone delete (`c548a84`, `40f830a`, `127b28d`). *Ghi chú: chưa có watcher tự động đọc JSONL trong phiên TUI tương tác ở `1 · Home`.* |
| **R15** | Conversation Sync & Exact Retrieval | **DONE** | `read_conversation_messages`, `list_authorized_conversations`, `get_latest_conversation`, `get_latest_message`, `get_last_n_messages`, `get_message_by_id`, `search_conversation_messages` (Vietnamese FTS5 + exact phrase), permission check trước khi trả dữ liệu (`82ccc06`, `40f830a`, `127b28d`). |
| **R16** | Durable Event Store | **DONE** | Schema v8 + v9 (`runtime_event`, `runtime_checkpoint`, `failed_runtime_event`), transactional append reference-only (không nhân bản body), idempotency, replay, projection rebuild (`0ad8f2f`, `40f830a`). |
| **R17** | Context Graph | **DONE** | Schema v9 (`context_node`, `context_edge`), 19 node kinds, 18 relation kinds, permissioned bounded BFS, cycle protection, `detect_stale_dependencies` (`9912edf`, `127b28d`). |
| **R18** | Automatic Context Retrieval | **DONE** | Bilingual Vietnamese/English intent & entity parser (`intent.rs`, `engine.rs`), phân biệt `Agy 01`/`02`, phát hiện ambiguity, never fabricates missing context (`1481429`). |
| **R19** | Context Compiler & Token Optimization | **DONE** | Budgets `Minimal (1K)`, `Standard (3K)`, `Extended (8K)`, `Deep (16K)`, `Custom(n)`, trust boundary header, mandatory constraint protection, reference-only fallback, `ContextPackageCache` invalidate theo revision (`1481429`). |
| **R20** | Native Provider Delivery | **DONE (CLI + hooks)** | Parsers cho `agy 1.6.7`, `codex`, `claude`, `gemini`, `context_delivery`, `format_provider_delivery`, MCP-free `--runtime-capture` & `--runtime-deliver` (`1481429`, `06eeb01`). |
| **R21** | Realtime Incremental Synchronization | **DONE** | Bounded `RuntimeEventBus` (backpressure không chặn producer), `get_workspace_delta`, `check_context_freshness` (`d230442`). |
| **R22** | Task Coordination & Conflict Detection | **DONE** | `expire_stale_file_claims`, `detect_workspace_conflicts` (overlapping file claims, duplicate active tasks, conflicting decisions, stale tests) (`d230442`). |
| **R23** | Context Verification & Git Evidence | **DONE** | `test_evidence`, `invalidate_stale_tests`, `EvidenceState` (7 trạng thái), `context_acknowledgement` kiểm định revision, missing requirements và superseded decisions (`d230442`). |
| **R24** | Shared Context File Generator | **DONE (core)** | `.ct-context/{WORKSPACE,ACTIVE,AGENTS,DECISIONS,TASKS,ACTIVITY}.md`, `INDEX.json`, `threads/<id>/{CONTEXT.md,REFERENCES.json}`, atomic + SHA-256 skip + symlink-safe + ownership marker + zero private export (`d230442`). *Ghi chú: chưa tách thêm file con `REQUIREMENTS/ANALYSIS/IMPLEMENTATION/REVIEW/FIXES/TESTS.md` và thư mục `artifacts/`.* |
| **R25** | UI & UX Integration | **DONE (core)** | Sub-tab `Runtime` trong `9 · Agents → Shared Context` (MCP ON/OFF, budget `1K/3K/8K/16K`, Health bar, Conversation list + exact message viewer + delete, Context Inspector, Generate `.ct-context/`) (`bc37365`). *Ghi chú: chưa có ô search FTS5/filter/pagination và nút đổi quyền từng agent trực tiếp trên sub-tab `Runtime`.* |
| **R26** | Search & Performance Optimization | **DONE** | Fix `O(N^2)` FTS5 insert scan & `O(N)` message scan; benchmark thực 1k / 10k / 100k messages & 2/4/8/16 agents (`127b28d`). |
| **R27** | Legacy Architecture Removal & Clean Code | **DONE** | Xóa `SharedContextHost`, hợp nhất scope/reader permissions, MCP mỏng hóa, `0` `TODO`/`FIXME`/`HACK`, `0` crate mới (`bc37365`, `127b28d`). |
| **R28** | End-to-End Testing & Benchmarks | **DONE** | Đủ 30 kịch bản `E2E-001`..`E2E-030` (`runtime_e2e_part1/1b/2/3.rs`) + `TEST-RESULTS.md` (`0191043`). |
| **R29** | Production Hardening & Release | **DONE (Linux)** | `scripts/check.sh` PASS, `cargo build --workspace --release` PASS, toàn bộ docs `docs/shared-runtime/` & `PLAN.md` đồng bộ (`0191043`). |

---

## 3. Tổng số task đã hoàn thành

- **21 / 21** nhóm task chính (`R11-01` .. `R29-01`) trong `docs/shared-runtime/TASKS.md` đã hoàn thành phần lõi, kiểm thử và tài liệu.

## 4. Tổng số task còn lại & hạng mục mở rộng tùy chọn

- **0** task P0/P1 nội bộ bị lỗi hay bỏ dở.
- **5 điểm còn thiếu ở mức trải nghiệm thực chiến / mở rộng** (ghi nhận thẳng thắn để minh bạch 100%):
  1. Tự động nối session-file watcher & tự động sinh hook/local-helper config khi mở pane TUI tương tác `agy`/`codex`/`claude` trong `1 · Home` (`app_context.rs`).
  2. Bổ sung ô search FTS5, filter provider/agent/ngày, phân trang và nút đổi quyền từng agent ngay trong sub-tab `Runtime` của UI `9 · Agents`.
  3. Sinh thêm các file con chi tiết `REQUIREMENTS.md`, `ANALYSIS.md`, `IMPLEMENTATION.md`, `REVIEW.md`, `FIXES.md`, `TESTS.md` và thư mục `artifacts/` trong `.ct-context/threads/<id>/`.
  4. Bổ sung flag/schema advertise 9 runtime tools trong `tools_runtime.rs` vào `tools/list` (hiện dispatch đã chạy, `tools/list` mặc định giữ 7 tools để không phá test tương thích ngược R10.2).
  5. Chạy lại `scripts/build-linux.sh` để tạo lại `.tar.gz`/`.rpm`, chạy soak test dài nhiều giờ, đo mốc 1,000,000 tin nhắn, và kiểm chứng môi trường ngoài (Gemini CLI, Claude API có credit, Wayland/IME thủ công, Windows/macOS).

---

## 5. Danh sách implementation đã tái sử dụng

- `crates/ct-core/src/context/worker.rs` (`ContextWorker`) — worker tuần tự off-UI theo workspace.
- `crates/ct-core/src/context/registry.rs` (`WorkspaceRegistry`) — quản lý workspace ID ổn định và relink.
- `crates/ct-core/src/context/search_norm.rs` — chuẩn hóa tiếng Việt NFC/NFD + `Đ/đ -> d` dùng chung cho `entry_fts` và `conversation_message_fts`.
- `crates/ct-core/src/context/safety.rs` — lọc secret fail-closed dùng chung cho entries, conversation capture, và runtime events.
- `crates/ct-core/src/context/{git_evidence,snapshot,claim,store_claims,store_evidence,handoff,store_handoff*}.rs` — tái sử dụng toàn bộ bảng `file_claim`, `agent_task`, `evidence_snapshot` trong R22–R24.
- `crates/ct-core/src/pty/` và `crates/ct-terminal-view/` — bảo toàn hoàn toàn terminal emulator, GPUI canvas, IME tiếng Việt.

## 6. Danh sách implementation đã refactor

- `crates/ct-core/src/context/host.rs` + `host_health.rs` — đổi `SharedContextHost` → `SharedStateRuntime`, thêm `RuntimeConfig` (hỗ trợ MCP tắt), `set_mcp_enabled`, `health_report`, `shutdown()` tự động kết thúc managed sessions.
- `crates/ct-core/src/context/store.rs` — bổ sung PRAGMA tối ưu WAL (`temp_store=MEMORY`, `cache_size=-16000`, `wal_autocheckpoint=1000`).
- `crates/ct-core/src/shared_runtime/conversations/retrieval_messages.rs` — đổi `get_last_n_messages` từ full workspace scan sang indexed `(conversation_id, sequence_no DESC) LIMIT`.
- `crates/ct-core/src/shared_runtime/conversations/fts.rs` & `store.rs` — tách `insert_conversation_fts_tx` cho tin nhắn mới, loại bỏ `DELETE` quét toàn bảng FTS5 `O(N^2)`.
- `crates/ct-app/src/views/context_render.rs` — tách `tab_btn` và `context_runtime_detail.rs` giữ toàn bộ file `<= 300` dòng.

## 7. Danh sách module đã hợp nhất

- **Permission & scope check:** Hợp nhất `can_read_conversation_scope`, `load_reader_scope`, và `ConversationSharingScope::{as_str, parse}` làm nguồn duy nhất cho cả `conversations/` và `graph/`.
- **Thin MCP + MCP-free CLI:** Tập trung runtime MCP tools mỏng tại `crates/ct-context-mcp/src/tools_runtime.rs` và runtime CLI không cần MCP tại `crates/ct-context-mcp/src/runtime_cli*.rs`.

## 8. Danh sách file và dependency đã loại bỏ

- **Trùng lặp đã xóa:** `load_graph_reader_scope` trong `graph/traversal.rs`; `visibility_str` & `parse_scope` trong `graph/store.rs`; xóa hoàn toàn định danh legacy `SharedContextHost` trên toàn workspace; `0` `TODO`/`FIXME`/`HACK`/`XXX` trong `crates/`.
- **Dependencies mới thêm vào `Cargo.toml`:** **`0`** (không thêm Tokio, Redis, PostgreSQL, Elasticsearch, Neo4j, ONNX hay embedding server).

---

## 9. Database migrations thực tế

- Chuỗi nâng cấp **additive-only** trong `BEGIN IMMEDIATE` transaction:
  - `v1–v5` (R7–R10): `workspace`, `thread`, `grant_binding`, `entry`, `link`, `receipt`, `change_notice`, `evidence_snapshot`, `file_claim`, `agent_task`, `task_attempt`, `task_event`, `entry_fts`, `thread_summary_cache`, `auto_publish_policy`.
  - `v6` (`schema_ddl_runtime.rs`): `agent_registry`, `agent_instance`, `runtime_session`.
  - `v7` (`schema_ddl_conversation.rs`): `conversation`, `conversation_message`, `message_revision`, `capture_receipt`.
  - `v8` (`schema_ddl_event.rs`): `runtime_event`.
  - `v9` (`schema_ddl_v9.rs`): `conversation_message_fts` (FTS5 + auto-backfill), `runtime_checkpoint`, `failed_runtime_event`, `context_node`, `context_edge`, `context_delivery`, `context_acknowledgement`, `test_evidence` + 4 composite indexes.
- Kiểm chứng nâng cấp thực tế từ synthetic v5 có dữ liệu lịch sử lên v9 trong `runtime_database_migration.rs`: bảo toàn nguyên văn dữ liệu cũ, `PRAGMA integrity_check = ok`, `pragma_foreign_key_check = 0`.

---

## 10. Kết quả tích hợp từng AI CLI

| Provider | Executable & Version | Kết quả xác minh thực tế |
| --- | --- | --- |
| **Agy CLI** | `/home/congthang/.local/bin/agy` (`1.6.7`) | Chạy thật `--no-server --output-format stream-json --print=...`, xác định schema thực (`"event":"init"`, `"event":"result"` với `result.response` & `result.conversation_id`). Capture nguyên văn user prompt + final assistant response vào SQLite (MCP tắt). Stop hook Level 3 vẫn `UNSUPPORTED`. |
| **Codex CLI** | `/home/congthang/.local/bin/codex` (`0.179.0`) | Chạy thật với `[mcp_servers]` rỗng (MCP tắt) và `CODEX_HOME` cách ly (không sửa `~/.codex`). Đường `local_helper` qua `AGENTS.md` + `--runtime-deliver` hoạt động 100% (trích đúng UUID, survive restart, phân biệt `Agy 01`/`02`, chặn sau thu hồi quyền). Trong `codex exec` headless, `.codex/hooks.json` chưa duyệt `/hooks` bị Codex chặn vì lý do bảo mật. |
| **Claude Code** | `/home/congthang/.local/bin/claude` (`2.1.348`) | Chạy thật với `--strict-mcp-config --mcp-config '{"mcpServers":{}}'` (MCP tắt) và `--settings` tạm. `UserPromptSubmit` hook **tự động chạy** và ghi `context_delivery` (`dlv_1af743ecfe0964ddedfd`, `before_prompt_hook`, `delivered`, 210 tokens). Phản hồi LLM cuối bị chặn bởi tài khoản API ngoài (`"Credit balance is too low"`). |
| **Gemini CLI** | Không tìm thấy trong `PATH` | `UNVERIFIED` cho live native CLI trên host này; parser `BeforeAgent`/`AfterAgent` và formatter `additionalContext` đã có sẵn trong core. |

---

## 11. Kết quả TEST A và TEST B

- **TEST A (`Agy → MCP → SQLite → MCP → Codex`):** **PASS (có giới hạn)** — đã xác minh ở `af53901`/`8220390`; publish/read entry chính xác qua MCP, survive restart, config Agy khôi phục nguyên byte (SHA-256 `bcaf48d84dec9fc3c4ed30ec7091cdaaf73ecb5acfa94ccd781d2bdb9bea18b9`).
- **TEST B (`Agy Native CLI → Adapter → Runtime → SQLite → Resolver → Compiler → Delivery → Codex/Claude`, MCP TẮT HOÀN TOÀN):**
  - UUID ngẫu nhiên không tồn tại ở prompt/env/`AGENTS.md`: `UUID1 = aa8bd762-1aa9-4199-81e2-a5b36dd765a8` (`Agy 01`), `UUID2 = 515573cf-ab64-4ffc-8fdb-dc943742b07b` (`Agy 02`).
  - **A. Runtime lưu được message:** **PASS** (cả user prompt lẫn final assistant response từ `agy 1.6.7`).
  - **B. Runtime truy xuất chính xác:** **PASS** (`--runtime-deliver` giải câu tiếng Việt, lọc quyền fail-closed).
  - **C. Provider chủ động yêu cầu ngữ cảnh:** **PASS** (`Codex 0.179.0`, MCP tắt, 4 bản ghi `context_delivery`).
  - **D. Provider tự động nhận ngữ cảnh qua before-prompt hook:** **PASS** trên `Claude Code 2.1.348` (`before_prompt_hook`); **PARTIAL** trên `Codex 0.179.0` headless (cần duyệt `/hooks` trong TUI; `local_helper` PASS).
  - **E. Provider trả lời đúng nguyên văn UUID:** **PASS** trên `Codex 0.179.0`:
    - Lần 1 (`Agy 01`): `> Hello CT-RUNTIME-aa8bd762-1aa9-4199-81e2-a5b36dd765a8` (`EXACT_MATCH=1`).
    - Sau restart (tiến trình Codex mới, cùng SQLite): `EXACT_MATCH=1`.
    - Phân biệt `Agy 02`: `> Hello CT-RUNTIME-515573cf-ab64-4ffc-8fdb-dc943742b07b` (`UUID2=1`, `UUID1=0`).
    - Thu hồi quyền (`Codex → private`, phiên Codex mới): từ chối trả lời (`UUID1=0`, `UUID2=0`).
    - `Claude Code 2.1.348`: **BLOCKED** do hết credit API ngoài.

---

## 12. Khả năng hoạt động khi MCP bị tắt

- `SharedStateRuntime::new_with_config(..., RuntimeConfig { mcp_enabled: false })` và nút `MCP: ON/OFF` trong UI cho phép tắt hoàn toàn UDS MCP IPC (`ipc_running == false`).
- Toàn bộ SQLite worker, capture, FTS5, Context Graph, Resolver, Compiler, Delivery CLI, Event Replay, Conflict Detection và `.ct-context/` projections hoạt động độc lập (đã chứng minh ở `runtime_r12_r16.rs`, `E2E-016`, và TEST B-v6).

## 13. Khả năng tự động đồng bộ hội thoại

- Capture idempotent theo `(provider_id, session_id, source_event_id)`, khóa `Final` chống hạ cấp bởi late `Partial`, ghi atomic đồng thời `conversation_message` + `message_revision` + `capture_receipt` + `conversation_message_fts` + `runtime_event`.
- `RuntimeEventBus` (bounded `256` notices/subscriber) thông báo realtime không chặn producer; subscriber bị lag phục hồi 100% qua `get_workspace_delta` và `runtime_checkpoint`.

## 14. Khả năng truy xuất lịch sử chính xác

- Hỗ trợ đọc theo `conversation_id` (phân trang `<= 100`), `get_message_by_id`, `get_latest_conversation`, `get_latest_message`, `get_last_n_messages`, tìm kiếm tiếng Việt có/không dấu (`NFC`/`NFD`/`Đ/đ`) và exact phrase.
- Phân biệt rõ nhiều instance cùng provider (`Agy 01` vs `Agy 02`), trả `ambiguity_candidates` khi người dùng không chỉ rõ instance, và trả `missing_info` khi không có dữ liệu hợp lệ (không bịa ngữ cảnh, không chọn nhầm agent theo recency).

## 15. Kết quả kiểm tra Permissions

- Tập trung tại `can_read_conversation_scope` + `load_reader_scope`, chạy trước khi trả bất kỳ body, snippet, metadata, graph node hay event delta nào.
- Session `unverified` không được tạo conversation chia sẻ.
- Thu hồi quyền (`Private`) có hiệu lực ngay lập tức (đã chứng minh ở `E2E-005`, `E2E-023`, và native Codex TEST B-v6 với `0` rò rỉ).
- Xóa hội thoại (`delete_conversation`) ghi đè `[deleted]`, xóa FTS5 và không bao giờ hồi sinh khi rebuild index hay replay events (`E2E-024`).
- `.ct-context/` không bao giờ xuất hội thoại `private` (`runtime_r21_r24.rs`).

---

## 16. Kết quả Build, Lint và Tests

- `cargo fmt --all --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (`0` warnings)
- `file length <= 300` (mọi `.rs` trong `crates/`): **PASS**
- `cargo test --workspace`: **PASS** — **153 passed, 0 failed, 2 ignored** (2 extended scale benchmarks đã chạy riêng bằng `--release -- --ignored` và PASS)
- `cargo build --workspace --release`: **PASS** (`18.18s`).

## 17. Benchmark trước và sau (Release, Intel Core i5-12500H, 16 CPU, 31 GiB RAM, Fedora 44)

| Chỉ số | Trước tối ưu R26 | Sau tối ưu R26 | So với mục tiêu R26 |
| --- | ---: | ---: | --- |
| Seed 1,000 msgs | `223.9 ms` | **`67.4 ms`** | Nhanh hơn **3.3x** |
| Seed 10,000 msgs | `8,183.7 ms` | **`687.9 ms`** | Nhanh hơn **11.9x** |
| Seed 100,000 msgs | — (timeout ở `O(N^2)`) | **`8,420.6 ms`** (`~11,875 msg/s`) | Tuyến tính `O(N log N)` |
| Exact Lookup P50/P95/P99 @ 100k | — | `0.06 / 0.08 / 0.11 ms` | Mục tiêu `< 20 ms` (**250x**) |
| Vietnamese FTS5 P50/P95/P99 @ 100k | — | `3.71 / 4.13 / 4.14 ms` (cold `4.53 ms`) | Mục tiêu `< 100 ms` (**24x**) |
| Resolver+Compiler P95 @ 10k / 100k | `8.42 ms` (@ 10k) | **`0.87 ms`** (@ 10k) / **`5.59 ms`** (@ 100k) | Mục tiêu `< 150 ms` (**26.8x**) |
| Event Delta P50/P95/P99 @ 100k | — | `0.11 / 0.12 / 0.12 ms` | Mục tiêu `< 100 ms` (**833x**) |
| Concurrency 2 / 4 / 8 / 16 agents (MCP off) | — | **`0.72 / 0.57 / 0.71 / 1.50 ms`** | `0` lỗi / `0` deadlock |

## 18. CPU, RAM và Disk Usage

- **Disk SQLite + WAL + FTS5:** `2,412 KiB` (1k msgs), `19,880 KiB` (10k msgs), `193,972 KiB` (~189.4 MiB @ 100k msgs).
- **RAM kiểm soát có chặn:** SQLite `cache_size = -16000` (tối đa 16 MiB/connection), `ContextPackageCache` tối đa 64 entries, `RuntimeEventBus` tối đa 256 notices/subscriber.
- **Kích thước binary release:** `ct-app` = `57M`, `ct-context-mcp` = `5.4M`.

## 19. Những lỗi đã khắc phục

1. Khớp schema thực tế của `agy 1.6.7 --output-format stream-json` (`"event":"result"`, nested `"result.response"` & `"result.conversation_id"`).
2. Sửa lỗi `None == None` khi kiểm tra `conversation_thread == reader_thread` ở phạm vi `ThreadShared`.
3. Xử lý nút thắt `O(N^2)` khi chèn tin nhắn mới vào `conversation_message_fts` (cột `message_id UNINDEXED` gây full-table scan trên `DELETE`).
4. Xử lý nút thắt `O(N)` trong `get_last_n_messages` bằng truy vấn theo index `(conversation_id, sequence_no DESC) LIMIT`.
5. Khắc phục `SharedStateRuntime::shutdown()` tự động kết thúc toàn bộ tracked managed sessions trước khi dừng worker.

## 20. Những giới hạn kỹ thuật còn tồn tại

- Ranh giới cùng OS user (same-UID): quyền ở mức ứng dụng không thay thế OS sandbox nếu shell CLI có quyền đọc trực tiếp filesystem.
- Thu hồi quyền chặn mọi truy xuất tiếp theo nhưng không thể thu hồi dữ liệu đã từng gửi lên API bên ngoài ở các lượt trước.
- `ContextDelivered` / `ContextAcknowledged` không đảm bảo chủ quan việc mô hình AI đã hiểu đúng 100%.
- Agy Stop hook Level 3 vẫn `UNSUPPORTED`; Codex `exec` headless yêu cầu duyệt `/hooks` trong TUI cho `.codex/hooks.json` (dùng `local_helper` khi MCP tắt).
- File claims mang tính cảnh báo (`advisory`), không khóa OS lock và không tự động reset/stash/ghi đè code người dùng.

## 21. Những tính năng chưa được kiểm chứng

- Live native E2E cho **Gemini CLI** (`gemini` chưa cài trên host).
- Phản hồi LLM cuối của **Claude Code 2.1.348** (hook delivery đã PASS, API ngoài báo `"Credit balance is too low"`).
- Mốc benchmark **1,000,000 messages** (đã đo tới 100,000 messages) và soak test kéo dài nhiều giờ.
- Kiểm chứng chạy trực tiếp trên **Windows / macOS** và kiểm thử tương tác trực quan **Wayland IME `ibus-unikey`**.

## 22. Hướng dẫn sử dụng từ A–Z

1. **Build & chạy ứng dụng:** `cargo build --workspace --release` → chạy `/home/congthang/.cache/ct-terminal/target/release/ct-app`.
2. **Bật Shared State Runtime:** Mở tab `9 · Agents` → chọn `Shared Context` → nhấn `Enable Shared Context for This Workspace`.
3. **Điều khiển Runtime & duyệt hội thoại:** Chuyển sang sub-tab `Runtime` để:
   - Bật/tắt `MCP: ON/OFF` (tắt MCP mà lõi Shared State Runtime vẫn chạy).
   - Chọn budget biên dịch ngữ cảnh (`1K` / `3K` / `8K` / `16K`).
   - Xem `Runtime Health` (schema v9, integrity, rev, event seq, số agent/conversation/FTS msgs, failed events, dung lượng).
   - Xem danh sách hội thoại, đọc nguyên văn từng message, xóa hội thoại.
   - Nhấn `Inspect Context` để xem gói ngữ cảnh biên dịch (token estimate, sources, truncation) hoặc `Generate .ct-context/` để xuất projection.
4. **Dùng trực tiếp không cần MCP từ CLI / Hook:**
   ```bash
   # Capture từ Agy stream-json (không cần MCP)
   agy --no-server --output-format stream-json --print="Hello" \
     | ct-context-mcp --runtime-capture --db <db> --workspace-id <ws> \
       --provider agy --instance-id ag_agy_01 --display-name "Agy 01" --stream-json

   # Deliver ngữ cảnh trực tiếp cho Codex / Claude (không cần MCP)
   ct-context-mcp --runtime-deliver --db <db> --workspace-id <ws> \
     --provider codex --instance-id ag_codex_01 --delivery-format plain \
     --prompt "M thấy đoạn chat gần nhất của tao với Agy không?"
   ```

## 23. Hướng dẫn Migration và Recovery

- **Nâng cấp từ R7–R10 (v5 → v9):** Mở workspace bằng `ct-app`, migration chạy tự động trong `BEGIN IMMEDIATE` transaction, giữ toàn bộ dữ liệu cũ.
- **Mở DB phiên bản mới hơn bằng binary cũ:** Fail-closed (`ContextErrorCode::Incompatible`), không tạo DB rỗng đè lên dữ liệu.
- **Sao lưu & phục hồi:** Dùng Online Backup API (`ct_core::context::maintenance`), cô lập DB hỏng bằng `quarantine_corrupt_db`, phục hồi bằng `restore_verified_backup` (kiểm tra `integrity_check`, `foreign_key_check`, xoay `store_epoch`). Dựng lại FTS5 bằng `rebuild_conversation_search_index()` hoặc nút `Rebuild Index`.

## 24. Danh sách Commit (R11–R29)

1. `b66d764` — `fix(mcp): negotiate supported protocol version`
2. `aaa7aeb` — `docs: record shared runtime architecture audit`
3. `af53901` — `docs: record native provider spike blocker`
4. `8220390` — `docs: record native provider capabilities`
5. `ad2b9a9` — `refactor: establish shared state runtime API`
6. `04b98a0` — `test: verify runtime database reopen preservation`
7. `0382e6c` — `feat: persist agent instance identity`
8. `85e3297` — `feat: track agent and terminal sessions`
9. `c548a84` — `feat: add durable conversation capture store`
10. `82ccc06` — `feat: add permissioned conversation retrieval`
11. `0ad8f2f` — `feat: persist shared runtime events`
12. `40f830a` — `feat(runtime): complete R12-R16 foundation and schema v9`
13. `9912edf` — `feat(graph): implement R17 permissioned context graph and stale detection`
14. `1481429` — `feat(runtime): implement R18 resolver, R19 compiler, R20 adapters and MCP-free CLI`
15. `06eeb01` — `fix(providers): match real agy 1.6.7 stream-json schema and record TEST B results`
16. `d230442` — `feat(runtime): implement R21 sync, R22 conflicts, R23 verification, R24 projections`
17. `bc37365` — `feat(ui,mcp): integrate R25 runtime panel and thin runtime MCP tools`
18. `127b28d` — `perf(search): optimize FTS5 insert/retrieval (R26) and deduplicate runtime scope logic (R27)`
19. `0191043` — `test(e2e),docs: complete R28 E2E-001..030 suite and R29 production hardening docs`

## 25. Đánh giá mức độ sẵn sàng Production

- **Lõi Shared State Runtime trên Linux (`ct-core`, `ct-context-mcp`, `ct-app`, SQLite v9):** **CONDITIONAL GO (Sẵn sàng chạy nội bộ / beta trên Linux)** — `153/153` tests PASS, `0` clippy warnings, `100k`-message benchmark vượt mọi ngưỡng P95, release build sạch, TEST B tắt MCP PASS trên `Agy 1.6.7 → Codex 0.179.0`.
- **Điều kiện để lên Production GA toàn diện:** Hoàn thiện cầu nối auto-sync cho phiên TUI tương tác trong `1 · Home`, kiểm chứng live desktop Wayland/IME, chạy test trên Windows/macOS, xác minh lại Claude API khi có credit và Gemini CLI khi cài đặt.

---

## Ma trận Năng lực Provider cuối cùng

| Provider | User Capture | Assistant Capture | Session Identity | Exact Retrieval | Automatic Delivery | MCP Disabled | Native E2E | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **Agy CLI 1.6.7** | PASS | PASS (`stream-json`) / UNSUPPORTED (Stop hook L3) | PASS | PASS | UNSUPPORTED (`local_helper` / MCP fallback) | PASS | PASS (source) | TEST A (`af53901`) + TEST B-v6 (`PROVIDER-CAPABILITIES.md`) |
| **Codex CLI 0.179.0** | PASS | PASS | PASS | PASS | PARTIAL (hook cần duyệt `/hooks`; `local_helper` PASS) | PASS | PASS | TEST A + TEST B-v6 (`EXACT=1`, `RESTART=1`, `AGY02=1`, `REVOKED=0`) |
| **Claude Code 2.1.348** | PASS | PASS | PASS | PASS | PASS (`UserPromptSubmit` hook chạy thật) | PASS | BLOCKED (hết credit API ngoài) | TEST B-v3 (`dlv_1af743ecfe0964ddedfd`, `before_prompt_hook`, 210 tokens) |
| **Gemini CLI** | UNVERIFIED | UNVERIFIED | UNVERIFIED | PASS (core runtime) | UNVERIFIED | UNVERIFIED | UNVERIFIED | Không có binary `gemini` trong `PATH` trên host kiểm chứng |
