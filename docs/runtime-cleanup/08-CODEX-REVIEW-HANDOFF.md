# 08 — BÁO CÁO BÀN GIAO INDEPENDENT CODE REVIEW CHO CODEX

> **Trạng thái:** Hoàn tất triển khai M0–M7, sẵn sàng cho Independent Code Review của Codex. Không tự tuyên bố production-ready trước khi qua review độc lập.

---

## 1. Baseline Commit
- `5b5c84b` (`fix(sync): read full Codex 0.179 session_meta lines over 8KB for cwd matching`)

## 2. Final Commit
- Commit code cuối (M7): `7750aee`
- Commit tài liệu bàn giao & cập nhật `PLAN.md`: commit cuối cùng trên nhánh `refactor/runtime-consolidation` (xem `git log -1` sau commit docs này).

## 3. Branch Name
- `refactor/runtime-consolidation` (tách trực tiếp từ `5b5c84b`, không push remote).

## 4. Danh Sách Toàn Bộ Commit

| Thứ tự | Commit | Milestone | Nội dung |
|---|---|---|---|
| 1 | `0f73da8` | M0 | `chore(m0): validate audit findings, add cleanup docs and baseline tests` |
| 2 | `a0fef6e` | M1 | `refactor(m1): remove dead UI/terminal/MCP code, gate PtyManager, archive spikes` |
| 3 | `ef8040d` | M2 | `fix(m2): guard IPC/pairing/managed auth when MCP OFF and decouple runtime agent registration` |
| 4 | `069e643` | M3 | `feat(m3): split ct-runtime binary, prefer ct-runtime with fallback, update packaging` |
| 5 | `9ed22bc` | M4 | `feat(m4): redesign Shared Context UI to Runtime-first with Inspector selector, Conversation Index, and wired Delivery Budget` |
| 6 | `74b4c80` | M5 | `feat(m5): distinguish native provider instances, track restored sessions, wire orphan cleanup and batch capture` |
| 7 | `553d1ea` | M6 | `docs(m6): record backend consolidation decisions and verify wired maintenance/batch/index APIs` |
| 8 | `7750aee` | M7 | `feat(m7): add optional mcp feature flag and harden MCP runtime tool identity binding` |
| 9 | HEAD | Docs | `docs(handoff): finalize PLAN.md and Codex independent review handoff report` |

## 5. Toàn Bộ Task M0–M7 và Trạng Thái

| Task ID | Hạng mục | Ưu tiên | Trạng thái | Commit |
|---|---|---|---|---|
| `M0-01` | Kiểm chứng audit, lập bộ docs `docs/runtime-cleanup/`, thêm baseline regression tests | P0 | **DONE** | `0f73da8` |
| `M1-01` | Gỡ `force_dom_renderer` UI & restart notice, giữ deserialize TOML cũ | P1 | **DONE** | `a0fef6e` |
| `M1-02` | Gỡ `focus_terminal()`, `TerminalPaneView::pane_id()`, `on_focus`, `on_status_changed`, `apply_pending_resize(force)`, thu hẹp public visibility `ct-terminal-view` | P1 | **DONE** | `a0fef6e` |
| `M1-03` | Gỡ `AdapterSession::is_bound()` và dependency `thiserror` dư trong `ct-context-mcp` | P2 | **DONE** | `a0fef6e` |
| `M1-04` | Chuyển `PtyManager` sang `#[cfg(test)]` (giữ nguyên toàn bộ PTY tests) | P2 | **DONE** | `a0fef6e` |
| `M1-05` | Archive `spikes/gpui/` & `spikes/context/` (55 files), bảo toàn `docs/shared-context/SPIKE-R7.0-RESULTS.md` | P2 | **DONE** | `a0fef6e` |
| `M2-01` | Guard `ensure_ipc_started()`, `open_pairing_window()`, `register_managed_pane_authorized()` khi MCP OFF; cleanup pairing/connections khi tắt MCP | P0 | **DONE** | `ef8040d` |
| `M2-02` | Tách `register_runtime_agent()` khỏi managed MCP registration; mặc định MCP OFF + lưu `mcpEnabled` vào `SavedContextState`; dừng poll pairing/connections khi MCP OFF | P0 | **DONE** | `ef8040d` |
| `M3-01` | Tách binary `ct-runtime` dùng chung CLI với fallback `ct-context-mcp`; app ưu tiên `ct-runtime` | P1 | **DONE** | `069e643` |
| `M3-02` | Cập nhật packaging Linux tarball/DEB/RPM/Arch, macOS, Windows & CI | P1 | **DONE** | `069e643` |
| `M4-01` | Tái cấu trúc `9 · Agents → Shared Context` sang Runtime-first (`Conversations` mặc định, `Context Inspector` có Agent selector, `Sync & Health` có `Rebuild Conversation Index` + Delivery Budget nối `--budget`, `Advanced` chứa MCP/Documents/Manual Share/Handoff/Export) | P1 | **DONE** | `9ed22bc` |
| `M5-01` | Phân biệt nhiều instance native (`Agy 01`/`02`, `Codex 01`/`02`), nối `track_runtime_session()` cho pane mới & restore, nối `cleanup_orphan_sessions()` & `expire_stale_file_claims()` vào `enable_workspace()`, nối batch capture có fallback | P1 | **DONE** | `74b4c80` |
| `M6-01` | Khóa ma trận quyết định toàn bộ 21 nhóm backend unwired/optional/duplication (`WIRE` / `KEEP OPTIONAL` / `KEEP COMPAT`) | P2 | **DONE** | `553d1ea` |
| `M7-01` | Thêm Cargo feature `mcp` (default gồm `mcp` cho tương thích, `--no-default-features` chỉ build `ct-runtime`); khóa P0 identity binding trên `tools_runtime.rs` theo grant đã xác thực | P0/P1 | **DONE** | `7750aee` |

