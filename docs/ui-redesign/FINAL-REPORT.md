# Báo cáo bàn giao · 01/01/2027

**Sẵn sàng để Neon xác minh và thiết kế. Chưa đủ căn cứ nghiệm thu release.** Audit tại ac42e7f trên main. Không thay production UI, business logic, Cargo, cấu hình global hay PLAN.md. Quy định chỉ thay skill và tài liệu của yêu cầu này được ưu tiên. Các mốc U là kế hoạch trong 16 và 17.

|Hạng mục|Kết quả|
|---|---|
|Màn hình|10 route theo nav.rs, chưa tính overlay và subpanel|
|Component|55 nhóm chức năng, 138 điểm dựng hoặc paint có ID. Không coi mỗi div là một component|
|Vấn đề|20 phát hiện. P0 0, P1 5, P2 11, P3 4 theo 05. Không suy diễn P0 bằng 0 đồng nghĩa đã chứng minh an toàn|
|UI nghiêm trọng|1100×650 cắt nhãn Agents và Menu. Chữ dim và error Nord thấp tương phản, chưa có keyboard path rõ cho nhiều nút. Docker lỗi và empty cùng hiện|
|UX nghiêm trọng|Replay một tin gây Conflict. Xóa và SIGTERM có đường gọi trực tiếp. Paste và Close có rủi ro nhắm Home ngoài ý định. F02–05 chủ yếu từ source, không thử xóa dữ liệu hay kill thật|
|Kiến trúc|B · Professional Developer Workspace. Giữ entity terminal, thêm rail co gọn, inspector theo nhu cầu, palette theo scope và status gọn. Chưa phê duyệt thẩm mỹ|
|Skill|5 skill, 3 cây local. Codex 5/5 được liệt kê. Agy và Claude có file, chưa xác nhận auto-load theo phiên. Không có engine Impeccable chạy|
|Roadmap|21 task U0–U20. 2 DONE, 2 PARTIAL, 1 PROPOSED và 16 PLANNED. Không có implementation production nào được đánh dấu xong|
|Thử nghiệm|40 ảnh thật gồm 2 ảnh cắt, 5 độ phân giải yêu cầu, màn hình bổ sung, minimum và fullscreen. 404–421 ms đến lần đọc cửa sổ đầu, 160268 KiB với Home trống. Median 1258 ms từ file tổng hợp tới SQLite|
|Rủi ro|Reentrant GPUI, mất PID hoặc session, sai focus/IME, kết quả async sai scope, đánh đồng preview và delivery, redraw diện rộng|
|Chưa xác minh|Chi tiết ở 14–15. Đặc biệt native Wayland/HiDPI, provider chờ input thật, screen reader, frame time nội bộ và latency bàn phím. Không có usability study với người dùng|
|Mức bàn giao|Có thể bắt đầu review U1/U3 và quyết định U4. Chưa chuyển sang U5. F01 cần owner runtime riêng|

## Đọc bằng chứng theo vấn đề

- [Cửa sổ tối thiểu](screenshots/before/min-window.png) và [fullscreen](screenshots/before/full-window.png) cho thấy vì sao không nên thiết kế chỉ theo màn hình lớn.
- [Cuối danh sách](screenshots/before/reader-end.png), [sau chọn](screenshots/before/conversations.png), [preview trước](screenshots/before/preview.png) và [sau đổi](screenshots/before/reader-changed.png) là các hành vi phải giữ. Đã thấy một lần launch tạo một pane và Open trở về pane khi dùng CLI stub. Không chứng nhận kết nối provider.
- [Lỗi sync](screenshots/before/sync-error.png) hiện 27 agent đã đăng ký, 23 conversation, 23 tin FTS, MCP off và 0 failed event. Có lỗi import độc lập với counter đó. [Repro](single-replay.patch) chỉ dành cho bản sao kiểm thử. Test bổ sung đỏ là kết quả audit, tách khỏi kết quả gate của source nguyên trạng.
- [Kiến trúc](01-PROJECT-ARCHITECTURE.md), [phát hiện](05-VISUAL-AUDIT.md), [baseline](14-PERFORMANCE-BASELINE.md), [roadmap](16-IMPLEMENTATION-ROADMAP.md), [bàn giao](19-NEON-HANDOFF.md) và [prompt](20-NEON-MASTER-PROMPT.md) là đường đọc nhanh. Ghi nhận sản phẩm tham khảo và liên kết nguồn ở 08.

## Gate thực thi

Build release workspace locked offline đạt. scripts/check.sh đạt fmt, clippy, 185 test pass, 3 ignored, giới hạn 300 dòng. evidence/verify.py đối chiếu 266 source, 429 file skill, 138 symbol trong 55 nhóm và liên kết nội bộ. Không sửa code để né test F01. Git diff của bản sao skill có cảnh báo whitespace nguyên bản nêu ở 02.

Hai chi tiết cần đưa vào T09 và T16. V/context_runtime_state.rs::invalidate_async_views dọn message và preview, không xóa ngay danh sách conversations. Kiểm tra metadata trong khi đổi reader bị delay hay thất bại, chưa kết luận có rò rỉ thực tế. C/config.rs chấp nhận font tới 48, A/theme.rs đặt MAX_TERM_FONT_SIZE 32. Thử cấu hình cũ 33–48 và ghi giá trị hiệu lực, không tự ý đổi schema.
