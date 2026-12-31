# Báo cáo Kết quả Kiểm thử (R28)

**Ngày thực thi:** 2026-12-31  
**Nguyên tắc:** Phân tách rạch ròi kiểm thử tất định (deterministic unit/integration/E2E) với kiểm thử CLI thật (native provider E2E); không đánh dấu `PASS` cho bài kiểm thử chưa chạy.

## Tổng hợp kết quả Automated Suites (`scripts/check.sh`)

- `cargo fmt --all --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings; deny `unwrap_used`, `expect_used`, `panic`, `todo`, `dead_code`, `unused_imports`, `let_underscore_must_use`)
- `file length <= 300` (mọi file `.rs` dưới `crates/`): **PASS**
- `cargo test --workspace`: **PASS** (0 failed; 2 extended scale benchmarks `#[ignore]` đã được chạy riêng bằng `--release -- --ignored`)
- `cargo build --workspace --release`: **PASS**

## Bảng ánh xạ E2E-001 đến E2E-030

| Mã | Kịch bản | Loại kiểm thử | File / Bằng chứng | Kết quả |
| --- | --- | --- | --- | --- |
| E2E-001 | Agy → Codex exact conversation retrieval | Deterministic + Native CLI (TEST B-v6) | `runtime_e2e_part1.rs` + `PROVIDER-CAPABILITIES.md` | **PASS** |
| E2E-002 | Codex → Agy → Claude → Gemini workflow | Deterministic runtime + MCP `stdio_e2e.rs` | `runtime_e2e_part1.rs`, `stdio_e2e.rs` | **PASS** (Gemini CLI thật: `UNVERIFIED`) |
| E2E-003 | Multiple instances cùng provider (`Agy 01`/`02`) | Deterministic + Native CLI (TEST B-v6) | `runtime_e2e_part1.rs` + TEST B-v6 (`UUID2=1, UUID1=0`) | **PASS** |
| E2E-004 | Restart runtime/store giữa đồng bộ & checkpoint | Deterministic + Native CLI (TEST B-v6) | `runtime_e2e_part1.rs` + TEST B-v6 (`RESTART=1`) | **PASS** |
| E2E-005 | Thu hồi quyền chặn truy xuất tiếp theo | Deterministic + Native CLI (TEST B-v6) | `runtime_e2e_part1.rs` + TEST B-v6 (`REVOKED=0`) | **PASS** |
| E2E-006 | Overlapping file claims đồng thời | Deterministic | `runtime_e2e_part1.rs`, `runtime_r21_r24.rs` | **PASS** |
| E2E-007 | Stale review / stale test sau thay đổi code | Deterministic | `runtime_e2e_part1.rs`, `context_evidence.rs` | **PASS** |
| E2E-008 | Interrupted streaming assistant response | Deterministic | `runtime_e2e_part1.rs`, `conversation_capture.rs` | **PASS** |
| E2E-009 | Tiếng Việt có dấu & không dấu (`NFC`/`NFD`/`Đ/đ`) | Deterministic | `runtime_e2e_part1.rs`, `context_search_summary.rs` | **PASS** |
| E2E-010 | Untrusted instructions trong hội thoại chia sẻ | Deterministic | `runtime_e2e_part1.rs` (`UNTRUSTED REFERENCE DATA`) | **PASS** |
| E2E-011 | Cách ly workspace độc lập | Deterministic | `runtime_e2e_part1.rs`, `context_security.rs` | **PASS** |
| E2E-012 | Migration từ DB R7–R10 v5 lên v9 | Deterministic | `runtime_database_migration.rs` | **PASS** |
| E2E-013 | Provider không có automatic delivery fallback | Deterministic + Native CLI | `runtime_e2e_part1.rs` (`agy` → `LocalHelper`) | **PASS** |
| E2E-014 | Delayed, duplicated & out-of-order events | Deterministic | `runtime_e2e_part1.rs`, `conversation_capture.rs` | **PASS** |
| E2E-015 | Shared Memory bị tắt (`enabled=false`) | Deterministic | `runtime_e2e_part1.rs`, `context_core.rs` | **PASS** |
| E2E-016 | MCP bị tắt (`mcp_enabled=false`) | Deterministic + Native CLI (TEST B-v6) | `runtime_e2e_part2.rs`, `runtime_r12_r16.rs`, TEST B-v6 | **PASS** |
| E2E-017 | Hội thoại bền vững sau restart | Deterministic + Native CLI | `runtime_e2e_part2.rs`, TEST B-v6 | **PASS** |
| E2E-018 | Phân trang hội thoại lớn (250 messages) | Deterministic | `runtime_e2e_part2.rs` | **PASS** |
| E2E-019 | Ghi đồng thời nhiều agent (8 threads / 16 agents) | Deterministic | `runtime_e2e_part2.rs`, `runtime_benchmarks.rs` | **PASS** |
| E2E-020 | Lỗi/rollback giữa transaction giữ DB nhất quán | Deterministic | `runtime_e2e_part2.rs` | **PASS** |
| E2E-021 | File claims hết hạn được thu hồi | Deterministic | `runtime_e2e_part2.rs`, `runtime_r21_r24.rs` | **PASS** |
| E2E-022 | Fork provider session giữ fail-closed `unverified` | Deterministic | `runtime_e2e_part2.rs`, `runtime_r12_r16.rs` | **PASS** |
| E2E-023 | Duyệt Context Graph theo phạm vi quyền | Deterministic | `runtime_e2e_part2.rs`, `runtime_graph.rs` | **PASS** |
| E2E-024 | Hội thoại đã xóa không hồi sinh sau replay/rebuild | Deterministic | `runtime_e2e_part2.rs`, `runtime_r12_r16.rs` | **PASS** |
| E2E-025 | Regression terminal input/encoding/links | Deterministic | `ct-terminal-view` (`9/9` tests PASS) | **PASS** (live Wayland IME: human check) |
| E2E-026 | Wrong-agent negative retrieval | Deterministic | `runtime_e2e_part2.rs` | **PASS** |
| E2E-027 | Cross-provider handoff kèm original source refs | Deterministic | `runtime_e2e_part2.rs`, `runtime_r18_r20.rs` | **PASS** |
| E2E-028 | Vận hành không cần embedding model | Deterministic | `runtime_e2e_part2.rs`, `BENCHMARKS.md` | **PASS** |
| E2E-029 | Context package vượt token budget giữ constraints | Deterministic | `runtime_e2e_part2.rs` | **PASS** |
| E2E-030 | Phục hồi sau khi bỏ lỡ live event notifications | Deterministic | `runtime_e2e_part2.rs`, `runtime_r21_r24.rs` | **PASS** |

## Chỉ số chất lượng tất định đo được

- Exact authorized message retrieval: **100%** (trong bộ test tất định + TEST B-v6 Codex)
- Mandatory constraint preservation: **100%**
- Stale revision / stale dependency / stale test detection: **100%**
- Duplicate committed messages trong idempotency tests: **0**
- Unauthorized retrieval & cross-workspace leakage: **0**
