# Future RFC · Chưa thuộc MVP

Đây là các phương án sau R7.3, chỉ triển khai khi được duyệt. Mốc và tiêu chí nằm tại [roadmap](ROADMAP.md).

## R8.1 · Evidence

### Git và phối hợp file

|Phương án|Attribution và xung đột|Khuyến nghị|
|---|---|---|
|Shared tree|Không tách tác giả, kể cả khác file có dependency|Mặc định một writer, nhiều reviewer đọc snapshot|
|Advisory claims|Unique path lease báo trùng, agent ngoài hệ thống có thể bỏ qua|Cho parallel khi user chấp nhận, kiểm cả dependency, rename, case và symlink|
|Worktree per agent|Giảm trùng file nhưng nhiều task trong cùng cây|Dùng nếu agent chuyên trách lâu dài|
|Worktree per task|Mỗi task có HEAD/index/files riêng, review reproducible hơn|Ưu tiên khi nhiều writer, user chuẩn bị và chọn sẵn|
|Temporary branch|Tách lịch sử commit, checkout cùng cây vẫn đụng file|Không xem là isolation|
|Patch handoff|Pin base và patch, áp dụng có thể conflict|User review, không tự apply|

[D Git worktree](https://git-scm.com/docs/git-worktree) tách nhiều working tree trong cùng repo. Vẫn chia sẻ một phần metadata, cache, dịch vụ, port và dependency bên ngoài. Worktree pre-existing sạch, một writer được kiểm soát chỉ nâng độ tin cậy theo task, không chứng minh tác giả từng dòng.

**Snapshot ĐX** — Trước task ghi repo/worktree, branch hoặc detached, base HEAD hoặc unborn, trạng thái index, staged diff, unstaged diff, untracked được duyệt, path bytes, mode, hash nội dung và baseline dirty của user. Sau task lấy lại cùng tập, so sánh trước/sau, lưu manifest + diff được duyệt + command test đã lọc, exit code, thời gian và snapshot ID. Dùng Git CLI read-only, disable external diff/textconv, tránh optional locks, không chạy script của repo, path literal sau --, format -z khi hỗ trợ. Không follow symlink, không tự đọc file bí mật/binary lớn. Đo hash bằng thư viện chuẩn đã duyệt, không dùng hash bản preview bị truncate. Kiểm tra fingerprint trước và sau capture/test, đánh dấu unstable nếu thay đổi. Không coi nhiều lần đọc là atomic filesystem snapshot. Conflict/unmerged, submodule và file không đọc được đánh dấu incomplete.

Hai người sửa cùng file hoặc có thay đổi từ trước thì chỉ nói “delta quan sát trong khoảng”, tách agent tự khai khỏi bằng chứng. Review pin snapshot + finding IDs; branch, index, file hoặc base đổi làm stale dù test cũ pass. Crash giữ nguyên dirty state. Non-Git dùng manifest file được duyệt và giới hạn attribution tương tự. Không tự commit, reset, checkout, stash, merge, xóa, tạo branch hay worktree. Xung đột dependency khác path cần integration test trên tổ hợp được duyệt.

## R8.2 · Task

### Task và handoff

Share tạo entry. Offer chứa source, target cụ thể hoặc pool được duyệt, thread, task description, refs và artifact version, expected output, acceptance criteria, priority, created_at, expires_at, attempt, revision, status, result. Đề xuất ở Draft, quyết định giao tại Pending. Tracking độc lập process và quyền native.

```mermaid
stateDiagram-v2
 Draft --> Pending: user dispatch
 Draft --> Cancelled
 Pending --> Accepted: target CAS
 Pending --> Rejected
 Pending --> Expired
 Pending --> Cancelled
 Accepted --> Working: explicit start
 Accepted --> Cancelled
 Accepted --> Blocked: lost lease
 Working --> Blocked
 Blocked --> Working: validated resume
 Blocked --> Cancelled
 Working --> Completed: evidence posted
 Working --> Failed
 Working --> Cancelled: confirmed stop
 Completed --> Verified: human verification
 Completed --> Disputed: missing criteria
```

Agent chưa chạy/busy/không hỗ trợ thì Pending và UI hiển thị, không ép Enter. Chỉ target có grant mới accept; transaction conditional trên status, revision, lease và attempt. Không tự chuyển instance sau restart. Khi mất kết nối giữa lúc chạy thì Blocked/unknown outcome sau lease, cần reconcile trước giao lại. Cancel request khác confirmed stop. Công việc ngoài CT có thể tiếp tục. Failed/Rejected/Expired/Disputed cần offer mới có parent, lý do, cùng lineage, pin revision mới và người duyệt. Chặn duplicate bằng unique key, fencing token, một active attempt, giới hạn hop và phát hiện chu kỳ task + refs + target. Không hứa exactly-once với side effects CLI ngoài DB.

### Handoff sequence

```mermaid
sequenceDiagram
 participant U as User
 participant C as CT
 participant B as Target CLI
 U->>C: approve offer with pinned refs
 C->>C: persist Pending
 B->>C: pull inbox on next user turn
 B->>C: accept with expected revision
 U->>B: authorize work under native permissions
 B->>C: start attempt
 B->>C: complete with evidence
 C-->>U: awaiting verification
 U->>C: verify or open follow-up
```

## R9.x · Từng provider

### Auto publish và ingestion

|Cơ chế|Đúng final và mapping|TUI, version, privacy, chi phí thao tác|
|---|---|---|
|Explicit agent publish|Đúng payload model gửi, có thể khác final hiển thị. Cần binding hoặc xác nhận|TUI giữ nguyên, ít phụ thuộc schema, cần rule hoặc prompt. Preview với grant hẹp|
|Native hook|Có thể thấy final và session. Hook nối tiếp có thể làm agent chạy tiếp|TUI còn, hook không được block lâu hoặc sửa quyết định. Cần opt-in, test từng version|
|JSONL watcher|Chỉ tin file và turn đã xác minh. Không đoán assistant cuối|Schema dễ đổi, đọc nhầm tool/secret. Loại khỏi MVP|
|Structured output|Tách result, tool, status nếu format được test|Phiên headless riêng, không thu TUI đang chạy|
|Wrapper|Know launch ID, không chứng minh text|Không chặn PTY stream, launch có kiểm soát thay đổi một phần workflow|
|ACP|Có lifecycle cho session mình tạo, cần phân loại chunk|Cần client riêng, không gắn TUI đã mở|
|Manual selection|User xác định trích đoạn, không xác nhận role tự động|Giữ TUI, phải preview, không capture nguyên buffer|
|Screen scraping|Không tin cậy do alternate screen, rerender, role lẫn nhau|Loại kể cả fallback tự động|

- **Streaming** chỉ giữ fragment text được phép trong RAM có cap theo session/turn, không publish delta. Nhiều assistant message phải dựa vào final discriminator và terminal success. Loại tool output, thought, hidden reasoning, system, prompt riêng tư, intermediate, cancelled/failed/interrupted. Không settle bằng timer. Nếu hook là pre-stop và không chứng minh được kết thúc sau hook khác, chỉ draft hoặc explicit.
- **Nếu buộc đọc JSONL về sau** chỉ mở file regular đã xác minh, offset theo file identity + provider session + generation, giới hạn byte/line, partial line chờ newline, không ghi fragment riêng tư xuống disk. Rotate, truncate, schema lạ, compaction, resume, restart làm ngừng ingest đến rebind; không tự đọc lại lịch sử. Dedupe bằng provider namespace + conversation + turn + message ordinal và receipt trong cùng transaction với cursor. Không có khóa ổn định thì không tự publish.

## R10 · Retrieval nâng cao

### Context retrieval, knowledge và ngân sách

Giữ [quy tắc phân giải MVP](MCP-CONTRACT.md), đánh giá thêm quan hệ semantic sau khi có corpus. Các lớp dưới đây là đề xuất bổ sung.

|Lớp|Nội dung|Ngân sách khởi điểm ĐX|
|---|---|---|
|L0|Quy tắc workspace công khai được user duyệt, không trích system prompt|256 token ước tính|
|L1|Summary có through_revision, quyết định còn hiệu lực, blocker|512|
|L2|Các entry liên quan, trích dẫn, trạng thái và nguồn|1.024|
|L3|Artifact, diff, bản đầy đủ theo yêu cầu|Trang thêm tối đa khoảng 2.048|

Giới hạn cứng bằng byte UTF-8 và số record, cắt tại ranh giới ký tự, ghi truncated. Ước lượng token không bảo đảm đúng tokenizer từng nhà cung cấp. Dedupe theo entry/version và source turn. Cursor theo revision để lấy delta. Summary sinh bằng template từ requirement, decision, task, kết quả test và các việc mở có refs. Có thể nhận summary từ CLI sẵn dùng theo yêu cầu, giữ nhãn generated và nguồn. Khi source bị xóa hoặc thay thế, loại summary khỏi truy xuất đến khi dựng lại. Không tự biến câu trả lời AI thành quyết định đã duyệt.

## Extended và stress · Giả thuyết ngân sách

**ĐX — mục tiêu để nghiệm thu, chưa phải benchmark.** Baseline là cùng build và workload với feature tắt. Đo thêm riêng chi phí adapter child theo PSS để tránh đếm trùng shared pages.

|Chỉ số|Ngưỡng thử ban đầu trên máy chuẩn local SSD|
|---|---|
|Startup|Disabled không mở DB/scan/spawn, p95 tăng ≤10 ms; enabled lazy, không đợi MCP để vẽ frame|
|UI|p95 frame ≤16,7 ms ở 60 Hz, phần collaboration ≤1 ms/frame, throughput PTY giảm ≤5% so baseline|
|Memory|App active tăng ≤24 MiB cache và worker, adapter mục tiêu ≤10 MiB PSS/connection, báo tổng 20 adapter|
|CPU idle|Tắt gần baseline, 5 client tăng ≤0,5 điểm % một core, 20 client ≤2 điểm %|
|DB/search|p95 indexed lookup ≤10 ms, search 10k ≤50 ms và 100k ≤150 ms, bounded result|
|Publish/retrieval|p95 4 KiB commit ≤100 ms ở 5 writer, ≤300 ms ở 20; read MCP local ≤100 ms không gồm inference/approval|
|Watcher|0 mặc định. Nếu duyệt, 1 pool theo active session, idle không đọc lại file, burst ≤256 KiB/lần|
|Workers|1 DB worker/app, queue 64 và cap 2 MiB, cache 8 MiB, một worker DB/adapter nếu cần. Không worker bổ sung mỗi pane thường|
|Disk|Theo quota của store, đo WAL peak, backup, FTS amplification và thời gian checkpoint|

**Benchmark matrix** — 1 agent đo cold/warm, 5 luồng cộng tác, 10 và 20 writer cùng barrier tạo burst, 50 pane có/không streaming, 100 thread, 10k/100k entry 1–32 KiB với phân bố công khai, session synthetic 1 GiB có partial record. So sánh app tắt, bật không client, mở timeline, search đồng thời publish và switch/unload. 20 adapter vượt RAM hoặc tranh writer là tín hiệu cân nhắc B, không phải lý do mặc định chạy daemon.

Chạy release pin revision, CPU/GPU/driver, OS, SQLite build, dung lượng cache, filesystem và display refresh. Tách cold/hot, ít nhất 30 lần startup và 1.000 operation mỗi profile sau warmup, ghi p50/p95/p99, lỗi, queue depth, dropped hints và max resident. Dùng perf, pidstat, /proc/PID/smaps_rollup, fd/thread counts, iostat, tracing span metadata và EXPLAIN QUERY PLAN. Soak 8–24 h lặp close/restart/switch, kiểm zombie, lease, handle, watcher và RAM sau warmup. Không chạy trên transcript thật. Debounce search 150 ms, cancel request cũ, lazy body, giới hạn cache theo bytes và invalidate khi revoke. Không giữ strong GPUI entity trong loop bị bỏ quên.

## Chỉ xem xét sau khi có bằng chứng nhu cầu

- FTS5 unicode61 remove_diacritics 2 là index dẫn xuất cập nhật trong transaction, hỗ trợ rebuild và purge. Fixture SQLite V1 cho thấy “đăng nhập” khớp NFC/NFD nhưng “dang nhap” không tìm ra “Đăng nhập”. Đánh giá cột fold đ→d và corpus tiếng Việt trước embedding. Tạo summary theo template và nén theo refs, không tự bỏ bằng chứng.
- Advanced propagation chỉ khi truy vấn parent giới hạn không đủ. Thử materialized dependency cache theo revision với kiểm tra lại lúc đọc. Không tự vô hiệu toàn đồ thị.
- FileClaim có unique active(worktree,path_key), owner task, lease, fencing epoch và revoke. Tạo worktree tự động, branch và cleanup chưa được duyệt. Nếu bổ sung cần preview user changes, explicit approval, baseline và recovery riêng.
- Workflow orchestration và Autonomous chỉ với executor có lifecycle và hủy được. Không dùng loop gửi text TUI. Giới hạn thử 5 bước, 1 retry tạm thời mỗi bước, 15 phút, 16k token context ước tính. Hard cost cap mà không đo được thì không chạy. Dừng khi scope đổi, cycle, stale, test fail, user stop hoặc hết budget. Approval trước thay đổi phá hủy, chuyển writer hoặc gửi ngoài. Revoke không bảo đảm dừng CLI độc lập.
- Extended workload gồm 10–20 agent, hàng nghìn entry và nhiều process dài hạn. Stress tách riêng 100k entry, 20 writer, soak 8–24 giờ. Fixture dung lượng lớn cần profile quota riêng. Các ngưỡng trên là giả thuyết để đo.
