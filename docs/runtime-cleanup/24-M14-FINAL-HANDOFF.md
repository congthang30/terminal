# 24 — M14 Same-Pane Retry Correctness Handoff

## 1. Metadata
- **Baseline commit:** `5b5c84b`
- **Previous M13 review commit:** `aa44417`
- **Branch:** `refactor/runtime-consolidation`
- **M14 Commits:**
  1. `d6908fe` — `fix(m14-01): preserve pane_id on cross-workspace prior grant revocation so same-pane retries enforce rollback until old workspace recovers`
  2. *(Docs commit)* — `docs(m14): add M14 final handoff and update PLAN.md changelog`

## 2. M14-01 (P2) — Same-Pane Cross-Workspace Retry

### Root Cause
Trong M13, `host_managed.rs` gọi `self.revoke_owned_grants(&extra_to_revoke)` (và `&replaced`), vốn lưu `PendingGrantRevocation` với `pane_id: None`. Sau khi lần chuyển pane `shared:pane` từ A→B đầu tiên thất bại (DB A outage) và rollback xóa binding khỏi registry, các lần retry tiếp theo trên chính `shared:pane` không nhận diện được pending revocation của A gắn với `shared:pane`, nên cho phép tạo grant mới trên B dù grant cũ ở A vẫn active.

### Implementation
- `crates/ct-core/src/context/host_managed.rs`: đổi cả 2 lời gọi `self.revoke_owned_grants(...)` sang `self.revoke_pane_grants(&pane_id, ...)` để gắn `pane_id: Some(pane_id)` khi lưu pending revocation VÀ kiểm tra lại mọi pending revocation thuộc đúng `pane_id` đó ở các lần retry kế tiếp (tuyệt đối không đụng các pane/workspace độc lập khác).

### Regression Test (`crates/ct-core/tests/runtime_m13_cross_workspace_revoke.rs`)
Đã mở rộng kịch bản bước 6 kiểm chứng đầy đủ cả 8 yêu cầu:
1. `shared:pane` A→B lần 1 rollback (`pending = 1`, `B active = 1`).
2. Retry lần 2 với `Some(cur_gen)` khi A còn outage -> **Err** (rollback).
3. Retry lần 3 với `None` khi A còn outage -> **Err** (rollback), `B active` vẫn = `1`, `pending = 1`.
4. Pane độc lập `b:indep` trên B vẫn đăng ký thành công trong lúc `shared:pane` bị chặn.
5. Khôi phục DB A -> retry `shared:pane` trên B thành công, `pending = 0`, grant cũ trên A bị revoke (`!contains(gid_move_a)`), đúng 1 grant mới của `shared:pane` active trên B.

## 3. Verification Gate Results (tất cả PASS)
- `cargo fmt --all --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS**
- `cargo check --workspace --all-features`: **PASS**
- `cargo test --workspace --all-features`: **PASS** (**183 passed, 0 failed, 3 ignored**)
- `cargo build --workspace --release`: **PASS**
- `cargo build --no-default-features -p ct-context-mcp --bin ct-runtime --release`: **PASS**
- `scripts/check.sh` (mọi file `.rs` `<= 300` dòng): **PASS**
- `git diff --check 5b5c84b..HEAD`: **PASS**

## 4. Remaining Limits & NOT VERIFIED (giữ nguyên minh bạch)
- `pending_revocations` lưu trong RAM (không crash-safe qua process restart); retry phụ thuộc background poll hoặc thao tác cùng pane.
- macOS/Windows native build, live Wayland UI/IME, và live AI provider quota pilots chưa được kiểm chứng trực tiếp.

## 5. Git Diff Commands cho Codex Review
```bash
git log --oneline aa44417..HEAD
git diff aa44417..HEAD
git diff --stat 5b5c84b..HEAD
git diff --check 5b5c84b..HEAD
```
