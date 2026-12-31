# 19 — M10 Test Results & Release Benchmark

Thực thi ngày `2026-12-31` trên branch `refactor/runtime-consolidation` tại commit `b9ef23b` (trước docs commit).

## 1. Final Verification Gate

| Lệnh kiểm tra | Kết quả | Chi tiết |
| --- | --- | --- |
| `cargo fmt --all --check` | **PASS** | 0 diff |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings |
| `cargo check --workspace --all-features` | **PASS** | Toàn bộ 4 crates sạch |
| `cargo test --workspace --all-features` | **PASS** | **178 passed, 0 failed, 3 ignored** (3 explicit benchmarks) |
| `cargo build --workspace --release` | **PASS** | `ct-app`, `ct-context-mcp` |
| `cargo build --no-default-features -p ct-context-mcp --bin ct-runtime --release` | **PASS** | Pure `ct-runtime` binary |
| `scripts/check.sh` | **PASS** | `fmt`, `clippy -D warnings`, `test`, mọi file `.rs` `<= 300` dòng |
| `git diff --check 5b5c84b..HEAD` | **PASS** | 0 whitespace/conflict issues |

## 2. M10-06 Release Benchmark (`cargo test --release -p ct-core --test runtime_m9_sync_corrections -- --ignored --nocapture`)

| Kịch bản replay (Codex rollout JSONL) | Messages (tổng / mới) | Thời gian đo thực tế | Ghi chú |
| --- | --- | ---: | --- |
| **0% duplicate** (initial capture) | 200 / 200 | **15.64 ms** | Ghi 200 message + FTS5 + events |
| **90% duplicate** | 224 / 22 | **4.22 ms** | Skip 202 receipts trong TX |
| **99% duplicate** | 202 / 2 | **2.58 ms** | Skip 200 receipts trong TX |
| **100% duplicate** (idle poll) | 200 / 0 | **2.26 ms** | ~0.11% CPU trên chu kỳ poll 2s |

Kết luận M10-06: Chi phí `batch_inputs.clone()` ở quy mô 200 messages không đáng kể (<0.05 ms so với 2.26 ms tổng I/O + JSONL parse + SQLite receipt check); giữ nguyên đường fallback an toàn, không refactor mạo hiểm khi chưa có bottleneck.

## 3. Hạng mục DEFERRED / NOT VERIFIED (giữ nguyên minh bạch)
- **DEFERRED:** Full 4-crate compile-time MCP stripping (`ct-core`/`ct-app` `--no-default-features`), pure-runtime packaging, các M6 optional backends (`RuntimeEventBus`, `ContextPackageCache`, Graph producer, Test Evidence UI, Git snapshot delta UI).
- **NOT VERIFIED:** Live native provider pilots mới tiêu tốn quota, native build/installer trên macOS/Windows, và live Wayland UI/IME desktop interaction.
