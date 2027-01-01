# Visual audit và sổ phát hiện duy nhất

Mức P0 dành cho lộ dữ liệu hoặc mất khả năng làm việc diện rộng được chứng minh. P1 là nguy cơ thao tác sai đích, mất dữ liệu hoặc lỗi chính đã tái hiện. P2 làm chậm hoặc giảm khả năng đọc. P3 là tinh chỉnh. V = quan sát trên release, S = kiểm tra source, R = rủi ro suy ra, chưa thử hành động phá hủy. Các test bổ sung và rủi ro ở 18 không cộng lần nữa.

|ID|Mức|Bằng chứng và hệ quả|Thay đổi đề xuất và điều kiện đạt|
|---|---|---|---|
|F01|P1|V+S sync-error.png. Phiên một tin được capture lại với MessageId mới, nhánh đơn báo Conflict. C/shared_runtime/session_sync_commit.rs và conversations/store.rs|Tách lỗi runtime khỏi UI. Test replay phải 0 insert, 1 duplicate, 0 failed. Giữ lỗi hiển thị tới khi có kết quả thật|
|F02|P1|S R062 → delete_selected_conversation_async → delete_conversation. C/shared_runtime/conversations/delete.rs thay body bằng [deleted] và purge FTS. Nút nhỏ cạnh danh sách|Xác nhận đúng hội thoại và ảnh hưởng FTS, hủy không mutate|
|F03|P1|S R105 bắt mouse down → V/ports_view.rs::kill_pid → SIGTERM|Nêu port và PID, mặc định hủy. Không dùng stale target|
|F04|P1|S+R A/app_context.rs::send_text_to_focused_pane tìm Home, fallback first, không có Home thì không có feedback. Có thể dán sai phiên|Hiện đích rõ, khi không có thì chọn lại. Không thêm Enter|
|F05|P1|S+R A/app_shortcuts.rs::on_global_key_down ClosePane ngoài tab Terminal rơi vào Home nếu event tới root. Ctrl+Shift+W trong Terminal đóng cả group|Scope theo visible target, kiểm thử từ text field, modal và nhiều subtab. Không đóng ẩn|
|F06|P2|V+S theme.rs và theme_presets.rs. Chữ dim và error dưới mục tiêu tương phản ở Nord|Tách foreground khỏi ANSI. Đủ 4.5 cho chữ thường và thêm nhãn|
|F07|P2|V min-window.png và R024. Tên giãn chữ, avatar lớn, 10 tab và cụm action chen cùng chiều ngang. 1100×650 chỉ còn đầu nhãn 9, tab 0 bị cắt|Ưu tiên workspace và tab active. 1100 px có overflow không che nút|
|F08|P2|S+V R132 sửa cuối chuỗi, Esc clear, không thấy selection hoặc marked text như T/view_ime.rs|Test Telex, chọn vùng, undo, paste và Esc tại draft|
|F09|P2|S R025, R051, R105 dựa vào chuột. Không thấy keyboard equivalent tại chính các nút này|Focus ring, tên và kích hoạt bàn phím, kiểm AT-SPI riêng|
|F10|P2|V R048–050. 23 phiên cuộn 5 dòng, tên lặp và ID kỹ thuật|Lọc theo pane, tên, ID, không tự chọn. Vẫn đọc được phiên cũ|
|F11|P2|S R059/R062, V/context_runtime_actions.rs lấy limit 50 offset 0 cho cả list và messages, không thấy nút page tiếp|Báo giới hạn và đề xuất paging qua API có sẵn. Không tự mở rộng quyền|
|F12|P2|V sync-error.png. Lỗi import cạnh số failed của health khác, timestamp thô|Đặt tên rõ đơn vị, thời gian địa phương, phân loại lỗi và next action|
|F13|P2|V docker-error.png. Daemon không truy cập được đồng thời báo không khớp bộ lọc|Ưu tiên unavailable. Chỉ nói không khớp sau fetch thành công|
|F14|P2|V access.png và R043. Access ở tầng ba cạnh adapter làm người dùng dễ hiểu MCP là điều kiện chia sẻ|Luôn cho xem phạm vi và revoke khi hợp lệ. Trình bày toggle tách biệt|
|F15|P2|V+S R006. Home trống đòi tìm nút + ở góc. Không thấy đường vào thư mục tại đây|Thêm lối vào trực tiếp cùng handler, có phím tắt|
|F16|P2|S R060 và V/context_runtime_actions.rs dùng search_input khi preview. Query rỗng được thay bằng prompt tiếng Anh|Hiện truy vấn mặc định, tách draft theo mục đích và reader|
|F17|P3|V general.png R089. Nhiều khung cùng cấp và ô kéo ngang hết vùng|Một trục label, giới hạn chiều rộng ô ngắn, giữ thông báo kề ô|
|F18|P3|V message.png R058. Viền riêng từng message, cạnh danh sách nhiều card|Dùng nhịp dòng, role và timestamp. Giữ ranh giới untrusted|
|F19|P3|S theme.rs accent_cyan thực lấy text_primary. Tên token không diễn đạt vai trò|Alias semantic khi được duyệt, ảnh 44 preset không đổi ngoài chủ ý|
|F20|P3|V R021, R024. Vùng trên và dưới tiêu tốn chỗ của terminal|Đo số hàng usable trước/sau tại cùng font và kích thước|

