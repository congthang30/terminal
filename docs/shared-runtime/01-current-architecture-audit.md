# Kiểm toán kiến trúc hiện tại

**Ngày kiểm toán:** 2026-12-31  
**Phạm vi:** source tại `HEAD 7f79e5e` cộng working tree hiện tại; không sửa implementation.  
**Kết quả tổng quát:** Shared Context đã là một tích hợp local SQLite + MCP chạy được qua các test production-path. Tuy vậy, đây là hệ thống chia sẻ tài liệu theo thread, chưa phải hệ thống đồng bộ toàn bộ hội thoại. Mục tiêu truy xuất nguyên văn mọi lượt chat chưa được đáp ứng.

## Phương pháp và phạm vi bằng chứng

- Đọc toàn bộ `PLAN.md`, `docs/CODING_RULES.md`, manifest workspace và manifest từng crate.
- Kiểm kê source bằng `rg --files`; lần theo caller từ `CtTerminalApp` → `ContextPanelView` / `SharedContextHost` → `ContextWorker` / `ContextStore` và từ `ct-context-mcp` → cùng các service trong `ct-core`.
- Đọc migration, DDL, policy, search, hook ingestion, Git evidence, handoff, IPC và các test R10.2 liên quan.
- Đối chiếu `docs/shared-context/R10.2-ACCEPTANCE-AUDIT.md`, backlog và provider setup với HEAD hiện tại. Audit R10.2 được viết cho baseline `a935ee5`, còn HEAD hiện tại đã có các commit khắc phục sau đó; do đó không lấy trạng thái TODO trong backlog làm bằng chứng rằng code hiện tại thiếu tính năng.
- Baseline đầu tiên dừng tại regression test MCP protocol do hai file working-tree thay đổi. Theo quyết định của người dùng, đã đồng bộ negotiation và regression tests trong commit `b66d764`; full `scripts/check.sh` sau đó PASS với target trong `/tmp`. Sandbox không thể bind Unix socket (`EPERM`), nên check được chạy với quyền socket cục bộ.
- Phase Zero chỉ chạy `--version` và `--help` của CLI đã cài. R11 Native Provider Spike tiếp theo dùng Agy/Codex CLI thật với dữ liệu tổng hợp; xem `05-native-provider-spike.md`. Không có cấu hình toàn cục nào được ghi thành công.

## Kiến trúc đang chạy

```mermaid
flowchart TD
  UI[ct-app: GPUI entities] -->|background executor| Host[SharedContextHost]
  Host --> Worker[ContextWorker: bounded std mpsc]
  Worker --> Store[ContextStore: rusqlite]
  MCP[ct-context-mcp: stdio JSON-RPC] -->|bootstrap UDS + worker| Host
  MCP --> Store
  Store --> DB[(SQLite theo workspace)]
  Store --> FTS[FTS5 projection]
  Store --> Evidence[Git snapshots / claims / handoff]
  CLI[Native AI CLI] <-->|MCP tools; pairing/managed bind| MCP
  UI -->|manual share / grants / inspection| Store
```

`crates/ct-app/src/app_context.rs::make_context_host` tạo host; `app.rs` giữ `Arc<SharedContextHost>`. `SharedContextHost::workspace_worker` tạo một worker cho workspace. Worker dùng `std::sync::mpsc::sync_channel`, capacity 64 và giới hạn 2 MiB queued estimate (`context/worker.rs`). UI gọi service trong `cx.background_executor()`; PTY input/output không đi qua Shared Context.

MCP adapter là binary độc lập `crates/ct-context-mcp/src/main.rs`; `server.rs` xử lý JSON-RPC stdio, `tools.rs`/`tools_collab.rs` dispatch qua adapter session, còn nghiệp vụ và ACL ở `ct-core`. IPC bootstrap dùng Unix domain socket cục bộ trong `context/bootstrap_ipc.rs`, discovery registry trong `bootstrap_discovery.rs`, và kiểm tra peer/process trong `pty/platform_ipc.rs` cùng bootstrap modules. Đây không phải daemon riêng; socket sống theo host của app và được bật khi workspace bật Shared Context.

## Identity và persistence thực tế

- ID opaque có kiểu trong `context/identity.rs`: workspace, pane generation, connection, conversation key, grant, thread, entry và store epoch.
- Pane managed được đăng ký qua `SharedContextHost::register_managed_pane*`; MCP connection có thể bind theo managed launch hoặc ghép thủ công bằng fingerprint. Binding không dựa riêng vào display name.
- SQLite schema hiện tại là **v5**, được khai báo trong `context/schema.rs` và DDL `schema_ddl.rs`; upgrade dùng transaction `Immediate` và `PRAGMA user_version`. App được phép migrate; adapter mở với `allow_migrate=false`.
- Canonical records hiện gồm workspace, thread, grant, entry/version, link, receipt, change notice, Git evidence, file claim, task/handoff, FTS5 projection, summary cache và auto-publish policy. `entry` lưu nội dung tài liệu chia sẻ; schema không có bảng `conversation`, `message`, `message_revision`, `session` hay event store tổng quát.
- SQLite bật foreign keys, WAL và busy timeout; bundled SQLite được kiểm tra tối thiểu 3.51.3. Có quota, private file modes, backup/restore, integrity verification và quarantine code.
- FTS5 và summary cache là dữ liệu suy diễn. `search_norm.rs` bảo toàn NFC và hỗ trợ fold dấu tiếng Việt; summary là template/deterministic, không gọi model.

