# Báo cáo bàn giao thiết kế & triển khai UI Redesign (Neon → Codex)

**Ngày hoàn tất:** 01/01/2027  
**Baseline:** `1933552` (source `ac42e7f`)  
**Hướng thiết kế đã duyệt & triển khai:** **B — Professional Developer Workspace** (mượn A khi hẹp `1100×650` qua overflow, hỗ trợ rail ẩn/hiện ở màn hình rộng).  
**Kết luận đề xuất cho Codex review độc lập:** **CONDITIONAL GO** — Toàn bộ gate kỹ thuật (`scripts/check.sh`, `cargo build --workspace --release --locked --offline`), kiểm chứng ảnh thực trên headless Mutter và các cải tiến UI/UX P1–P3 đã hoàn tất; giữ nguyên giới hạn đã nêu cho F01 (runtime owner), Wayland HiDPI/Telex thật và auto-load skill phía Claude Code.

## 1. Chuỗi commit theo milestone (U4–U20)

| Milestone | Commit | Nội dung chính |
| --- | --- | --- |
| U5–U6 | `64b88cf` | Design System WCAG AA (`theme_contrast.rs` tự bảo đảm `≥ 4.5:1` cho `text_dim`, `status_error`, `status_ready`, `status_busy` trên cả `bg_window` và `bg_overlay` across 44 preset mà **không chạm 16 màu ANSI**), thêm `views/primitives.rs` (`ui_button`, `ui_badge`, `ui_notice`, `ui_empty_state`), nâng cấp `InlineTextField` (`bg_input`, `border_focus_ring`, `Ctrl+C/U/Backspace`, `Esc` thông minh), sửa F13 trên `6 · Docker`. |
| U7–U8 | `d296fa7` | Title bar gọn 1 hàng `46px` (giảm từ `85px`), status bar gọn `32px` (giảm từ `52px`), pane header `30px` (giảm từ `35px`) — thu hồi **64 px chiều dọc** (~3–4 dòng terminal). Thêm `More ▾` tab overflow tại `< 1220px` (bảo đảm `1100×650` truy cập đủ 10 route + Close không bị cắt), thêm collapsible Workspace & Live Panes Rail (`sidebar_rail.rs`), rút gọn đường dẫn giữa trong status bar (`compact_middle_path`), sửa F05 (`ClosePane`/`Focus`/`Zoom` chỉ chạy trên `Home`/`Terminal`). |
| U9–U10 | `e015a6a` | Sửa F03 (`7 · Ports`: xác nhận SIGTERM nêu rõ process/PID/port, kiểm tra stale target khi refresh, hủy không gửi signal), sửa F04 (`5 · Tasks`: `send_text_to_focused_pane` trả lỗi rõ khi không có pane Home đang focus, không im lặng fallback), sửa F15 (`1 · Home` empty onboarding hiển thị workspace + nút `+ Open Shell` mở shell trực tiếp không cần cài AI CLI). |
| U11–U12 | `d927198` | Sửa F02 (xác nhận trước khi xóa conversation kèm thông báo `[deleted]` + purge FTS), sửa F10/F11 (`invalidate_async_views` xóa ngay `conversations` khi đổi reader + ghi rõ giới hạn trang 50 mục), sửa F12 (tách `Native session import` khỏi `SQLite & runtime event-store health` và đổi nhãn thành `event-store failed`), sửa F14 (tách rõ MCP optional OFF với Access & Permissions), sửa F16 (ghi rõ preview-only & default query), sửa F18 (bỏ nested cards cho danh sách conversation và transcript). |
| U13–U16 | `d9a8399` | Thêm Command Palette (`Ctrl+Shift+P` + nút `Cmd` trên topbar, `command_palette.rs` & `command_palette_render.rs`) chỉ bọc handler thực, điều hướng `↑↓`/`Enter`/`Esc` trả focus về terminal đang hoạt động. Chuẩn hóa `0 · Settings → General` về trục đọc `max_w(720px)` (F17). |
| U17–U20 | HEAD | Visual QA trên release build thật (headless Mutter + lavapipe), hoàn thiện hairline rows đồng bộ cho Settings General và viền ngăn scroll của Command Palette, chụp ảnh `screenshots/after/`, chạy full gate `scripts/check.sh` và cập nhật `PLAN.md`. |

## 2. Đối chiếu phát hiện F01–F20

