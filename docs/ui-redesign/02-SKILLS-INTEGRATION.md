# Bộ skill cấp repository

Đã đối chiếu README, metadata SKILL.md, hướng dẫn cài, license, cây file và cơ chế hook trước khi chép. Clone nông vào thư mục tạm, kiểm tra symlink, dùng _validate_skill và _copy_skill của skill-installer cho từng đích chưa tồn tại. Longbridge và AprilNEA hướng dẫn dùng npx skills add. Impeccable có installer riêng, CLI scope và tùy chọn hook. Không dùng npx hay chạy installer dự án bên thứ ba. Không cài plugin, không đổi cấu hình, không kích hoạt hook, không tải engine vào HOME. skills.csv ghi SHA-256 của từng file. Giữ các bản theo provider, không sửa file nguồn upstream.

|Nguồn và commit|Skill đã đặt trong mỗi thư mục skills|Đọc thủ công và áp dụng|Giới hạn|
|---|---|---|---|
|[Longbridge](https://github.com/longbridge/gpui-kit/tree/d0b5782f0769cc0206557027d3bc9d1b5d109d94/skills) Apache-2.0, xem thêm LICENSE-DOCS|gpui-kit|coding-guides, boundary, focus, identity, perf, kiểm tra cửa sổ|gpui_kit và API snapshot không có trong manifest|
|Cùng bản trên|gpui-kit-design-guides|design-guides, hierarchy, density, keyboard, states, review|Dịch sang ThemeTokens, không dùng cx.theme() của Kit|
|[AprilNEA](https://github.com/AprilNEA/gpui-skills/tree/3961d8cb27c345c04b592e79794eff0d278865ed) MIT theo README và front matter, không có LICENSE riêng|gpui|Entity, event-focus, notify, async ownership|Đối chiếu phiên bản 0.3.0 trước code|
|Cùng bản trên|gpui-component|Tách presentation, state, dialog và form|Chưa có crate gpui-component. Chỉ áp dụng pattern|
|[Impeccable](https://github.com/pbakaus/impeccable/tree/af94057be30c3c1363977fe945dbef530aad1c37) Apache-2.0 kèm NOTICE|impeccable 4.13.22|Operate, audit.native, critique, hierarchy, accessibility, polish|Không có bộ đo GPUI. Không chạy browser, engine, usage sharing hoặc hook|

## Xác minh nhận diện

- Codex CLI 0.179.0 dùng .agents/skills. Chạy codex app-server với CODEX_HOME tạm, initialize → initialized → skills/list cho cwd repo, forceReload. Cả năm trả scope repo và enabled true. Không chạy turn model. [Cấu trúc skill](https://developers.openai.com/codex/skills). Mở turn mới để nạp catalog.
- Agy 1.6.7 có cờ disable-slash-commands. [Google](https://antigravity.google/docs/skills/) chỉ .agents/skills, bản phân phối Impeccable có .agent/skills cho Antigravity. Đã đặt cả hai, dùng cùng tên. Nếu trình khách quét cả hai, ưu tiên đường dẫn .agents/skills và không gọi hai lần. Chưa xác nhận tự nhận riêng từng skill trong phiên Agy Neon.
- Claude Code 2.1.348 có mặt. [Project skill](https://code.claude.com/docs/en/skills) ở .claude/skills. Đã kiểm file, chưa gọi slash command trong phiên Claude thật.
- Nếu thiếu trong catalog, đọc trực tiếp SKILL.md và reference trong một cây, ghi phiên bản. Không tự chạy trình cài Impeccable vì README đề xuất design hook và launcher có thể tải engine ngoài repo. Phần áp dụng là đọc tài liệu, không phải chứng nhận engine đã chạy. Bản sao trên filesystem không dùng symlink. Cập nhật theo commit mới cần so sánh hash trước và chỉ thay bản đã được duyệt.

## Đối chiếu bản sao

Các bản sao có một số Markdown dùng dấu cách cuối dòng và launcher .cmd dùng CRLF. git diff --check sẽ báo whitespace trong 10 file upstream mỗi cây. Giữ nguyên byte để kiểm chứng theo commit nguồn. Cờ executable của scripts/impeccable được giữ cho hệ Unix, việc chép không chạy launcher. Dùng evidence/verify.py từ root để phát hiện sai hash. Không thêm rule bỏ qua whitespace vào cấu hình repo.