## Đo thị giác

Nord theo theme_presets.rs::spec, theme.rs::from_preset. Tỉ lệ tính từ sRGB tuyến tính với hệ số 0.2126, 0.7152, 0.0722, cộng 0.05 cho hai độ chói trước khi chia. Nền window #2e3440 và overlay #3b4252. Tỉ lệ token opaque, không phải đo pixel anti-alias.

|Màu|Window|Overlay|
|---|---:|---:|
|Primary #eceff4|10.84|8.73|
|Muted #b8c2d1|6.94|5.59|
|Dim #7b88a1|3.50|2.82|
|Error #bf616a|3.05|2.46|
|Busy #ebcb8b|8.00|6.44|
|Ready #a3be8c|6.13|4.94|

Nền header #292e39, hover trắng chính alpha 8%, active 14%, border subtle 16%, focused 45%. Đo riêng khi compositing. Trạng thái selection và focus cần đồng thời phân biệt được. Chữ đỏ mảnh ở thông báo nhỏ là điểm ưu tiên. Không sửa 16 màu người dùng yêu cầu trong ANSI. Không thấy gradient trang trí hay bảng dashboard tổng hợp trên 10 route. Các badge job và waiting có tác dụng định hướng, chỉ gộp khi lặp cùng số liệu.

JetBrains Mono dùng cả chrome. Cỡ 12/13 cho chi tiết và tab, 15/16 cho profile và tiêu đề. Mono, tiêu đề giãn và semibold làm điều hướng nặng so với đường dẫn. Giữ mono cho terminal, ID và diff. Kiểm line height theo cell T/view.rs và snapshot riêng, không suy ra từ cỡ chữ. Trong home-1440x900.png thử hậu tố khác nhau với tiếng Việt. Nên cắt ở giữa đường dẫn, giữ hậu tố, có cách xem đầy đủ bằng bàn phím.

Theme đặt topbar 85, status 52 và header 35. Tổng danh nghĩa 172 px bằng 23.9% của 720 trước margin, không phải toàn bộ phần bị mất đo thực. Radius window/panel/control 14/12/6 và nhiều border trên form tạo nhiều cấp bằng nhau. Duy trì mép ngoài, giảm viền con khi có khoảng cách. Kiểm splitter 6 px và scrollbar R137 bằng kéo thật. Icon SVG trên topbar khác nút chữ, tooltip và disabled chưa chứng minh ở mọi nơi. Xem ma trận 12 trước khi thay.
