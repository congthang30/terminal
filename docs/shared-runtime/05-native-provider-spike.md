# R11 — Native Provider Spike

**Ngày kiểm chứng:** 2026-12-31  
**Trạng thái:** `BLOCKED` — Agy hiện chỉ cho phép MCP server từ cấu hình toàn cục; chưa chạy được đường Agy → SQLite → Codex bằng dữ liệu thử nghiệm.  
**Phạm vi:** CLI thật và MCP stdio; không sửa cấu hình toàn cục, không đọc nội dung hội thoại người dùng.

## Kết quả đã xác minh

| Provider | CLI đã cài | Cách cấu hình quan sát được | Kết quả spike | Mức xác minh |
| --- | --- | --- | --- | --- |
| Agy | `1.6.7` | `--settings` từ chối key `mcpServers`; `agy mcp add` báo sẽ ghi `~/.gemini/config/mcp_config.json`. `agy mcp list` trong thư mục thử nghiệm vẫn cho thấy binary MCP cấu hình toàn cục `/usr/bin/ct-context-mcp`. | CLI thật đã gọi `context_pair_info` và nhận `DENIED`; một lần gọi `context_search` nhận `UNBOUND`. Không đọc được marker thử nghiệm, không publish. | MCP tool invocation thật: PASS; ghép nối và truy xuất qua SQLite thử nghiệm: NOT VERIFIED. |
| Codex | `0.179.0` | CLI cho override `mcp_servers.*` theo lệnh; phiên `codex exec --ephemeral` được cấu hình với server thử nghiệm. | `context_search` bị chặn vì noninteractive exec không thể xin phê duyệt MCP. `approval_policy="never"` cũng từ chối lời gọi MCP. | MCP config được nhận; tool execution: BLOCKED bởi phê duyệt tương tác. |
| Claude Code | `2.1.348` | `--mcp-config` / `--strict-mcp-config` có trong help. | Chưa gọi turn thật trong spike này. | Chưa kiểm chứng. |
| Gemini CLI | Không tìm thấy executable `gemini` trong `PATH`. | Không áp dụng. | Chưa thể chạy. | Không khả dụng trên host hiện tại. |

## Các bước và bằng chứng

1. Chạy `--version` và `--help` của Agy, Codex và Claude; không đăng nhập hoặc cài provider.
2. Tạo host Shared Context tạm trong `/tmp`, SQLite tạm và requirement tổng hợp `NPS-AGY-CODEX-2026-01`.
3. Xác nhận host tạm trả `pair_window_open: true` qua UDS; harness có thể tạo manual pairing trực tiếp và ghi grant chỉ vào DB tổng hợp.
4. Tạo MCP config trong `.agents/mcp_config.json` của thư mục `/tmp` rồi chạy Agy thật. CLI vẫn liệt kê cấu hình toàn cục và gọi binary `/usr/bin/ct-context-mcp`, thay vì binary/UDS tạm; lời gọi pairing bị `DENIED`, truy vấn tiếp bị `UNBOUND`.
5. Thử `agy --settings` với MCP config: CLI báo `unknown setting "mcpServers"`. `agy mcp add` với `XDG_CONFIG_HOME` tạm vẫn cố mở `/home/congthang/.gemini/config/mcp_config.json`; thao tác bị filesystem từ chối và không ghi thành công.
6. Chạy Codex CLI với MCP server tổng hợp, read-only sandbox và ephemeral session. CLI ghi nhận tool approval không khả dụng ở exec mode; lần thử chính sách `never` cũng không chạy tool.
7. Không có message Agy được capture/publish và Codex không đọc được marker. Kết quả này không chứng minh full conversation capture hoặc sync hoạt động.

## Capability matrix tạm thời

| Capability | Codex CLI | Agy CLI |
| --- | --- | --- |
| Native TUI còn được giữ nguyên khi tích hợp MCP | Chưa kiểm chứng trực tiếp; không có thao tác mô phỏng phím | Chưa kiểm chứng trực tiếp; lần chạy là print mode |
| MCP stdio process có thể được khai báo tạm | Có qua `-c mcp_servers...` | Chưa tìm được cách session/project scoped trên bản `1.6.7`; CLI trỏ tới global config |
| Gọi MCP tool tự động ở CLI không tương tác | Bị approval gate chặn | Tool được gọi, nhưng authorization tới host thử nghiệm không được thiết lập |
| Capture toàn bộ prompt và final response | Chưa kiểm chứng | Chưa kiểm chứng; code hiện tại ghi Agy Level 3 `UNSUPPORTED` |
| Giữ nguyên native session identity | Chưa kiểm chứng | Chưa kiểm chứng |
| Full conversation SQLite sync | Chưa kiểm chứng | Chưa kiểm chứng |

## Kết luận và điều kiện tiếp tục

MCP handshake/CLI discovery không đồng nghĩa với full conversation sync. Spike chưa đạt vertical slice Agy → CT-Terminal → SQLite → Codex. Đường an toàn tiếp theo là dùng một cấu hình MCP chỉ dành cho lần thử Agy, bảo toàn bản gốc và khôi phục nguyên trạng sau đó, đồng thời xử lý MCP approval tương tác cho Codex. Hiện chưa được phép sửa cấu hình toàn cục Agy và chưa có provider path nào đã chứng minh capture message tự động.

Native CLI configuration is provider setup, not project database state. Khi được cho phép chạy test cấu hình Agy, cần:

- tạo backup có mode riêng tư;
- chỉ thêm server tạm tới executable/UDS trong `/tmp`;
- xác nhận cấu hình parse và Agy gọi đúng binary tạm;
- chạy test với marker tổng hợp, không gửi dữ liệu hội thoại người dùng;
- khôi phục byte-for-byte cấu hình ban đầu dù test thành công hay lỗi;
- kiểm tra sau cùng không còn process, socket hay MCP entry tạm.

Không dùng kết quả mock/harness làm bằng chứng provider production-ready. Native PTY/TUI hiện không bị thay đổi.
