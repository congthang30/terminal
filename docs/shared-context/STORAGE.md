# SQLite · Nguồn chuẩn cho lưu trữ V2

Một DB local mỗi workspace dưới data_local_dir/ct-terminal/contexts/<opaque-id>, không mở theo path model cung cấp. Registry local chỉ ánh xạ profile và canonical alias đã được xác nhận. SQLite là nguồn duy nhất, Markdown export một chiều khi user yêu cầu. Không cần index.json. [MVP](MVP.md) quy định binding, [MCP](MCP-CONTRACT.md) quy định operation identity.

## DDL minh họa

Chạy trên DB trống. Cột *_ms dùng UTC. Registry, OS identity và proof bootstrap không nằm trong DB này. grant_binding lưu metadata quyền, không có secret. Quyền runtime còn cần kiểm chứng connection sống. Lifecycle là trạng thái xuất bản, freshness được đánh giá khi đọc kể cả khi cột chưa đổi. Không dùng một enum cho cả ba chiều.

```sql
PRAGMA foreign_keys=ON;
CREATE TABLE workspace(
 singleton INTEGER PRIMARY KEY CHECK(singleton=1),
 id TEXT NOT NULL UNIQUE, store_epoch TEXT NOT NULL,
 policy_epoch INTEGER NOT NULL, enabled INTEGER NOT NULL CHECK(enabled IN(0,1)),
 current_revision INTEGER NOT NULL DEFAULT 0 CHECK(current_revision>=0)
);
CREATE TABLE thread(
 id TEXT PRIMARY KEY NOT NULL, title TEXT NOT NULL,
 archived INTEGER NOT NULL DEFAULT 0 CHECK(archived IN(0,1)),
 last_changed_revision INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE grant_binding(
 id TEXT PRIMARY KEY NOT NULL, thread_id TEXT NOT NULL REFERENCES thread(id),
 principal TEXT NOT NULL, instance_id TEXT NOT NULL, connection_id TEXT NOT NULL,
 conversation_key TEXT, binding_epoch INTEGER NOT NULL, policy_epoch INTEGER NOT NULL,
 scope_json TEXT NOT NULL CHECK(json_valid(scope_json)),
 expires_ms INTEGER NOT NULL, revoked_ms INTEGER,
 UNIQUE(thread_id,id)
);
CREATE INDEX grant_connection ON grant_binding(connection_id,expires_ms);
CREATE TABLE entry(
 id TEXT PRIMARY KEY NOT NULL, thread_id TEXT NOT NULL REFERENCES thread(id),
 binding_id TEXT, author TEXT NOT NULL, source TEXT NOT NULL, source_turn TEXT,
 series TEXT NOT NULL, version INTEGER NOT NULL CHECK(version>0),
 kind TEXT NOT NULL, body TEXT, metadata TEXT, created_ms INTEGER NOT NULL,
 created_revision INTEGER NOT NULL, changed_revision INTEGER NOT NULL,
 deleted_revision INTEGER, lifecycle TEXT NOT NULL DEFAULT 'effective'
   CHECK(lifecycle IN('effective','superseded','deleted')),
 freshness TEXT NOT NULL DEFAULT 'valid' CHECK(freshness IN('valid','potential','stale')),
 verification_status TEXT NOT NULL DEFAULT 'reported'
   CHECK(verification_status IN('reported','observed','snapshot','human')),
 UNIQUE(thread_id,id), UNIQUE(thread_id,series,version),
 FOREIGN KEY(thread_id,binding_id) REFERENCES grant_binding(thread_id,id),
 CHECK(changed_revision>=created_revision),
 CHECK((lifecycle='deleted' AND deleted_revision IS NOT NULL AND deleted_revision=changed_revision
        AND body IS NULL AND metadata IS NULL)
    OR (lifecycle<>'deleted' AND deleted_revision IS NULL AND body IS NOT NULL
        AND metadata IS NOT NULL AND json_valid(metadata)))
);
CREATE UNIQUE INDEX one_head ON entry(thread_id,series) WHERE lifecycle='effective';
CREATE INDEX lookup ON entry(thread_id,kind,author,created_revision DESC,id);
CREATE INDEX timeline ON entry(thread_id,created_revision DESC,id);
CREATE TABLE link(
 thread_id TEXT NOT NULL, child TEXT NOT NULL, parent TEXT NOT NULL,
 relation TEXT NOT NULL CHECK(relation IN('depends','history','supersedes')),
 PRIMARY KEY(thread_id,child,parent,relation), CHECK(child<>parent),
 FOREIGN KEY(thread_id,child) REFERENCES entry(thread_id,id),
 FOREIGN KEY(thread_id,parent) REFERENCES entry(thread_id,id)
);
CREATE INDEX affected ON link(thread_id,parent,relation);
CREATE TABLE receipt(
 thread_id TEXT NOT NULL, principal TEXT NOT NULL, namespace TEXT NOT NULL,
 operation_key TEXT NOT NULL, digest TEXT NOT NULL, entry_id TEXT NOT NULL,
 committed_revision INTEGER NOT NULL, created_ms INTEGER NOT NULL,
 PRIMARY KEY(thread_id,principal,namespace,operation_key),
 FOREIGN KEY(thread_id,entry_id) REFERENCES entry(thread_id,id)
);
CREATE INDEX candidate ON receipt(thread_id,principal,digest,created_ms);
CREATE TABLE change_notice(
 workspace_revision INTEGER NOT NULL, ordinal INTEGER NOT NULL CHECK(ordinal>=0),
 thread_id TEXT REFERENCES thread(id), entity_id TEXT NOT NULL, kind TEXT NOT NULL,
 PRIMARY KEY(workspace_revision,ordinal)
);
CREATE TRIGGER sequential_version BEFORE INSERT ON entry
WHEN NEW.version<>1+COALESCE((SELECT MAX(version) FROM entry
 WHERE thread_id=NEW.thread_id AND series=NEW.series),0)
BEGIN SELECT RAISE(ABORT,'version gap'); END;
CREATE TRIGGER immutable_entry BEFORE UPDATE ON entry
WHEN OLD.lifecycle='deleted' OR NEW.id<>OLD.id OR NEW.thread_id<>OLD.thread_id
 OR NEW.series<>OLD.series OR NEW.version<>OLD.version OR NEW.created_revision<>OLD.created_revision
 OR NEW.created_ms<>OLD.created_ms OR NEW.kind<>OLD.kind OR NEW.author<>OLD.author
 OR NEW.binding_id IS NOT OLD.binding_id OR NEW.source<>OLD.source
 OR (OLD.lifecycle='superseded' AND NEW.lifecycle='effective')
 OR (NEW.lifecycle<>'deleted' AND (NEW.body IS NOT OLD.body OR NEW.metadata IS NOT OLD.metadata
                                  OR NEW.source_turn IS NOT OLD.source_turn))
BEGIN SELECT RAISE(ABORT,'immutable entry'); END;
```

