# ADR và phản biện V2

Mọi ADR sau có trạng thái **Proposed**. Không thay Decisions (locked).

|ADR và context|Options considered|Decision và rationale|Hệ quả, phương án loại và điều kiện xem lại|
|---|---|---|---|
|01 Native TUI và không copy|Scrape, ACP, headless, MCP|Pull MCP + explicit publish giữ TUI|Phụ thuộc host gọi tool. ACP chỉ trở lại nếu user muốn client điều khiển phiên riêng|
|02 Hai agent cùng thư mục|cwd, PID, launcher, binding|Connection scoped grant + proof riêng cho conversation, fail closed|Phải pair lại khi không chắc. Chỉ giảm thao tác nếu vendor cung cấp identity đáng tin|
|03 Cần lịch sử nhất quán|Markdown, JSON, SQLite chung/riêng|SQLite theo workspace, một transaction, Markdown export tùy chọn|Thêm migration/backup, tránh dual write. Xem lại khi có yêu cầu cross-workspace chính thức|
|04 Nhiều host|stdio, broker, HTTP, daemon|stdio trực tiếp DB cho client tin cậy để tránh service thường trú|Tốn process. Chuyển sang broker nếu cần policy tập trung, contention hoặc PSS vượt ngân sách. Cách ly OS nếu threat model yêu cầu|
|05 GPUI latency|Tokio toàn app, worker, async DB|Worker bounded và cx.spawn; async SDK nằm riêng|Thêm cancel/deadline. Chỉ thêm runtime app khi đo được nhu cầu riêng|
|06 Sync và crash|Event Bus, watcher, journal|Revision + notice tối thiểu, GPUI notify|Chấp nhận độ trễ poll, thêm IPC nếu không đạt SLO|
|07 Final response|Hook, JSONL, screen, explicit|Explicit trước, opt-in hook theo version có bằng chứng|Một số CLI mãi ở explicit. Chỉ ingest khi có ID và consent ổn định|
|08 Parallel writers|Shared, claims, branch, worktree|Một writer mặc định theo policy, worktree per task do user chọn|Advisory không cưỡng chế. Tự tạo worktree cần phê duyệt riêng và recovery plan|
|09 Knowledge và chi phí|Latest, FTS5, embedding, LLM|Refs, rule ranking, template, FTS5 khi cần|Không hiểu mọi đồng nghĩa. Xem xét semantic khi corpus chứng minh recall thiếu|
|10 Điều phối|Text paste, scheduler, inbox|Inbox + CAS và user verification|Không wake idle, không exactly-once đối với code chạy bên ngoài. Xem lại khi có adapter kiểm soát executor|

### Anti-overengineering review

Bảng nêu vấn đề thực tế, hậu quả nếu bỏ, đường đơn giản hơn, chi phí maintenance/coupling, lock-in và process. Đánh giá build định tính vì chưa thêm dependency hoặc đo build mới.