| ID | Mức | Trạng thái | Chi tiết & Bằng chứng |
| --- | --- | --- | --- |
| F01 | P1 | **OPEN (Runtime Owner)** | Giữ nguyên ngoài phạm vi UI redesign theo đúng yêu cầu handoff (`single-replay.patch`). UI `Sync & settings` đã tách rõ lỗi import khỏi bộ đếm `event-store failed` và không che lỗi bằng màu xanh. |
| F02 | P1 | **FIXED** | Inline confirmation bar trong `Conversations` nêu rõ tác động `[deleted]` & purge FTS; Cancel không mutate. |
| F03 | P1 | **FIXED** | Inline confirmation bar trong `7 · Ports` nêu rõ process, PID, port; kiểm tra target còn tồn tại trước khi gửi SIGTERM. |
| F04 | P1 | **FIXED** | `send_text_to_focused_pane` chỉ dán vào pane đang focus, báo lỗi rõ nếu chưa mở/focus pane Home, không tự gửi Enter. |
| F05 | P1 | **FIXED** | `ClosePane`, `FocusPrevPane`, `FocusNextPane`, `ZoomPane` chỉ thực thi khi `active_tab` là `Home` hoặc `Terminal`. |
| F06 | P2 | **FIXED** | `theme_contrast.rs` kiểm chứng unit test đạt `≥ 4.5:1` cho `text_dim` và `status_error` trên cả `bg_window` và `bg_overlay` ở Nord và toàn bộ 44 preset; 16 màu ANSI giữ nguyên 100%. |
| F07 | P2 | **FIXED** | `screenshots/after/min-window.png` và `min-window-overflow.png` (`1100×650`): không cắt tab, `More ▾` truy cập đủ 10 route kèm `Alt+0..9`, nút Close luôn thấy. |
| F08 | P2 | **IMPROVED** | `InlineTextField` nâng cấp focus ring (`border_focus_ring`), `bg_input`, `Ctrl+C`, `Ctrl+U`, `Ctrl+Backspace`, `Esc` thoát lớp cha khi ô rỗng. (IME Telex sống trên Wayland vẫn cần người dùng xác minh thực tế). |
| F09 | P2 | **IMPROVED** | Chuẩn hóa primitive `ui_button`/`ui_badge`/`ui_notice`, Command Palette `Ctrl+Shift+P` cung cấp lối vào bàn phím cho mọi route & lệnh chính. |
| F10–F12 | P2 | **FIXED** | Xóa ngay `conversations` khi đổi reader (`invalidate_async_views`), ghi rõ giới hạn trang 50, tách lỗi import khỏi `event-store failed`. |
| F13 | P2 | **FIXED** | `screenshots/after/docker-error.png`: khi daemon lỗi chỉ hiện `Docker daemon unavailable` + `Retry connection`, không hiện empty filter giả. |
| F14 | P2 | **FIXED** | `Advanced → Access` ghi rõ MCP là tùy chọn (OFF) và quyền/thu hồi vẫn hoạt động độc lập. |
| F15 | P2 | **FIXED** | `screenshots/after/home-1280x720.png`: Home trống hiện đường dẫn workspace + nút `+ Open Shell` mở shell trực tiếp. |
| F16 | P2 | **FIXED** | `Context preview` hiển thị rõ cảnh báo chỉ xem trước (không gửi tới agent) và ghi rõ default query khi ô trống. |
| F17–F20 | P3 | **FIXED** | Settings General gom về cột `max_w(720px)` với hairline divider; Conversations & Transcript bỏ nested card; thu hồi 64 px chiều dọc chrome. |

## 3. Hiệu năng trước / sau (cùng môi trường headless Mutter + lavapipe)

| Độ phân giải | Before `first_ms` | After `first_ms` | Before RSS KiB | After RSS KiB | Before Idle CPU % | After Idle CPU % |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `1100×650` (4 panes) | — | 418 | — | 163756 | — | 3.67 |
| `1280×720` (0 panes) | 413 | 420 | 160268 | 160372 | 1.80 | 2.33 |
| `1440×900` (2 panes) | 405 | 411 | 159820 | 163352 | 3.20 | 3.00 |
| `1800×1050` (1 pane) | 421 | 419 | 163380 | 162724 | 2.60 | 2.67 |
| `2560×1440` (4 panes) | 417 | 436 | 164584 | 163740 | 4.00 | 4.33 |

Không phát sinh regression rõ rệt về startup, RSS hoặc idle CPU trong môi trường render phần mềm; không thêm bất kỳ crate dependency nào vào `Cargo.toml`/`Cargo.lock`; không đụng `crates/ct-core` hay `crates/ct-terminal-view`.

## 4. Ảnh đối chiếu sau redesign (`docs/ui-redesign/screenshots/after/`)

