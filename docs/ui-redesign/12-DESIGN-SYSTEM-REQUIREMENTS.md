# Hệ thống thiết kế cần thiết

Neon đề xuất và kiểm chứng giá trị sau U4. Tất cả token ở A/theme.rs theo CODING_RULES, preset ở A/theme_presets*.rs. Tên dưới đây là vai trò đề xuất. Cần bảng chuyển token cũ và screenshot từng trạng thái trước khi xóa alias.

|Nhóm|Nguồn hiện tại|Yêu cầu|
|---|---|---|
|Surface|bg_window, bg_pane_header, bg_overlay, bg_backdrop|Phân tầng bằng khoảng cách trước. Chỉ overlay cần elevation. Dùng chung trục căn từ title đến status|
|Text|text_primary, muted, dim, syn_*, diff_*|Ba cấp đọc, tên và lệnh chính dễ thấy. Đặt mục tiêu chữ thường ≥4.5:1, chữ lớn và hình trạng thái ≥3:1. Tính sau alpha ở từng nền|
|Interaction|border_focused, active_surface, hover, status_*|Focus, selected, attention, busy và error riêng. Không đổi ANSI để làm màu danger. Có chữ hoặc hình bổ sung|
|Typography|JetBrains Mono, Symbols Nerd Font, preset font_size|Mono cho cell, lệnh, ID. Test ascent, descent, baseline và fallback tiếng Việt, CJK, emoji, box drawing. Không thay line height terminal từ font chrome|
|Geometry|SPACE_*, CONTROL_HEIGHT, ROW_BTN_HEIGHT, RADIUS_*, SPLITTER_*|Quy định compact và normal, cùng chiều cao giữa peer, hit rộng hơn nét. Token cho min/max rail và padding. Đo tại scale 1, 1.25, 2|
|Icon và chuyển động|assets.rs, SVG topbar, ký tự tree|Một lưới quang học, icon-only có accessible name, shortcut và hover. Không animate resize grid. Tôn trọng reduced motion nếu có|
|Dữ liệu|ThemeTokens.ansi, terminal palette, runtime scopes|Đo Nord, một theme sáng, tương phản cao trước rồi toàn bộ preset. Duy trì truecolor, selection và cursor|

## Ma trận component

|Trạng thái|Hiển thị|Hành vi và phép thử|
|---|---|---|
|Default, hover, pressed|Mặt nền yên, hover nhẹ, pressed tại đích|Hover không đổi layout. Drag ra ngoài không thực thi lệnh phá hủy|
|Focused|Ring hình học ngoài selection|Focus qua keyboard vẫn thấy trên item đang chọn. Đóng overlay khôi phục trigger|
|Active hoặc selected|Chỉ báo vị trí bền, tên rõ|Đổi selection không tự xác nhận hay chạy lệnh|
|Disabled|Nhãn lý do có thể truy cập|Chặn cả chuột và phím. Không giả pending khi không có job|
|Loading|Giữ vùng ổn định với nhãn tiến trình|Chặn double submit. Không giữ body cũ khi đổi quyền|
|Empty, filtered, failed|Heading đúng nguyên nhân và một việc tiếp theo|Không gợi ý xóa filter nếu daemon lỗi. Cho retry chỉ với thao tác an toàn|
|Destructive|Tên động từ, đối tượng, hậu quả và Cancel|Kiểm lại identity tại commit, Esc hủy|

Component tối thiểu gồm Button, IconButton, Field, TabStrip, ListRow, StatusLabel, Splitter, Popover, Dialog, Notice, EmptyState và Tooltip. Mỗi loại có ví dụ compact, nhãn dài, bàn phím, empty và disabled thích hợp trong test. Dùng GPUI hiện có, giữ State ở entity gần nhất cần nó. Bản mẫu chỉ trong fixture, không đưa gallery giả vào ứng dụng.
