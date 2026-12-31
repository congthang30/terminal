# CT-Terminal Shared Context — Complete User Guide

**Applies to:** `ct-terminal` v0.1.0 (`R7.0 → R10.1`)  
**Storage:** Per-workspace local SQLite (`~/.local/share/ct-terminal/context/workspaces/<workspace_id>/context.sqlite`, mode `0700`/`0600`)  
**Local IPC Socket:** `~/.local/share/ct-terminal/context/bootstrap.sock` (Unix `0700`/`0600`, started lazily only when a workspace enables Shared Context or opens Pairing)

---

## 1. Quick End-to-End Setup & Daily Workflow

### Step 1 — Install & Verify Both Binaries
After building or installing the Fedora RPM / Linux tarball:
```bash
which ct-terminal ct-context-mcp
ct-context-mcp --version
```
Both binaries must exist (RPM installs `/usr/bin/ct-terminal` and `/usr/bin/ct-context-mcp`). If upgrading an existing same-version RPM on Fedora, run:
```bash
sudo dnf reinstall -y --disablerepo='*' ./dist/ct-terminal-0.1.0-1.fc44.x86_64.rpm
```

### Step 2 — Register `ct-context-mcp` in Your AI CLI (One-Time, User-Controlled)
CT-Terminal **never automatically edits** your personal CLI config files. Open `9 · Agents → Shared Context → Access → Provider MCP Setup` and click **Copy Setup** (or follow [`PROVIDER-SETUP.md`](PROVIDER-SETUP.md)):
- **Codex:** `codex mcp add ct-context -- /usr/bin/ct-context-mcp`
- **Claude Code:** `claude mcp add --transport stdio ct-context -- /usr/bin/ct-context-mcp`
- **Gemini CLI:** `gemini mcp add ct-context /usr/bin/ct-context-mcp`
- **Antigravity (`agy`):** add `ct-context` pointing to `/usr/bin/ct-context-mcp` in `mcp_config.json`, and launch isolated panes with `agy --no-server`.

### Step 3 — Enable Shared Context & Create an Active Thread
1. Open your workspace (e.g. `MN-MOCAP`) in CT-Terminal.
2. Go to **`9 · Agents`** and switch the top mode pill from **Monitor** to **Shared Context**.
3. Click **Enable Shared Context for This Workspace**. CT-Terminal creates/opens the per-workspace SQLite DB and starts the local `bootstrap.sock` IPC listener.
4. In the left **Threads** sidebar, enter a feature name (e.g. `Hand Tracking`) and click **Create**.
5. Optional: switch to **Manual Share** (Level 1) to share your initial requirement, or pull selected terminal text with **Share Selection** and click **Confirm & Share to Thread**.

### Step 4 — Connect Agents (Two Supported Paths)

#### Path A — Managed Agent Launch (Fastest, Automatic Ancestry Binding)
1. Ensure Shared Context is **Enabled** and your target thread (`Hand Tracking`) is selected.
2. Launch agents from CT-Terminal's Agent Launcher (`+` / `9 · Agents → Monitor`).
   - CT-Terminal automatically passes `agy --no-server` for Antigravity panes when Shared Context is active so panes stay isolated.
   - Each launched pane is registered with its shell PID + Linux process start time and displays its `Thread: Hand Tracking` badge in the pane header.
   - When the CLI spawns `ct-context-mcp` as a descendant process, the adapter automatically binds via `TryManagedBind` (single-claim per pane, verified by `SO_PEERCRED` UID + `/proc/<pid>/stat` ancestry & start time).

#### Path B — Manual Pairing (For Manually Typed `codex`/`claude`/`agy`/`gemini` or Non-Descendant Hosts)
1. Open **`9 · Agents → Shared Context → Access`**.
2. Click **Open Pairing Window (120s)**.
3. In your AI CLI chat, ask the agent to call `context_pair_info` (e.g. *"Call `context_pair_info` to pair with CT-Terminal Shared Context"*).
4. Within 2 seconds, the agent appears under **Pending Connections** with its **128-bit fingerprint**, PID, and verification level.
5. Verify the fingerprint matches what your CLI printed, then click:
   - **Approve Thread** — grants scoped read/write access to the currently selected thread only, OR
   - **Approve 1-Doc (60s)** — grants a single-use 60-second read of only the currently selected entry (consumes automatically after reading).
6. Your live CLI is now bound without restarting!

### Step 5 — Multi-Agent Collaboration Happy Path (`Codex → Agy → Claude → Agy`)
- **Codex 01:** *"Phân tích nguyên nhân bàn tay model 3D bị giật, chưa cần sửa code, rồi publish phân tích lên Shared Context."*
- **Agy 01:** *"Tìm và đọc phân tích của Codex trong Shared Context, sửa code và publish báo cáo implementation."*
- **Claude 01:** *"Đọc requirement, phân tích của Codex và implementation của Agy trong Shared Context rồi publish review."*
- **Agy 01:** *"Đọc review của Claude và sửa các lỗi còn lại."*
- Zero copy-paste, zero manual entry IDs, zero PTY injection, zero auto-Enter.

---

## 2. Features Reference

