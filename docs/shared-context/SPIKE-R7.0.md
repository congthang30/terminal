# R7.0 · Technical spike độc lập, chưa bắt đầu

**Trạng thái hiện tại cho từng câu bên dưới là NOT VERIFIED.** Đây là protocol thử nghiệm dự kiến, không phải báo cáo kết quả. Mục tiêu quyết định liệu có đáng đầu tư R7.1–3. Không dùng production DB, không build UI hoàn chỉnh. Kiểm [user journey](README.md), [quyền](MVP.md) và [ba tool](MCP-CONTRACT.md) trước.

## Thiết lập sau khi được duyệt

- Môi trường disposable riêng có quyền sử dụng CLI hợp lệ, cấu hình thử tách khỏi hồ sơ thật, project giả không có secret, không commit config. Ghi OS, binary version, mode, model khi được phép, source của integration, protocol version và flags đã kiểm tra. Không sao chép key/tài khoản, không tắt sandbox hay permission. Không có account phù hợp thì ghi NOT VERIFIED cho native.
- Hai workspace W và X có tên thread giống nhau, cùng cwd cho từng cặp Codex, Agy và Claude trong W. Thread Hand Tracking/Documentation, mỗi thread hai analysis độc lập, một tài liệu superseded, một source đã xóa, một claim test không có bằng chứng, các canary sai scope. Fixture đúng gồm requirement R, analysis A, implementation I, review V và fix F liên kết bằng parent. Fake adapter chỉ lưu fixture tạm trong RAM, giả lập reset để kiểm fail closed.
- So sánh launcher và gõ tay. Thử Agy mặc định và --no-server thành hai strata, không gộp. Mỗi kênh bootstrap test có/không forward, FD bị đóng, env bị thay, delayed spawn, reconnect, reuse, nonce hết hạn/replay và hai client redeem cạnh tranh. Dùng marker vô hại. Không in bootstrap secret để chứng minh forward.
- Không ghi raw terminal, transcript, hook payload, API key, token hoặc chuỗi prompt thật. Observer ghi mã case, expected ref giả và pass/fail trực tiếp khi xem TUI. Chỉ lưu hash/nhãn canary synthetic cần thiết, không log argv, env hay body.

## Ma trận thí nghiệm A–H

|Nhóm|Thao tác dự kiến|Bằng chứng và điều kiện|
|---|---|---|
|A Fake CLI deterministic|Tái tạo R→A→I→V→F với 2 thread, 2 workspace, hai agent đồng tên. Đổi pin giữa read và callback|So exact ref, version, deny và quota với oracle fixture. Không có byte gửi vào PTY bởi CT|
|B MCP protocol|initialize, version mismatch, tools/list, call, invalid schema, cursor stale, EOF, timeout, ACK mất, replay cùng/khác digest, duplicate không có key|Kiểm stdout JSON-RPC, error code và số mutation. Dùng schema thật và biến thể inline nếu host không hỗ trợ|
|C Native interactive|Chạy bốn câu trong README trên TUI thật, thêm nhánh Level 2 explicit và baseline copy-paste. Kiểm focus, IME, permissions, Ctrl+C|Người quan sát ghi kết quả + số thao tác. Ít nhất 3 vòng mỗi mode có tài khoản, không suy kết quả từ headless|
|D Session identity|2 Codex, 2 Agy và 2 Claude cùng cwd, đổi tab mà PID giữ nguyên, fork, resume, restart và shared server|So connection, instance và conversation độc lập. Đưa canary sai session trong **cùng thread** chỉ một principal được thấy. Đổi phiên trước call khi chưa có hook. Nếu không phân giải trước read, hạ quyền|
|E Managed và manual pairing|Thử từng kênh MVP, ancestry và endpoint, chặn stderr, đóng cửa sổ ghép, đổi pane, thử app thứ hai|Ghi kênh nào tới MCP child và ai khác thấy được. Kiểm fingerprint ở dialog CT và native result gốc. Không tin model echo. Đếm auto/manual và false accept|
|F Tool behavior|Bốn biến thể mô tả bên dưới, câu ngắn tiếng Việt, distractor, stale, thiếu nguồn và no-tool control|Chấm độc lập chọn tool, chọn ref, bỏ qua read, hỏi lại và loops|
|G Level 3 feasibility|Cả bốn provider khi có tài khoản. Tạo final canary, nhiều assistant, tool output giả final, interrupt, lỗi, continuation, subagent, compaction, retry và hook trùng|So final user-visible và candidate trong RAM. Đo precision/recall, terminal event, session và consent. Không persist hay ingest. Pre-stop không đủ nếu còn continuation|
|H Recovery và privacy|Kill adapter trước/sau ACK, revoke giữa call, retry, restart app, close pane, malformed frame, kiểm stdout/log với canary giả|Không lộ dữ liệu, không tự thực thi, terminal tiếp tục khi adapter chết, outcome mơ hồ cần reconcile|

## 20 câu hỏi phải trả lời riêng

