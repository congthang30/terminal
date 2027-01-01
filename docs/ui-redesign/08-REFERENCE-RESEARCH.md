# Nghiên cứu sản phẩm

Đối chiếu tài liệu công khai và repo, không tuyên bố đã benchmark ứng dụng khác. Ưu và nhược là nhận định áp dụng cho CT. Không đưa mã, asset, font hoặc thương hiệu của họ vào sản phẩm.

|Sản phẩm và nguồn|Pattern|Ưu|Nhược khi áp dụng|Áp dụng cho CT|Độ phức tạp|
|---|---|---|---|---|---|
|[Zed](https://github.com/zed-industries/zed), [actions](https://zed.dev/docs/all-actions)|Pane và lệnh theo ngữ cảnh trong native GPUI|Lệnh và phím có thể cùng đích|Binding editor có thể nuốt phím shell|Wrapper typed quanh select_tab và group actions, ưu tiên focus|Cao|
|[Okena](https://github.com/contember/okena)|Workspace, worktree và split kéo được|Nhìn nhiều phiên cạnh nhau|Thêm lifecycle Git vượt scope|Chỉ mượn phân cấp workspace → pane, không tự tạo worktree|Vừa|
|[GPUI Kit](https://github.com/longbridge/gpui-kit)|List, overlay, token, tách entity và presentation|Giảm nút viết tay|API Kit không có trong CT|Định nghĩa contract cho R051 và R105 trước. Không thêm crate|Vừa|
|[Ghostty](https://github.com/ghostty-org/ghostty), [features](https://ghostty.org/docs/features)|Terminal native, split và cấu hình phím|Bảo vệ diện tích lưới chữ|Khó thêm AI state mà vẫn gọn|Metadata ở header hoặc inspector, không overlay lên cell|Vừa|
|[Linear](https://linear.app/docs/search)|Quick search theo phạm vi đối tượng|Đi nhanh tới kết quả|Dễ lẫn tìm với thực thi|Scope rõ trong picker, không lấy / của shell|Vừa|
|[Raycast](https://manual.raycast.com/action-panel)|Lệnh chính và danh sách action theo item, Esc quay lại|Tăng khả năng tìm chức năng phụ|Nhiều tầng nếu giấu hết|Open là chính, quyền và thao tác nguy hiểm có nhãn riêng|Vừa|
|[VS Code](https://code.visualstudio.com/docs/terminal/basics)|Phân biệt session, group và split trong terminal|Quản lý nhiều shell|Hai hệ tab gây lẫn|Hiển thị tên group và số sibling trước Close|Cao|
|[Warp](https://docs.warp.dev/terminal/blocks)|Ranh giới command và output|Dễ quét kết quả|Tái dựng command qua PTY có thể vi phạm riêng tư và phá TUI|Chỉ áp dụng cho Tasks có start/exit sẵn, không parse PTY để dựng block|Thấp với Tasks|

Chọn pattern theo ba câu hỏi. Có giảm thời gian xác định đích không? Có hoạt động trên dữ liệu sẵn có không? Có giữ nguyên input và permission không? Bỏ các tính năng đòi thay runtime. Không dùng số liệu marketing làm ngưỡng nghiệm thu.
