# 03 — Target Architecture

## Before (`5b5c84b`)
- `ct-app` coupled native Runtime launch to MCP managed pane registration and polled MCP pairing/connections even when MCP was OFF.
- `ct-context-mcp` was a single binary serving both MCP stdio and Runtime CLI (`--runtime-deliver`, `--runtime-capture`), causing architectural ambiguity.
- `9 · Agents → Shared Context` defaulted to R7–R10 `Timeline` (Threads/Entries) while native conversation sharing ran in the `Runtime` sub-panel.

## Target (Runtime-First, MCP Optional)

```text
ct-app
├── ct-terminal-view          (alacritty_terminal + GPUI canvas + IME)
├── ct-core::pty              (portable-pty + platform.rs)
└── ct-core::shared_runtime   (SQLite v9 canonical storage)
    ├── Agent Registry & Sessions
    ├── Native Session Sync (Agy / Codex / Claude)
    ├── Conversation Store & Vietnamese FTS5
    ├── Context Resolver (Bilingual)
    ├── Context Compiler & Budgets
    └── Context Delivery

ct-runtime (default local CLI helper)
├── --runtime-deliver
└── --runtime-capture

ct-context-mcp (optional via `mcp` feature, compat fallback preserved)
├── MCP stdio JSON-RPC server
├── Bootstrap UDS IPC & Manual Pairing
├── Scoped Collaboration Tools
└── Legacy R9 Hook CLI
```

## Non-Negotiable Constraints
- SQLite per workspace remains the single canonical durable store.
- No daemon, HTTP server, Redis, or vector DB.
- No new third-party dependencies.
- Native AI CLI TUI and provider permission prompts remain untouched.
- Zero PTY keystroke injection; zero terminal I/O logging.
