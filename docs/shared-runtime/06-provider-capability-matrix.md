# R11 — Ma trận capability của native provider

**Ngày đánh giá:** 2026-12-31  
**Phạm vi:** Agy 1.6.7, Codex 0.179.0, Claude Code 2.1.348, Gemini CLI không có executable trong PATH. Tách capability được mô tả trong tài liệu nhà cung cấp khỏi capability đã chạy thật trên host này.

## Capability theo provider

| Provider | Capture user message | Capture assistant final response | Identify native session | Detect turn completion | Automatic context injection | Cross-agent retrieval | Hoạt động khi MCP tắt |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Codex CLI 0.179.0 | UserPromptSubmit hook cung cấp prompt | Stop + transcript path hoặc structured events; cần kiểm tra final/turn-complete | session_id trong hook; stream có thread/turn ID | Stop, turn/completed trong app-server | SessionStart / UserPromptSubmit có additionalContext | MCP TEST A đọc chính xác sau pairing | CLI hooks/events có thể làm đường; CT Runtime adapter chưa có |
| Claude Code 2.1.348 | UserPromptSubmit hook có prompt | Stop + transcript path / final stream result | session_id trong hook và result | Stop, result event | SessionStart / UserPromptSubmit có thể thêm context | Chưa test | CLI có hook/stream; CT Runtime adapter chưa có |
| Gemini CLI, không cài | BeforeAgent hook nhận prompt | AfterAgent nhận prompt_response | session_id và transcript_path trong hook | AfterAgent sau final response | SessionStart / BeforeAgent có additionalContext | Chưa test | Có mechanism CLI theo docs; CT Runtime adapter chưa có |
| Agy 1.6.7 | PreInvocation có lastUserInput theo docs; bản cài chưa test hook | PostInvocation không nêu final text trực tiếp; Stop cho completion và transcriptPath để adapter đọc | conversationId theo docs; bản cài chưa test | Stop có terminationReason và fullyIdle | PreInvocation có injectSteps theo docs | TEST A đọc requirement và analysis qua MCP | Hook/session có thể là CLI path theo docs; TEST B chưa có Runtime |

## Sáu phương thức tích hợp

Trạng thái “theo docs” là capability được tài liệu provider mô tả, chưa phải adapter CT-Terminal đã kiểm chứng. “Chưa test” nghĩa là chưa chạy provider cụ thể trên host này.

| Phương thức | Codex | Claude | Gemini | Agy | Quy tắc sản phẩm |
| --- | --- | --- | --- | --- | --- |
| Native CLI Hooks | Có UserPromptSubmit/Stop/SessionStart | Có UserPromptSubmit/Stop/SessionStart | Có theo docs; chưa cài | Có theo docs Antigravity; chưa test bản cài | Adapter kiểm tra identity/completion; hook lỗi không đánh dấu capture thành công |
| Native Session File Sync | Hook cung cấp transcript path; schema/độ ổn định chưa kiểm chứng | Hook cung cấp transcript path; schema/độ ổn định chưa kiểm chứng | Hook docs nêu transcript_path; bản cài chưa có | Hook docs nêu transcriptPath; bản cài chưa test | Chỉ đọc path của session được cấp quyền; dedup theo event/revision; không scan sessions unrelated |
| Structured Event Stream | codex exec --json; app-server stream | stream-json + result metadata | stream-json | stream-json trong print mode | Phân biệt print automation với native TUI; chỉ final/turn-complete mới commit completed |
| MCP Adapter | TEST A read pass | Chưa test CLI | Chưa test | TEST A publish pass | Optional adapter gọi Runtime service; không chứa business logic |
| Shared Context Files | Có thể tham chiếu AGENTS.md | Có thể tham chiếu CLAUDE.md | Có thể tham chiếu GEMINI.md | Có thể tham chiếu project instruction file | Chỉ là input tĩnh theo cấu hình provider; không chứng minh đã đọc hay tự đồng bộ |
| Terminal Capture fallback | Có thể phân tích PTY, độ tin cậy thấp | Tương tự | Tương tự | Tương tự | Tắt mặc định; partial output giữ partial; không giả lập keystroke |

Có trong tài liệu không đồng nghĩa CT-Terminal đã triển khai adapter. Hiện chỉ TEST A MCP được chạy end-to-end; không provider nào đã chứng minh full conversation capture vào model conversation của Shared State Runtime.

## Kết quả TEST A và TEST B

### TEST A — MCP Integration

**PASS có giới hạn:** Agy CLI thật publish requirement và analysis tổng hợp vào SQLite qua MCP; Codex CLI thật đọc đúng speaker/body qua MCP read-only grant. Sau restart host, Codex đọc lại hai entry; database còn đúng một requirement và một analysis.

Đây là exact retrieval của entry được agent publish chủ động. Database hiện lưu entry theo kind/author/body, không phải tự capture mọi prompt/final response thành conversation/message record. TEST A không phải Full Conversation Sync.

### TEST B — New Architecture

**CHƯA CHẠY:** R11 chưa có Shared State Runtime, Conversation Store hoặc Provider Adapter path độc lập với MCP. Không suy luận TEST B từ TEST A. R12–R15 phải tạo runtime/store/adapter; sau đó chạy lại với MCP tắt và chứng minh Agy → Provider Adapter → Shared State Runtime → SQLite → Context Resolver → Codex Adapter.

## Fallback an toàn

1. Hooks hoặc structured stream nếu provider cung cấp event/session identity đáng tin cậy.
2. Session file sync theo path do native provider trả về, chỉ trong phạm vi session được cấp quyền.
3. MCP optional retrieval nếu được cấu hình và pair rõ ràng.
4. Shared context projection chỉ khi filesystem reader được phép xem nội dung.
5. Terminal capture chỉ khi người dùng bật rõ ràng; partial response không publish thành final.
6. Nếu không resolve được provider/session/workspace, giữ session unverified và không auto-publish.

## Nguồn tài liệu provider

- Codex: https://developers.openai.com/codex/hooks/ và https://developers.openai.com/codex/app-server/
- Claude Code: https://code.claude.com/docs/en/hooks và https://code.claude.com/docs/en/cli-reference
- Gemini CLI: https://github.com/google-gemini/gemini-cli/blob/main/docs/hooks/reference.md và https://developers.googleblog.com/en/pick-up-exactly-where-you-left-off-with-session-management-in-gemini-cli/
- Antigravity CLI: https://antigravity.google/docs/hooks/?app=cli, https://antigravity.google/docs/mcp/, https://antigravity.google/docs/cli/headless/

Online docs có thể mới hơn bản cài. Agy hooks và Gemini cần test đúng installed CLI trước khi production bật.
