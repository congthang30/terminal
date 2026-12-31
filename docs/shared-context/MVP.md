# MVP · R7.0–R7.3

[Luồng người dùng](README.md) · [Thí nghiệm trước triển khai](SPIKE-R7.0.md) · [Roadmap](ROADMAP.md)

## Biên hệ thống

C/context trong `crates/ct-core/src/` giữ identity, policy, resolver, validation và store. Cụ thể dùng các module identity.rs, policy.rs, entry.rs, resolve.rs, store.rs và schema.rs khi cần. Một ContextStore cụ thể và các hàm thuần đủ cho MVP. Actor do thành phần tin cậy tạo, không deserialize từ model. AppError có code và retryability, không chứa text riêng tư. Không tạo Manager theo entity. GPUI trong ct-app chỉ điều phối và render. ct-terminal-view chỉ cung cấp selection do user yêu cầu. Binary ct-context-mcp tách stdout protocol khỏi GPUI, không truy cập PTY. [Audit](AUDIT.md) ghi chi tiết call path.

**Bất biến** — Không thu terminal buffer, keystroke, reasoning, system prompt hay transcript. Level 1 chỉ lưu trích đoạn đã biên tập và duyệt. Không gửi context qua PTY, không Enter, không tự đọc chat cũ. Monitor hiện dùng cwd, mtime và process hint, tuyệt đối không dùng để authorize. Nếu context lỗi, tiếp tục terminal thường.

## Identity và bằng chứng

|Đối tượng|Bằng chứng cần có|Không chứng minh|
|---|---|---|
|Workspace|Registry local cấp ID ngẫu nhiên theo profile đã duyệt, canonical root là alias. Rename giữ ID, move/recreate/relink phải xác nhận|Quyền chỉ từ cwd, slug hoặc branch|
|Launcher|CT ghi intent, executable tuyệt đối đã duyệt, launch ID mới, owner app run/window|Binary nào thực sự nhận tool|
|Pane|Workspace + app run + window + surface/group + PaneId + generation mới mỗi spawn|Provider hay phiên đã resume|
|Process / AgentInstance|Launch riêng, PID + OS boot + start time, ancestry nếu quan sát được. Wrapper, tmux, SSH và detached có thể làm mất proof|Conversation chỉ từ tên process, env, foreground hoặc PID|
|Connection|Mỗi stdio initialize có connection ID mới. Bootstrap được redeem đúng endpoint hoặc user xác nhận client qua kênh độc lập|Host không multiplex|
|Conversation|Provider + profile opaque + session/conversation ID từ kênh tin cậy gắn với call, hoặc kênh độc quyền đã chứng minh dừng trước mọi đổi phiên|Chỉ có ID từ model, launch flag hoặc hook đến sau khi đọc|
|Turn|Conversation đã biết + event/turn ID và loại output cuối đã xác minh|Task completed chỉ từ Idle/Waiting|

Exact phải ghi rõ đối tượng. High là bằng chứng thiếu mắt xích, Ambiguous là có nhiều khả năng hoặc tín hiệu xung đột, Unknown là không có bằng chứng. Chỉ Exact conversation hoặc bằng chứng tương đương về tính độc quyền mới được cấp thread liên tục. Không nâng mức qua nhiều lần quan sát cùng cwd. Không trust chính lời khai provider của model.

## Ba đường kết nối

### A · Managed Launch

Hiện tại `app_shortcuts.rs::launch_agent_pane` chuyển startup_cmd qua login shell, `pty/session.rs::write_startup_command` thêm LF. Với tích hợp được duyệt, cần đường launch typed riêng, không nội suy shell. Đường cũ tiếp tục cho terminal thường. Mọi phương án sau là **NEEDS SPIKE**.

