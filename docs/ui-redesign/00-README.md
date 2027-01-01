# CT-Terminal · audit UI/UX và bàn giao Neon

Bản 01/01/2027 tại ac42e7f. Bắt đầu bằng [kết luận](FINAL-REPORT.md). Khi giao implementation dùng [handoff](19-NEON-HANDOFF.md) và [master prompt](20-NEON-MASTER-PROMPT.md) sau khi xác nhận milestone. Không coi tài liệu này là lệnh đổi UI.

## Cách đọc

A = crates/ct-app/src, V = A/views, T = crates/ct-terminal-view/src, C = crates/ct-core/src, M = crates/ct-context-mcp/src. Cùng prefix áp dụng cho các file liệt kê chung trong một ô. R là điểm dựng giao diện, F là phát hiện, T kèm số là test và U là milestone đề xuất. Tên mới ở 09–13 là yêu cầu tương lai. Đường dẫn ngắn trong tài liệu tính từ root repo hoặc theo prefix.

- [source.csv](source.csv) là chỉ mục đọc tĩnh 266 file Rust dưới crates/*/src, gồm số dòng, hash, type, function và chỉ báo listener. Không tính test integration tách ngoài src. [render.csv](render.csv) nhận dạng khai báo dựng element và paint, trường state và call theo tên. Số đếm không phải số widget runtime. Regex có thể gồm tên khai báo, comment, cùng tên khác scope và bỏ sót macro. Phân tích thủ công tập trung đường gọi chính, không tuyên bố review từng dòng hoặc chứng minh mọi nhánh.
- [skills.csv](skills.csv) và [licenses](licenses/) mô tả bản cài. Không dùng skill để thay quyền hay quy tắc repo. [evidence](evidence/) chỉ chứa dữ liệu đo và script phân tích. [single-replay.patch](single-replay.patch) là test đỏ độc lập. Không áp vào production.
- [Ảnh gốc trước redesign](screenshots/before/) dùng fixture tách biệt. Mọi dữ liệu agent trong ảnh là thử nghiệm. Không tái sử dụng ảnh để dựng UI giả.

## Tài liệu
- [00-README](00-README.md)
- [01-PROJECT-ARCHITECTURE](01-PROJECT-ARCHITECTURE.md)
- [02-SKILLS-INTEGRATION](02-SKILLS-INTEGRATION.md)
- [03-UI-INVENTORY](03-UI-INVENTORY.md)
- [04-COMPONENT-MAP](04-COMPONENT-MAP.md)
- [05-VISUAL-AUDIT](05-VISUAL-AUDIT.md)
- [06-UX-AUDIT](06-UX-AUDIT.md)
- [07-USER-FLOWS](07-USER-FLOWS.md)
- [08-REFERENCE-RESEARCH](08-REFERENCE-RESEARCH.md)
- [09-DESIGN-DIRECTION](09-DESIGN-DIRECTION.md)
- [10-INFORMATION-ARCHITECTURE](10-INFORMATION-ARCHITECTURE.md)
- [11-REDESIGN-SPECIFICATION](11-REDESIGN-SPECIFICATION.md)
- [12-DESIGN-SYSTEM-REQUIREMENTS](12-DESIGN-SYSTEM-REQUIREMENTS.md)
- [13-TECHNICAL-CONSTRAINTS](13-TECHNICAL-CONSTRAINTS.md)
- [14-PERFORMANCE-BASELINE](14-PERFORMANCE-BASELINE.md)
- [15-REGRESSION-TEST-PLAN](15-REGRESSION-TEST-PLAN.md)
- [16-IMPLEMENTATION-ROADMAP](16-IMPLEMENTATION-ROADMAP.md)
- [17-TASK-CHECKLIST](17-TASK-CHECKLIST.md)
- [18-RISK-ASSESSMENT](18-RISK-ASSESSMENT.md)
- [19-NEON-HANDOFF](19-NEON-HANDOFF.md)
- [20-NEON-MASTER-PROMPT](20-NEON-MASTER-PROMPT.md)

## Danh mục ảnh

|Trạng thái|Kích thước pixel|
|---|---|
|[access](screenshots/before/access.png)|1800 × 1050|
|[activity](screenshots/before/activity.png)|1800 × 1050|
|[close-detail](screenshots/before/close-detail.png)|560 × 270|
|[conversations](screenshots/before/conversations.png)|1800 × 1050|
|[docker-error](screenshots/before/docker-error.png)|1800 × 1050|
|[documents](screenshots/before/documents.png)|1800 × 1050|
|[export](screenshots/before/export.png)|1800 × 1050|
|[files](screenshots/before/files.png)|1800 × 1050|
|[full-window](screenshots/before/full-window.png)|2560 × 1440|
|[general](screenshots/before/general.png)|1800 × 1050|
|[git](screenshots/before/git.png)|1800 × 1050|
|[handoffs](screenshots/before/handoffs.png)|1800 × 1050|
|[home-1280x720](screenshots/before/home-1280x720.png)|1280 × 720|
|[home-1366x768](screenshots/before/home-1366x768.png)|1366 × 768|
|[home-1440x900](screenshots/before/home-1440x900.png)|1440 × 900|
|[home-1920x1080](screenshots/before/home-1920x1080.png)|1672 × 941|
|[home-2560x1440](screenshots/before/home-2560x1440.png)|1672 × 941|
|[launch-picker](screenshots/before/launch-picker.png)|1800 × 1050|
|[layout](screenshots/before/layout.png)|1800 × 1050|
|[message](screenshots/before/message.png)|1800 × 1050|
|[min-window](screenshots/before/min-window.png)|1100 × 650|
|[palette](screenshots/before/palette.png)|1800 × 1050|
|[ports-header](screenshots/before/ports-header.png)|1800 × 168|
|[preview-empty](screenshots/before/preview-empty.png)|1800 × 1050|
|[preview](screenshots/before/preview.png)|1800 × 1050|
|[reader-change](screenshots/before/reader-change.png)|1800 × 1050|
|[reader-changed](screenshots/before/reader-changed.png)|1800 × 1050|
|[reader-end](screenshots/before/reader-end.png)|1800 × 1050|
|[reader-open](screenshots/before/reader-open.png)|1800 × 1050|
|[review](screenshots/before/review.png)|1800 × 1050|
|[scroll-before](screenshots/before/scroll-before.png)|1440 × 900|
|[scroll-split-after](screenshots/before/scroll-split-after.png)|1440 × 900|
|[share](screenshots/before/share.png)|1800 × 1050|
|[shared](screenshots/before/shared.png)|1800 × 1050|
|[shortcuts](screenshots/before/shortcuts.png)|1800 × 1050|
|[sync-error](screenshots/before/sync-error.png)|1800 × 1050|
|[tasks](screenshots/before/tasks.png)|1800 × 1050|
|[terminal](screenshots/before/terminal.png)|1800 × 1050|
|[workspace](screenshots/before/workspace.png)|1800 × 1050|
|[workspaces](screenshots/before/workspaces.png)|1800 × 1050|

## Kiểm tra lại

Tại baseline chạy `python3 docs/ui-redesign/evidence/verify.py` để đối chiếu hash, symbol, số nhóm, link nội bộ và bảng. Sau khi đổi source, sai hash là tín hiệu phải kiểm tra lại bản đồ. Chạy `python3 docs/ui-redesign/evidence/measure.py` để tính lại các mẫu trong 14. Tệp có thể di chuyển bằng Git trên hệ không hỗ trợ symlink.