|Thành phần|Nếu bỏ và phương án tận dụng|Chi phí và thời điểm|
|---|---|---|
|Rust, GPUI, Serde, thiserror|Đã có, giữ domain typed và view native|Không đổi stack, không thêm process|
|Agent/Session Manager|Chỉ thiếu binding. Dùng identity.rs cạnh monitor|Không gắn parser vendor vào pane, không tạo manager|
|Context/Thread Manager|Cần ACL, resolve và transaction. Dùng struct + hàm thuần|Một module có boundary, không generic framework|
|Task/Handoff Manager và scheduler|Thiếu inbox khi chuyển task, không ảnh hưởng đọc tài liệu|Một state machine sau MVP. Không background executor tự chạy|
|SQLite, rusqlite|Nếu bỏ cần tự xử lý lock, index, recovery|R7.1 sau proof. Native linking, bundled tăng build và trách nhiệm update, system phải verify patch. Không thêm service|
|Markdown parser|Plain text đủ đọc, export UTF-8|Không thêm parser/renderer có HTML|
|FTS5|Thiếu free-text ranking, filter đủ cho ít dữ liệu|R10, chi phí index và build option|
|UUID v7|Không cần thứ tự theo đồng hồ, đã có revision|Opaque random ID, có thể dùng UUID v4 qua dependency được duyệt. Không dùng ID làm secret|
|Tokio mới trong UI|GPUI executor và thread đủ|Không. [rmcp transport](https://docs.rs/rmcp/latest/rmcp/transport/index.html) có thể cần Tokio trong adapter. Đo binary, features, cold start trước chọn|
|rmcp|Tự viết protocol tăng bảo trì và sai negotiation|R7.0 so feature tối thiểu. R7.3 pin nếu đạt. SDK coupling chỉ ở adapter|
|notify|Không watcher thì không tự theo JSONL|Hoãn, tránh native backend và file handles mỗi OS|
|Git CLI/git2|Đã có Git CLI và review UI|Giữ CLI, kiểm lỗi, tránh libgit2 và chi phí native build|
|UDS/named pipe và daemon|Không có broker trung tâm|Chỉ B khi cần. Thêm ACL, version, process, restart, platform code|
|Event sourcing/bus|Không replay toàn lịch sử, revision đủ reload|Loại log nội dung vĩnh viễn và schema event song song|
|Vector DB, embeddings, local LLM|Không có semantic tự do, vẫn truy vấn theo refs và FTS|Loại, tránh model lifecycle, GPU, lưu dữ liệu suy diễn, phụ thuộc provider|
|Redis, Docker, microservices|Không có phân tán multi-host trong scope|Loại server, auth, networking và vận hành nền|
|Workflow engine, autonomous|Không tự chain nhiệm vụ, user vẫn điều phối|Loại khỏi roadmap cam kết, cần cost và stop proof|
|Git worktree automation|User phải tạo hoặc chọn cây khi cần|Trì hoãn tránh mutation, clone setup và cleanup|
|Nhiều MCP tools|Không có API chuyên biệt cho từng biến thể|Ba tool đủ kiểm chứng, giảm context overhead, quyền và test matrix|

## Quyết định V2 bổ sung

|Bối cảnh|Quyết định và lý do|Khi nào xem lại|
|---|---|---|
|Không thấy stderr|Chỉ dùng UI kết quả gốc được đối chiếu, không tin text do model tạo. Setup là capability thử nghiệm|Host cung cấp pairing native|
|Retry qua host khác nhau|Tách stable ID khỏi digest, không bắt model tạo ID. Chấp nhận unknown outcome|Provider có ID event đáng tin cậy qua reconnect|
|Batch thay đổi nhiều entity|Revision cấp workspace theo commit, notice có ordinal. Không ép unique entry revision|Nếu tỷ lệ stale cursor vượt ngân sách UX|
|Head đã cũ|Giữ lịch sử, chỉ dùng head valid và có quyền. Không resurrect v1|Nếu cần workflow draft và promotion riêng|
|Scope đã vào model|Tách UI selection và quyền, yêu cầu conversation sạch khi đổi phạm vi nhạy cảm|Host chứng minh reset context hoàn toàn|


---

## ADR-R10.1 — Production `SharedContextHost`, Single-Claim Managed Ancestry Bind & Scoped Collab Tools (2026-12-31)

- **Context:** Sau review độc lập baseline `3ad0645`, `ct-context-mcp` mặc định bị `UNBOUND` do `ct-app` chưa chạy `BootstrapIpcServer` và `launch_agent_pane` chưa đăng ký pane; đồng thời handoff tasks (R8.2) và advisory file claims (R8.1) chưa có đường gọi production từ MCP agent.
- **Decision:**
  1. Tách coordinator production `SharedContextHost` vào `ct-core` (dùng chung trực tiếp giữa `ct-app` và production-path E2E tests — không tạo runtime giả song song). IPC socket khởi chạy lazy chỉ khi bật Shared Context hoặc mở Pairing Window và tự dọn khi tắt/thoát.
  2. `TryManagedBind` chỉ chấp nhận descendant đã được user ủy quyền trước trên pane với xác minh `SO_PEERCRED` + Linux `/proc/<pid>/stat` start time (fail-closed nếu thiếu start time, single-claim per pane, fail-closed với shared-server `agy`), và thu hồi SQLite grant ngay khi đóng pane (`HomeView::on_pane_closed`).
  3. Bổ sung đúng 3 MCP tools tối thiểu (`context_task_list`, `context_task_update`, `context_claim`) gắn kiểm tra `verify_actor_thread_scope_tx` (chặn single-doc & read-only writes) trong `BEGIN IMMEDIATE`.
- **Consequences:** Không cần daemon độc lập; zero-flag `ct-context-mcp` hoạt động end-to-end cho cả Managed Launch và Manual Pairing (kể cả khi CLI khởi động trước khi bật Shared Context) mà vẫn fail-closed tuyệt đối.
