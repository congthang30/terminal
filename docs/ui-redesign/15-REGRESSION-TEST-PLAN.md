# Kiểm thử sau mỗi lần thay giao diện

Tạo HOME và XDG_RUNTIME_DIR tạm, tách session, DB, CLI, Git repo và PATH. Cấm clipboard thật, quyền thật, dữ liệu tài khoản và tự gõ vào PTY. Không giữ dump hoặc screenshot có secret. Chạy cùng baseline trước và sau, lưu ảnh theo commit, state, viewport, scale và compositor. Những ca dưới đây là yêu cầu sau redesign. Xem 14 để biết những lần chạy thực tế.

|ID|Thiết lập và thao tác|Oracle và nguồn đối chiếu|
|---|---|---|
|T01|Build release, mở lần đầu và với session cũ, thử đóng khi bận|Không panic. Empty có lối đi, Cancel giữ PID và focus. A/main.rs và chrome.rs|
|T02|1100×650, 5 màn hình, full và HiDPI. Kéo cạnh, double click vùng title và click icon|Không mất đường tới 10 tab, hit riêng, không double action. nav.rs|
|T03|Mở 1/2/3/4 pane, Columns/Grid/Main stack/Single, kéo splitter rồi zoom|Tỉ lệ hợp lệ, không mất pane, stty size hợp grid. C/layout.rs và layout_tests.rs|
|T04|Hai workspace trùng tên agent. Switch 20 vòng, unload một workspace, quit/reopen|PID cũ sống khi cache, chỉ reap đúng nhóm khi unload. Restore tab, ratio và cwd. config_tests.rs, app_workspaces.rs|
|T05|Terminal hai group, ba tab, title OSC dài, focus qua lại, đóng một tab|Không đóng sibling, không đổi PID khi sidebar chỉ thay selection. V/terminal_*|
|T06|Thử shell và TUI cục bộ. Người kiểm gõ Telex, CJK, emoji, Shift+Enter, copy/paste và middle-click|Không double commit, giữ bracketed paste, SGR, OSC 8, truecolor và scrollback. T/tests.rs và view_ime.rs|
|T07|Mở menu, modal, search và palette từ PTY, thử Esc, Tab, Alt+digit, ClosePane và chord custom|Chỉ một owner nhận phím. Không gửi vào pane ẩn. Không mất focus sau dismiss. T/view_input.rs và A/app_shortcuts.rs|
|T08|Activity từ workspace sạch, launch stub một lần, đếm marker rồi Open, thử pane exit|Một PID mới, Open không launch thêm, không panic. Tách limited với waiting thật. R032/035|
|T09|Tạo ≥23 instance, chọn cuối, xem body, preview reader A rồi đổi B giữa refresh|Chọn đúng ID, đóng list, không thấy preview hoặc body A. Kiểm cả metadata trong lúc await. V/context_runtime_state.rs|
|T10|MCP off, reader khác scope, revoked, expired, cùng pane khác workspace, bật lại|Không mở rộng scope, không rò body. Chạy context_auth_policy, runtime_m13_cross_workspace_revoke và runtime_m11_revoke_error|
|T11|Session đã xóa, session một tin, hai tin, trùng source, 51 message và FTS sau xóa|Không resurrect. Test runtime_sync_deleted và patch F01 độc lập. Không giả pass nếu replay còn Conflict|
|T12|Thread, share selection, handoff, evidence, export dẫn xuất, switch khi pending|Không auto-accept, không ghi ngoài scope. context_handoff, context_evidence, runtime_r21_r24|
|T13|Files binary/ảnh/text/rất dài, filter dotfiles, mất path, Git sạch/bẩn, Review đổi hunk|Preview đúng selection. Review không mutate Git. Stage/commit chỉ trên repo disposable có chủ ý|
|T14|Tasks thiếu script, failed start, Run, Stop, Paste có hoặc không có Home|Dừng đúng job, đích được xác nhận, không tự Enter hoặc lộ output trong log|
|T15|Docker stub unavailable, empty, logs. Ports dùng fixture PID riêng. Hủy Kill|Lỗi khác no matches, hidden ngừng poll, hủy không phát signal. Không thử trên tiến trình máy thật|
|T16|Thử toàn bộ theme, font 8/32, avatar sai, reset và trùng shortcut, Save, Revert|Không thay ANSI ngoài preset, lỗi inline, reload đúng. C/config_tests.rs và shortcuts_edit.rs|
|T17|Kiểm AT-SPI, zoom, focus ring, keyboard-only, reduced motion, nhãn Việt dài trên nền sáng và tối|Không focus trap ngoài modal, trạng thái có tên ngoài màu. Đo contrast theo 05|
|T18|Đo lại 14 cùng cấu hình, 20 lần chuyển panel và 10 chu kỳ mở/đóng|Theo dõi RSS sau idle, PID, subscriptions, frame interval và số lần invalidate. Điều tra tăng đều|
|T19|Tắt runtime, lỗi DB giả lập, provider thiếu, lỗi delivery, mạng không có|Không block UI hoặc tự thay grant. Hiển thị unavailable, không tự nhận ACK|
|T20|Kiểm staging, cargo metadata và full gate|Không thay stack, schema, session format hay permission ngoài phạm vi. scripts/check.sh và release pass|

## Lệnh từ root

```sh
cargo test --locked --offline -p ct-core --test runtime_sync_deleted
cargo test --locked --offline -p ct-core --test context_auth_policy
cargo test --locked --offline -p ct-core --test runtime_m13_cross_workspace_revoke
cargo test --locked --offline -p ct-terminal-view
scripts/check.sh
cargo build --locked --offline --workspace --release
git diff --check
git status --short
```

Repro F01 độc lập trong bản sao tạm của ac42e7f. Áp dụng single-replay.patch bằng git apply ở bản sao rồi chạy test runtime_sync_deleted. Ghi nhận thực tế failed_sessions = 1, message “Conflict: source event was already captured for another message”. Bản gốc chỉ test import đầu của session còn lại. Phiên audit đã bỏ phần test tạm khỏi cây source. Bản vá chỉ thêm assertion, không sửa logic. Không dùng lại target directory với timestamp cũ khi so các checkout.

Bất kỳ thất bại về quyền, gửi nhầm input, session, crash hoặc sai dữ liệu đều chặn release. Phân biệt lỗi baseline với regression. Repro → test đỏ → căn nguyên → thay đổi nhỏ nhất trong phạm vi → test xanh + hành vi lân cận → full gate. Sau hai giả thuyết sai dừng theo CODING_RULES.
