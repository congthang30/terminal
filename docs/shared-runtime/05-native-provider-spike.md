# R11 — Native Provider Spike

**Ngày kiểm chứng:** 2026-12-31  
**Trạng thái:** TEST A PASS có giới hạn; TEST B CHƯA CHẠY vì Shared State Runtime/Provider Adapter chưa được triển khai (R12–R15).
**Phạm vi:** CLI thật với marker tổng hợp; thay đổi config Agy chỉ tạm thời, có backup/restore; không dùng hội thoại thật hoặc dữ liệu nhạy cảm.

## Kết quả đã xác minh

| Provider | CLI đã cài | Cách cấu hình quan sát được | Kết quả spike | Mức xác minh |
| --- | --- | --- | --- | --- |
| Agy | 1.6.7 | MCP test entry chỉ được thêm tạm vào config toàn cục qua guard có backup/hash/restore. | CLI thật pair, đọc exact requirement và publish exact analysis vào SQLite tổng hợp. | TEST A publish PASS; full conversation capture chưa được chứng minh. |
| Codex | 0.179.0 | MCP stdio server được khai báo session-only qua CLI override. | CLI thật đọc đúng hai body và author qua read-only pairing; đọc lại sau restart. | TEST A retrieval PASS; TEST B chưa chạy. |
| Claude Code | `2.1.348` | `--mcp-config` / `--strict-mcp-config` có trong help. | Chưa gọi turn thật trong spike này. | Chưa kiểm chứng. |
| Gemini CLI | Không tìm thấy executable `gemini` trong `PATH`. | Không áp dụng. | Chưa thể chạy. | Không khả dụng trên host hiện tại. |

## Các bước và bằng chứng

1. Chạy `--version` và `--help` của Agy, Codex và Claude; không đăng nhập hoặc cài provider.
2. Tạo host Shared Context tạm trong `/tmp`, SQLite tạm và requirement tổng hợp `NPS-AGY-CODEX-2026-01`.
3. Xác nhận host tạm trả `pair_window_open: true` qua UDS; harness có thể tạo manual pairing trực tiếp và ghi grant chỉ vào DB tổng hợp.
4. Agy project config không được CLI dùng trong lần kiểm tra đầu; với sự cho phép rõ ràng, guard chỉ thêm một server tạm vào config toàn cục, rồi Agy gọi đúng binary/UDS của harness.
5. Trước khi có sự cho phép, agy --settings từ chối mcpServers và agy mcp add không thể ghi config. Sau khi được phép, guard backup file, ghi duy nhất test entry và phục hồi nguyên bytes sau khi CLI thoát.
6. Codex CLI dùng MCP server tổng hợp với read-only grant; Codex đọc đúng requirement và analysis, kể cả sau khi host restart trên cùng database.
7. Agy/Codex publish/read thành công cho entry được chọn. Không có capture tự động tất cả message, do đó không gọi đây là full conversation sync.

## Capability matrix tạm thời

| Capability | Codex CLI | Agy CLI |
| --- | --- | --- |
| Native TUI còn được giữ nguyên khi tích hợp MCP | Chưa kiểm chứng trực tiếp; không có thao tác mô phỏng phím | Chưa kiểm chứng trực tiếp; lần chạy là print mode |
| MCP stdio process có thể được khai báo tạm | Có qua CLI override | Đã dùng tạm trong cấu hình toàn cục có guard; file được khôi phục nguyên trạng |
| Gọi MCP tool trong CLI | Đã gọi search/read thành công sau pairing | Đã gọi pair/search/read/publish trong print mode |
| Capture toàn bộ prompt và final response | Chưa kiểm chứng | Chưa kiểm chứng; code hiện tại ghi Agy Level 3 `UNSUPPORTED` |
| Giữ nguyên native session identity | Chưa kiểm chứng | Chưa kiểm chứng |
| Full conversation SQLite sync | Chưa kiểm chứng | Chưa kiểm chứng |

## Kết quả sau khi được phép dùng cấu hình Agy tạm thời

- Config guard sao lưu chính xác file toàn cục, thêm đúng một server ct-r11-native-spike, chạy CLI Agy thật với marker tổng hợp, rồi khôi phục file byte-for-byte.
- Hash sau khôi phục khớp trước test: bcaf48d84dec9fc3c4ed30ec7091cdaaf73ecb5acfa94ccd781d2bdb9bea18b9; entry tạm không còn.
- Agy tìm và đọc đúng requirement, publish analysis body Agy native spike reply: deterministic-blue-17. SQLite ghi author Spike User và Agy Native Spike riêng.
- Codex 0.179.0 qua MCP read-only đọc đúng hai body và author. Sau restart host trên cùng database, Codex đọc lại đúng hai body; row count vẫn một requirement và một analysis.
- Đây là TEST A. Nó xác minh MCP stdio, pairing, persistence và exact retrieval cho entry được publish chủ động.
- TEST A chưa chứng minh tự capture mọi prompt/final response, raw timestamp, native session mapping hoặc retrieval khi MCP tắt. Database hiện lưu entry, không phải conversation/message records.
- TEST B hiện chưa chạy vì Shared State Runtime và provider-neutral conversation store chưa tồn tại; dependency chuyển sang R12–R15, không chặn các milestone đó.

## Kết luận và điều kiện tiếp tục

MCP handshake/CLI discovery không đồng nghĩa với full conversation sync. TEST A exact publish/read/restart đã pass qua MCP; TEST B chưa chạy. Native hooks, session-file, structured-stream và MCP adapter phải được đánh giá riêng theo docs/shared-runtime/06-provider-capability-matrix.md.

Cấu hình CLI toàn cục chỉ được thay đổi tạm theo quyền người dùng. Guard đã sao lưu, thêm một entry, khôi phục byte-for-byte và kiểm tra SHA-256.








Không dùng kết quả mock/harness làm bằng chứng provider production-ready. Native PTY/TUI hiện không bị thay đổi.
