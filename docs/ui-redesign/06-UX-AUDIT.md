# Đánh giá trải nghiệm

Đây là walkthrough chuyên gia, chưa có phỏng vấn người dùng hay số liệu hành vi ngoài phòng thử. Cách chấm xét mục đích, hành động, phản hồi, phục hồi và khả năng thao tác khi chỉ dùng bàn phím. Tham chiếu F ở 05.

## Đích của một hành động

Một workspace, một pane đang chạy, một instance lưu trong SQLite và một thread có thể cùng có tên Codex. R035 Open phục hồi focus PTY. R048 View as thay reader. R041 thay quyền. R064 xuất nội dung cho thread. Dùng bốn động từ khác nhau, hiển thị đích ngay tại lần quyết định cuối. Cho phép xem tên đầy đủ và provider. Không biến reader lịch sử thành chấm xanh đang chạy. V/context_reader.rs::last_seen dùng thời gian, không chứng minh tiến trình còn sống.

- F04–05. Trước thao tác có hậu quả, hiển thị workspace + pane hoặc group + số tab liên quan. Nếu mục tiêu không còn, hủy intent và yêu cầu chọn mới. Không chuyển sang phần tử đầu.
- F02–03. Xác nhận khi dữ liệu bị xóa hoặc gửi signal. Mặc định Cancel, Esc trở lại dòng. Khi pending, chặn lặp và đọc trạng thái cuối theo ID. Không hứa undo nếu store không có undo.
- F10–11, F14 và F16. Reader hiện phân biệt bằng display name, terminal và hậu tố ID, là điểm nên giữ. Chỉ báo có thêm khi biết has_more hoặc còn trang theo API. Nêu bản xem, nguồn, quyền, thời điểm. Không coi preview là provider ACK.

## Phục hồi và khả năng tiếp cận

|Tình huống|Hiện trạng và bằng chứng|Hành động đề xuất|
|---|---|---|
|Provider thiếu|Picker Ready/Missing, Activity lọc installed, R019/031|Một link nội bộ tới Details, quét lại, không tự cài CLI|
|Provider crash hoặc shell exit|C/views/agents_monitor.rs và T/session.rs::exit_banner_text dùng tín hiệu khác nhau|Tách CLI kết thúc khỏi PTY chết. Chỉ restart bằng thao tác rõ ràng, không tự gửi lại prompt|
|Không xác nhận được waiting|C/views/agents_records.rs và agents_proc.rs, R027–036|Nhãn limited/process với nguồn. Chỉ nhảy khi người dùng yêu cầu|
|Root mất|C/config.rs::validate_config, A/main.rs có fallback và workspace_picker.rs|Ghi tên workspace cũ và chọn lại. Giữ session cũ, không âm thầm mở shell nhầm cwd|
|Lỗi sync và quyền|V/context_actions_sync.rs, context_runtime_actions.rs kiểm epoch, notice R053|Tách permission denied, unavailable, timeout và stale. Thu hồi thì ngừng hiển thị nội dung cũ|
|Delivery chưa rõ|C/shared_runtime/delivery.rs và R060|Chỉ hiển thị ACK nếu có bằng chứng. Nêu không có dữ liệu khi không đo được|
|Lỗi lưu cấu hình|V/menu_actions.rs::save_draft|Giữ draft, focus lỗi đầu tiên và cho thử lại sau khi sửa|

**Bàn phím.** Tập trung kiểm tra vòng focus từ trường nhập tới toolbar, vùng nội dung và overlay. Không cướp Esc trong TUI. Esc ở InlineTextField hiện xóa toàn bộ chuỗi, cần quy tắc rõ khi ô nằm trong overlay. Đánh giá qua AT-SPI từng nút icon, trạng thái mở/đóng và thông báo async. D-Bus a11y trên desktop thử không sẵn sàng, chưa chứng nhận screen reader.

**Điểm mạnh nên bảo toàn.** Số tab phản ánh phím Alt, Open quay lại pane, chọn reader có chủ đích, MCP tắt vẫn đọc được dữ liệu hợp lệ, cửa sổ cảnh báo khi bận. Menu có Save, Revert và thẻ màu trực quan. Không thêm bước xác nhận cho chuyển tab thông thường.