|Phương án|Cách dùng và gate|
|---|---|
|Capability một lần|CT tạo nonce CSPRNG 256 bit, giữ hash và scope trong RAM, TTL khởi điểm 60 s từ handshake được duyệt. Bind app, workspace, launch, pane generation, epoch và connection. CAS consume trước cấp. Không dùng bearer lâu dài|
|Pipe/FD kế thừa|Ưu tiên thử anonymous pipe riêng, chỉ endpoint cần đọc, đóng đầu thừa ngay. Host có thể đóng fd, spawn trễ hoặc chuyển cho child khác. Không để shell hoặc tool con thừa hưởng. Thiếu bảo đảm thì bỏ|
|IPC challenge local|Ưu tiên thực tế nếu không truyền FD. CT mở endpoint bootstrap ngắn hạn theo user, Unix private runtime dir 0700 và peer credentials, Windows pipe ACL. Xác minh process và ancestry với launch record trước khi trao nonce qua kênh riêng, adapter trả proof trên cùng kênh. Thiếu proof thì không auto-pair|
|Temporary file|Phương án cuối, ngoài repo, exclusive 0600 trong dir riêng, no-follow, mở đúng handle, consume qua CT, unlink khi dùng hoặc timeout. Có risk cùng UID và crash nên mặc định loại nếu không giới hạn được reader|
|Env và config theo launch|Chỉ hint không bí mật như CT_AGENT_ID, CT_PANE_ID, CT_WORKSPACE_ID, CT_THREAD_ID, CT_SESSION_ID local, endpoint locator. Host có thể lọc, clone hoặc giữ qua server. Không đặt secret vào env, argv, prompt, model, log, repo, terminal, Markdown hay config. Per-launch config chỉ khi CLI hỗ trợ và không ghi đè config thật|
|Provider-native identity|Tín hiệu session/fork và hook tin cậy bổ sung. Kiểm quan hệ call với conversation trước trả data. Không dùng hậu kiểm thay enforcement|

Chỉ cần một kênh bootstrap đạt yêu cầu. IPC nếu dùng thuộc CT đang chạy, chỉ phục vụ setup, không là daemon hoặc nơi chuyển body. Khi spawn lazy, intent hết hạn phải được xác nhận lại. Revoke khi đóng, đổi scope, timeout hoặc proof sai. Xóa nonce và endpoint, dọn orphan thuộc app sau kiểm owner, từ chối replay kể cả đồng thời. Không có đường forward nào được coi là đã hoạt động. Quyền kết nối chưa mở quyền đọc.

### B · Manual Launch

Người dùng gõ CLI trong shell. Nếu CLI chưa cấu hình adapter thì chỉ Level 1, không can thiệp process đang chạy. Khi đã có adapter, ưu tiên native UI có thể hiển thị nguyên văn kết quả ghép. [MCP stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) cho phép host bỏ qua stderr.

1. Trong **Agents → Pair existing** user chọn pane cần ghép. CT tạo cửa sổ ghép 60 s. Adapter dùng kênh setup local đã kiểm OS user để đăng ký connection và nhận fingerprint công khai ngẫu nhiên riêng, ví dụ bốn nhóm hex, 128 bit tổng. Proof bí mật giữ ngoài TUI.
2. Nếu host không có UI setup riêng, thử một tool setup tạm `context_pair_info` chỉ khi unbound và user mở cửa sổ ghép. Không input, chỉ trả fingerprint công khai với expiry trong **native tool-result details**. Không workspace, thread, token, data hoặc quyền. CT hiện cùng fingerprint trong dialog kèm pane user chọn, process proof nếu có. User mở chi tiết kết quả gốc, so khớp rồi bấm Confirm, không nhập mã. Không tin bản diễn giải do model viết.
3. Chỉ khi spike xác nhận host hiển thị nguyên văn và phân biệt đúng kết nối mới dùng cách này. Nếu host cache tools/list, kiểm tra khả năng refresh hoặc giữ tool luôn denied sau ghép. Không có trusted display thì tắt setup đó. Không đưa tool thứ tư vào data contract. Nếu có native kênh tin cậy tương đương thì bỏ setup tool.

