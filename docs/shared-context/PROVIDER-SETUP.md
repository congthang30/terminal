# CT-Terminal Shared Context — Provider Setup Guide

**Binary:** `ct-context-mcp` (bundled alongside `ct-terminal`, e.g. `/usr/bin/ct-context-mcp` from RPM/DEB or `~/.local/bin/ct-context-mcp` from tarball)  
**Important:** CT-Terminal **never automatically edits** your personal `~/.codex`, `~/.claude`, `~/.gemini`, or Antigravity config files. Copy and apply only the commands you want. Never place bootstrap nonces, tokens, or secrets into repository config files.

---

## Provider Compatibility Matrix (Honest Status — 2026-12-31)

| Provider | Local CLI Checked | Level 1 (Manual Share) | Level 2 (MCP Stdio Adapter) | Level 3 (Assisted Auto Publish) | Native Interactive CLI Pilot |
| --- | --- | --- | --- | --- | --- |
| **OpenAI Codex CLI** | `codex-cli 0.179.0` | **PRODUCTION PATH VERIFIED** | **PRODUCTION PATH VERIFIED** (zero-flag binary + `SharedContextHost` E2E PASS) | **LOCAL PROTOCOL VERIFIED** (opt-in `--ingest-hook codex`, disabled by default) | **`NOT VERIFIED`** (requires owner account/quota auth) |
| **Google Antigravity CLI (`agy`)** | `agy 1.6.7` (`--no-server` confirmed in `--help`) | **PRODUCTION PATH VERIFIED** | **PRODUCTION PATH VERIFIED** (isolated `agy --no-server` binds; shared-server fails closed) | **`UNSUPPORTED`** (exit code `5`; no verified final text in `Stop` hook; never scrapes terminal or guesses `transcriptPath`) | **`NOT VERIFIED`** |
| **Claude Code** | `2.1.348 (Claude Code)` | **PRODUCTION PATH VERIFIED** | **PRODUCTION PATH VERIFIED** (zero-flag binary + `SharedContextHost` E2E PASS) | **LOCAL PROTOCOL VERIFIED** (opt-in `--ingest-hook claude`, disabled by default) | **`NOT VERIFIED`** |
| **Gemini CLI** | `DOCUMENTED` (not in default non-NVM PATH on test host) | **PRODUCTION PATH VERIFIED** | **PRODUCTION PATH VERIFIED** (zero-flag binary + `SharedContextHost` E2E PASS) | **LOCAL PROTOCOL VERIFIED** (opt-in `--ingest-hook gemini`, disabled by default) | **`NOT VERIFIED`** |

---

## How Binding Works (Zero Flags Required)

Running bare `ct-context-mcp` with zero flags automatically discovers `~/.local/share/ct-terminal/context/bootstrap.sock` (overridable via `CT_CONTEXT_BOOTSTRAP_SOCKET` for isolated tests):

1. **Managed Launch (`TryManagedBind`):** If the CLI was launched from CT-Terminal's Agent Launcher while Shared Context was enabled and a thread was selected, `ct-context-mcp` verifies same-UID `SO_PEERCRED` + Linux `/proc/<pid>/stat` process ancestry & start time and binds automatically (single-claim per pane; shared-server `agy` fails closed).
2. **Manual Pairing Fallback (`context_pair_info`):** If started manually in a shell (or before Shared Context was enabled), `ct-context-mcp` stays safely **`UNBOUND`** and exposes `context_pair_info`. In **`9 · Agents → Shared Context → Access`**, click **Open Pairing Window (120s)**, ask your CLI to call `context_pair_info`, verify the **128-bit fingerprint**, and click **Approve Thread** or **Approve 1-Doc (60s)**. The live CLI binds immediately without restarting.

---

## 1. OpenAI Codex CLI

```bash
codex mcp add ct-context -- /usr/bin/ct-context-mcp
```

Or add to `~/.codex/config.toml`:
```toml
[mcp_servers.ct-context]
command = "/usr/bin/ct-context-mcp"
args = []
```

## 2. Google Antigravity CLI (`agy`)

Add to your Antigravity `mcp_config.json`:
```json
{
  "mcpServers": {
    "ct-context": {
      "command": "/usr/bin/ct-context-mcp",
      "args": []
    }
  }
}
```
Always launch isolated panes with `agy --no-server` (done automatically by CT-Terminal's Agent Launcher when Shared Context is active). Shared-server `agy` instances without conversation proof are intentionally rejected (`UNBOUND` / `DENIED`). Level 3 Auto Publish is **`UNSUPPORTED`** for `agy`.

## 3. Claude Code

```bash
claude mcp add --transport stdio ct-context -- /usr/bin/ct-context-mcp
```

Or in user-scoped `.mcp.json`:
```json
{
  "mcpServers": {
    "ct-context": {
      "command": "/usr/bin/ct-context-mcp",
      "args": []
    }
  }
}
```

## 4. Gemini CLI

```bash
gemini mcp add ct-context /usr/bin/ct-context-mcp
```

Or in `~/.gemini/settings.json`:
```json
{
  "mcpServers": {
    "ct-context": {
      "command": "/usr/bin/ct-context-mcp",
      "args": []
    }
  }
}
```

---

## 5. Level 3 Assisted Auto Publish Hook CLI Contract (Disabled by Default)

Level 3 is **disabled by default** and never enabled automatically. When explicitly opted-in by the user with a conversation-bound grant and a bounded (`<= 16 KiB`) consent JSON file:

```bash
ct-context-mcp --ingest-hook <codex|claude|gemini> \
  --consent-file <path-to-consent.json> \
  --grant-id <grt_...> \
  --connection-id <con_...> \
  [--db <override-sqlite-path>] [--principal <label>]
```

| Exit Code | Outcome | Meaning |
| --- | --- | --- |
| `0` | **Persisted / Replayed** | Verified final response committed atomically to SQLite (or idempotently replayed via stable `provider_event` key). |
| `1` | **Storage Failed** | SQLite open/write error or exhausted `BUSY` retries (never falsely exits `0`). |
| `2` | **Invalid Input** | Bad CLI arguments, non-UTF-8 stdin, or payload > 64 KiB. |
| `3` | **Auth / Consent Denied** | Missing/oversized/invalid `--consent-file`, missing `--grant-id`/`--connection-id`, revoked/expired grant, or DB grant missing `conversation_key`. |
| `4` | **Rejected** | Secret detected, wrong conversation/version, kill switch active, non-terminal/continuation/subagent/failure turn (`StopFailure`, `SubagentStop`, `AfterModel`), or unknown schema. |
| `5` | **Unsupported** | Provider Level 3 permanently unsupported (always returned for `agy`). |
