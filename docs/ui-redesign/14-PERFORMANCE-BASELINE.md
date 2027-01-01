# Baseline release · 01/01/2027

Binary ct-app từ cargo build --locked --offline --workspace --release tại ac42e7f. Mutter headless với virtual-monitor, Xwayland riêng, Vulkan phần mềm lavapipe, HOME, XDG_RUNTIME_DIR, PATH và workspace tạm. Mỗi lần khởi động mới có một Shell ở Terminal ngoài số pane Home ghi dưới. Lệnh codex thử in marker rồi sleep, không chạy LLM. Docker là stub unavailable. Bắt hình qua XGetImage ở cửa sổ app. Điều khiển bằng chuột D-Bus của compositor tạm, không inject phím vào terminal.

|Màn hình|Window thực|Home|Mở đến lần đọc ảnh đầu ms|RSS KiB|CPU idle % một lõi|
|---|---|---:|---:|---:|---:|
|1280×720|1280×720|0|413|160268|1.8|
|1366×768|1366×768|1|414|162580|2.8|
|1440×900|1440×900|2 tên dài|405|159820|3.2|
|1920×1080|1672×941|3|404|163224|3.8|
|2560×1440|1672×941|4|417|164584|4.0|
|1800×1050|1800×1050|1|421|163380|2.6|

Một lần mỗi cấu hình. Từ trước spawn tới lần helper đọc ảnh thành công của cửa sổ mapped, polling khoảng 25 ms và có chi phí copy. Không bằng thời gian shell sẵn sàng hay cold start có xóa page cache. Sau khoảng 2 giây đo chênh utime + stime của PID app trong 5 giây qua `/proc/<pid>/stat` và VmRSS cuối mẫu. Không gồm PTY con hoặc compositor. Không tách được ảnh hưởng số pane khỏi độ phân giải. Mẫu 4 pane vượt mục tiêu lịch sử dưới 2%, khác máy và phương pháp, chưa kết luận regression.

## Tương tác và runtime

- Hai PTY thử ở 1440×900. Mỗi lệnh in 1000 dòng rồi 360 dòng cách khoảng 16 ms. Helper đọc ô x=10, y=140 rộng 230 cao 170 mỗi vòng XGetImage cộng nghỉ 4 ms. Lưu monotonic timestamp khi ảnh vùng này đổi, không lưu hash hoặc bytes. 175 thay đổi trong pha output. Khoảng giữa lần đổi p50 33.64 ms và p95 35.09 ms, lần đầu cách mốc phát output khoảng 39.64 ms. Đây là khoảng thay đổi nhìn thấy từ ngoài, không phải thời gian GPU hoặc input latency.
- 40 nấc cuộn cách 50 ms trên pane trái, quan sát 39 lần đổi, lần đầu khoảng 62.69 ms, p50 khoảng 49.91 ms và p95 65.84 ms. Pha này chịu nhịp gửi chuột. So scroll-before.png và scroll-split-after.png, pane phải vẫn ở Frame 0359. Kéo vạch từ khoảng x=720 sang x=860 bằng 35 bước, session lưu 59.72/40.28. Chưa đo được p95 của riêng resize.
- Thêm lần lượt 5 JSONL tổng hợp, hai tin mỗi file, khi Shared Context bật. Poll SQLite read-only mỗi 25 ms tới khi count tăng 2. 23→33 tin. Các mẫu 1210, 1991, 1637, 1258, 905 ms, median 1258 ms. So với tick STATUS_POLL_TICK 1s và tick lẻ gọi poll_context_sync_now. Không đo delivery provider, thời điểm inspector repaint hay đảm bảo tất cả session không lỗi. C/shared_runtime/session_sync.rs chỉ lấy tối đa 3 rollout Codex khớp mỗi lượt. Đã thay đổi mtime theo nhóm để tích lũy 23 conversation thử.
- Tệp evidence lưu số đo. Chạy python3 docs/ui-redesign/evidence/measure.py từ root. Đây là phân tích timestamp, không cần DB cũ. Số lẻ có thể lệch 0.01 ms do làm tròn.
- Chưa đo latency từ phím người dùng, frame time nội bộ GPUI, native GPU, nhiệt và leak dài hạn. Không dùng ước tính thay số đo. Lần sau cố định độ phân giải và đổi riêng số pane, ≥10 mẫu mỗi case, đo median và p95, so cùng compositor. Dùng tracing chỉ metadata trong harness được duyệt. Đặt ngưỡng điều tra tạm khi median chậm hơn 10% qua hai đợt hoặc bộ nhớ tăng đều sau đóng, không coi là SLA.

## Phạm vi ảnh

[screenshots/before](screenshots/before/) giữ cửa sổ gốc, trừ ports-header và close-detail là phần cắt nguyên pixel để loại thông tin process và command. min-window 1100×650 và full-window 2560×1440 qua WM, xác nhận _NET_WM_STATE_FULLSCREEN. Kịch bản chủ động dừng ứng dụng thử sau thu ảnh nên mã thoát khi teardown không phải phép thử graceful quit. Có cảnh báo về XInput ảo và a11y bus, một số lần chụp còn tab trước đã loại. Không chụp desktop cá nhân.

- Home theo 5 kích thước, Files tree, Git ngoài repo, Terminal shell, Tasks rỗng, Docker lỗi, Ports header, Review, Activity, Settings 4 mục. Workspace, layout, launch picker có Missing, modal bận.
- Shared Context khi bật, reader mở/đáy/chọn, message, preview rỗng/đã compile/đổi reader, sync error, Access, Documents, Share, Handoffs, Export. Fixture chứa dữ liệu thử. Không dùng screenshot cũ của người dùng làm baseline.
- Không có global sidebar collapse hoặc palette lệnh để chụp. Chưa xác minh native file chooser, mọi trạng thái transient/loading, waiting provider thật, revoked/denied thật, menu chuột phải hệ điều hành, đầy đủ diff/log, HiDPI, native Wayland Telex và screen reader. Không đánh dấu các trường hợp này đạt.
