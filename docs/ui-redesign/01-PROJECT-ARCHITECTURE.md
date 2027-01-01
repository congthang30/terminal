# Kiến trúc đang chạy

Baseline ac42e7f, Cargo.toml, edition 2024. Bốn crate trong workspace. PLAN.md còn sơ đồ cũ ba crate. Dùng manifest và source.csv khi có khác biệt. Đường dẫn viết tắt theo 00.

```mermaid
flowchart TD
 main["A/main.rs · config + session + font"] --> win["GPUI Window · CSD"]
 win --> root["CtTerminalApp · A/app.rs"]
 root --> shell["topbar · statusbar · chrome · popovers"]
 root --> nav["app_nav · render_workspace_content"]
 nav --> home["HomeView / pane_tile"]
 nav --> term["TerminalView / terminal_group"]
 nav --> tools["Files Git Tasks Docker Ports Review"]
 nav --> settings["MenuView / InlineTextField"]
 nav --> agents["AgentsView / Activity"]
 agents --> panel["ContextPanelView / RuntimePanelState"]
 home --> canvas["T/view + canvas + snapshot"]
 term --> canvas
 canvas <--> session["T/session · alacritty_terminal"]
 session <--> pty["C/pty · portable-pty"]
 root --> cache["app_workspaces · cached workspace entities"]
 root --> save["app_shortcuts · C/config · TOML"]
 tools --> backend["C/views · local OS and CLI"]
 panel --> worker["context_actions_sync + context_runtime_actions"]
 worker --> host["C/context/host · SharedStateRuntime"]
 mcp["M · optional adapter / CLI"] --> core["C/shared_runtime · ContextStore methods"]
 host --> core
 core --> db[("per-workspace SQLite")]
 core --> files["projections · derived only"]
```

## Cycle và ownership

1. A/main.rs::main khởi tạo logging, đọc config/session với fallback, tạo window trong suốt theo theme.rs, đăng ký embedded fonts qua assets.rs. Hai đường đóng từ chrome và on_window_should_close cùng phụ thuộc busy. Client resize và drag khác sự kiện trong PTY. Cargo bật wayland và x11 cho GPUI và gpui_platform =0.3.0. Đo thực tế dưới Xwayland, không suy ra native Wayland, macOS hay Windows.
2. A/app.rs::CtTerminalApp giữ 10 Entity và active_tab, active_popover, font, theme, workspace. Render dựng frame, nav chọn child, rồi status, dải resize, popover và modal. Chuyển tab chỉ đổi view được gắn. A/app_nav.rs::select_tab điều khiển visibility Docker/Ports, refresh Git/Tasks/Review, poll Agents và phục hồi FocusHandle của Home hoặc Terminal. Không di chuyển ownership PTY sang sidebar.
3. A/app.rs::new giữ sysstats qua poller, task clock cập nhật root và poll agent/context ở tick lẻ. Task khác kiểm tra font delta và flush dirty mỗi 350 ms. Đây là timer kiểm tra, không bảo đảm debounce tính từ phím cuối. A/app_agents.rs tạo callback và probe. V/agents_view.rs chuyển kết quả sang panel. C/shared_runtime/sync.rs có subscribe/unsubscribe, còn đường UI vừa nêu dùng poll, không suy diễn toàn UI được push.
4. Listener của con gọi callback yếu về cha. A/app_nav.rs::build_menu_view defer khi thay theme/save. V/agents_render.rs::launch_button nhận callback trực tiếp vì A/app_context.rs::launch_agent_pane đọc agents_view. Không bọc lại trong listener giữ mutable lease. Rủi ro panic khi cha đọc lại chính entity. Tách cập nhật async theo owner. Sau await kiểm tra entity còn sống, workspace_epoch, thread_epoch, seq và object ID trước khi notify.
5. A/app_workspaces.rs::switch_workspace và swap_active_workspace thay cụm Home, Terminal, Files, Git, Tasks, Review và đồng bộ các view dùng chung. C/config.rs::workspace_session_slug, write_toml_atomic và A/app_shortcuts.rs::build_session_state lưu cấu trúc, V/terminal_persist.rs lưu group. Giữ cache khác với unload và mở lại sau quit. Không hứa khôi phục tiến trình hay toàn scrollback từ TOML.
6. C/pty/workers.rs::spawn_io_workers đọc và coalesce off-thread. T/session_sink.rs → T/session.rs::drain_frame → snapshot → T/canvas.rs::prepaint, paint. Chiều ngược T/view_input.rs, view_mouse.rs, view_ime.rs → input_encode và FIFO. Giữ alacritty_terminal 0.26.0, portable-pty 0.9.0, cell geometry, IME, selection, SGR, exit và cleanup process group trong C/pty/platform.rs. Không dùng TextField thay terminal.
7. A/app_shortcuts.rs::on_global_key_down xử lý Esc khi confirm, gọi C/shortcuts.rs, tách group Terminal với pane Home. V/text_field.rs tiêu thụ phím riêng. Không tìm thấy action registry cho command palette. Hãy kiểm tra propagation thực trước khi đổi keymap.

## Runtime qua từng giai đoạn

|Pha|Nguồn kiểm tra|Ranh giới UI|
|---|---|---|
|R11–12|docs/shared-runtime/05-native-provider-spike.md, C/shared_runtime.rs, context/host.rs|Điều phối provider độc lập, MCP tùy chọn. Kết quả spike là lịch sử|
|R13|registry_ops.rs, sessions.rs, session_ops.rs|Provider, instance, session tách biệt với tên và pane|
|R14–15|conversations/create.rs, store.rs, batch.rs, retrieval.rs, session_sync*.rs|Kiểm quyền trước body. File native → parse → capture. Tôn trọng deleted_ms|
|R16–17|events.rs, event_store.rs, event_replay.rs, graph/|Sequence, checkpoint và quan hệ có scope. UI không replay tùy ý|
|R18–20|resolver/, compiler/, providers/, delivery.rs, A/app_context_launch.rs|Resolve → compile theo budget → provider. Preview không xác nhận đã gửi|
|R21–23|sync.rs, coordination.rs, verification*.rs, C/context/claim.rs|Delta và freshness, claim advisory, evidence có thể stale|
|R24–25|projections*.rs, V/context_view.rs và context_advanced_render.rs|File export là bản dẫn xuất, phải do người dùng chọn|
|R26–29|C/context/search_fts.rs, shared_runtime/conversations/, M, crates/ct-core/tests/runtime_e2e*, docs/shared-runtime/TEST-RESULTS.md|Search, adapter, E2E, release. Không dùng số cũ làm baseline UI|

Các tên không có tiền tố trong bảng runtime thuộc C/shared_runtime/. Chính sách còn ở C/context/policy_auth.rs và store_grants*.rs. SQLite rusqlite 0.44.0 là nguồn chính. Không coi .ct-context, activity process, MCP on hoặc pin thread là quyền đọc.