- **Timeline, Search & Pagination:** Search supports Vietnamese NFC/NFD, diacritic folding (`"dang nhap"` matches `"Đăng nhập"`), `Đ/đ -> d`, and code identifiers via FTS5. Use **Load More...** for keyset pagination, **Clear** to reset filters, **Show Archived** to view/restore archived threads, and **Rebuild Index** to re-index FTS5.
- **Preview, History & Delete:** Inspect plain-text content, provenance (`source`, `verification_status`, `freshness`), parent links, and full version history. Deleting requires 2-step confirmation (`Delete → Confirm Delete`) and atomically tombstones the entry and purges its FTS5 row and cached summaries.
- **Git Snapshot (`R8.1`) & Advisory File Claims:** Click **Git Snapshot** for a read-only SHA-256 manifest + sanitized diff (zero Git mutations). Use **Access → Advisory File Claims** (or MCP `context_claim`) to warn other agents which files are being edited (*advisory only — not an OS lock*).
- **Agent Handoff Inbox (`R8.2`):** Switch to **Inbox** to draft, dispatch, cancel, and human-verify (`Verify` / `Dispute`) tasks. Bound agents use `context_task_list` and `context_task_update` (`accept`/`start`/`block`/`resume`/`complete`/`reject`) with optimistic revision & fencing tokens. Tab **`5 · Tasks`** remains strictly for project build/test scripts.
- **L1 Summary & Export (`R10`):** Click **L1 Summary** for a deterministic, zero-LLM template summary or **Export MD** for an atomic single-snapshot Markdown export.
- **Disable & Revocation:** Clicking **Revoke** on a grant immediately blocks that connection in SQLite and live IPC. Closing a managed pane automatically revokes its grant. Clicking **Disable** commits revocation in SQLite and stops the IPC listener before reporting disabled. *(Revocation cannot erase text already inside an LLM's active conversation memory — start a new conversation when switching sensitive threads.)*

---

## 3. Troubleshooting Guide

| Symptom / Error | Cause | How to Fix |
| --- | --- | --- |
| **`UNBOUND` on `context_search` / `context_publish`** | `ct-context-mcp` is not bound to an authorized workspace/thread (normal fail-closed default when started outside an authorized managed pane). | 1) Enable Shared Context in `9 · Agents → Shared Context`. 2) Either launch the agent via CT-Terminal's Agent Launcher while a thread is selected, OR click **Open Pairing Window (120s)** in `Access`, ask the CLI to call `context_pair_info`, and click **Approve Thread**. |
| **`DENIED` (Permission denied)** | Grant was revoked, expired, workspace was disabled, thread was archived, single-doc grant was already consumed, or `agy` ran in shared-server mode without `--no-server`. | Check `Access → Active Grants` and `Connected Agents`. Re-authorize the pane/connection for an active (unarchived) thread. For `agy`, ensure it is launched with `agy --no-server`. |
| **`No pairing endpoint configured` / IPC Offline** | Shared Context is disabled for all workspaces so `bootstrap.sock` has not been created. | Click **Enable Shared Context for This Workspace** first; the `Access` header will change from `IPC: Offline` to `IPC: Listening`. |
| **`ct-context-mcp: command not found`** | Package was installed without reinstalling an older same-version RPM, or tarball `~/.local/bin` is not on `PATH`. | Run `sudo dnf reinstall -y --disablerepo='*' ./dist/ct-terminal-*.rpm` or add `~/.local/bin` to `PATH`. Verify with `which ct-context-mcp`. |
| **Expired grant / Expired pairing fingerprint** | Pairing windows expire after 120s; single-doc grants expire after 60s; thread grants expire after 8h. | Re-open the pairing window and call `context_pair_info` again (the adapter automatically clears expired/rejected fingerprints — no CLI restart needed). |
| **Agent reads/writes wrong thread** | Agent grant is pinned to a different thread than the one currently selected in the UI (UI selection never silently widens grants). | Check the pane's `Thread:` badge and `Access → Active Grants`, revoke the old grant, select the new thread, and re-authorize (start a clean CLI conversation for sensitive switches). |
| **`UnsupportedProviderLevel3` (Exit code `5`)** | Level 3 Auto Publish is permanently `UNSUPPORTED` for `agy` (no verified final response text in `Stop` hook). | Use Level 2 (`context_publish` via MCP) or Level 1 (Manual Share). |
| **Hook rejected (Exit code `3` or `4`)** | Level 3 is disabled by default (exit `3`: missing/invalid consent, unbound `conversation_key`, or revoked grant; exit `4`: secret detected, continuation/subagent/failed turn, or schema mismatch). | Inspect `stderr` metadata reason. Ensure `--consent-file`, `--grant-id`, `--connection-id`, and a conversation-bound grant are configured, and remove any secret patterns. |
| **`BUSY` / Database locked** | Heavy concurrent SQLite write contention. | Retry once; `ct-context-mcp` automatically retries `BUSY` on publish/hook writes using idempotent operation keys. |
| **Agent disconnected after closing pane** | Closing a pane automatically revokes its managed grant and removes its active registration. | Expected security behavior; launch a new pane or pair a new CLI session when needed. |
| **No search results (`empty`)** | Wrong thread selected, active `kind` filter excludes matches, or FTS5 index needs rebuild after manual inspection. | Click **Clear** next to the search bar, verify the selected thread, and click **Rebuild Index** in the toolbar. |
