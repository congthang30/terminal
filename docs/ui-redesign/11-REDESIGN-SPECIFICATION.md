# Hợp đồng từng màn hình cho Neon

Đây là đặc tả đề xuất. Tên component mới là gợi ý. Các hành vi thêm mới chỉ đi vào code sau khi duyệt milestone tương ứng. Rxxx ánh xạ nguồn ở 03. Trong từng hàng, áp dụng cả hai bảng và quy tắc chung. Mọi chuỗi trong ảnh chỉ là dữ liệu thử.

|Route và mục tiêu|Ưu tiên và giữ|Bỏ hoặc giảm|Tái dùng → bổ sung|Tương tác và phím|
|---|---|---|---|---|
|Shell · xác định workspace và mục tiêu|Workspace, active route, trạng thái bận, close và resize|Tên giãn chữ và metric phụ khi chật|R024, R021, R003 → NavOverflow và FocusReturn|Alt+1…0, drag trừ control, double click zoom. Không bắt phím printable|
|1 Home · chạy nhiều agent|Pane đang focus, tên phân biệt, cwd, waiting, launch|Watermark nếu cản chữ, chrome lặp|R005, R013, R019 → PaneIdentity và LaunchAction|+ chọn CLI hoặc shell, click focus, kéo chia, Ctrl+Shift+Z zoom, không gửi prompt|
|2 Files · đọc nhanh|Root, filter, cây, tệp chọn, preview|Path lặp ở nhiều cấp|R074, R072 → TreeRow keyed theo path|Alt+2, đề xuất ↑↓, ←→ và Enter trong cây. Escape về cây. Giữ dotfiles toggle|
|3 Git · xem và thay đổi có chủ đích|Repo, branch, staged, diff, command pending|Nút ghi lẫn dòng status|R079, R078 → ChangeList và CommitBar|Alt+3, Enter chọn, stage qua action rõ. Không dùng Enter trong filter để commit|
|4 Terminal · chạy shell|Group, subtab, live title, cwd, focus và grid|Ẩn chip không thể tới khi tràn|R121, R134 → TabOverflow có CloseTab riêng|Alt+4, + tạo group, nút trong group thêm tab, Shift+PageUp theo mode. Nêu phạm vi Close|
|5 Tasks · chạy script|Workspace, script, lệnh, output, exit, stop|Nút có thể gửi không rõ đích|R118, R114 → RunStatus và TargetPicker|Alt+5, Enter chọn. Run và Paste riêng, hiện đích, không Enter sau paste|
|6 Docker · xem môi trường|Daemon, tên, trạng thái, filter, log|Đếm 0 như kết quả khi lỗi|R067/068 → TableState và ActionMenu|Alt+6, chọn container, mở logs, Esc về dòng. Xác nhận thao tác gián đoạn|
|7 Ports · truy nguồn socket|Proto, địa chỉ, port, PID, process và mở URL|Command dài khi hẹp, Kill sát Open|R103 → ProcessTarget và ConfirmAction|Alt+7, chi tiết theo dòng, hành động theo ID. Không bind Delete trực tiếp|
|8 Review · xác minh thay đổi|Workspace, file, hunk, trạng thái và copy|Card lồng từng đoạn|R112, R107 → ReadOnlyDiff và HunkMarker|Alt+8, đề xuất next hunk, Space toggle khi đang ở marker. Không stage|
|9 Agents · chuyển đúng pane|Live trước, waiting và failed có lý do, Open|Pill dư và chi tiết process dài|R026, R033 → AgentRow chung sidebar|Alt+9 và Next Waiting. Open chuyển tới đối tượng thực, launch tách riêng|
|Shared Context · đọc có quyền|Workspace, reader ID, conversation, role, thời gian và scope|Danh sách ngang lặp, dữ liệu cũ sau đổi reader|R048, R059, R058 → ReaderFilter và Transcript|Mở list, lọc, Enter chọn, Esc hủy. Không tự chọn, không auto-grant. Delete xác nhận|
|Preview và Sync · kiểm tra nguồn|Prompt thực, budget, kết quả, lỗi sync và health|Số liệu kỹ thuật nằm cạnh lỗi không chú thích|R060/061 → ScopeSummary và SyncNotice|Show preview chỉ compile. Refresh khác Rebuild. Disable là lệnh riêng|
|Advanced · chia sẻ có chủ đích|Thread, entry, quyền, pairing, evidence, handoff, export|Ẩn quyền sau tên adapter|R041/044/045/064 → AccessSummary và ShareReview|Chuyển tab không cấp quyền. Chọn target đủ grant, nêu file sắp tạo. Enter trong form không tự gửi|
|0 Settings · cấu hình|Palette, General, Workspaces, Shortcuts, draft|Card kéo hết bề rộng, chữ thừa|R086–102, R132 → SettingRow và ValidationSummary|Alt+0, Tab theo thứ tự, Save, Revert. Không nhận nhầm shortcut trong lúc chỉnh|
|Overlay · lệnh, thông báo, onboarding|Đích và hậu quả, cancel, status gần action|Dialog cho việc nhẹ, toast chứa nội dung nhạy cảm|R004, R015, R053 → CommandPicker, Notice, EmptyStart|Palette mới cần duyệt chord và conflict. Esc trả focus, Enter chạy action mặc định an toàn|

