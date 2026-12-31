# CT-Terminal Shared Context — Provider Setup Guide

**Binary:** `ct-context-mcp` (installed alongside `ct-terminal`, e.g. `/usr/bin/ct-context-mcp` from RPM/DEB or `~/.local/bin/ct-context-mcp` from tarball)  
**Important:** CT-Terminal **never automatically edits** your personal `~/.codex`, `~/.claude`, `~/.gemini`, or Antigravity config files. Copy and apply only the commands you want. Never place bootstrap nonces, tokens, or secrets into repository config files.

---

## Provider Support Matrix (Honest Status)

| Provider | Installed Local Version Checked | Level 1 (Manual Share) | Level 2 (MCP Stdio Adapter) | Level 3 (Assisted Auto Publish) | Native Interactive CLI Pilot |
| --- | --- | --- | --- | --- | --- |
| **OpenAI Codex CLI** | `codex 0.179.0` | **READY** | **READY (Local SQLite E2E PASS)** | **GUARDED (Opt-in, disabled by default)** | `NOT VERIFIED` (requires user account/quota auth) |
| **Google Antigravity CLI (`agy`)** | `agy 1.6.6` | **READY** | **READY (Use `--no-server` for isolation)** | **`UNSUPPORTED` (Fail-closed; no verified final text in Stop hook)** | `NOT VERIFIED` |
| **Claude Code** | `claude 2.1.348` | **READY** | **READY (Local SQLite E2E PASS)** | **GUARDED (Opt-in, disabled by default)** | `NOT VERIFIED` |
| **Gemini CLI** | `gemini 0.66.0` | **READY** | **READY (Local SQLite E2E PASS)** | **GUARDED (Opt-in, disabled by default)** | `NOT VERIFIED` |

---

## 1. OpenAI Codex CLI

Add `ct-context-mcp` as a local stdio MCP server:

```bash
codex mcp add ct-context -- /usr/bin/ct-context-mcp
```

Or add manually to `~/.codex/config.toml`:

```toml
[mcp_servers.ct-context]
command = "/usr/bin/ct-context-mcp"
args = []
```

- **Schema mode:** Uses default inline JSON Schema 2020-12 (`--inline-schema`).
- **Level 3 Guard:** Requires explicit per-version consent file (`ct-context-mcp --ingest-hook codex --consent-file <path>`); disabled by default.

---

## 2. Google Antigravity CLI (`agy`)

Configure `ct-context-mcp` in your Antigravity MCP config (`mcp_config.json`) using isolated `--no-server` sessions so concurrent `agy` panes do not multiplex across threads without conversation proof:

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

Launch isolated panes in CT-Terminal with:

```bash
agy --no-server
```

- **Level 3 Status:** **`UNSUPPORTED`**. Antigravity `Stop` hooks do not include a verified final assistant response field, and CT-Terminal never reads `transcriptPath` or scrapes terminals to guess final output. Always use Level 2 (`context_publish`) or Level 1 (Manual Share).

---

## 3. Claude Code

Register `ct-context-mcp` via Claude's native MCP CLI:

```bash
claude mcp add --transport stdio ct-context -- /usr/bin/ct-context-mcp
```

Or in `.mcp.json` (user-scoped only; never commit secrets):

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

- **Level 3 Guard:** Strictly rejects `StopFailure`, `SubagentStop`, and `stop_hook_active=true` continuation loops; disabled by default until native pilot verification.

---

## 4. Gemini CLI

Register `ct-context-mcp` using Gemini CLI:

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

- **Notes:** Ensure the `node`/NVM PATH used by `gemini` is available in your login shell.
- **Level 3 Guard:** Evaluates `AfterAgent` only (rejects `AfterModel`, retries, and cancelled/failed turns); disabled by default.

---

## 5. Manual Pairing Fallback

If a CLI host does not preserve inherited pipe FDs for Managed Launch bootstrap:

1. Start `ct-context-mcp --pair-mode --bootstrap-socket <path>`.
2. Call `context_pair_info` from the CLI — it returns a public 128-bit visual fingerprint and 60s expiry (zero secrets or workspace data).
3. Visually verify and confirm the fingerprint inside CT-Terminal (`9 · Agents → Shared Context → Access`) to bind a scoped thread grant or a 60s single-document approval.