## Luồng dữ liệu và giới hạn nội dung

1. Người dùng chọn/chia sẻ một phần nội dung hoặc agent gọi `context_publish` theo quyền hiện hành.
2. `ContextStore::publish` kiểm tra actor, grant, audience, freshness, secret filter, dependency và idempotency rồi commit entry/revision.
3. `context_search` trả metadata có giới hạn; `context_read` đọc body của reference được phép; `context_publish` thêm entry. Tool handoff/claim là phần cộng tác tùy chọn.
4. Hooks Codex/Claude/Gemini có evaluator Level 3 và đường commit qua CLI, chỉ bật khi có consent/grant; Agy bị khóa UNSUPPORTED. Hooks chưa chứng minh tương thích trong native interactive pilot.

Không có capture engine tổng quát ghi mỗi user prompt và final answer vào bảng message. Manual Share phải do người dùng chọn; MCP publish phụ thuộc model gọi tool; Level 3 chỉ là hook-specific, disabled by default và không phải capture stream đầy đủ. Do đó yêu cầu truy vấn “đọc lại 10 tin nhắn”, “tao vừa hỏi gì”, giữ thứ tự/raw timestamp cho mọi lượt và resume nguyên hội thoại chưa có nền tảng dữ liệu.

## Provider và native TUI

Provider setup có lệnh MCP thủ công, và launcher có thể mở managed pane. Không có adapter API thống nhất với capability negotiation toàn diện; CLI-specific hook evaluator không đồng nghĩa native event stream. `docs/shared-context/PROVIDER-SETUP.md` ghi rõ native interactive pilot `NOT VERIFIED`.

Trên host này: Codex CLI `0.179.0`, Claude Code `2.1.348`, Agy `1.6.7`; `gemini` không có trong PATH. Agy và Codex đã được gọi trong R11 spike, nhưng chưa có provider nào chứng minh full conversation capture hoặc sync. Agy Level 3 hiện `UNSUPPORTED`; Codex MCP tool call bị approval gate trong exec mode. Native CLI vẫn chạy trong PTY; không có bằng chứng adapter tự bơm phím vào TUI.

## Đối chiếu objective và các khoảng trống quan trọng

| Mục tiêu | Thực trạng từ source | Đánh giá |
| --- | --- | --- |
| Native terminal giữ nguyên | `ct-terminal-view` giữ Alacritty + portable-pty; MCP riêng | Đã có cấu trúc phù hợp |
| Nhiều agent/session có identity riêng | Pane generation, connection, provider, conversation proof và grant | Có ở mức binding; chưa có registry phiên hội thoại toàn diện |
| Full conversation sync, giữ nguyên message/order/time | Chỉ lưu entry chia sẻ; không có raw message/session schema và capture stream | Chưa đáp ứng |
| Retrieval tự nhiên qua MCP | Search/read theo tool schema; tool description hướng dẫn model xử lý ambiguity | Có retrieval tài liệu; không bảo đảm model luôn gọi tool và không tự hiểu mọi câu hỏi |
| Context graph nhiều node/edge | `link` giữa entry với relation `depends/history/supersedes`, task/evidence riêng | Graph giới hạn, chưa có model node/edge tổng quát |
| Durable event store + bus | `change_notice`/revision là cursor để polling; không có event log tổng quát hay realtime bus | Chưa có; hiện có 2s refresh poll |
| Workspace isolation/ACL | Workspace DB riêng, grant/scope/audience và test production path | Có trong app policy; không tạo OS boundary chống process cùng UID |
| Multi-agent conflict coordination | Task handoff, lease/fencing và advisory file claims | Có ở mức advisory; không khóa file system writes |
| Performance target suite | Có FTS 10k benchmark/test; không có matrix 1k–1M × 2–16 agents cùng P50/P95/P99/memory | Chưa đủ dữ liệu cho target đầy đủ |
| Migration từ R7–R10 | Schema v1–v5 transaction và tests; context DB riêng | Có migration nội bộ; không có raw-conversation database migration vì loại dữ liệu đó chưa tồn tại |

## Baseline và release gate

- `cargo fmt --all --check`: qua trong `scripts/check.sh`.
- `cargo clippy --workspace --all-targets -- -D warnings`: qua.
- Lần baseline đầu tiên xác nhận conflict giữa fallback và expectation cũ. Sau khi người dùng chọn fallback, `server.rs`, `stdio_protocol_consistency.rs`, `stdio_security.rs` được đồng bộ và commit `b66d764`; full suite chạy xanh: 134 passed, 0 failed, 1 ignored.
- Sandbox không thể bind UDS (`EPERM`); cùng check được chạy với quyền socket cục bộ và PASS.
- Release build chưa được chạy trong Phase Zero; không ghi nhận benchmark mới. Các số R10.x cũ chỉ là lịch sử tài liệu, không phải kết quả chạy lại.

## Phân loại kiến trúc ban đầu

Xem [02-component-inventory.md](02-component-inventory.md) để biết KEEP/REUSE/REFACTOR/MERGE/REPLACE/DEPRECATE/REMOVE theo module và bằng chứng. Kết luận định hướng: giữ terminal/SQLite/host/MCP; tái sử dụng policy, evidence, handoff, FTS; refactor mô hình để thêm session/message capture, richer graph và event/revision delivery trước khi claim hoàn thành full conversation sync. MCP commit `b66d764` giữ nguyên security checks và thêm negotiation fallback cho unsupported string version.