## 6. File Đã Thêm, Sửa, Xóa
- **Tổng diff `5b5c84b..7750aee`:** `123 files changed, 2,245 insertions(+), 17,010 deletions(-)`.
- **Thêm mới:**
  - `crates/ct-context-mcp/src/bin/ct-runtime.rs`
  - `crates/ct-app/src/views/context_advanced_render.rs`
  - `crates/ct-core/src/shared_runtime/session_sync_fs.rs`
  - `crates/ct-core/tests/runtime_cleanup_baseline.rs`
  - `crates/ct-core/tests/runtime_mcp_lifecycle.rs`
  - `crates/ct-core/tests/runtime_session_sync_m5.rs`
  - `crates/ct-context-mcp/tests/runtime_binary_parity.rs`
  - `crates/ct-context-mcp/tests/runtime_tools_security.rs`
  - `docs/runtime-cleanup/00..08*.md`
  - `docs/shared-context/SPIKE-R7.0-RESULTS.md` (rename từ `spikes/context/RESULTS.md`)
- **Xóa / Archive:** Toàn bộ 54 file còn lại trong `spikes/gpui/` và `spikes/context/`.

## 7. LOC Trước và Sau

| Crate | `src/` Trước (`5b5c84b`) | `src/` Sau (`7750aee`) | `tests/` Trước | `tests/` Sau |
|---|---:|---:|---:|---:|
| `ct-app` | 80 files (17,567 LOC) | 81 files (17,986 LOC) | 0 (0) | 0 (0) |
| `ct-terminal-view` | 13 files (2,356 LOC) | 13 files (2,331 LOC) | 0 (0) | 0 (0) |
| `ct-core` | 152 files (27,348 LOC) | 153 files (27,518 LOC) | 30 (6,711) | 33 (7,197) |
| `ct-context-mcp` | 15 files (2,495 LOC) | 16 files (2,524 LOC) | 15 (3,331) | 17 (3,552) |
| `spikes/` | 55 files (~16,400 LOC) | **0 files (0 LOC)** | — | — |

## 8. Dependency Trước và Sau
- **Zero dependency mới được thêm vào workspace.**
- **Đã gỡ:** `thiserror.workspace = true` khỏi `crates/ct-context-mcp/Cargo.toml` (dư thừa; `ct-core` vẫn giữ).
- Toàn bộ 21 workspace dependency còn lại đều có consumer thực tế.

## 9. Dead Code Đã Loại
- `render_renderer_card` (`force_dom_renderer` UI toggle) & `needs_restart` notice trong `menu_general.rs` / `menu_actions.rs` (giữ field serde TOML).
- `TerminalPaneView::focus_terminal()`, `TerminalPaneView::pane_id()`, `PaneEventCallback`, `TerminalPaneCallbacks::on_focus`, `on_status_changed`, tham số `force: bool` của `apply_pending_resize()`.
- Thu hẹp `canvas`, `input_encode`, `links`, `session`, `snapshot` trong `ct-terminal-view/src/lib.rs` thành private `mod`.
- `AdapterSession::is_bound()` trong `ct-context-mcp/src/tools.rs`.
- `PtyManager` chuyển sang `#[cfg(test)]` trong `ct-core/src/pty/mod.rs`.

