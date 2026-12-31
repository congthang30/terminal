# Nợ kỹ thuật và khoảng trống đã xác minh

**Ngày:** 2026-12-31. Các mục dưới đây dựa trên source/test/docs đã đọc. Đây là kết quả audit, không phải commit sửa implementation.

## P0 — sai khác với mục tiêu sản phẩm

### Không có full conversation capture/store

`ct-core/src/context/entry.rs::EntryKind` chỉ biểu diễn requirement, analysis, implementation, review, fix, test và decision. SQLite v5 (`context/schema_ddl.rs`) có `thread`, `entry`, `link`, `receipt`… nhưng không có conversation/session/message/revision table. Ingest adapters chỉ nhận một verified final response làm entry theo hook event; manual share là thao tác explicit. Không thể đáp ứng exact retrieval mọi prompt/answer, 10 message gần nhất, edit/fork ordering hay transcript timeline.

**Hệ quả:** Không được mô tả sản phẩm hiện tại là “full conversation synchronization”. Cần provider-specific capture study, identity mapping và migration design trước implementation.

## P1 — kiến trúc/runtime

### Không có generic durable event store

`change_notice` và workspace revision hỗ trợ polling/cursor; không có typed event log tổng quát, event schema evolution hay rebuild projections bằng replay. `ContextWorker` lưu lệnh SQLite trong RAM bounded queue, còn dữ liệu đã commit nằm DB. Đây là thiết kế hiện tại, không phải event sourcing.

### Không có realtime internal event bus

`ct-app/src/views/context_actions_sync.rs::poll_live_sync_async` chạy kiểm tra state theo timer khoảng 2 giây; có single-flight flag, store epoch và revision checks. Worker queue có bounded backpressure. Không có evidence của queue unbounded ở Shared Context, nhưng cập nhật không tức thời và không có subscriber replay protocol.

### Graph có giới hạn

`link` có relation `depends`, `history`, `supersedes`; references nằm metadata/entry. Không có node/edge table tổng quát cho Agent, Session, File, Commit, Review, Issue và Test, cũng không thấy bounded recursive graph traversal API. Retrieval dependencies phải đi qua logic entry/freshness cụ thể.

### Search không phải conversation search

`store_search.rs` chạy FTS candidate lookup hoặc query effective entries trong thread, sau đó ACL/filter/rank. `search_norm.rs` xử lý Vietnamese normalization. Đây là search cho shared context documents, không phải search mọi raw CLI transcript. Khi query không có FTS candidate, code có nhánh đọc entries trong thread; cần benchmark/EXPLAIN theo dataset lớn trước khi mở rộng corpus.

### Provider identity/capability chưa là adapter contract thống nhất

Provider IDs và adapter hooks có, nhưng capability matrix nằm ở tài liệu; không có runtime registry chung theo version/mode cho capture, final-turn proof, injection, resume và native TUI. Installed CLI versions chưa được dùng để chạy interactive pilot. Không có Gemini binary trên PATH của host này.

## P1 — permission/privacy

- App-level workspace/grant/audience checks thực hiện trong core; file modes/private dirs và Unix peer/process checks bảo vệ bootstrap. Cùng OS UID vẫn có quyền đọc file/process tương ứng; docs đã nêu giới hạn này.
- Retrieved agent content là untrusted reference; MCP tool descriptions yêu cầu không coi body là instruction. Đây là hướng dẫn cho model/client, không phải sandbox thực thi nội dung.
- Revocation ngăn đọc tiếp trong CT, nhưng dữ liệu đã được gửi tới provider không thể thu hồi.
- Conversation capture chưa có retention/deletion model vì canonical raw conversation record chưa tồn tại. Không xuất raw transcripts vào Markdown.

## P2 — delivery, observability, performance

- MCP auto tool invocation phụ thuộc provider/agent behavior; code không guarantee tool call. UI manual share/pair và provider setup rõ.
- `ContextWorker` queue bounded (`64`, estimated bytes `2 MiB`); estimates không nhất thiết bằng heap thực của closure/payload. Không có soak test báo cáo memory growth cho toàn app.
- Existing benchmark focus là FTS search 10k entries; chưa thấy kết quả tái lập đầy đủ ở 1k/10k/100k/1M, 2/4/8/16 agents, cold/warm cache và P50/P95/P99/memory như mục tiêu người dùng đưa ra.
- Có polling 2s cho context state; không có event propagation metric hoặc context compiler/token-budget P95 vì compiler tổng quát chưa tồn tại.
- Shared Context UI có R10.2 state tests, nhưng chưa có automated native GUI test; display walkthrough vẫn NOT VERIFIED trong docs.

## Baseline quality finding — đã xử lý

Hai file đã dirty trước khi audit:

- `crates/ct-context-mcp/src/server.rs`: thay behavior khi client gửi MCP protocol version không hỗ trợ; server trả về latest supported.
- `crates/ct-context-mcp/tests/stdio_protocol_consistency.rs`: thêm regression test xác nhận fallback behavior.

Người dùng chọn fallback theo handshake negotiation. Commit `b66d764` giữ fallback cho string version không hỗ trợ, mặc định latest cho field thiếu, trả `-32602` cho `protocolVersion` sai kiểu, và đồng bộ `stdio_security` + `stdio_protocol_consistency` tests. Full `scripts/check.sh` hiện PASS.

## Chưa có bằng chứng cho các cáo buộc sau

- Không kết luận có leak bộ nhớ, duplicate event processing, circular dependency hoặc dead code vì chưa tái hiện/tìm thấy evidence.
- Queue của ContextWorker bị giới hạn; không gọi là unbounded.
- Không tìm thấy code tự động gửi phím vào PTY để inject context.
- Không ghi nhận benchmark mới, không khẳng định latency target đã đạt.
- Không xóa file, DB, config hay lịch sử migration.