Ghép tay xác nhận lựa chọn của user cho connection hiện tại. Grant thread cần thêm proof conversation. TTL đề xuất tối đa 8 h cho phiên sống, idle 30 phút, giới hạn bởi expiry sớm nhất và khả năng thu hồi. Revalidate trên từng call. Không mặc định mở quyền lại ngày hôm sau.

### C · Unverified Client

Connection user đã đối chiếu nhưng chưa chứng minh conversation chỉ được xin **một bản tài liệu cố định cho đúng một request**. UI ngoài model hiển thị người nhận chưa xác minh, dữ liệu preview, provider có thể nhận dữ liệu, expiry 60 s. User approve ràng buộc digest, connection, epoch, ref/version, action, lần dùng. UI chọn bản bằng tiêu đề, CT có thể trả duy nhất Ref công khai của bản vừa duyệt qua search bị giới hạn (không liệt kê hay gợi ý). Chỉ read đúng ref đó được tiêu thụ grant, trả một trang đủ giới hạn, không cấp cursor đọc thêm. Với publish duyệt đúng draft và đích, tác giả user-approved unverified. Không list thread. Metadata và body được duyệt cùng một lần, CT dùng scope read:list giới hạn đúng ref đó và read:body một lần. Nếu không xác định được endpoint nhận, host có thể multiplex không kiểm soát hoặc user không thể thấy request cụ thể thì từ chối cả grant một lần, chỉ còn Manual Share trong CT. Không giả định chọn pane là đủ.

## Active Thread và vòng đời

- Default thread của workspace là gợi ý cho launch. UI selected thread là lựa chọn xem của cửa sổ. Pane pin là gợi ý bền theo layout. Authorized thread là grant đã duyệt cho instance/conversation. Connection scope chỉ là giao của grant còn hạn với bằng chứng hiện tại. Không union grant, không fallback sang default.
- Codex 01, Agy 01, Claude 01 có thể cùng pin **Hand Tracking**, Gemini 01 pin **Documentation**. Mỗi header chỉ có tên, badge thread và trạng thái chữ Bound / Pending / Limited. Alt+9 → Context cho phép xem thread khác mà không đổi quyền. “Assign thread” là thao tác riêng, preview phạm vi và xác nhận.
- Switch có hiệu lực tại commit revoke. Dừng request mới, tăng binding epoch, thu hồi grant và mọi cursor cũ, bỏ cache, hủy read, bỏ callback generation cũ. Draft cũ giữ ngoài đường gửi, yêu cầu duyệt lại hoặc hủy, không chuyển sang thread mới. Write commit trước revoke ở thread cũ giữ receipt, write sau phải bị từ chối. Đọc phải kiểm lại ngay trước gửi, không thu hồi được byte đã rời process. Nếu yêu cầu cách ly tuyệt đối cả lúc concurrent switch, phải serialize output với revoke tại broker được cô lập hoặc tắt tích hợp.
- **Context đã vào bộ nhớ hội thoại không thể thu hồi.** Không đổi grant sang thread nhạy cảm khác trong cùng conversation. Tạo conversation sạch, rebind, không carry nội dung cũ. Khi fork hoặc resume có thể kế thừa lịch sử, giới hạn ở scope cũ sau duyệt hoặc tạo phiên sạch.

|Sự kiện|Xử lý|
|---|---|
|MCP reconnect|Connection mới. Có thể khỏi thao tác ghép tay nếu CT còn lease, xác minh lại cùng process, conversation, scope và handshake mới. Không tái dùng nonce|
|CLI restart, pane restart hoặc conversation mới|Instance/generation hoặc binding mới, revoke cũ. Managed launch chỉ tự ghép lại khi proof mới đủ và consent còn áp dụng|
|Resume|So ID provider, profile, workspace, thread và proof. Không lấy --last làm identity. Thiếu proof thì Limited|
|Fork|Binding mới, ghi nguồn nếu biết. Không kế thừa grant|
|Shared server reuse|Nếu không phân được từng call thì không có grant thread, chặn khi đích không rõ|
|Workspace switch|Tách state theo workspace. Pane nền không đổi scope, chỉ giữ grant nếu user cho phép hoạt động nền, mặc định suspend. Unload revoke|
|Archive / restore / reopen|Archive thu hồi grant và chuyển read-only cho user. Restore hoặc mở lại chỉ nhớ pin, không khôi phục capability. Disable tăng policy_epoch và dọn queue/cache|

