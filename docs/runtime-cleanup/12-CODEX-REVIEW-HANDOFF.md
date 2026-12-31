# 12 — BÁO CÁO BÀN GIAO M8 CHO CODEX RE-REVIEW

- **Baseline:** `5b5c84b`
- **Previous Review HEAD:** `998dd74`
- **Branch:** `refactor/runtime-consolidation`
- **M8 Commits:**
  - `e10c3fe` — `fix(m8): durable SQLite grant revocation on MCP OFF, 24h session activity/resume, remove unverified heuristic, fix IPC race and batch replay`
  - `1102b65` — `fix(m8): per-workspace MCP isolation, production grant agent registration, Explorer seq/identity guard, and structured sync report`
  - Final commit — `feat(m8): expose authenticated runtime tools in MCP tools/list and finalize M8 docs`

## Tóm tắt xử lý 13 findings của Codex
- **2/2 P0 đã sửa triệt để và có regression test:** `P0-01` (durable SQLite grant revocation), `P0-02` (24h `last_seen_at` + safe verified session resume + rejected stay blocked).
- **6/6 P1 đã sửa triệt để và có regression test:** `P1-01`, `P1-02`, `P1-03`, `P1-04`, `P1-05`, `P1-06`.
- **4/5 P2 đã sửa (`P2-01`, `P2-02`, `P2-04`, `P2-05`)** và **1/5 P2 (`P2-03`)** được phân tích rõ phạm vi: `ct-context-mcp` hỗ trợ build `--no-default-features` thuần `ct-runtime`, còn `default = ["mcp"]` được giữ để bảo toàn tương thích `cargo test --workspace` và 14 test `stdio_*.rs`.

## Lệnh Git để Codex re-review delta M8
```bash
git log --stat 998dd74..HEAD
git diff 998dd74..HEAD -- crates/
git diff --check 5b5c84b..HEAD
```
