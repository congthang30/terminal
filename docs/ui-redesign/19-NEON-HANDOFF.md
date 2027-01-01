# Bàn giao cho Agy Gemini 4 Neon

**Mục tiêu.** CT-Terminal là desktop terminal native quản lý nhiều workspace và nhiều AI CLI. Người dùng cần biết ngay mình đang gõ ở đâu, tác vụ nào cần chú ý và ai có quyền xem nội dung nào. Ưu tiên đúng đích và độ đọc của terminal trước trang trí. Bắt đầu ở 00 rồi chạy lại kiểm kê nếu HEAD khác ac42e7f. Bản audit không cấp quyền sửa core.

## Mở repo lần đầu

1. Đọc hết PLAN.md, AGENTS.md, docs/CODING_RULES.md rồi 00–20 và FINAL-REPORT trong docs/ui-redesign. Kiểm git status, git log và git diff ac42e7f -- crates Cargo.toml Cargo.lock. Không sửa thay đổi đang dở của người khác. Xem Cargo.toml cho danh sách crate đang hoạt động.
2. Đọc 02, load 5 skill từ một cây project. Phân biệt GPUI 0.3.0 với GPUI Kit và gpui-component. Không cài thư viện hay bật hook để làm theo ví dụ. U1 còn kiểm tra catalog Agy và Claude, U3 thiếu máy thực, U4 chờ duyệt. Kiểm tra milestone được phép trước khi bắt đầu code.
3. Từ root chạy scripts/check.sh và cargo build --workspace --release. Xem .cargo/config.toml để tìm target. Tên executable là ct-app, bên cạnh ct-runtime và ct-context-mcp. Dùng config riêng, môi trường XDG tạm, workspace chỉ có fixture. Không mở dữ liệu thật để dựng ảnh.
4. Đọc 03 và render.csv theo thứ tự R001 → R024 → R005 hoặc R125 → R138 và R026 → R066 → R052. Theo handler bằng 04 và source.csv. So ảnh min-window, full-window, reader-end, conversations, preview, reader-changed và sync-error trước khi vẽ phương án.

## Quyết định còn mở

B là ứng viên vì rail có thể thu gọn khi cần nhiều cột và inspector không chiếm diện tích nếu chia sẻ tắt. Kiểm thử thêm A và C trước khi chốt. Chủ động phát triển màu, type, icon, mật độ và hình khối. Không khóa font UI mới nếu cần dependency. Chưa duyệt phím tắt mở palette, schema alias, tìm scrollback hay thêm provider. Không dựng nút giả. Thiết kế cho trạng thái chưa có workspace, không CLI, quyền hết hạn và chưa có kết quả.

## Việc cần giải quyết trước release

|Nhóm|Hành động của Neon|Bằng chứng trả lại|
|---|---|---|
|Sai scope F02–05|Đề xuất confirm và nhãn đích, ghi rõ khi Close là group. Không đổi permission hay tự chọn fallback|Video hoặc ảnh cancel và trường hợp không còn target, test không signal hoặc input|
|Lỗi baseline F01|Giao riêng cho owner runtime bằng single-replay.patch. UI báo phân biệt import và failed event. Không dùng badge xanh để che lỗi|Test đỏ baseline và trạng thái owner, không nhận đã sửa nếu chưa có commit|
|Chật và tương phản F06–09|Thử overflow với 1100×650 và so chữ trên cả hai nền|Ảnh 5 cỡ, min/full, báo cáo contrast và focus|
|Reader và quyền F10–16|Giữ một ContextPanelView. Đổi reader xóa ngay lựa chọn, message, preview và kiểm danh sách cũ trong lúc chờ. Không tự cấp grant|T09–12, hai instance cùng tên và stale async|
|Chi tiết F17–20|Giảm card, tách role token, đo số hàng hữu dụng|Cặp ảnh và số liệu cùng preset|

**Bằng chứng đã có.** Activity launch một lần, Home có pane mới và Open trở lại được với CLI thử. Reader cuộn cuối chọn Codex 02, 23 hội thoại, compile preview 149/3000 rồi đổi sang instance khác thì body preview biến mất. Tách khỏi việc test provider thật. Baseline và dữ liệu đo ở 14. Không xem ảnh tĩnh là chứng cứ kiểm quyền.

**Hồ sơ chuyển lại.** Mỗi milestone gửi commit SHA và diff scope, trước/sau cùng viewport, phương án đã bỏ và lý do, Txx pass/fail/blocked, CPU/RSS và latency có phương pháp, kiểm quyền/IME và rollback. Báo NO-GO nếu còn lỗi dữ liệu, sai input hay permission. Không merge, push hoặc sửa config global nếu chưa được yêu cầu.
