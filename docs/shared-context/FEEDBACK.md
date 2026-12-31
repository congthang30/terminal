# Feedback Resolution Matrix

Nguồn **CG** là tổng hợp ChatGPT và Gemini do người dùng cung cấp, số chỉ mục trong brief. Không có hai bản review riêng để gán phát biểu độc lập. **V2** là phát hiện trong vòng này. Evidence S = [source và help](AUDIT.md), D = tài liệu chính thức dẫn trong [MVP](MVP.md) hoặc [MCP](MCP-CONTRACT.md), T = [validation fixture](VALIDATION.md), U = chưa kiểm chứng native. Các quyết định là thiết kế, không phải kết quả spike.

|ID|Feedback|Source|Priority|Decision|Technical Reason|Evidence|Target Document|Target Milestone|Remaining Risk|
|---|---|---|---|---|---|---|---|---|---|
|01|Ba level Auto Publish|CG mục 3|P0|PARTIALLY ACCEPTED|Chia level, chỉ tự publish khi chứng minh đúng final|D Stop/AfterAgent, U|MVP.md|R7.0, R9.x|Hook pre-stop|
|02|Tách agent/pane/connection/conversation|CG mục 4|P0|ACCEPTED|Một PID có nhiều conversation|S PtySession và agents_records|MVP.md|R7.1|Thiếu event đổi phiên|
|03|Managed auto-pair|CG mục 4A|P0|NEEDS SPIKE|Launch intent chưa chứng minh đích call|S startup_cmd, U|SPIKE-R7.0.md|R7.0, R7.3|Host multiplex|
|04|Bootstrap và fingerprint|CG mục 4B|P0|NEEDS SPIKE|Thử FD/IPC và native result gốc ngoài model|D stdio, U|MVP.md|R7.0|Host ẩn result|
|05|Bỏ request_id bắt buộc từ LLM|CG mục 6|P0|ACCEPTED|Adapter sở hữu identity nội bộ|T schema negative|MCP-CONTRACT.md|R7.0, R7.3|Crash mất khóa RAM|
|06|Idempotency nhiều cấp|CG mục 6|P0|ACCEPTED|Khóa ổn định, digest chỉ báo nghi trùng|T receipt unique|STORAGE.md, MCP-CONTRACT.md|R7.1, R7.3|Không chứng minh retry mới|
|07|English tool descriptions|CG mục 7|P1|ACCEPTED|Diễn đạt quyền, hành vi và khi dừng|D tools, U hiệu quả|MCP-CONTRACT.md|R7.0|Token overhead|
|08|User Journey bốn lượt|CG mục 2|P1|PARTIALLY ACCEPTED|Giữ câu tự nhiên, phân biệt cần chỉ dẫn Level 2|U thao tác|README.md|R7.0|Tốn thêm xác nhận|
|09|Native CLI E2E|CG mục 13|P0|ACCEPTED|Fake pass không chứng minh TUI thật|S CLI flags, U|SPIKE-R7.0.md|R7.0|Tài khoản hạn chế|
|10|Active Thread|CG mục 5|P0|ACCEPTED|Pin không cấp quyền, đổi scope revoke|S app_workspaces|MVP.md|R7.1–3|Model còn context cũ|
|11|Metadata tìm kiếm|CG mục 8|P1|PARTIALLY ACCEPTED|Trường tùy chọn có ACL, giữ source_turn nội bộ|T Meta|MCP-CONTRACT.md|R7.1–3|Tên file nhạy cảm|
|12|Structured Context|CG mục 9|P1|PARTIALLY ACCEPTED|Body tự do, details nhỏ. Handoff nâng cao hoãn|T Details|MCP-CONTRACT.md|R7.3, R8.2|Agent báo sai|
|13|Một allocator, batch và notice|CG mục 10|P0|ACCEPTED|Một commit nhiều entity, ordinal tách notice|T batch, D SQLite|STORAGE.md|R7.1|Cursor churn|
|14|Tách state, freshness, verification|CG mục 11|P0|ACCEPTED|Head không đồng nghĩa dùng được|T CAS, tombstone|STORAGE.md|R7.1|Cần API enforce|
|15|Dependency stale|CG mục 12|P1|PARTIALLY ACCEPTED|So parent version có giới hạn, không invalidate toàn đồ thị|D SQLite, U policy|STORAGE.md|R7.1|Thiếu parent|
|16|Tách tài liệu|CG mục 14|P1|ACCEPTED|Mỗi hợp đồng một nơi, giữ audit riêng|T links|README.md|Trước R7.0|Drift khi đổi schema|
|17|Anti-overengineering|CG mục 1,14–16|P1|ACCEPTED|Ba data tool, không service mặc định, tuning gộp|S manifest|ADR.md, ROADMAP.md|R7|Process overhead|
|18|Benchmark A–D|CG mục 7,13|P1|ACCEPTED|Đo hành vi xác suất riêng với oracle deterministic|U|SPIKE-R7.0.md|R7.0|Cỡ mẫu|
|19|Tách stress khỏi MVP|CG mục 15|P2|DEFERRED|100k và soak dành cho giai đoạn mở rộng, giữ concurrency correctness|S worker|FUTURE-RFC.md|R10|Chi phí RAM chưa đo|
|20|Dùng stderr làm fingerprint duy nhất|V2|P0|REJECTED|Host được phép bỏ stderr|D stdio|MVP.md|R7.0|Cần trusted display|
|21|Dùng digest làm unique key|V2|P0|REJECTED|Hai ý định có thể cùng nội dung|T receipt scope|MCP-CONTRACT.md|R7.1|Nghi trùng giả|
|22|Đổi thread trong conversation chứa dữ liệu nhạy cảm|V2|P0|REJECTED|Revoke không xóa memory phía host|S giới hạn quyền CT|MVP.md|R7.2|Fork kế thừa lịch sử|
|23|R7.4 riêng|CG mục 16|P2|REJECTED|Chỉ tune nếu đã có số đo, gộp adapter|U A–D|ROADMAP.md|R7.3|Host drift|
|24|Khóa cursor sau restore|V2|P0|ACCEPTED|DB backup có thể lùi số revision, đổi store_epoch|D SQLite backup|STORAGE.md|R7.1|Phải đóng mọi writer|
