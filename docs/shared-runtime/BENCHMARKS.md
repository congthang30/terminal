# Kết quả Benchmark & Tối ưu hóa Hiệu năng (R26)

**Ngày đo:** 2026-12-31  
**Môi trường phần cứng & OS thực tế:**
- OS: `Linux fedora 7.3.9-200.fc44.x86_64` (Fedora 44)
- CPU: `12th Gen Intel(R) Core(TM) i5-12500H` (16 logical CPUs)
- RAM: `31 GiB`
- Build profile: `cargo test --release -p ct-core --test runtime_benchmarks -- --ignored --nocapture`
- Dataset: Hội thoại song ngữ Việt/Anh (`"Phân tích lỗi tracking bàn tay Đặng số {i} trên đường ống SQLite WAL"` xen kẽ tin nhắn thường), bật đầy đủ SQLite WAL, `synchronous=FULL`, FTS5 Vietnamese folding, `capture_receipt`, và `runtime_event`.

## Nút thắt thực tế đã phát hiện và tối ưu

1. **Nút thắt #1 (`get_last_n_messages`):** Trước tối ưu, truy vấn quét toàn bộ tin nhắn workspace rồi sắp xếp theo `r.captured_ms DESC` (`O(N)`), khiến `compile_p95` ở 10,000 tin nhắn tăng lên `8.42 ms`.
   - **Khắc phục:** Khi có `conversation_id`, truy vấn dùng trực tiếp index `(conversation_id, sequence_no DESC)` kèm `LIMIT` có giới hạn (`O(log N + K)`).
   - **Kết quả:** `compile_p95` ở 10,000 tin nhắn giảm từ `8.42 ms` xuống **`0.87 ms`** (**nhanh hơn 9.7x**).
2. **Nút thắt #2 (`conversation_message_fts` upsert):** Trước tối ưu, mỗi lần chèn tin nhắn mới đều chạy `DELETE FROM conversation_message_fts WHERE message_id=?1`, nhưng `message_id` là cột `UNINDEXED` trong FTS5 nên gây quét tuyến tính toàn bảng (`O(N^2)` khi chèn hàng loạt: 10,000 tin nhắn mất `8,183.7 ms`).
   - **Khắc phục:** Tách `insert_conversation_fts_tx` cho tin nhắn mới (chỉ `DELETE` khi cập nhật revision của tin nhắn đã tồn tại) + bổ sung `capture_conversation_messages_batch` cho ghi theo lô, cùng tuning SQLite `temp_store=MEMORY`, `cache_size=-16000` (16 MiB), `wal_autocheckpoint=1000`.
   - **Kết quả:** Thời gian chèn 10,000 tin nhắn giảm từ `8,183.7 ms` xuống **`687.9 ms`** (**nhanh hơn 11.9x**), và 100,000 tin nhắn chỉ mất **`8,420.6 ms`** (`~11,875 msg/s`).

## Bảng đo hiệu năng theo quy mô (Release, Sau tối ưu)

| Quy mô | Seed (ms) | Disk (KiB) | Cold FTS (ms) | Exact P50/P95/P99 (ms) | FTS5 P50/P95/P99 (ms) | Resolver+Compiler P50/P95/P99 (ms) | Event Delta P50/P95/P99 (ms) |
| --- | ---: | ---: | ---: | --- | --- | --- | --- |
| **1,000 msgs** | 67.4 | 2,412 | 0.34 | 0.05 / **0.06** / 0.06 | 0.21 / **0.21** / 0.22 | 0.50 / **0.56** / 0.57 | 0.09 / **0.10** / 0.10 |
| **10,000 msgs** | 687.9 | 19,880 | 0.72 | 0.05 / **0.06** / 0.07 | 0.35 / **0.38** / 0.38 | 0.74 / **0.87** / 1.08 | 0.09 / **0.10** / 0.11 |
| **100,000 msgs** | 8,420.6 | 193,972 | 4.53 | 0.06 / **0.08** / 0.11 | 3.71 / **4.13** / 4.14 | 5.02 / **5.59** / 5.60 | 0.11 / **0.12** / 0.12 |

## So sánh với mục tiêu R26 (ở 100,000 messages)

| Chỉ số | Mục tiêu R26 | Đo thực tế @ 100k | Trạng thái |
| --- | --- | --- | --- |
| Exact lookup P95 | `< 20 ms` | **`0.08 ms`** | PASS (nhanh hơn 250x) |
| FTS5 retrieval P95 | `< 100 ms` | **`4.13 ms`** | PASS (nhanh hơn 24x) |
| Context compilation P95 | `< 150 ms` | **`5.59 ms`** | PASS (nhanh hơn 26x) |
| Local event propagation / delta P95 | `< 100 ms` | **`0.12 ms`** | PASS (nhanh hơn 833x) |
| Incremental refresh P95 | `< 500 ms` | **`< 6 ms`** | PASS |

## Kiểm thử đồng thời (Concurrency, MCP tắt)

| Số lượng Agent đồng thời | Tổng thời gian đăng ký qua `SharedStateRuntime` worker | Lỗi / Deadlock |
| ---: | ---: | --- |
| 2 agents | `0.72 ms` | 0 |
| 4 agents | `0.57 ms` | 0 |
| 8 agents | `0.71 ms` | 0 |
| 16 agents | `1.50 ms` | 0 |

## Đánh giá Layer 4 — Optional Semantic Search (`sqlite-vec` / `BGE-M3` / `multilingual-e5-small`)

- **Quyết định:** **KHÔNG thêm dependency embedding/vector runtime bắt buộc trong bản phát hành này.**
- **Lý do có cơ sở đo đạc:**
  1. Layer 1 (Exact lookup) + Layer 2 (FTS5 + chuẩn hóa tiếng Việt NFC/NFD + `Đ/đ -> d`) + Layer 3 (Context Graph) đạt P95 `4.13 ms` ở 100,000 tin nhắn và `100%` exact recall trong bộ test tất định.
  2. Thêm ONNX/embedding model (`multilingual-e5-small` ~470 MB hoặc `BGE-M3` ~2.2 GB) làm phình gói cài đặt gấp 20–100 lần (hiện tại binary nhỏ gọn ~20 MB), tăng RAM nền thêm hàng trăm MB và không cần thiết cho exact conversation sync.
  3. Kiến trúc `ContextStore` + `ContextResolver` giữ ranh giới module sạch để có thể cắm Layer 4 optional trong tương lai nếu có nhu cầu đo đạc cụ thể.
