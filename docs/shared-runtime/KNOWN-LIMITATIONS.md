# Các giới hạn kỹ thuật & Ranh giới hệ thống (Known Limitations)

**Cập nhật:** 2026-12-31

1. **Ranh giới cùng OS User (Same-UID Filesystem Boundary):**
   - Kiểm soát quyền trong `SharedStateRuntime` ngăn lỗi truy cập nhầm giữa các agent tuân thủ hợp đồng (Runtime CLI, MCP adapter, UI). Nó **không** thay thế sandbox mức OS: một tiến trình CLI bất kỳ chạy dưới cùng UID Linux vẫn có quyền đọc trực tiếp file trên đĩa nếu người dùng cấp quyền shell không giới hạn.
2. **Không thể thu hồi ngữ cảnh đã gửi ra ngoài:**
   - Thu hồi quyền (`Private` / `revoke_grant`) chặn ngay mọi truy xuất tiếp theo của runtime, nhưng **không thể** xóa dữ liệu đã từng được gửi lên máy chủ AI bên ngoài trong các lượt trước.
3. **Lưu trữ / Truyền tải ngữ cảnh ≠ Chứng minh AI đã hiểu:**
   - `ContextDelivered` chỉ chứng minh dữ liệu đã được truyền qua adapter; `ContextAcknowledged` kiểm tra cấu trúc và độ mới revision, không đảm bảo suy luận chủ quan của mô hình AI.
4. **Giới hạn thực tế theo từng Provider CLI:**
   - **Agy CLI 1.6.7:** Chế độ `--no-server --output-format stream-json` capture được cả user prompt và final assistant response (`event: "result"`), nhưng Stop hook Level 3 vẫn `UNSUPPORTED` và chưa có automatic before-prompt hook; sử dụng Local Helper / MCP fallback.
   - **Codex CLI 0.179.0:** Trong `codex exec` headless, `.codex/hooks.json` chưa được duyệt qua lệnh `/hooks` tương tác bị Codex chặn vì lý do bảo mật; đường **Local Helper qua `AGENTS.md` + `--runtime-deliver` hoạt động 100% khi MCP tắt** (đã chứng minh TEST B-v6).
   - **Claude Code 2.1.348:** Automatic `UserPromptSubmit` hook (`--settings`, MCP tắt hoàn toàn) đã kích hoạt thật và ghi bản ghi `context_delivery` vào SQLite (`dlv_1af743ecfe0964ddedfd`, 210 tokens), nhưng lượt gọi API cuối cùng bị chặn bởi trạng thái billing bên ngoài (`"Credit balance is too low"`).
   - **Gemini CLI:** Không có binary `gemini` trong `PATH` trên host kiểm chứng, do đó native CLI E2E giữ trạng thái `UNVERIFIED`.
5. **Kiểm chứng giao diện tương tác & đa nền tảng:**
   - Toàn bộ build/test/benchmark được chạy trực tiếp trên **Linux (Fedora 44 x86_64)**. Windows và macOS chưa được chạy trực tiếp trên host này (chỉ kiểm chứng compile/packaging thông qua CI workflow).
   - Kiểm tra trực quan Wayland/X11, gõ tiếng Việt IME `ibus-unikey` Telex trực tiếp, và kéo-thả cửa sổ vẫn cần xác nhận thủ công trên phiên desktop thật.
6. **File Claims mang tính cảnh báo (Advisory):**
   - `file_claim` giúp phát hiện sớm xung đột giữa nhiều agent mà không khóa cứng OS file lock và không bao giờ tự động `git reset`/`stash`/ghi đè file người dùng.
7. **Quy mô benchmark:**
   - Đã đo thực tế 1,000 / 10,000 / 100,000 tin nhắn trên đĩa thật (`~194 MB` ở 100k). Mốc 1,000,000 tin nhắn chưa chạy trong phiên này do giới hạn dung lượng/thời gian (~1.9 GB WAL trên đĩa tạm).
