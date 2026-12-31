#!/usr/bin/env bash
set -euo pipefail

# Disposable, session-only native CLI pilot template for R7.0.
# Does NOT modify ~/.codex, ~/.claude, ~/.gemini, or any real CLI configuration.
# Defaults to dry-run: prints exact commands for human-approved native pilot execution.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
SPIKE_BIN="${CARGO_TARGET_DIR:-/home/congthang/.cache/ct-terminal/target}/debug/ct-context-spike-mcp"

if [[ ! -x "$SPIKE_BIN" ]]; then
  printf 'Build spike binary first: cargo build --manifest-path %s/spikes/context/Cargo.toml\n' "$ROOT_DIR" >&2
  exit 1
fi

TMP_DIR="$(mktemp -d /tmp/ct-spike-pilot-XXXXXX)"
trap 'rm -rf "$TMP_DIR"' EXIT

cat >"$TMP_DIR/claude-mcp.json" <<EOF
{
  "mcpServers": {
    "ct-context-spike": {
      "type": "stdio",
      "command": "$SPIKE_BIN",
      "args": ["--connection", "conn_claude_01", "--inline-schema"]
    }
  }
}
EOF

cat >"$TMP_DIR/agy-settings.json" <<EOF
{
  "mcpServers": {
    "ct-context-spike": {
      "command": "$SPIKE_BIN",
      "args": ["--connection", "conn_agy_01", "--inline-schema"]
    }
  }
}
EOF

cat <<EOF
=== Disposable Native Pilot Dry-Run (No external calls made, no real config touched) ===
Temp dir: $TMP_DIR
Spike MCP binary: $SPIKE_BIN

1) Claude Code (session-only, strict MCP config):
   claude --mcp-config "$TMP_DIR/claude-mcp.json" --strict-mcp-config

2) Agy isolated mode (session-only settings, never saved):
   agy --no-server --settings "$TMP_DIR/agy-settings.json"

3) Agy default shared-server mode (compare separately from --no-server):
   agy --settings "$TMP_DIR/agy-settings.json"

4) Codex (disposable CODEX_HOME or per-launch -c override; requires user auth approval):
   codex -c 'mcp_servers.ct_context_spike.command="$SPIKE_BIN"' \\
         -c 'mcp_servers.ct_context_spike.args=["--connection","conn_codex_01","--inline-schema"]'

5) Gemini CLI (requires separate account/entitlement verification; avoid global --scope user):
   gemini --allowed-mcp-server-names ct-context-spike
EOF
