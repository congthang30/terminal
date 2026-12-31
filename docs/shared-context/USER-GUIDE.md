# CT-Terminal Shared Context — User Guide

**Applies to:** `ct-terminal` v0.1.0 (`R7.0 → R10`)  
**Storage:** Per-workspace local SQLite (`~/.local/share/ct-terminal/context/workspaces/<workspace_id>/context.sqlite`, mode `0700`/`0600`)

---

## 1. Overview & Safety Model

Shared Context lets multiple AI CLIs (`Codex`, `Antigravity (agy)`, `Claude Code`, `Gemini CLI`) collaborate inside a CT-Terminal workspace while keeping each CLI's native TUI and native permission prompts intact.

- **Disabled by default:** SQLite is never opened for a workspace until you explicitly click **Enable Shared Context for This Workspace** in `9 · Agents → Shared Context`.
- **Zero PTY injection & zero auto-Enter:** Shared context is never pasted into terminal PTYs automatically and CT-Terminal never presses Enter on your behalf.
- **Data, not permission:** Every shared entry is treated as source-attributed reference data (`reported` / `observed` / `snapshot` / `human`). Models cannot self-escalate verification status.
- **Active Thread isolation:** Agents only see entries in the specific thread you authorize them for. Selecting a different thread in the UI never widens an agent's grant.

---

## 2. Enabling Shared Context & Managing Threads

1. Open tab **`9 · Agents`** and switch the top mode pill from **Monitor** to **Shared Context**.
2. Click **Enable Shared Context for This Workspace**.
3. In the left **Threads** sidebar:
   - Enter a feature title (e.g. `Hand Tracking`) and click **Create**.
   - Click a thread to view its Timeline.
   - Use **Archive** / **Restore** to freeze completed threads (archiving immediately revokes active write/read grants on that thread).
4. Click **Disable** in the toolbar at any time to immediately revoke all active grants, bump `policy_epoch`, and close workspace context views.

---

## 3. Sharing Context (Three Levels)

### Level 1 — Manual Share (Always Available, Works Without MCP)
1. In any terminal pane (`1 · Home` or `4 · Terminal`), select text with the mouse, then open `9 · Agents → Shared Context` and click **Share Selection** (or open **Manual Share** directly).
2. Choose the entry kind (`requirement`, `analysis`, `implementation`, `review`, `fix`, `test`, `decision`), edit title/body in the preview, and click **Confirm & Share to Thread**.
3. Secret patterns (API keys, private keys, credential assignments, `.env*` paths) are automatically blocked before saving.

### Level 2 — Explicit Agent Publish & Retrieval (MCP Stdio Adapter)
1. Configure your AI CLI to connect to the bundled `ct-context-mcp` binary (see [`PROVIDER-SETUP.md`](PROVIDER-SETUP.md)).
2. In **`9 · Agents → Shared Context → Access`**, assign an active agent pane to the selected thread (**Allow Selected Thread**).
3. You can then instruct agents naturally in their native CLI panes:
   - Codex: *"Phân tích nguyên nhân bàn tay model 3D bị giật và chia sẻ lên Shared Context."*
   - Agy: *"Đọc phân tích của Codex trong Shared Context rồi sửa toàn bộ lỗi và chia sẻ báo cáo."*
   - Claude: *"Đọc requirement, phân tích của Codex và implementation của Agy rồi review."*
   - Agy: *"Đọc review của Claude và sửa tiếp các lỗi còn lại."*
4. Revoke any agent's grant instantly via **Revoke** in the **Access** sub-panel. *(Note: revoking blocks future MCP tool calls, but cannot erase text already inside a provider's conversation memory — start a fresh conversation when switching sensitive threads.)*

### Level 3 — Assisted Auto Publish (Opt-In & Disabled by Default)
- Disabled by default for every provider (`Codex`, `Claude`, `Gemini`) until live native CLI pilots are verified for your installed CLI version.
- **`agy` Level 3 is permanently `UNSUPPORTED`** because Antigravity CLI's `Stop` hook does not provide verified final response text (and CT-Terminal never scrapes terminals or guesses from `transcriptPath`). Use Level 2 or Level 1 with `agy`.

---

## 4. Reviewing, Git Evidence, Handoff Inbox & Summaries

- **Timeline & Vietnamese Search:** Search supports Unicode NFC/NFD normalization, diacritic folding (`"dang nhap"` matches `"Đăng nhập"`), `Đ/đ -> d`, and code identifiers (`hand_tracking_v2`, `src/auth/login.rs`) via SQLite FTS5. Click **Rebuild Index** to re-index effective entries from scratch.
- **Preview & Single-Doc Approval:** Click any entry to inspect plain-text content, provenance, parent links, and version history. Click **Approve 1-Doc (60s)** to grant a temporary single-document read to an unverified client, or **Delete → Confirm Delete** to permanently tombstone an entry (body, metadata, FTS5 row, and cached summaries are purged atomically).
- **Git Snapshot (`R8.1`):** Click **Git Snapshot** to capture a strictly read-only SHA-256 file manifest and bounded sanitized diff (zero Git mutations). Reviews pinned to a snapshot are automatically flagged stale if HEAD/branch/files drift.
- **Agent Inbox (`R8.2`):** Switch to **Inbox** to draft, dispatch, monitor, cancel, and human-verify (`Verify` / `Dispute`) agent handoff tasks with lease & fencing protection. Tab **`5 · Tasks`** remains dedicated to project build/test scripts.
- **L1 Template Summary & Export (`R10`):** Click **L1 Summary** for a deterministic, zero-LLM, source-attributed summary (`through_revision`, requirements, decisions, completed work, agent-reported vs snapshot-verified files, tests, open issues, blockers, next steps). Click **Export MD** for an atomic one-way Markdown export.
