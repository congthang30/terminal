# Báo cáo dọn kiến trúc Legacy & Chuẩn hóa Clean Code (R27)

**Ngày kiểm toán:** 2026-12-31  
**Nguyên tắc:** Không giữ song song hai nguồn sự thật; tập trung permission policy vào một chỗ; MCP giữ mỏng và uỷ quyền cho Shared State Runtime; không xóa historical migrations v1–v8.

## Phân loại toàn bộ thành phần

| Thành phần | Đường dẫn | Phân loại | Ghi chú thực tế |
| --- | --- | --- | --- |
| `SharedContextHost` (tên cũ) | `crates/ct-core/src/context/host.rs` | **REPLACE / REFACTOR** | Đã thay hoàn toàn bằng `SharedStateRuntime`, bổ sung `RuntimeConfig` (hỗ trợ MCP tắt), `health_report`, và đóng managed sessions khi shutdown. Không còn caller `SharedContextHost` trong toàn repo. |
| `ContextWorker` | `crates/ct-core/src/context/worker.rs` | **REUSE** | Tái sử dụng làm worker nối tiếp per-workspace thuộc sở hữu duy nhất của `SharedStateRuntime`. |
| `ContextStore` | `crates/ct-core/src/context/store.rs` | **REUSE / REFACTOR** | Giữ làm SQLite canonical store duy nhất (WAL + `temp_store=MEMORY` + 16 MiB cache + `synchronous=FULL`), mở rộng schema additive tới v9. |
| `WorkspaceRegistry` | `crates/ct-core/src/context/registry.rs` | **KEEP** | Giữ ID ổn định & relink an toàn. |
| `search_norm.rs` | `crates/ct-core/src/context/search_norm.rs` | **REUSE** | Dùng chung cho cả R10 `entry_fts` và R14/R15 `conversation_message_fts` (không nhân bản bộ fold tiếng Việt). |
| `safety.rs` | `crates/ct-core/src/context/safety.rs` | **REUSE** | Dùng chung kiểm tra secret cho cả R7–R10 entries, R14 conversation capture, và R16 runtime events. |
| `can_read_conversation_scope` & `load_reader_scope` | `shared_runtime/conversations/retrieval*.rs` | **MERGE** | Hợp nhất kiểm tra quyền đọc conversation và context graph node về duy nhất một implementation; đã xóa `load_graph_reader_scope`, `visibility_str`, `parse_scope` trùng lặp trong `graph/`. |
| `ct-context-mcp` MCP tools | `crates/ct-context-mcp/src/tools*.rs` | **REFACTOR** | Mỏng hóa; mọi logic nghiệp vụ và quyền nằm trong `ct-core::shared_runtime`; bổ sung `tools_runtime.rs` và `--runtime-capture`/`--runtime-deliver` không phụ thuộc MCP. |
| Legacy R7–R10 entries, grants, claims, handoff | `crates/ct-core/src/context/store_*.rs` | **KEEP (compat)** | Giữ để đảm bảo tương thích ngược dữ liệu lịch sử v1–v5 và hợp đồng MCP 7-tool đã kiểm chứng ở R10.2. |
| Migrations v1–v8 | `crates/ct-core/src/context/schema_ddl*.rs` | **KEEP** | Giữ nguyên theo yêu cầu tương thích nâng cấp dữ liệu hiện hữu của người dùng; bổ sung additive v9 (`schema_ddl_v9.rs`). |
| Native PTY / Terminal View | `crates/ct-core/src/pty/`, `crates/ct-terminal-view/` | **KEEP** | Giữ nguyên hoàn toàn đường render GPUI & IME tiếng Việt, zero regression. |
| `TODO` / `FIXME` / `HACK` / `XXX` | Toàn bộ `crates/` | **VERIFIED CLEAN** | `0` kết quả trên toàn bộ workspace Rust. |

## So sánh Dependencies (Trước vs Sau R11–R29)

- **Số crate dependency bên thứ ba mới thêm vào `Cargo.toml`:** **`0`** (tái sử dụng hoàn toàn `rusqlite`, `serde`, `serde_json`, `sha2`, `getrandom`, `unicode-normalization`, `thiserror`, `tracing`, `gpui`, `alacritty_terminal`, `portable-pty`, `libc`, `sysinfo`, `dirs`, `toml`, `tempfile`).
- Không thêm Redis, PostgreSQL, Elasticsearch, Neo4j, Tokio, ONNX hay embedding server.

## So sánh Kiến trúc Trước và Sau

- **Trước (R7–R10):** `SharedContextHost` thiên về MCP bootstrap + thread documents (`entry`); chưa có conversation/message model, chưa có event store, chưa có context graph, chưa có bilingual resolver/compiler, chưa thể vận hành đầy đủ khi MCP bị tắt.
- **Sau (R11–R29):** `SharedStateRuntime` là trung tâm độc lập với MCP; SQLite v9 là nguồn chuẩn duy nhất (identity, sessions, conversations, message revisions, FTS5, durable events, checkpoints, failed events, context graph, deliveries, acknowledgements, test evidence); MCP chỉ là optional adapter mỏng; `.ct-context/` là derived projection an toàn; UI tích hợp bảng `Runtime` không làm rerender các terminal panes.