## Chia sẻ và mức độ tin cậy

Level 1 = Manual Share qua preview và user confirm. Level 2 = Explicit Agent Publish khi user yêu cầu và scope cho phép. Server kiểm consent theo thao tác hoặc chính sách hẹp người dùng chọn, không tự suy ý định từ câu chat. Level 3 = Assisted Auto Publish chỉ khi opt-in theo provider/version, workspace, thread, kind và thời hạn, Exact turn và final thành công. Thiếu proof thì không ingest. Bản explicit có thể khác final.

|Provider|Level 1 và 2|Level 3 cần thử trong R7.0, production sau MVP|Failure và fallback|
|---|---|---|---|
|Codex|1 nếu chọn được, 2 qua stdio có quyền|[Stop](https://developers.openai.com/codex/hooks) session_id, turn_id, last_assistant_message nullable. Tiềm năng tốt nếu terminal outcome rõ|Loại subagent, continuation, null hoặc interrupt → 2 rồi 1|
|Claude|1, 2 nếu tool được phép|[Stop](https://code.claude.com/docs/en/hooks), session_id và last_assistant_message, cần khóa turn ổn định|StopFailure có thể chứa lỗi, SubagentStop và retry không phải final → 2 hoặc 1|
|Agy|1, ưu tiên thử 2 với shared và isolated|[Stop](https://antigravity.google/docs/hooks/?tab=cli) có conversationId, terminationReason, fullyIdle, chưa chứng minh final text. Độ tin cậy thiếu|Không đọc transcriptPath để đoán. Cancel, budget, multiplex → 2 nếu an toàn hoặc 1|
|Gemini|1, 2 tùy quyền tài khoản|[AfterAgent](https://geminicli.com/docs/hooks/reference/) có prompt_response, cần chứng minh final sau retry|Không dùng AfterModel, lỗi/quyền thiếu → 2 hoặc 1|

Mọi Level 2/3 với TUI thật đều NOT VERIFIED. CT không bypass consent hoặc native hook trust. Không tự gửi Enter, tự wake hay tự chạy nội dung.

## Phạm vi vận hành

2–4 agent, 1–3 thread hoạt động, vài chục đến vài trăm entry mỗi thread. Một worker DB lazy mỗi process, bounded queue 64 job hoặc 2 MiB, cache 8 MiB, try_send trả Busy, cancel theo generation. Không giữ lock qua await. GPUI cx.spawn nhận kết quả qua weak entity, coalesce notify, không query trong render. Không sao chép stream PTY. EOF/unload dừng subscription và đóng connection. UI chỉ Monitor/Context, pin, search metadata, preview text thuần, provenance, delete, revoke và indicator. Settings opt-in, kiểm shortcut conflict, giữ Ctrl+Shift+A. Màn hình nhỏ dùng list/detail và quay lại.

Đích nghiệm thu là đúng ref hoặc từ chối, không leak, không nhập ID, fallback hiển thị rõ, crash consistency, phục hồi pin qua restart và terminal tiếp tục khi adapter lỗi. Mọi payload và metadata qua cap, secret filter, loại escape, không ghi raw log. DB 0600/dir 0700 hoặc ACL tương đương. Cùng UID có thể vượt policy qua filesystem. Không triển khai nếu cần cách ly OS mà chưa có sandbox. Ngoài phạm vi gồm tự thu hội thoại, task queue, đồng bộ Git, FTS, daemon, workflow, Level 3 production và stress gate. Xem [RFC](FUTURE-RFC.md).