## 10. Legacy Code Đã Loại Hoặc Cô Lập
- Archived toàn bộ `spikes/gpui/` & `spikes/context/` (giữ `docs/shared-context/SPIKE-R7.0-RESULTS.md`).
- Cô lập toàn bộ MCP server, pairing, grants, legacy R9 hook CLI dưới feature `mcp` trong `ct-context-mcp` và dưới tab `Advanced` trong `9 · Agents → Shared Context`.
- Ẩn hoàn toàn Thread RO badge trên `pane_tile.rs` khi MCP OFF.

## 11. Backend Đã Nối Vào Production
- `expire_stale_file_claims()` → nối vào `SharedStateRuntime::enable_workspace()`.
- `cleanup_orphan_sessions()` → nối vào `SharedStateRuntime::enable_workspace()`.
- `capture_conversation_messages_batch()` → nối vào `session_sync_commit.rs` (có fallback per-message an toàn khi gặp duplicate/secret).
- `rebuild_conversation_search_index()` → nối vào nút `Rebuild Conversation Index` trong `Sync & Health`.
- `track_runtime_session()` → nối cho cả pane mới (`app_context.rs`) và pane restore (`app_context_restore.rs`), hoạt động độc lập với MCP.
- `verify_active_grant_instance()` → nối vào toàn bộ 9 runtime handlers trong `tools_runtime.rs`.

## 12. Backend Còn Optional và Lý Do
Xem bảng chi tiết 21 hạng mục tại `docs/runtime-cleanup/06-REMOVED-COMPONENTS.md` (Context Graph writers, `RuntimeEventBus`, `ContextPackageCache`, `runtime_checkpoint`, `test_evidence`, `fork/reject/resume`, `backup_to`/`restore_verified_backup`, v.v. — giữ để bảo toàn khả năng mở rộng và dữ liệu lịch sử mà không tạo nút UI thừa).

## 13. UI Trước và Sau
- **Trước:** Mặc định `Timeline` (Threads/Entries) với thanh công cụ lẫn `Share Selection`, `Git Snapshot`, `L1 Summary`, `Rebuild Index` (chỉ rebuild Entry FTS), `Export MD`; Inspector tự lấy `agents.first()`; Delivery Budget không nối CLI; hiển thị `Thread: ... · RO` badge.
- **Sau:** Mặc định `Conversations` → `Context Inspector` (có selector `Inspect as agent`, không tự lấy `agents.first()`) → `Sync & Health` (trạng thái sync thực `last_sync_ms`/`last_sync_error`, `Rebuild Conversation Index`, `Delivery Budget` lưu session TOML và truyền `--budget`) → `Advanced` (`MCP Adapter & Pairing`, `Shared Documents`, `Manual Share`, `Agent Handoff`, `Export & Projections`). Toolbar thay đổi theo panel.

## 14. Architecture Trước và Sau
- **Trước:** `ct-context-mcp` kiêm Runtime CLI; `ct-app` gắn chặt `register_managed_pane` (`?`) trước `register_runtime_agent` và poll pairing khi MCP OFF.
- **Sau:** Runtime-first (`ct-app` + `ct-core::shared_runtime` + `ct-runtime`), MCP optional bằng Cargo feature `mcp` + runtime toggle mặc định OFF (persisted), giữ fallback `ct-context-mcp` cho tương thích ngược.

## 15. Database Schema và Compatibility
- **Schema SQLite v9 giữ nguyên 100%, toàn bộ migrations v1–v9 bảo toàn nguyên vẹn.**
- Không `DROP TABLE`, không xóa dữ liệu lịch sử, không destructive migration.
- `config.toml` cũ có `forceDomRenderer` và `sessions/*.toml` cũ thiếu `mcpEnabled`/`deliveryBudget` đều deserialize an toàn.

## 16. MCP ON/OFF Behavior
- **Mặc định mới:** `RuntimeConfig::default().mcp_enabled == false`, `SavedContextState::mcp_enabled == false`.
- **Khi MCP OFF:** `ensure_ipc_started()`, `open_pairing_window()`, và `register_managed_pane_authorized()` đều trả `ContextError::denied` và KHÔNG khởi động socket IPC; app không poll `list_pending_pairs`/`list_connections`/`is_pairing_window_open`; `register_runtime_agent()` và `session_sync` chạy bình thường.
- **Khi chuyển MCP ON → OFF:** Đóng pairing window, thu hồi live connections của workspace đang bật, dừng IPC server sạch sẽ.