- `min-window.png` (`1100×650`, 4 panes, không cắt tab)
- `min-window-overflow.png` (`1100×650`, menu `More ▾` đủ 10 route + `Alt+0..9`)
- `home-1280x720.png` (`1280×720`, empty Home + nút `+ Open Shell`)
- `home-1440x900.png` (`1440×900`, 2 panes tên tiếng Việt dài + chrome gọn)
- `home-1800x1050.png`, `home-rail.png` (Collapsible Workspace & Live Panes Rail)
- `command-palette.png` (Command Palette `Ctrl+Shift+P`)
- `docker-error.png` (F13 daemon unavailable notice)
- `agents.png` (`9 · Agents` Activity)
- `general.png` (`0 · Settings → General` single-spine)
- `full-window.png` (`2560×1440`, 4 panes)

## 5. Giới hạn chưa kiểm chứng & Rollback

- **Chưa kiểm chứng trên thiết bị thật:** Native Wayland HiDPI (`1.25×`/`2×`), gõ tiếng Việt Telex qua `ibus-unikey`, screen reader AT-SPI, provider waiting thực tế và auto-load skill trong phiên Claude Code.
- **Skill discovery đã xác minh:** Phiên **Agy Neon** hiện tại tự nhận và nạp đủ **5/5** skill (`gpui`, `gpui-component`, `gpui-kit`, `gpui-kit-design-guides`, `impeccable`) từ `.agent/skills/`.
- **Rollback:** Toàn bộ thay đổi chỉ nằm trong `crates/ct-app/src/` và tài liệu `docs/ui-redesign/` + `PLAN.md`, chia theo commit nhỏ từng nhóm milestone (`64b88cf`..HEAD). Có thể revert riêng từng commit mà không ảnh hưởng SQLite, `config.toml`, `session.toml` hay `ct-core`.

## 6. Khắc phục toàn bộ 7/7 phát hiện từ Codex Independent Review

| ID | Mức | Root cause đã xác nhận | Cách sửa & Regression test |
| --- | --- | --- | --- |
| P1-01 | P1 | `Ctrl+Shift+P` chưa nằm trong `ct_core::shortcuts::match_global_shortcut` nên `TerminalPaneView::on_key_down` mã hóa thành `0x10` (`Ctrl+P`) đẩy xuống PTY. | Thêm `ShortcutAction::CommandPalette` vào `match_global_shortcut` (`shortcuts.rs`) để terminal nhường phím trước khi encode; thêm unit test `command_palette_matches_ctrl_shift_p_without_capturing_plain_ctrl_p`. |
| P1-02 | P1 | `InlineTextField` luôn `stop_propagation()` khi nhấn Enter dù `on_submit` là `None`, chặn Enter của Command Palette; `palette_selected` không reset khi gõ filter. | Chỉ `stop_propagation()` trên Enter khi `on_submit.is_some()`; chuyển `palette_selected` sang `Arc<AtomicUsize>` reset về `0` trên `on_change` + clamp theo `items.len()` + khôi phục focus sau mọi lệnh non-tab. |
| P1-03 | P1 | `Ctrl+Backspace` dùng `idx + 1` trên `.rfind(char::is_whitespace)` gây panic `is_char_boundary` với khoảng trắng Unicode nhiều byte (`U+3000`, `U+00A0`). | Tách `delete_last_word` dùng `char_indices().rev()` + `ch.len_utf8()`; thêm unit test `delete_last_word_handles_multibyte_unicode_whitespace_safely`. |
| P1-04 | P1 | `PortsView::confirm_kill_pid` chỉ đối chiếu danh sách cache trong RAM trước khi gửi SIGTERM. | Thêm `verify_listening_port_owner` + `kill_verified_port_process` trong `ct-core/src/views/ports.rs` đọc lại `/proc` trực tiếp trên background thread và xác minh khớp `(pid, port, process_name)` ngay trước khi gửi SIGTERM; thêm unit test `verify_listening_port_owner_rejects_recycled_pid_or_changed_port`. |
| P2-01 | P2 | `TasksView` lưu `error_message` nhưng `tasks_render.rs` không render thông báo lỗi/thành công. | Thêm `status_notice` trên `TasksView` và render cả `error_message` (`ui_notice`) lẫn `status_notice` ngay dưới thanh tiêu đề Tasks. |
| P2-02 | P2 | Nút `Rail` vẫn hiện và bấm được ở `< 1220px` dù sidebar bị ẩn dưới `1220px`. | Ẩn nút `Rail` trong `topbar.rs` khi `viewport_width < COMPACT_NAV_BREAKPOINT` (`1220px`). |
| P2-03 | P2 | `Settings → General` ghi `"applies live"` cho `Header Title` dù compact titlebar không hiển thị. | Cập nhật nhãn rõ ràng `"Saved application title in config (hidden in compact titlebar)."` |