DDL minh họa cần SQLite hỗ trợ JSON, RETURNING và partial index. Kiểm build thực. Core là writer duy nhất ở cấp API, không expose SQL. Cấm hard DELETE, UPDATE link và INSERT OR REPLACE ở API. Mọi link chỉ tạo khi thêm child, parent phải tồn tại trước child trong thứ tự insert của batch. Kiểm parent cùng thread và không trỏ chính nó, không chấp nhận future ref. Cách này ngăn chu trình mà không cần graph engine. Foreign key chỉ kiểm quan hệ, không chứng minh authorization, CAS hay tính đúng của revision.

## Một allocator và một commit

1. Canonical validation và preview ngoài transaction. Trên mỗi connection bật foreign_keys. [BEGIN IMMEDIATE](https://sqlite.org/lang_transaction.html) giành writer trước kiểm đọc–sửa–ghi. Kiểm workspace ID, store_epoch, policy, grant, binding epoch, TTL, thread, quyền refs rồi tra receipt. Replay hợp lệ trả receipt cũ dù head đã tiến, không cấp quyền đọc body. Trùng key khác digest báo CONFLICT. Receipt trỏ tombstone trả GONE cho actor còn quyền. Không tiết lộ sự tồn tại cho actor khác.
2. Kiểm expected head và dependency hiện tại. Chỉ khi có mutation mới chạy đúng một lần `UPDATE workspace SET current_revision=current_revision+1 WHERE singleton=1 RETURNING current_revision`. Kết quả r dùng chung cho **toàn bộ** mutation của transaction, kể cả nhiều thread. Từ chối mutation nếu vượt miền số nguyên an toàn của wire contract. Không có revision độc lập cho thread, không UNIQUE trên created_revision. Transaction chỉ đọc, no-op, receipt replay và maintenance checkpoint không tăng r.
3. Insert gán created_revision = changed_revision = r. Supersede dùng conditional update theo thread, series, id, version và lifecycle effective. Nếu row count khác 1 rollback toàn bộ và báo STALE_VERSION. Chuyển head cũ sang superseded với changed_revision=r trước insert version max+1 và link supersedes. Chỉ author được phép hoặc user duyệt. Core lưu trường nhận dạng và nguồn dưới dạng opaque ID, không lưu tên nhạy cảm ở cột bất biến. Không merge ngầm hai writer. Receipt và link thuộc cùng transaction.
4. Verification, archive, policy, grant, stale flag và delete là mutation. Delete đặt deleted_revision=changed_revision=r, lifecycle deleted, xóa body, metadata, source_turn, cache và dữ liệu dẫn xuất do CT quản lý. Giữ opaque tombstone và số version. Không phục hồi bản cũ. Ghi last_changed_revision=r cho từng thread bị chạm. Thay đổi toàn workspace có notice thread_id null, tăng epoch phù hợp. Chèn notice (r,0..n-1) theo entity, COMMIT trước ACK. ROLLBACK hủy cả r chưa commit, số đó có thể được dùng lại. Writer thứ hai thấy trạng thái sau commit hoặc Busy. Không công bố r chưa commit.
5. App poll revision bằng worker khi có subscriber. Load notices keyset (workspace_revision,ordinal) theo thứ tự, hoàn thành toàn bộ r trước khi đánh dấu đã nhận r. Buffer trang theo giới hạn hoặc full reload khi gap/compact. Dedupe và bỏ callback epoch cũ. Cursor search/read gắn workspace, store_epoch, policy_epoch, binding_epoch, principal, thread, filter, watermark current_revision, vị trí và TTL. Bất kỳ commit mới làm cursor MVP cũ hết hiệu lực. Quá nhiều restart là tiêu chí cân nhắc snapshot riêng sau này. Không đọc byte qua cursor đã revoke.

## Phiên bản, độ mới và bằng chứng

```mermaid
stateDiagram-v2
 [*] --> Effective: publish v1
 Effective --> Superseded: CAS and insert next version
 Effective --> Deleted: remove head
 Superseded --> Deleted: remove history
 Deleted --> [*]
```

- Latest published là version lớn nhất từng cấp kể cả tombstone, chỉ trả metadata được phép. Effective là head đang được chọn, tối đa một hàng. Latest verified phải nêu loại bằng chứng yêu cầu và version cụ thể, có thể là lịch sử. Không dùng nó thay cho head hiện tại. Xóa head để series không có head, muốn tiếp tục thì tạo series mới có xác nhận. Không sửa body tại chỗ.
- Bản v1 effective cùng v2 published stale trong **cùng series** là bất hợp lệ ở MVP. Khi v2 được publish thay v1, v1 đã superseded. V2 có thể trở nên stale trong khi vẫn giữ vị trí effective. Lúc đó không bản nào đủ điều kiện dùng tự động. Draft chưa commit không có version. Superseded và deleted không được phục hồi ngầm.
- Freshness valid / potential / stale tách biệt với lifecycle. verification_status là nhãn bằng chứng hiện được trình bày, không xếp hạng tuyến tính. reported là agent tự báo, observed là tool độc lập có record, snapshot gắn manifest kiểm chứng, human là người xác nhận rõ ràng. Core quản lý nguồn, actor và revision của xác nhận trong entry bằng chứng liên kết khi có, không nâng trạng thái chỉ do publish. Kết quả từng được xác nhận vẫn có thể stale.

|Quan hệ và thay đổi|Kết luận|Đường xử lý|
|---|---|---|
|Đúng parent version, không có bằng chứng đổi|Still valid theo dữ liệu đã biết|Cho đọc, không tuyên bố đã kiểm file thực tế|
|History hoặc supersedes dùng đối chiếu|Historical reference|Chỉ xem lịch sử theo quyền, không propagate vô hiệu|
|Requirement → analysis → implementation, analysis v1 được thay bằng v2|Implementation phụ thuộc v1 là potentially stale|Tìm con trực tiếp qua affected. Cảnh báo, yêu cầu đối chiếu thay đổi trước thực thi|
|Implementation → review → fix → verification|Review còn đúng snapshot cũ nhưng có thể chịu ảnh hưởng gián tiếp|Hiện cảnh báo nguồn thay đổi nếu chuỗi phụ thuộc có vấn đề. Không ghi stale hàng loạt|
|Review nhắm implementation cũ hoặc test gắn snapshot khác bản đang xét|Definitely stale đối với bản mới|Cấm dùng cho bản mới, chạy lại test hoặc review nếu cần xác nhận kết quả mới|
|Parent bắt buộc bị xóa hoặc không thể kiểm phạm vi|Không đủ bằng chứng để dùng tự động|Ẩn metadata bị thu hồi, báo thiếu nguồn chung chung, yêu cầu xác nhận nguồn mới|

MVP đọc parents đã pin, so phiên bản trực tiếp và kiểm chuỗi phụ thuộc cần dùng bằng truy vấn giới hạn 6 cạnh, 64 node, visited set. Nếu vượt budget, thiếu nguồn hoặc mâu thuẫn thì potential, không tự resolve. Chỉ dùng tự động khi effective và valid sau kiểm tại read, publish và trước quyết định dựa vào context. Parent cũ do user cố ý đối chiếu chỉ là history qua UI. Nếu agent review bản vừa bị thay, trả STALE_VERSION, không gắn sang head mới. Không thể ngăn CLI sử dụng bản đã vào model, cần nêu version trong câu trả lời.

## Recovery và giới hạn

WAL trên đĩa local có shared memory sau khi kiểm [WAL-reset fix](https://sqlite.org/wal.html), ưu tiên SQLite được hỗ trợ có fix 3.51.3+ hoặc backport xác nhận. Không suy từ version distro. synchronous FULL ban đầu, busy_timeout 150 ms và retry có giới hạn trong 1 s với cùng operation. Không giữ transaction khi chờ agent, user, Git hoặc mạng. Một app điều phối user_version và migration có lock, adapter không migrate, schema lạ từ chối ghi. [Online Backup](https://sqlite.org/backup.html), không copy riêng main file đang WAL. Corruption thì đóng, cách ly, không tạo DB trống thay thế.

Restore khi đã ngắt writer, integrity_check, foreign_key_check và kiểm workspace trên bản tạm. Đổi store_epoch ngẫu nhiên, tăng policy_epoch, revoke grant, xóa cursor/cache, thay file an toàn khi mọi connection cũ đã đóng. Revision chỉ đơn điệu trong một store_epoch, không so số giữa hai epoch. Không tự retry thao tác vượt mốc restore. Dọn notice sau 7 ngày hoặc 10k bản, gap thì reload. Receipt giữ suốt thời hạn chấp nhận replay, tối thiểu 7 ngày, event có thể replay lâu hơn phải giữ khóa đến khi purge hoặc từ chối event cũ. Xóa workspace gồm revoke, close, DB, WAL, SHM, registry và backup do CT quản lý. Không hứa xóa bản export hay bản đã sang provider. Kiểm quota 256 MiB mềm, 512 MiB cứng gồm WAL, báo rõ và từ chối ghi khi đầy. Markdown export theo revision đã duyệt, file tạm exclusive + sync + rename, lỗi export không đổi DB.
