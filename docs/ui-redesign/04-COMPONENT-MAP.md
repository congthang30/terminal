# Bản đồ component và action

Đối chiếu từng R trong 03 với render.csv để tìm đường dẫn, dòng định nghĩa, hàm con, listener, trường state và style. Chỉ mục tĩnh nhận dạng theo tên, có thể chứa chính khai báo và trùng tên. Không phải trace chạy. source.csv bao phủ cả module không render. Đơn vị tái dùng nên là view trình bày hoặc hành vi thuần, không dùng chung mutable state giữa workspace.

|Owner → composition hiện tại|Đường action|Nên giữ, tách hoặc thay|
|---|---|---|
|CtTerminalApp → R024 → R025, R015 → R017–020, R021, R003–004|A/topbar.rs → app_nav.rs, app_shortcuts.rs → window và workspace_picker.rs|Giữ CSD, tách NavStrip, WindowActions và trích popup frame. Tách metrics tránh đăng ký timer lần hai|
|HomeView → R005 → R011 → R013/014 → R138|A/home_actions.rs, home_layout.rs, C/layout.rs|Giữ pane và ID. Tái dùng khung splitter R010/R129, không gộp persistence Home và Terminal|
|TerminalView → R125 → R121 → R122/123/124|V/terminal_actions.rs → terminal_persist.rs, T/view.rs|Chia sẻ nhãn rút gọn. Tách CloseTab, CloseGroup và ClosePane bằng kiểu đích|
|R138 → R134–137|T/view_input.rs, view_mouse.rs, view_ime.rs → session.rs|Giữ nguyên pipeline, không bọc canvas trong scroll của shell|
|FilesView → R074 + R072, GitView → R079 + R078, ReviewView → R112 + R107|V/files_view.rs, git_actions.rs, review_view.rs|Khung master/detail và empty có thể dùng chung. Git có mutation, Review chỉ đánh dấu|
|TasksView → R118 + R114|V/tasks_view.rs → A/app_agents.rs::build_tasks_view → A/app_context.rs::send_text_to_focused_pane|Tách run và paste. Không đổi cách shell parse command|
|DockerView → R067/068, PortsView → R103|V/docker_view.rs::trigger_action, ports_view.rs::kill_pid|Tái dùng filter và row action. Giữ visibility, timer và target riêng|
|AgentsView → R026 → R031 + R033 hoặc R066|A/app_agents.rs::build_agents_view, jump_to_agent_pane, A/app_context.rs::launch_agent_pane|Tách catalog read model và nút launch. Không suy ra provider từ title|
|ContextPanelView → R052 → R059/060/061/043|V/context_runtime_actions.rs và context_actions_sync.rs gọi worker rồi kiểm epoch/seq|R048 dùng chung reader, R058 dùng chung body. Tách query tài liệu khỏi prompt. Không clone state để dựng panel phụ|
|R043 → R041, R044, R064, R045 và export|V/context_actions_grants.rs, context_actions_threads.rs, context_actions_extra.rs, context_inbox.rs|Tách access review khỏi nội dung và khỏi bật adapter. Giữ revoke khi đổi presentation|
|MenuView → R102 + R086/094/096/099 → R132|V/menu_actions.rs → A/app_nav.rs::build_menu_view|Tái dùng field row, validation và preview. Bảo toàn deferred callback|

## Trùng lặp có thể xử lý ở U6

- R037, R051, R070, R076, R084, R092–093, R105, R109, R115 và R130 đều dựng nút bằng tay. Trích geometry, focus ring, disabled và label trước. Duy trì riêng callback typed và kích hoạt khi xác nhận, không sao chép logic Git sang Review.
- R006/R057/R073 và lỗi Docker khác nguyên nhân nhưng cùng cần heading, mô tả và hành động an toàn. Phân biệt empty, no matches, unavailable, denied và stale bằng enum trình bày lấy từ kết quả thật.
- R089 và R083 đều đóng khung. Một nhóm cùng tác vụ chỉ cần một heading và khoảng cách. Giới hạn số đường phân cách trên cùng một trục.
- A/topbar.rs::build_avatar_image và V/menu_general.rs::render_general_section gọi resolve_avatar_path. C/config.rs::resolve_avatar_path kiểm tra đường dẫn. Đo IO trước, chuẩn bị asset khi draft thay đổi ngoài render nếu được duyệt.
