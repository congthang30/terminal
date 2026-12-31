# 23 — M13 Final Cross-Workspace Isolation Handoff

## 1. Metadata
- **Baseline commit:** `5b5c84b`
- **Previous M12 review commit:** `aa67581`
- **Branch:** `refactor/runtime-consolidation`
- **M13 Commits:**
  1. `418ead2` — `fix(m13-01): isolate operation-specific grant revocation from unrelated workspaces' pending revocations`
  2. *(Docs commit)* — `docs(m13): add M13 final handoff and update PLAN.md changelog`

## 2. M13-01 (P1) — Cross-Workspace Pending Revocation Isolation

### Root Cause
Trong M12, `SharedStateRuntime::revoke_owned_grants(&self, grants)` đã drain toàn bộ `self.pending_revocations` của **mọi workspace**, merge với `grants` của thao tác hiện tại, và trả về `first_err`. Khi Workspace A có DB outage (`pending_revocations = 1`), việc đăng ký managed pane độc lập tại Workspace B gọi `revoke_owned_grants(&extra_to_revoke)` (rỗng) lại kéo theo pending của A, gặp lỗi DB A và rollback nhầm grant mới của B.

### Implementation (đã audit toàn bộ 5 callers)
- `crates/ct-core/src/context/host.rs`: lưu `PendingGrantRevocation { pane_id: Option<String>, ownership: PaneGrantOwnership }` trong `pending_revocations`.
- `crates/ct-core/src/context/host_cleanup.rs`: tách rõ 4 hàm theo phạm vi:
  1. `revoke_owned_grants(&self, grants)` — **chỉ** thu hồi các `grants` của thao tác hiện tại (dùng bởi `host_managed.rs` và `unregister_all_managed_panes`), tuyệt đối không kéo pending của workspace khác; mọi item lỗi được xếp vào `pending_revocations`.
  2. `revoke_pane_grants(&self, pane_id, grants)` — dùng bởi `unregister_managed_pane_cas` (`host_pairing.rs`): thu hồi `grants` hiện tại cộng các pending gắn đúng `pane_id` đó (không đụng pane/workspace khác).
  3. `revoke_workspace_prefix_grants(&self, workspace_prefix, grants)` — dùng bởi `unregister_workspace_panes` (`host_pairing.rs`): thu hồi `grants` hiện tại cộng các pending cùng prefix workspace đó.
  4. `reconcile_pending_revocations(&self)` — chạy trên background poll (`context_actions_sync.rs`, không block GPUI thread): xử lý từng workspace độc lập, chỉ giữ lại các workspace còn lỗi.

### Regression Test (`crates/ct-core/tests/runtime_m13_cross_workspace_revoke.rs`)
`m13_01_workspace_a_outage_never_blocks_workspace_b_and_recovers_independently` xác minh đầy đủ:
1. A outage (`pending = 1`), B healthy -> B registration **thành công**, `B active = 1`, `A pending = 1`.
2. A outage, B replacement **thành công**.
3. A outage, B unregister **thành công**, `A pending = 1`.
4. Dual outage (A và B cùng lỗi, `pending = 2`), B phục hồi trước -> `reconcile_pending_revocations()` thu hồi sạch B (`pending = 1`), giữ nguyên A.
5. Tạo grant B mới (`b:live`), rồi khôi phục A -> stale CAS `same_gen = false`, retry `a:p1` (`None`) thu hồi sạch grant cũ của A (`pending = 0`), đồng thời grant `b:live` vẫn active.
6. Cùng một pane `shared:pane` thực sự chuyển từ A sang B khi DB A đang lỗi -> rollback grant mới trên B đúng như hợp đồng an toàn.

## 3. Verification Gate Results (tất cả PASS)
- `cargo fmt --all --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS**
- `cargo check --workspace --all-features`: **PASS**
- `cargo test --workspace --all-features`: **PASS** (**183 passed, 0 failed, 3 ignored**)
- `cargo build --workspace --release`: **PASS**
- `cargo build --no-default-features -p ct-context-mcp --bin ct-runtime --release`: **PASS**
- `scripts/check.sh` (mọi file `.rs` `<= 300` dòng): **PASS**
- `git diff --check 5b5c84b..HEAD`: **PASS**

## 4. Giới hạn & NOT VERIFIED (ghi nhận minh bạch)
- **`pending_revocations` lưu trong RAM:** cơ chế retry xử lý transient SQLite outage trong cùng vòng đời tiến trình app; **chưa** bền vững qua process crash/restart (không tuyên bố crash-safe).
- **Retry phụ thuộc background poll:** khi workspace bị đóng hoặc Shared Context bị tắt, background poll không chạy cho workspace đó; cần gọi `reconcile_pending_revocations()` hoặc thao tác mở lại workspace.
- **DEFERRED:** Full 4-crate compile-time MCP stripping (`ct-core`/`ct-app`), pure-runtime packaging, các M6 optional backends.
- **NOT VERIFIED:** Live native provider pilots mới tiêu tốn quota, native build/installer macOS/Windows, và live Wayland UI/IME desktop interaction.

## 5. Git Diff Commands cho Codex Review
```bash
git log --oneline aa67581..HEAD
git diff aa67581..HEAD
git diff --stat 5b5c84b..HEAD
git diff --check 5b5c84b..HEAD
```
