# CT-Terminal · Shared Context MVP V2

## Executive Summary

**GO cho thiết kế thử nghiệm R7.0, chưa có kết quả tích hợp.** Mục tiêu là chuyển kết quả công việc có chủ đích giữa các TUI native. CT giữ thread, bản tài liệu và quyền. CLI hiểu câu người dùng, gọi tool và tiếp tục áp dụng quyền riêng của nó. Ba điều phải chứng minh trước production là đúng người nhận, đúng phiên bản và số thao tác thực tế ít hơn copy-paste.

Giữ Rust, GPUI, ct-core, SQLite local mỗi workspace và MCP stdio. Không có model phụ, không đọc màn hình để suy ra hội thoại và không điều khiển TUI bằng phím giả. Cho phép dùng tài khoản hiện có nếu CLI hỗ trợ. Chưa xác minh entitlement hay chi phí.

## User Journey · MN-MOCAP

**Giả định để đếm**, không phải benchmark. CLI đã có adapter được phê duyệt. Ba launch có bằng chứng conversation riêng, user cho phép ba agent đọc thread và publish các loại được chọn trong phiên này. Không tự chia sẻ prompt. Người dùng muốn Claude kiểm cả yêu cầu gốc thì chọn riêng câu yêu cầu để Share một lần hoặc cho phép Codex chia sẻ bản tóm ý có nhãn tự khai. Bảng dùng lựa chọn đầu.

|Bước|Người dùng|CLI và CT|Xác nhận CT mục tiêu|
|---|---|---|---|
|1|Mở workspace **MN-MOCAP**, Alt+9 → Context → New thread, nhập **Hand Tracking**, chọn làm mặc định cho launch mới|CT lưu thread và gợi ý pin, chưa cấp quyền|0 ngoài thao tác tạo|
|2|Bấm mở Codex, Agy, Claude từ launcher. Kiểm tra danh sách rồi bấm **Allow this thread for this session**|CT kiểm chứng từng binding và tập hợp grant. Badge hiển thị Hand Tracking trên từng pane|1 duyệt nhóm, 3 binding tự động, 0 ghép tay nếu đạt gate|
|3|Gõ “Phân tích nguyên nhân bàn tay model 3D bị giật, chưa cần sửa code.” Chọn câu hỏi → Share → Confirm|CT lưu requirement user-selected. Ở Level 2 thêm “Chia sẻ phân tích cho nhóm.” Codex tìm và đọc requirement nếu cần liên kết, gọi context_publish với parent tương ứng|1 cho trích dẫn. Không cần nếu bỏ yêu cầu nguyên văn|
|4|Chuyển Agy, gõ “Đọc phân tích của Codex rồi fix toàn bộ đi.” Ở Level 2 thêm “Chia sẻ kết quả và test.”|Agy gọi context_search rồi context_read phân tích, đọc requirement nếu liên quan. CLI xin quyền sửa và chạy test như thường lệ. context_publish lưu implementation có file, test, vấn đề mở và refs|0 nếu scope đủ|
|5|Chuyển Claude, gõ “Review những gì Agy vừa sửa, đối chiếu với phân tích của Codex.” Ở Level 2 thêm “Chia sẻ review.”|Claude tìm implementation, đọc nó và các parent analysis, requirement. So với file được phép xem. context_publish review pin đúng bản implementation|0 nếu scope đủ|
|6|Quay lại Agy, gõ “Fix tiếp những lỗi Claude vừa chỉ ra.”|Agy tìm review của Claude, đọc nội dung và kiểm bản nguồn còn phù hợp. Dừng hỏi nếu có hai review độc lập. Không cần publish thêm nếu không được yêu cầu|0 nếu duy nhất|

**Số thao tác dự kiến.** Cùng bốn prompt, ba lần đổi pane và cùng quyền native. Với copy-paste, ba lần chuyển kết quả cần ít nhất 3 chọn + 3 copy + 3 paste, chưa tính chuyển lại nguồn cho Claude. Mục tiêu MCP Level 2 có 0 copy/paste, 0 ID nhập tay, một lần chọn thread, 1 duyệt nhóm, thêm 1 duyệt nếu chia sẻ câu hỏi gốc, 3 chỉ dẫn chia sẻ có thể gõ ngay trong prompt. Ba binding không đồng nghĩa ba xác nhận cá nhân. Nếu chỉ có ghép tay riêng thì thay duyệt nhóm bằng tối đa 3 ghép ban đầu cho ba kết nối riêng ổn định. Nếu chỉ cấp được từng tài liệu, số duyệt tăng theo lượt và không còn giới hạn trên đó. Đếm riêng prompt xin quyền native, cài đặt ban đầu và reconnect trong thử nghiệm.

**Điểm khác biệt quyết định UX.** Với đúng bốn câu ngắn trên, tự chia sẻ đòi Level 3 trên cả ba nguồn hoặc quy tắc publish rõ ràng được user cho phép và agent tuân thủ. Level 2 không bảo đảm tự gọi. Nếu thiếu bản, CT báo chưa chia sẻ, người dùng yêu cầu agent xuất bản hoặc chọn trích đoạn Level 1. Thiếu kênh đọc đáng tin thì ở lại UI, không tự động gửi vào pane. Không mở file Markdown thủ công trong happy path.

## Architecture Overview

```mermaid
flowchart LR
  User --> UI[GPUI Agents]
  User --> TUI[Native CLI]
  TUI -->|stdio| Adapter[Scoped MCP adapter]
  UI --> Worker[Bounded worker]
  Worker --> Core[ct-core context]
  Adapter --> Core
  Core --> DB[(SQLite per workspace)]
  DB -->|approved snapshot| Export[Optional Markdown]
```

Core là thư viện dùng chung, mỗi process có connection riêng. Authorization luôn kiểm tại thao tác. Không cần service nền. Chỉ xét broker và sandbox riêng nếu threat model vượt khả năng bảo vệ của process cùng user.

## Key Decisions và tài liệu có thẩm quyền

|Tài liệu|Phạm vi quyết định|
|---|---|
|[MVP](MVP.md)|Identity, Active Thread, quyền, ba level, UI, phạm vi R7|
|[Storage](STORAGE.md)|DDL, revision, version, dependency, transaction và recovery|
|[MCP contract](MCP-CONTRACT.md)|Ba tool, JSON Schema, mô tả, retry, hướng dẫn gọi|
|[Spike R7.0](SPIKE-R7.0.md)|Thiết kế thí nghiệm, 20 câu hỏi và gate|
|[Roadmap](ROADMAP.md)|Thứ tự, effort, acceptance và rollback|
|[Future RFC](FUTURE-RFC.md)|Các lựa chọn ngoài MVP, chưa cam kết|
|[ADR](ADR.md)|Lý do và lựa chọn đã loại|
|[Audit](AUDIT.md)|Source, tài liệu CLI, so sánh giải pháp, threat model và failure matrix|
|[Feedback](FEEDBACK.md)|Từng nhóm phản biện và quyết định|
|[Validation](VALIDATION.md)|Kiểm tra thực tế của tài liệu và giới hạn|

## Current Status và Open Questions

31/12/2026 · baseline fb7f278. V2 thay thế bản nghiên cứu V1. Chưa triển khai R7.0, chưa thay đổi PLAN.md, binary hay cấu hình CLI. Cần xác minh MCP child có dùng chung khi fork, kênh bootstrap nào còn qua host, ai hiển thị fingerprint, tỷ lệ chọn tool với tiếng Việt, mức xác nhận thực và khả năng phân biệt final với pre-stop. Mọi năng lực native trong spike hiện là **NOT VERIFIED**.