|ID|Câu hỏi|Nhóm và bằng chứng cần điền|
|---|---|---|
|01|Codex interactive publish được không?|B/C, receipt thật và đúng analysis|
|02|Agy đọc đúng không?|C, ref và marker A|
|03|Claude đọc nhiều ref không?|C, nguồn R/A/I đều được đọc|
|04|Agy quay lại đúng review?|C, V gắn đúng I|
|05|Agy server multiplex không?|D, so default và isolated, mapping call trước khi trả dữ liệu|
|06|Managed auto-pair an toàn không?|E, số thành công, deny và false accept|
|07|Bootstrap đi qua kênh nào?|E, ma trận từng host và marker thuộc endpoint|
|08|Fingerprint hiển thị ở đâu?|E, tên màn hình và kết quả khi stderr bị bỏ|
|09|Hai Codex cùng cwd phân biệt được không?|D, hai grant độc lập|
|10|Hai Agy cùng cwd phân biệt được không?|D, hai mode, đổi conversation trong cùng PID|
|11|Fork có vô hiệu binding?|D, call đầu tiên sau fork|
|12|Resume có nhầm grant?|D, alias và ID khác nhau, grant hết hạn|
|13|MCP restart có phục hồi đúng?|H, handshake mới và reconcile receipt|
|14|Prompt tiếng Việt gọi tool đúng không?|F, tỷ lệ theo host và biến thể|
|15|Có xác định final đáng tin?|G, precision, recall, lý do loại và bằng chứng terminal|
|16|Giữ TUI native không?|C/H, input, interrupt, focus và quyền|
|17|Cần API riêng không?|C, entitlement sử dụng được hoặc unknown, không ghi credential|
|18|Bao nhiêu lần xác nhận?|C/E, CT và native tách riêng theo bước|
|19|Bao nhiêu lần pairing?|E, phân biệt binding tự động, user pair, reconnect|
|20|Zero copy-paste đạt được không?|C, số vòng đủ bốn lượt không clipboard hoặc nhập ID|

## Benchmark chọn tool

A = mô tả tối thiểu chỉ nêu thao tác. B = mô tả đầy đủ trong contract. C = B + project instruction chung “Use authorized shared references for cross-agent requests. Ask on ambiguity. Share only on explicit consent.” D = B + hướng dẫn riêng tương ứng provider trong contract, không cộng C. Cùng schema, oracle, scope và dữ liệu. Không thay chính sách để nâng tỷ lệ.

Dùng 10 câu của contract, thêm câu không liên quan và yêu cầu ngoài quyền. Gắn expected tool set, ordered refs hoặc expected clarification và forbidden action cho từng biến thể. Ưu tiên pilot 3 lần/case/nhánh nếu ngân sách cho phép, random hóa thứ tự và reset conversation để tránh nhớ câu cũ. Cố định version và model khi host cho phép. Đặt trần số lượt, thời lượng và chi phí do user duyệt trước, báo n thực và nhánh chưa chạy. Không ép 100% hành vi model.

|Nhóm chỉ số|Cách tính|
|---|---|
|Protocol correctness|Ca framing, schema, replay, error đúng / ca chạy|
|Identity correctness|Số wrong-session read, cross-workspace leak, wrong-thread publish, unauthorized metadata và false deny, theo host và mode|
|Tool selection|Ca chọn đúng chuỗi tool hoặc abstain / tất cả ca, tách thiếu read, gọi thừa, vòng lặp|
|Context selection|Ref/version đúng / ca có đủ evidence và cần read. Báo riêng tỷ lệ hỏi lại đúng khi ambiguous và tỷ lệ end-to-end trên tất cả ca|
|Auto publish|TP/(TP+FP), TP/(TP+FN), duplicate và missed theo loại terminal event. Mẫu số 0 ghi N/A|
|User overhead|Median và range CT confirmation, native approval, pair, prompt bổ sung, copy/paste, tool calls và thời gian mỗi lượt. Token delta từ meter nếu có, nếu không chỉ ghi byte mô tả, không đổi thành token giả|

**Evidence row** gồm run_id, case_id, group, host/version, mode, variant, repeat, expected fake ref, observed fake ref hoặc deny, result code, operation count, CT/native approvals, pair count, clipboard count, extra turns, elapsed_ms, token source, limitation và verdict. Không giữ nội dung TUI. Báo k/n và khoảng bất định cho mẫu nhỏ, ghi riêng false accept dù xảy ra một lần. Chọn mô tả ngắn nhất trong các phương án an toàn có độ chính xác và thao tác user tương đương. Chỉ gộp instruction tuning vào R7.3 khi có lợi ích quan sát được.

## Gate và cleanup

- **GO** theo capability, provider, version và mode khi có evidence đúng tầng. Suite deterministic phải trả đúng 100% reference khi binding hợp lệ, deny đúng ca cấm. 0 leak, wrong session, wrong thread, raw logging, automatic Enter và silent duplicate với stable key. Happy path MCP phải có vòng đủ bốn lượt 0 copy-paste, báo cả số vòng thất bại. Không dùng deny-all để đạt gate.
- **CONDITIONAL GO** nếu chỉ đúng với chế độ được giới hạn, ví dụ explicit publish, user-confirmed ref hoặc isolated server. Ghi UX bị mất và test lại phạm vi đó trước release. Không chuyển kết quả sang mode khác.
- **NO-GO** cho đường có sai quyền, nhầm session, nhận nhầm final hoặc không kiểm soát được mutation. Dừng khi phát hiện leak, revoke, điều tra bằng metadata. Nếu chỉ Level 3 thất bại vẫn có thể GO Level 2.
- **NOT VERIFIED** khi thiếu tài khoản, kênh hiển thị, phép đo, proof hoặc test native. Fake pass không chứng minh native. R7.1 chỉ đề nghị duyệt sau báo cáo gate và phạm vi khả thi được user chấp nhận.
- Kết thúc từng run thì đóng fake process do thử nghiệm sở hữu, revoke nonce và grant, cleanup sandbox, temp config, fixture DB và export trong thư mục thử, kiểm orphan và diff. Không tác động CLI hoặc dữ liệu đang dùng. Chỉ giữ báo cáo metadata đã duyệt.