## Trạng thái và nghiệm thu

|Route|Đang tải → trống → lỗi|Hẹp và hỗ trợ tiếp cận|Nghiệm thu|
|---|---|---|---|
|Shell|Restore → chọn workspace → đường dẫn lỗi có đổi root|Overflow liệt kê tab ẩn, đọc tên và phím|1100×650 tới đủ 10 route, không mất close|
|Home|Starting → Launch → exit/restart|Grid khi yêu cầu, border và tên focus|4 pane, resize và zoom giữ PID, không mất cell|
|Files|Đang đọc → chưa chọn → tệp mất|Một cột, nút Back về đúng dòng|Tên Unicode dài, preview text và ảnh đúng path|
|Git|Fetching → clean → ngoài repo hoặc lệnh lỗi|Chi tiết thay list, dấu +/- cùng màu|Stage một lần, branch và diff đúng sau refresh|
|Terminal|Spawn → shell mới → banner có restart|Overflow chip, focus ring độc lập active|2 group × 3 tab, restore đúng ID, IME và ANSI không đổi|
|Tasks|Scanning → không có script → failed start|Output ưu tiên sau Run, exit có văn bản|Dừng đúng job, mất đích thì không dán|
|Docker|Refreshing → không khớp → daemon unavailable|Ẩn cột phụ, logs có tên và close|Không hiện empty khi daemon lỗi, ẩn dừng refresh|
|Ports|Scanning → không match → denied|Command ở detail, tên nút kèm PID|Refresh không đổi mục tiêu, Cancel không signal|
|Review|Loading diff → no changes → không đọc được Git|Hunk label và nút quay lại file|Hash đổi reset mark, summary không ghi Git|
|Agents|Rescan → không cài → CLI failed|Thu detail, status có chữ và nguồn|Hai phiên cùng provider Open đúng, không crash|
|Conversations|Loading → chưa chọn hoặc không có → denied|Inspector dạng sheet, đọc role trước body|≥23 instance chọn cuối, đổi reader bỏ dữ liệu cũ, thử 51 tin|
|Preview và Sync|Compiling → chưa preview → lỗi có nguồn|Bọc controls, token còn thấy, lỗi có nhãn|Đổi reader giữa await không lộ preview, không báo đã gửi|
|Advanced|Đang ghép → chưa có grant → hết TTL hoặc revoked|Thu rail, revoke luôn đến được bằng phím|Không lẫn permission giữa workspace, export không chứa private|
|Settings|Đọc draft → defaults → lỗi cạnh ô|Form một cột có label và lỗi liên kết|Không mất giá trị lỗi, restart giữ config đã lưu|
|Overlay|Pending → không có action → action không còn hợp lệ|Giữ trigger ID và vòng Tab, Enter không mặc định phá hủy|Dismiss đúng một lớp, không phát input vào shell|

### Hợp đồng chi tiết vùng phụ

- Workspace rail mới đọc snapshot do root sở hữu, pinned và live tách bằng nhãn. Không thêm dữ liệu pin nếu config chưa hỗ trợ. Click workspace gọi switch_workspace. Unload nằm trong nhóm có hậu quả và nêu số job. Hiển thị lỗi tại dòng, không xóa khỏi danh sách khi không truy cập được.
- Documents chọn thread, hiện entry và revision, filter và Load more. Share text cho xem trước title, kind, body, nguồn selection và đúng thread. Handoffs hiển thị target xác thực, offer, kết quả xác minh. Export phân biệt clipboard, Markdown và projection trên đĩa. Không tự bật MCP để mở các vùng này.
- Picker lệnh mới chỉ liệt kê action có handler thực. ↑↓ đổi lựa chọn, Enter chọn, Escape đóng. Khi scope thay đổi trong lúc mở phải tái kiểm tra trước khi chạy. Không lập chỉ mục shell history, conversation, hay tự tạo CLI lệnh mới.
- Onboarding là empty có thể sử dụng nhiều lần. Hiện tên workspace, mở terminal và launch agent. Khi chưa cài provider vẫn mở được shell. Không tạo transcript ví dụ hay bật chia sẻ mặc định.
