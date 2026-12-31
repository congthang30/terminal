# 20 — M10 Codex Final Review Handoff

## 1. Metadata
- **Baseline commit:** `5b5c84b`
- **M9 review commit:** `944dbad`
- **Branch:** `refactor/runtime-consolidation`
- **M10 Commits:**
  1. `1d72634` — `fix(m10-01): report provider DB/query/JSON/transcript read failures and distinguish Unavailable vs Failed`
  2. `7ce7aec` — `fix(m10-02,04,05): canonical thread delta filtering, direct delivery lookup + context_get->ack E2E, and 9/9 auth matrix tests`
  3. `b9ef23b` — `fix(m10-03,06): synchronize MCP grant issuance with workspace disable via lifecycle_lock and add incremental replay benchmark`
  4. *(Docs commit)* — `docs(m10): finalize M10 correctness reports and Codex final review handoff`

## 2. Đối chiếu M10-01..M10-07
- **M10-01 (P1):** Đã sửa & kiểm chứng bằng corrupted Agy DB reproducer (`failed_sessions >= 1`, `NativeSyncStatus::Failed`) vs missing providers (`Unavailable`).
- **M10-02 (P1):** Đã đưa canonical thread filtering về `ct-core::ContextStore::get_workspace_delta_for_thread`, loại bỏ hoàn toàn `payload_json.contains()`, phân trang chính xác nhiều trang qua 2 agent cùng thread & 1 agent khác thread.
- **M10-03 (P1):** Đã đồng bộ `lifecycle_lock -> binding_lock -> leaf locks` trên managed auth, pairing window và manual approval; xác minh 12 vòng đua song song bằng `std::sync::Barrier` (zero `sleep`).
- **M10-04 (P1):** Đã phủ đủ **9/9 runtime tools** với valid arguments và assert exact error code `DENIED`, phủ `SingleDocument`, `Metadata-only`, `ReadOnly`, `ReadWrite`, `Expired`, `Policy epoch mismatch`, `Revoked`.
- **M10-05 (P1):** Đã nối `context_get` → `record_context_delivery()` → trả `delivery_id` → `context_acknowledge` kiểm tra O(1) `get_context_delivery()` + owner + revision → `DeliveryState::Acknowledged`.
- **M10-06 (P2):** Đã đo release benchmark 0% (`15.64 ms`), 90% (`4.22 ms`), 99% (`2.58 ms`), 100% (`2.26 ms`).
- **M10-07 (P2):** Toàn bộ Final Verification Gate PASS (`178 passed, 0 failed, 3 ignored`).

## 3. Lệnh Git diff cho Codex Final Review
```bash
git log --oneline 944dbad..HEAD
git diff 944dbad..HEAD
git diff --stat 5b5c84b..HEAD
git diff --check 5b5c84b..HEAD
```
