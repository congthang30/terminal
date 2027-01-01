# Rủi ro thay đổi, không cộng thêm vào 20 phát hiện

|Ưu tiên kiểm soát|Đường code nhạy cảm|Failure mode|Phòng ngừa, bằng chứng và rollback|
|---|---|---|---|
|Chặn release|A/app_context.rs, V/agents_render.rs, app_agents.rs|GPUI reentry khi click launch, double launch|Giữ callback độc lập, T08. Hoàn nguyên adapter action, không đụng PTY|
|Chặn release|A/app_workspaces.rs, home_view.rs, V/terminal_persist.rs, C/config.rs|Drop entity, mất cwd, save nhầm workspace|T04–05, so TOML và PID. Revert shell theo commit, không reset config|
|Chặn release|V/context_runtime_actions.rs, context_runtime_state.rs, context_actions_sync.rs|Kết quả reader cũ hoặc workspace vừa thu hồi quay lại|Guard epoch và seq, dọn cả danh sách khi scope thay đổi. T09–12. Trở về một panel, không cấp quyền để sửa lỗi|
|Chặn release|C/context/host_managed.rs, policy_auth.rs, bootstrap_revoke.rs, shared_runtime/delivery.rs|Cùng provider bị coi cùng quyền, projection lộ dữ liệu|Đóng băng core. Chạy T10/T12/T19. Tách finding core trước khi merge|
|Chặn release|T/view_ime.rs, view_input.rs, input_encode.rs, session.rs, C/pty/|Mất preedit, gửi nhầm Enter, zombie, khóa UI|Giữ FIFO và lifecycle, test T06–07. Hoàn nguyên handler thay vì đổi parser|
|Cao|A/app_shortcuts.rs, V/tasks_view.rs, ports_view.rs, git_actions.rs|Sai đích trong lúc refresh, đóng nhầm group|Target typed, revalidate, cancel an toàn. T07/T13–15. Không tự undo lệnh bên ngoài|
|Cao|A/app.rs, V/files_tree.rs, agents_rows.rs, context_reader.rs, T/canvas.rs|Notify diện rộng, list eager, clone string, nhiễu frame|Đo T18. Chỉ virtualize khi cần, khóa theo ID chứ không theo index. Giữ surface cũ đến khi test đạt|
|Cao|A/theme.rs, theme_presets*.rs, T/palette.rs, snapshot.rs|Mất phân biệt focus hoặc đổi màu ANSI và cell|Kiểm palette và screen reader, T16–17. Hoàn nguyên mapping riêng|
|Vừa|A/chrome.rs, topbar.rs, workspace_picker.rs, C/opener.rs|Khác biệt portal, CSD, scale, input trên OS|Kiểm T01–02 theo nền tảng, báo phần chưa có môi trường. Không thay backend mở file|

Không rollback bằng cách xóa SQLite hay giảm quyền kiểm tra. F01 là issue baseline core cần owner riêng. Thiếu đo HiDPI/IME không được quy thành PASS. Mọi đề xuất lưu alias, thêm shortcut mới hoặc mở API phải được xác nhận scope trước.
