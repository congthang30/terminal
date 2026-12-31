#!/usr/bin/env bash
set -euo pipefail

# Lifecycle-managed disposable native pilot harness for R7.0.
# - NEVER modifies ~/.codex, ~/.claude, ~/.gemini, or ~/.config.
# - NEVER invokes external AI providers or uses real credentials automatically.
# - Connects ALL CLI adapters to the SAME temporary in-memory Shared Oracle UDS socket.
#
# Usage:
#   native_pilot_dryrun.sh --dry-run
#   native_pilot_dryrun.sh --prepare <disposable-session-dir>

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
SPIKE_BIN="${CARGO_TARGET_DIR:-/home/congthang/.cache/ct-terminal/target}/debug/ct-context-spike-mcp"

if [[ ! -x "$SPIKE_BIN" ]]; then
  printf 'Build spike binary first: cargo build --manifest-path %s/spikes/context/Cargo.toml\n' "$ROOT_DIR" >&2
  exit 1
fi

MODE="${1:---dry-run}"
SESSION_DIR="${2:-}"

print_commands() {
  local dir="$1"
  local sock="$dir/oracle.sock"
  cat <<EOF
=== Disposable Shared-Oracle Native Pilot Commands ===
Session dir : $dir
Oracle sock : $sock (shared by Codex, Agy, Claude, Gemini adapters; --real-clock)
MCP binary  : $SPIKE_BIN

Step 1 (Terminal 1) — Start temporary in-memory Shared Oracle (foreground):
  "$dir/start-oracle.sh"

Step 2 (Terminal 2) — Claude Code (session-only strict MCP config, shared oracle):
  claude --mcp-config "$dir/claude-mcp.json" --strict-mcp-config

Step 3 (Terminal 3) — Agy isolated mode (session-only settings, shared oracle):
  agy --no-server --settings "$dir/agy-settings.json"

Step 3b (Optional separate stratum) — Agy default shared-server mode:
  agy --settings "$dir/agy-settings.json"

Step 4 (Terminal 4) — Codex (per-launch override, shared oracle; requires user auth approval):
  codex -c 'mcp_servers.ct_context_spike.command="$SPIKE_BIN"' \\
        -c 'mcp_servers.ct_context_spike.args=["--oracle-socket","$sock","--connection","conn_codex_01","--inline-schema","--real-clock"]'

Step 5 (Cleanup after pilot) — Stop oracle and delete disposable session dir:
  "$dir/cleanup.sh"
EOF
}

case "$MODE" in
  --dry-run)
    print_commands "/tmp/ct-spike-pilot-example"
    ;;
  --prepare)
    if [[ -z "$SESSION_DIR" ]]; then
      printf 'Usage: %s --prepare <disposable-session-dir>\n' "$0" >&2
      exit 1
    fi
    if [[ -e "$SESSION_DIR" ]]; then
      printf 'Refusing to overwrite existing path: %s\n' "$SESSION_DIR" >&2
      exit 1
    fi
    mkdir -m 0700 -p "$SESSION_DIR"
    SOCK="$SESSION_DIR/oracle.sock"

    cat >"$SESSION_DIR/claude-mcp.json" <<EOF
{
  "mcpServers": {
    "ct-context-spike": {
      "type": "stdio",
      "command": "$SPIKE_BIN",
      "args": ["--oracle-socket", "$SOCK", "--connection", "conn_claude_01", "--inline-schema", "--real-clock"]
    }
  }
}
EOF
    chmod 0600 "$SESSION_DIR/claude-mcp.json"

    cat >"$SESSION_DIR/agy-settings.json" <<EOF
{
  "mcpServers": {
    "ct-context-spike": {
      "command": "$SPIKE_BIN",
      "args": ["--oracle-socket", "$SOCK", "--connection", "conn_agy_01", "--inline-schema", "--real-clock"]
    }
  }
}
EOF
    chmod 0600 "$SESSION_DIR/agy-settings.json"

    cat >"$SESSION_DIR/start-oracle.sh" <<EOF
#!/usr/bin/env bash
set -euo pipefail
echo \$\$ >"$SESSION_DIR/oracle.pid"
trap 'rm -f "$SESSION_DIR/oracle.pid" "$SOCK"' EXIT INT TERM
exec "$SPIKE_BIN" --oracle-server "$SOCK" --real-clock
EOF
    chmod 0700 "$SESSION_DIR/start-oracle.sh"

    cat >"$SESSION_DIR/cleanup.sh" <<EOF
#!/usr/bin/env bash
set -euo pipefail
if [[ -f "$SESSION_DIR/oracle.pid" ]]; then
  pid="\$(cat "$SESSION_DIR/oracle.pid")"
  if [[ "\$pid" =~ ^[0-9]+$ ]] && kill -0 "\$pid" 2>/dev/null; then
    kill -TERM "\$pid" 2>/dev/null || true
    sleep 0.2
  fi
fi
rm -rf "$SESSION_DIR"
printf 'Cleaned up disposable pilot session: %s\n' "$SESSION_DIR"
EOF
    chmod 0700 "$SESSION_DIR/cleanup.sh"

    print_commands "$SESSION_DIR"
    ;;
  *)
    printf 'Unknown mode: %s (expected --dry-run or --prepare <dir>)\n' "$MODE" >&2
    exit 1
    ;;
esac