## 17. Security và Permission Changes
- **P0 (`tools_runtime.rs`):** Loại bỏ hoàn toàn chọn identity qua `args["instance_id"]` tùy ý, `display_name` hoặc `agents.first()`. Mọi tool runtime MCP hiện xác thực qua `ContextStore::verify_active_grant_instance(&grant_id, &actor)` (kiểm tra workspace enabled, grant tồn tại, khớp principal/connection, `policy_epoch`, chưa revoke, chưa expire). Cố tình truyền `instance_id` khác bị từ chối với `DENIED`.
- **P0 (`host.rs`/`host_pairing.rs`/`host_managed.rs`):** Fail-closed khi MCP OFF, không bao giờ vô tình mở UDS IPC.

## 18. Kết Quả Từng Test Suite
- `cargo fmt --all --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS**
- `cargo check --workspace --all-features`: **PASS**
- `cargo test --workspace --all-features`: **PASS** (100% unit + integration tests xanh, gồm 9 regression tests mới: `runtime_cleanup_baseline`, `runtime_mcp_lifecycle`, `runtime_binary_parity`, `runtime_session_sync_m5`, `runtime_tools_security`, và unit tests `ct-app`).
- `cargo build --workspace --release`: **PASS**
- `cargo build --no-default-features -p ct-context-mcp --bin ct-runtime --release`: **PASS** (chứng minh build không cần MCP hoàn chỉnh).
- `scripts/check.sh`: **PASS** (mọi file Rust `<= 300` dòng).

## 19. Benchmark Trước và Sau
- Các benchmark mở rộng (`benchmark_search_10k_corpus`, `runtime_benchmarks`) được giữ nguyên ở chế độ `ignored` (đã xác minh ở R26: `100k` Exact P95 `0.08 ms`, FTS5 P95 `4.13 ms`, Compile P95 `5.59 ms`). Chưa chạy lại full 100k benchmark trong đợt cleanup này.

## 20. Những Phần Chưa Hoàn Thành / NOT VERIFIED
- **macOS & Windows installers:** Đã cập nhật `build-macos.sh`, `build-windows.ps1`, `ct-terminal.iss`, nhưng **NOT VERIFIED** runtime trên macOS/Windows (môi trường hiện tại là Linux Fedora).
- **Live Native Provider Pilots (tốn quota):** **NOT VERIFIED** theo đúng giới hạn ủy quyền (không tiêu tốn quota provider). Toàn bộ parser/sync/delivery/multi-instance được kiểm chứng bằng fixture và multi-process CLI/SQLite tests.
- **Live Wayland Interactive UI & Vietnamese IME (`ibus-unikey`):** Cần kiểm chứng thủ công trên desktop session.

## 21. Remaining Risks
- Khi hai pane cùng provider chạy đồng thời và provider không gắn pane ID vào file native session, hệ thống tạo instance riêng theo hash native session (`Agy 01`/`Agy 02`) thay vì đoán theo tên; điều này an toàn (zero misattribution) nhưng không tự gán 1:1 ngược về `pane_id` khi có `>= 2` pane unverified cùng provider.
- Các packaging script Linux/macOS/Windows hiện vẫn build `ct-context-mcp` cùng `ct-runtime` để bảo toàn tương thích nâng cấp; nếu sau này muốn phân phối gói pure-runtime không có `ct-context-mcp`, cần thêm tùy chọn flag ở build script.

## 22. Danh Sách Các Vị Trí Codex Cần Review Kỹ
1. `crates/ct-core/src/context/{host,host_health,host_managed,host_pairing,host_sessions}.rs` — M2 MCP OFF guards, cleanup, và `track_runtime_session`.
2. `crates/ct-core/src/context/store_grants_row.rs` + `crates/ct-context-mcp/src/tools_runtime.rs` — M7 P0 identity binding & revocation enforcement.
3. `crates/ct-app/src/{app_context,app_context_launch,app_context_restore}.rs` — Tách runtime registration khỏi MCP, `ct-runtime` discovery + fallback, `--budget` wiring, restore lifecycle.
4. `crates/ct-core/src/shared_runtime/{session_sync_commit,session_sync_fs}.rs` — Multi-instance attribution (`resolve_sync_identity`) và batch capture fallback.
5. `crates/ct-app/src/views/{context_render,context_advanced_render,context_runtime_render,context_runtime_actions,context_actions_sync}.rs` — Runtime-first UI, Inspector agent selector, sync error surfacing, Conversation Index vs Entry Index.
6. `crates/ct-context-mcp/{Cargo.toml,src/lib.rs,src/bin/ct-runtime.rs}` — Feature flag `mcp` và binary split.

## 23. Lệnh Git Diff Để Codex Review Toàn Bộ Thay Đổi
```bash
git log --stat 5b5c84b..HEAD
git diff --stat 5b5c84b..HEAD
git diff 5b5c84b..HEAD -- crates/ scripts/ packaging/ Cargo.toml
```
