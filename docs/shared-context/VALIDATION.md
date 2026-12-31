# Validation · Review V2 ngày 31/12/2026

Baseline Git fb7f278. Phạm vi chỉ tài liệu và fixture tổng hợp trong thư mục tạm. Không chạy agent prompt, không thiết lập MCP, không bắt đầu R7.0.

|Hạng mục|Kết quả và giới hạn|
|---|---|
|JSON và schema|PASS. Parse bundle và toàn bộ 7 dòng JSONL. Ajv 2020 đã có trên máy, strict compile 12 definitions, kiểm từng ví dụ đúng schema. 6 input âm bị từ chối gồm request_id, thread, verification_status, author tự khai, version 0 và body rỗng. Chưa chứng minh host hỗ trợ dialect hay giới hạn byte nghiệp vụ|
|DDL SQLite|PASS trên SQLite 3.51.2 với file temp, foreign_keys bật, journal mặc định. integrity_check ok và foreign_key_check không lỗi. Không dựa vào test này để duyệt WAL production|
|Ràng buộc|PASS. Chặn FK binding và link chéo thread, head thứ hai, version nhảy cóc, sửa body, duplicate receipt key, duplicate ordinal và hồi sinh superseded|
|Revision và CAS|PASS. Một transaction hai thread cùng r=1 với hai notice. Rollback allocation tiếp theo. Hai OS thread Python dùng hai connection độc lập cùng đọc v1 trước barrier, đúng một CAS thắng tạo v2 ở r=2 và một stale rollback. Thread còn lại giữ r=1. Xóa v2 tại r=3 không hồi sinh v1|
|Operation replay|PASS giới hạn ở uniqueness và truy xuất receipt gốc bằng fixture SQL. NOT VERIFIED với ACK mất trên MCP, retry sau crash, canonical digest và host replay thực|
|Mermaid|PASS. Mermaid CLI có sẵn render cả 5 sơ đồ thành SVG tạm. Chromium cần quyền ngoài sandbox|
|Liên kết và nhất quán|Kiểm đích Markdown nội bộ, fenced blocks, độ rộng bảng, số dòng feedback và câu hỏi. Rà thuật ngữ, roadmap, ownership của contract và mapping tên revision. Không có bộ chứng minh tự động cho nhất quán ngữ nghĩa|
|Repo|scripts/check.sh PASS với Cargo cache đã cấu hình, fmt, clippy, 65 test hiện có, file length Rust. git diff và git diff --cached không có thay đổi tracked. File mới nằm trong docs/shared-context/ và chưa stage|
|NOT VERIFIED|TUI thật, quyền account, bootstrap, fingerprint, multiplex, hook final, chất lượng prompt, số thao tác thực, latency, RAM, WAL đa process, migration và isolation OS. Các câu hỏi nằm ở [spike](SPIKE-R7.0.md)|

Để lặp kiểm tra tài liệu, lấy fenced SQL từ [storage](STORAGE.md) vào DB trống. Tạo hai thread khác ID, một grant thuộc thread đầu, cùng series name ở cả hai, rồi chạy trình tự batch và CAS trên. Với [MCP](MCP-CONTRACT.md), compile mỗi $defs làm root qua $ref local, dùng thứ tự bảy dòng ghi trước khối JSONL. Dữ liệu và script smoke test tạm không phải module ứng dụng.
