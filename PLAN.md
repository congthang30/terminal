# `ct-terminal` — Native GPUI Rust Terminal Workspace Plan

## Vision & Scope
- **App name / bundle ID:** `ct-terminal` (`com.congthang.ct-terminal`)
- **Goal:** A fast, GPU-accelerated, native Rust multi-pane developer terminal & workspace matching `docs/reference/target.png` (neon-cyan near-black aesthetic), running concurrent AI CLIs (`claude`, `codex`, `agy`, `bash`) and developer views (`Files`, `Git`, `Terminal`, `Docker`, `Ports`) on Linux (Wayland + X11) first, with OS-specific code isolated in `crates/ct-core/src/pty/platform.rs`.
- **In scope (G0–G6 parity):**
  - Frameless, transparent, rounded GPUI window (`1672x941`, min `1100x650`) with custom drag, double-click maximize, and 8-direction edge/corner resize.
  - Native `alacritty_terminal` + `portable-pty` terminal pane with batched per-line `TextRun` GPU painting, truecolor, alt screen, `10_000` scrollback, SGR mouse, bracketed paste, OSC 0/2/8, wide CJK/emoji, box-drawing, Nerd Font glyphs, DEC 2026 sync, `Shift+Enter` (`\x1b\r`), `Ctrl+Shift+C/V`, middle-click paste, Wayland `EntityInputHandler` Vietnamese IME inline preedit, live cwd, PGID kill/reap, and exit/restart banner.
  - `1 · Home` (multi-pane tiling + AI Agent CLI launcher), `2 · Files` (lazy tree, search, dotfiles toggle, syntax-highlighted preview, native image preview), `3 · Git` (CLI status/stage/unstage/commit/branch checkout/fetch/pull/push/log/colorized diff), `4 · Terminal` (tiled pane groups + sub-tabs, live cwd inheritance, live OSC 0/2 titles), `6 · Docker` (CLI 3s refresh, filters, start/stop/restart, inline logs drawer), `7 · Ports` (`/proc` socket parser, filters, Open URL via `xdg-open`, SIGTERM kill via platform module).
  - Real developer views for all tabs: `1 · Home`, `2 · Files`, `3 · Git`, `4 · Terminal`, `5 · Tasks`, `6 · Docker`, `7 · Ports`, `8 · Review`, `9 · Agents`, `0 · Menu`.
  - Per-workspace atomic TOML session persistence (`~/.config/ct-terminal/sessions/<slug>.toml` + legacy `session.toml` auto-migration), `config.toml` live settings editor, and native custom `avatar_path` loading.
- **Out of scope:** M10+ items (SSH remotes, plugin SDK, Kitty/Sixel image protocols, network/telemetry).

## Decisions (locked)

| Area | Locked Decision | Notes |
| --- | --- | --- |
| App name / Bundle ID | `ct-terminal` / `com.congthang.ct-terminal` | Preserved across migration |
| UI Framework | **GPUI** (`gpui = "=0.3.0"`, `gpui_platform = "=0.3.0"`, Apache-2.0) | Pure Rust GPU renderer (`wgpu` over Vulkan on Linux Wayland + X11); zero GPL-3.0 code copied |
| Terminal Emulator | **`alacritty_terminal = "=0.26.0"`** (Apache-2.0) | Pure Rust VT parser (`vte 0.15.0`), DEC 2026 `StdSyncHandler`, OSC 0/2/8, truecolor, alt screen, 10k scrollback, selection |
| PTY Backend | **`portable-pty = "=0.9.0"`** (MIT) | Login shell (`$SHELL -l`), `64KB/8ms` off-UI coalescing, Unix stop-pipe `poll`, PGID `SIGTERM→200ms→SIGKILL` + reap |
| External URL Opener | `std::process::Command` (`xdg-open` / `open` / `cmd`) in `crates/ct-core/src/opener.rs` | Zero extra crates; strict `http://`/`https://` scheme + control-char validation |
| Target Platform | Linux Wayland + X11 first | All `unsafe` syscalls isolated in `crates/ct-core/src/pty/platform.rs` with `// SAFETY:` |
| Build Target Dir | `CARGO_TARGET_DIR=/home/congthang/.cache/ct-terminal/target` (`.cargo/config.toml`) | Keeps build artifacts on `btrfs` while workspace lives on `exfat` |
| Config & Sessions | `~/.config/ct-terminal/config.toml`, `session.toml`, `sessions/<slug>.toml` | Atomic tmp+fsync+rename; backward-compatible with pre-migration TOML files |
| Logs | `~/.local/share/ct-terminal/logs/` (`tracing-appender` daily rotation) | Metadata & errors only — never log terminal input/output bytes |
| Theme & Fonts | `crates/ct-app/src/theme.rs` + embedded TTFs in `assets/fonts/` | `JetBrainsMono-{Regular,SemiBold,Bold}.ttf` (OFL-1.1) + `SymbolsNerdFontMono-Regular.ttf` (MIT) |
| Toolchain & Checks | Rust `1.100.1+` (edition `2024`), `scripts/check.sh` | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, file length `<= 300` |

## Dependencies & Licenses (all pinned exact)

| Crate / Asset | Version | License | Purpose |
| --- | --- | --- | --- |
| `gpui` | `=0.3.0` | `Apache-2.0` | GPU-accelerated native Rust UI framework |
| `gpui_platform` | `=0.3.0` | `Apache-2.0` | Linux Wayland + X11 platform & `wgpu` Vulkan renderer |
| `alacritty_terminal` | `=0.26.0` | `Apache-2.0` | VT100/xterm terminal grid, scrollback, selection, DEC 2026 |
| `portable-pty` | `=0.9.0` | `MIT` | Cross-platform PTY allocation & login shell spawn |
| `sysinfo` | `=0.40.5` | `MIT` | Off-UI 1s CPU % and RAM telemetry |
| `serde` / `serde_json` | `=1.0.230` / `=1.0.157` | `MIT OR Apache-2.0` | Config/session & Docker JSON serialization |
| `toml` | `=1.2.3` | `MIT OR Apache-2.0` | Human-editable TOML config/session files |
| `dirs` | `=7.0.0` | `MIT OR Apache-2.0` | XDG config/data directory resolution |
| `thiserror` / `anyhow` | `=2.0.21` / `=1.0.105` | `MIT OR Apache-2.0` | Typed core errors & app boundary error propagation |
| `tracing` / `tracing-subscriber` / `tracing-appender` | `=0.1.45` / `=0.3.24` / `=0.2.6` | `MIT` | Structured metadata-only rotating file logs |
| `libc` | `=0.2.191` | `MIT OR Apache-2.0` | Unix PGID kill, `tcgetpgrp`, `poll`, `localtime_r`, `SIGTERM`, `SO_PEERCRED`, `pipe2` (isolated in `pty/platform*.rs`) |
| `rusqlite` | `=0.44.0` (`bundled`, `backup`) | `MIT` | Per-workspace SQLite `>= 3.51.3` (WAL-reset fix, FTS5, Online Backup API) |
| `sha2` | `=0.11.3` | `MIT OR Apache-2.0` | Canonical payload digests, compact cursor MACs, Git snapshot hashes, bootstrap nonce hashing |
| `getrandom` | `=0.4.4` | `MIT OR Apache-2.0` | CSPRNG opaque IDs, 256-bit bootstrap nonces, 128-bit pairing fingerprints |
| `unicode-normalization` | `=0.1.26` | `(MIT OR Apache-2.0) AND Unicode-3.0` | Vietnamese NFC/NFD normalization & diacritic folding for FTS5 search |
| `tempfile` (dev-only) | `=3.27.0` | `MIT OR Apache-2.0` | Isolated temporary databases and Git repos in automated tests |
| `JetBrainsMono-{Regular,SemiBold,Bold}.ttf` | official TTF | `OFL-1.1` | Bundled monospace UI & terminal font (Latin + Vietnamese + box-drawing) |
| `SymbolsNerdFontMono-Regular.ttf` | existing asset | `MIT` | Bundled Nerd Font icon fallback |

### Fedora 44 System Packages Required for GPUI
`vulkan-loader`, `vulkan-loader-devel`, `mesa-vulkan-drivers`, `wayland-devel`, `wayland-protocols-devel`, `libxkbcommon-devel`, `libxkbcommon-x11-devel`, `libxcb-devel`, `libX11-devel`, `fontconfig-devel`, `freetype-devel`, `libglvnd-devel`.

## File Tree

```text
.
├── .cargo/config.toml                  # btrfs CARGO_TARGET_DIR
├── .github/workflows/build.yml         # CI build & release for Windows, macOS, and Linux
├── Cargo.toml / Cargo.lock             # 3-crate Rust workspace (excl. spikes/gpui)
├── clippy.toml / rustfmt.toml          # Workspace lint & formatting config
├── AGENTS.md / CLAUDE.md / PLAN.md     # Project instructions & plan
├── docs/
│   ├── CODING_RULES.md                 # Rust + GPUI engineering rules
│   └── reference/target.png            # Visual target reference
├── packaging/
│   ├── arch/PKGBUILD
│   ├── linux/com.congthang.ct-terminal.desktop
│   ├── macos/Info.plist
│   ├── rpm/ct-terminal.spec
│   └── windows/ct-terminal.iss
├── scripts/{build.sh,build-linux.sh,build-macos.sh,build-rpm.sh,build-windows.ps1,check.sh} # Checks & cross-platform packagers
├── assets/
│   ├── icon.png / avatar-placeholder.png
│   └── fonts/{JetBrainsMono-{Regular,SemiBold,Bold},SymbolsNerdFontMono-Regular}.ttf
├── spikes/gpui/                        # Committed G0 feasibility spike (excluded from workspace)
├── spikes/context/                     # Independent R7.0 Shared Context spike (excluded from workspace)
└── crates/
    ├── ct-core/                        # UI-agnostic backend & domain logic
    │   └── src/{lib,config,config_types,config_tests,error,layout,layout_tests,logging,opener,shortcuts,shortcuts_edit,syntax,syntax_extra,sysstats}.rs
    │       ├── pty/{mod,platform,session,workers,tests}.rs
    │       └── views/{mod,agents,agents_monitor,agents_proc,agents_records,docker,files,git,git_parse,ports,review,review_tests,tasks,tasks_parse}.rs
    ├── ct-terminal-view/               # alacritty_terminal wrapper + GPUI canvas & IME
    │   └── src/{lib,canvas,input_encode,links,palette,session,session_sink,snapshot,view,view_ime,view_input,view_mouse,tests}.rs
    └── ct-app/                         # Thin GPUI desktop application
        └── src/
            ├── {main,app,app_agents,app_nav,app_shortcuts,app_workspaces,assets,chrome,nav,topbar,popovers,statusbar,theme,theme_presets,theme_presets_classic,theme_presets_modern}.rs
            ├── {home_view,home_actions,home_layout,pane_tile,workspace_picker}.rs
            └── views/{mod,text_field,agents_view,agents_render,agents_rows,files_view,files_tree,files_preview,git_view,git_actions,git_sidebar,git_diff,tasks_view,tasks_render,tasks_output,terminal_view,terminal_actions,terminal_group,terminal_layout,terminal_persist,docker_view,docker_render,ports_view,ports_render,review_view,review_render,review_diff,menu_view,menu_actions,menu_general,menu_lists,menu_palette,menu_shortcuts}.rs
```

## Risks & Mitigations

| Risk | Severity | Mitigation |
| --- | --- | --- |
| Live Vietnamese IME (`ibus-unikey` / `fcitx`) composition quirks on Wayland `zwp_text_input_v3` | High | `EntityInputHandler` wired to `replace_and_mark_text_in_range` + `bounds_for_range` + `replace_text_in_range` with NBSP normalization and no double-commit; requires live human Telex verification |
| GPUI pre-1.0 API churn (`0.3.0`) | Medium | Exact version pins (`=0.3.0`) in workspace `Cargo.toml` + `Cargo.lock` |
| Frameless transparent rounded window drag & 8-edge resize feel across Wayland compositors | Medium | Explicit `WindowDecorations::Client`, `WindowBackgroundAppearance::Transparent`, `start_window_move()`, `zoom_window()`, and all 8 `ResizeEdge` strips via `start_window_resize()` |
| High-throughput floods (`yes`, 50MB `cat`) starving UI frames | Medium | `64KB/8ms` off-UI coalescing, `128KB` per-frame drain cap, batched per-line `TextRun` GPU painting |
| Orphan child processes or zombies on pane close / app exit | Medium | Unix stop-pipe `poll` + PGID kill (`SIGTERM` -> `200ms` -> `SIGKILL` to `-pgid`) + `wait()` in `pty/platform.rs`, covered by live Rust tests |

## GPUI Migration Milestones (G0–G6)

- [x] **G0: Feasibility spike & GO/NO-GO gate** — **Done (GO)** (`spikes/gpui/`): proved Wayland + XWayland frameless transparent rounded window (`290–512 ms` debug boot), `alacritty_terminal 0.26.0` batched per-line `TextRun` paint (`0.37–3.57 ms/frame`), `50MB cat` at `14.0 MB/s` (debug), 4 idle PTY panes at `0.20%` CPU over 10s, embedded TTF font loading (`119` families), and `EntityInputHandler` IME architecture.
- [x] **G1: Cargo workspace restructure** — **Done**: 3-crate workspace (`ct-core`, `ct-terminal-view`, `ct-app`), UI-agnostic backend, isolated `SIGTERM` into `pty/platform.rs`, ported `layout.rs` (8 tests) & `shortcuts.rs` (3 tests), preserved all 17 backend tests (`28` tests green).
- [x] **G2: Native GPUI terminal pane** — **Done**: real login PTY, coalescing, frame-capped drain, debounced deduped resize, PGID kill/reap, batched per-line painting, selection/copy/paste/middle-click, OSC 8 & URL opener (`xdg-open`), `EntityInputHandler` IME preedit, exit/restart banner, and audit fix #3 (FIFO write + `is_exited` guard on `Shift+Enter`).
- [x] **G3: Chrome, layout & live status bar** — **Done**: frameless drag/maximize/8-edge resize, topbar with native custom avatar + profile switcher + tabs `1..0` + popovers, `1..N` tiling + 6px splitters clamped ≥260px, focus/glow, zoom, inline rename, icon/watermark picker, close confirmation modal, active-view status dot + background-jobs badge, 1s off-UI `sysinfo` + clock, `Alt+0..9`.
- [x] **G4: Real views parity (`Files`, `Git`, `Terminal`, `Docker`, `Ports`)** — **Done**: ported all 5 active views + `syntax.rs` tokenizer (3 tests), fixed audit bug #1 (active-view status dot + background badge) and #5 (bidirectional font zoom sync across `1 · Home` and `4 · Terminal`), kept `5/8/9/0` as placeholders.
- [x] **G5: Persistence & config parity + audit gaps** — **Done**: atomic tmp+fsync+rename, 350ms debounced save + flush on quit/workspace switch, per-workspace `sessions/<slug>.toml` + legacy `session.toml` auto-migration (audit bug #6), full `4 · Terminal` group/sub-tab persistence, native custom `avatar_path` (`~/` expansion), `40` passing workspace tests.
- [x] **G6: Parity gate & complete legacy cleanup** — **Done**: verified A–J parity table and release binary launch, deleted all legacy UI & web/JS build files, moved assets into `assets/`, rewrote `scripts/check.sh`, `docs/CODING_RULES.md`, and `PLAN.md` for the pure-Rust GPUI workspace.

## Remaining Feature Milestones (R1–R6 on GPUI)

### Backlog Table

| Item | Source | Priority | Files touched | Acceptance check |
| --- | --- | --- | --- | --- |
| **R1: Audit bugs parity & regression tests** | Audit bugs #1–#6 (GPUI verification) | P0 | `crates/ct-app/src/{app_nav,statusbar}.rs`, `crates/ct-core/src/pty/tests.rs` | Active-view status dot + bg badge unit-tested; zero `unsafe` outside `pty/platform.rs`; `Shift+Enter` FIFO + exited guard & font-zoom sync verified; `scripts/check.sh` green |
| **R2: M4 persistence verification** | M4 gap (already built in G5) | P0 | `crates/ct-core/src/{config,config_types,config_tests}.rs`, `crates/ct-app/src/views/terminal_persist.rs` | Per-workspace `sessions/<slug>.toml`, legacy `session.toml` migration, and `4 · Terminal` group/sub-tab/title/ratio/preset/cwd roundtrip verified by cargo tests |
| **R3: `0 · Menu` settings editor** | Placeholder / partial palette picker | P1 | `crates/ct-core/src/{config,shortcuts}.rs`, `crates/ct-app/src/{app,app_nav,home_view}.rs`, `crates/ct-app/src/views/{menu_view,menu_settings,menu_shortcuts,terminal_view,text_field}.rs` | Edits profile, app title, avatar path, workspaces, default panes, font size, `force_dom_renderer`, theme palette, and shortcuts with conflict detection & reset; atomic `save_config`; inline validation; live apply or restart notice |
| **R4: `9 · Agents` live monitor** | Placeholder | P1 | `crates/ct-core/src/views/{mod,agents_monitor,agents_records}.rs`, `crates/ct-core/src/pty/{platform,session}.rs`, `crates/ct-terminal-view/src/{session,view}.rs`, `crates/ct-app/src/views/{agents_view,agents_render}.rs` | Detects installed AI CLIs; reports per-pane state (`starting`/`running`/`waiting`/`idle`/`failed`) from `/proc` + `tcgetpgrp` + exit code + read-only Claude/Codex local JSONL (degrades to `"limited"` or `"process-level only"`); click-to-jump; `"Next Waiting"` shortcut; optional hidden-pane alert |
| **R5: `8 · Review` agent diff review** | Placeholder | P2 | `crates/ct-core/src/{config_types,views/review}.rs`, `crates/ct-app/src/views/{review_view,review_render}.rs` | Read-only uncommitted changes via `git` CLI; file list + unified hunk diff; per-file & per-hunk reviewed marks persisted per workspace and invalidated on content hash change; `All`/`Unreviewed` filter; `"Copy Review Summary"` |
| **R6: `5 · Tasks` project task runner** | Placeholder + commit `8dd9b0e` intent | P2 | `crates/ct-core/src/views/{mod,tasks,tasks_parse}.rs`, `crates/ct-app/src/views/{tasks_view,tasks_render}.rs` | Follows commit `8dd9b0e`: auto-detects `package.json`, `Makefile`, `justfile`, `Cargo.toml`, `scripts/*.sh`; 1-click off-UI run with live output, exit status, and stop; `"Send to Pane"` pastes command without auto-Enter |

### Design Notes

- **R3 (`0 · Menu`):** Extends the existing 44-palette picker in `crates/ct-app/src/views/menu_view.rs` into a sectioned Settings editor (`Palette`, `General`, `Workspaces`, `Default Panes`, `Shortcuts`) backed by atomic `ct_core::config::save_config`. Validation runs in `ct_core::config::validate_config` (non-empty profile name, valid workspace roots, font size 8..=48, positive default pane ratios) and shortcut conflict detection runs in `ct_core::shortcuts::find_shortcut_conflicts`. Live-applicable changes (profile name, app title, avatar path, theme, font size, workspaces list, shortcuts) propagate immediately across `CtTerminalApp`, `HomeView`, and `TerminalView`; fields that only affect new sessions or legacy web builds (`default_panes`, `force_dom_renderer`) display an explicit "applies to new sessions / restart required" notice.
- **R4 (`9 · Agents`):** Pure-Rust monitor in `ct-core` that combines (1) the existing `views/agents.rs` PATH catalog, (2) Linux `/proc` process-tree inspection anchored on each pane's `shell_pid` and `tcgetpgrp` foreground PGID (`pty/platform.rs`) plus PTY exit codes, and (3) defensive, read-only local session-record parsers for Claude Code (`~/.claude/projects/<encoded-cwd>/*.jsonl`) and Codex (`~/.codex/sessions/**/rollout-*.jsonl`). When local records are missing, stale, or unrecognized, Claude/Codex gracefully degrade with a `"limited"` badge; all other CLIs (`agy`, `opencode`, `gemini`, `aider`, `copilot`, `goose`, plain shells) are explicitly labeled `"process-level only"` and never guess `"waiting for you"` from terminal text. The GPUI view groups active panes by workspace/tab (`1 · Home`, `4 · Terminal`), jumps directly to a pane/sub-tab on click, binds a configurable `"Next Waiting"` shortcut (`Ctrl+Shift+A`), and provides an opt-in alert banner (plus optional local `notify-send` when a hidden pane enters `waiting`/`failed`, zero network).
- **R5 (`8 · Review`):** Read-only agent-change reviewer reusing `ct-core`'s `git` CLI layer to inspect uncommitted working-tree changes (staged, unstaged, and untracked files, deduplicated per path) for any configured workspace. Each file diff is parsed into discrete unified hunks with FNV-1a content hashes; per-file and per-hunk reviewed marks live in `SessionState.review` (persisted per workspace in `sessions/<slug>.toml`) and auto-invalidate whenever a file's diff content hash changes. Provides `All`/`Unreviewed` filtering, file/hunk reviewed toggles, and a `"Copy Review Summary"` action exporting a Markdown checklist to the system clipboard—with zero staging, commit, or discard mutations.
- **R6 (`5 · Tasks`):** Commit `8dd9b0e` explicitly defined `5 · Tasks` as: *auto-detect `package.json` scripts, `Makefile`, `justfile`, `Cargo.toml`, `scripts/*.sh`; 1-click run & exit status*—so we follow that git-history intent rather than a Kanban board. `ct-core::views::tasks` scans the active workspace off-UI to discover tasks across those five sources (respecting lockfile package managers `pnpm`/`yarn`/`bun`/`npm`), runs any task off-UI with capped stdout/stderr capture, elapsed timing, exit-code badge, and SIGTERM cancellation, and also offers a `"Send to Pane"` button that writes the command into the focused `1 · Home` or `4 · Terminal` pane via the FIFO write queue without pressing Enter.

### R1–R6 Checklist
- [x] **R1:** Audit bugs verified on GPUI + regression tests (`status dot`, `unsafe` isolation, FIFO `Shift+Enter`, font zoom sync)
- [x] **R2:** Per-workspace `sessions/<slug>.toml`, legacy `session.toml` migration, and `4 · Terminal` persistence verified
- [x] **R3:** `0 · Menu` full settings editor wired to atomic `save_config`
- [x] **R4:** `9 · Agents` live agent monitor + jump-to-pane + next-waiting shortcut + hidden-pane alert
- [x] **R5:** `8 · Review` read-only uncommitted diff review + hash-invalidated reviewed marks + summary export
- [x] **R6:** `5 · Tasks` project task auto-detector + 1-click runner + send-to-pane (per commit `8dd9b0e`)

## Shared Context MVP V2 Roadmap (R7.0–R10)

Authoritative design specifications live in `docs/shared-context/` (`README.md`, `MVP.md`, `SPIKE-R7.0.md`, `MCP-CONTRACT.md`, `STORAGE.md`, `ROADMAP.md`, `ADR.md`, `AUDIT.md`, `FEEDBACK.md`, `FUTURE-RFC.md`, `VALIDATION.md`).

### Product Goal & Approved Architecture
- Enable multi-agent shared context collaboration (`codex`, `agy`, `claude`, `gemini`, and future CLIs) inside the same workspace while preserving each CLI's native interactive TUI and native permission prompts, with zero copy-paste and zero manual ID entry in verified happy paths.
- Keep the locked pure-Rust + GPUI stack: domain core in `crates/ct-core/src/context/`, per-workspace local SQLite as Single Source of Truth (with optional one-way Markdown export), local MCP stdio adapter (`ct-context-mcp`) exposing 3 data tools (`context_search`, `context_read`, `context_publish`), bounded background DB worker (no Tokio runtime in GPUI), Active Thread with strict scope isolation (explicit sharing, never injecting shared context into PTY, never auto-sending Enter, never logging raw terminal I/O).
- No standalone daemon, HTTP server, Redis, Docker service, vector DB, embeddings, local LLM, or autonomous workflow engine. Any new production crate (`rusqlite`, `rmcp`, etc.) requires explicit dependency approval before R7.1/R7.3.

### Shared Context Milestone Table

| Milestone | Depends On | Scope & Non-Goals | Acceptance Gate | Status |
| --- | --- | --- | --- | --- |
| **R7.0: Technical Spike** | Design V2 | Independent PoC in `spikes/context/` executing test groups A–H, answering all 20 questions in `SPIKE-R7.0.md`, verifying protocol, session identity, bootstrap channels, pairing, recovery, privacy, and Level 3 feasibility. No production DB or UI. | `spikes/context/RESULTS.md` complete with evidence, honest `GO / CONDITIONAL GO / NO-GO / NOT VERIFIED` verdicts (distinguishing fake vs native CLI), zero leaks/PTY injection, cleanup verified. | Conditional Go (Corrective R7.0 PASS: 29/29 spike tests; Native Pilot NOT VERIFIED) |
| **R7.1: Shared Context Core** | R7.0 gate + approval | `crates/ct-core/src/context/` SQLite store, workspace/agent/pane/connection/conversation identity, Active Thread, scoped grants, `publish`/`read`/`search`, single workspace revision allocator, CAS versioning, idempotency receipts, stale detection, tombstone delete, quota. No live bootstrap, UI, FTS, or tasks. | Strict `STORAGE.md` invariants, concurrent two-process CAS, receipt replay/conflict, zero cross-scope leaks, DB unopened when disabled, `scripts/check.sh` green. | **Done** (`79/79` workspace tests green) |
| **R7.2: Shared Context UI** | R7.1 | Extend `9 · Agents` with Shared Context view: thread list/create/pin, agent assignment, timeline, plain-text preview, metadata search, Manual Share (Level 1), delete, disable, revoke, ambiguity resolution, minimal pane header badge. | UI selection never grants permission, zero PTY injection, zero UI thread blocking, IME/shortcuts preserved, works with MCP disabled. | **Done** (`79/79` tests green) |
| **R7.3: Production MCP Adapter & Pairing** | R7.0–R7.2 | `crates/ct-context-mcp/` stdio server (`context_search`, `context_read`, `context_publish`), verified Managed Launch pairing (if gate passed) + manual pairing fallback, bootstrap expiry/revocation, reconnect reconciliation, measured prompt/description tuning, packaging. | Verified compatibility matrix per provider/version/mode, zero copy-paste / zero manual IDs on verified native happy path, terminal survives adapter crash. | **Done (Local/SQLite E2E PASS; Native CLI Pilot NOT VERIFIED)** |
| **R8.1: Git Evidence & Conflict Detection** | R7.3 + approval | Read-only baseline/post-task Git snapshots (`FUTURE-RFC.md`), stale review detection, advisory file claims, pre-existing worktree selection. Zero Git mutations. | Separates `reported`/`observed`/`snapshot`/`human` evidence; handles dirty tree, untracked, branch switch, non-Git. | **Done** (`86/86` tests green) |
| **R8.2: Task Management & Handoff** | R8.1 + approval | Agent inbox, task offers, pinned context refs, CAS accept, lease + fencing token, duplicate/cycle protection, human verification. No autonomous executor. | One active attempt, lost-ACK recovery, no auto-Enter/wake, explicit user verification. | **Done** (`89/89` tests green) |
| **R9.x: Assisted Auto Publish** | R7.3 + Gate G per provider | Provider-specific opt-in hook ingestion (per verified provider/version) with exact conversation/turn/final-response proof and deduplication. | Zero pre-stop/intermediate/reasoning/secret ingestion; per-version kill switch back to Level 2. | **Done (Guarded/Disabled by default; Agy L3 UNSUPPORTED; Native Pilot NOT VERIFIED)** |
| **R10: Search Optimization & Summary** | R7.3 + benchmark | SQLite FTS5 Vietnamese search with Unicode normalization, source-attributed template summaries, token budgets, stale summary invalidation. | Meets measured latency/memory budget, deleting source purges derivatives. | **Done** (`102/102` tests green; `16.5x` 10k speedup; `0 P0/P1`) |

### Shared Context Checklist (R7.0–R10)
- [ ] **R7.0:** Technical Spike in `spikes/context/` — Corrective R7.0 complete (`29/29` spike tests pass incl. cross-process IPC handoff, atomic authorized supersede, stale blocking, bootstrap auth integration, real/fake clock separation, `39/39` files `<= 300` lines; `CONDITIONAL GO` for R7.1); Native CLI interactive pilot remains `NOT VERIFIED` pending user authorization
- [x] **R7.1:** Shared Context Core + SQLite + Identity + Policy (`crates/ct-core/src/context/`) — `79/79` workspace tests green, bundled SQLite `>= 3.51.3` WAL-reset verified
- [x] **R7.2:** Shared Context UI + Active Thread + Manual Share (`crates/ct-app`, `crates/ct-terminal-view`) — `9 · Agents` Monitor/Shared Context switcher, off-UI SQLite actions, minimal pane thread badge, zero PTY injection
- [x] **R7.3:** Production MCP stdio adapter + Managed/Manual Pairing + Packaging (`crates/ct-context-mcp`) — `84/84` workspace tests green (real multi-process SQLite E2E, `SIGKILL` crash replay, inherited pipe FD + UDS `SO_PEERCRED`, PTY survival); native CLI interactive pilot remains `NOT VERIFIED`
- [x] **R8.1:** Git Evidence + Stale Review + Advisory Claims (`git_evidence.rs`, `snapshot.rs`, `claim.rs`, `store_evidence.rs`, SQLite v2 migration) — `86/86` tests green
- [x] **R8.2:** Task Management + Handoff Inbox (`handoff.rs`, `store_handoff*.rs`, SQLite v3 migration, `context_inbox.rs` in `9 · Agents`) — `89/89` tests green
- [x] **R9.x:** Provider-specific Assisted Auto Publish (`ingest/{mod,codex,claude,agy,gemini}.rs`, `hook_cli.rs`) — R9.1 Codex, R9.2 Claude, R9.3 Agy explicitly `UNSUPPORTED`, R9.4 Gemini (`91/91` tests green; Level 3 disabled by default until native pilot verified)
- [x] **R10:** FTS5 Vietnamese Search + Template Summaries + Independent Security/Code Review + Final Linux Release/RPM Build (`102/102` workspace tests + `29/29` spike tests green, `16.5x` 10k FTS5 speedup, `0 P0/P1` open; native CLI interactive pilots remain `NOT VERIFIED`)

### R11 — Phase Zero Architecture Audit (single active milestone)

| Task ID | Task name | Priority | Description | Current implementation | Proposed changes | Affected files | Dependencies | Acceptance criteria | Test requirements | Compatibility considerations | Migration considerations | Rollback strategy | Completion status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| R11-AUDIT-01 | Kiểm toán source và baseline Shared Runtime | P0 | Đối chiếu source, callers, SQLite, MCP, provider setup, tests và R7–R10.x trước thay đổi kiến trúc. | R7.1–R10.2 có code production; PLAN trước đây dừng ở R10/R10.1 trong docs khác. | Ghi nhận kiến trúc, inventory, technical debt và baseline; không sửa implementation. | `docs/shared-runtime/01-current-architecture-audit.md` tới `04-baseline-results.md`, `PLAN.md` | Đọc toàn bộ PLAN và CODING_RULES | Bốn audit docs có evidence path/callers; baseline cuối cùng xanh; Phase Zero hoàn thành. | `scripts/check.sh`, `cargo build --workspace`; 134 pass, 1 ignored. | Giữ native PTY/MCP; không sửa provider config hay gọi AI trong audit. | Không có migration trong milestone này. | Revert audit docs và PLAN hunks bằng git nếu cần; không động DB/config. | **Hoàn tất; baseline PASS.** |

- [x] **R11-AUDIT-01:** Audit source và baseline Shared Runtime; bốn báo cáo được tạo; MCP protocol mismatch được reconcile theo quyết định người dùng ở commit `b66d764`; baseline PASS. Không có architecture decision nào khác được khóa/thay đổi trong milestone này.

**Lưu ý trạng thái repository:** Protocol fallback được giữ và test đồng bộ ở commit `b66d764`. R10.2 source/test commits đã tồn tại sau checkpoint tài liệu R10.1; native provider interactive pilot vẫn chưa verified và là nhánh công việc tiếp theo.

### Shared Context Technical Risks
- **Host MCP multiplexing & conversation switching:** Shared server hosts (e.g., `agy` default mode) may reuse one MCP child across multiple conversations; requires fail-closed per-call scoping or isolated mode (`--no-server`).
- **Bootstrap channel survival across CLI hosts:** Inherited FDs or env vars may be stripped or delayed by host CLIs; local UDS + `SO_PEERCRED` challenge-response and manual pairing fallback must be verified per host.
- **Probabilistic LLM tool calling (Vietnamese prompts):** Models may skip `context_read`, ignore ambiguity, or over-call tools; requires native empirical A/B/C/D pilot before locking instructions.
- **Level 3 final-response ambiguity:** Pre-stop hooks, subagents, retries, and missing final-text fields (e.g., `agy` Stop hook) can cause false publishes; fail closed to Level 2/1.
- **Same-UID OS boundary:** Application-level isolation protects against accidental cross-scope bugs and compliant MCP clients, not hostile processes running under the same OS user.

## Acceptance Tests (for Human Verification on Wayland/X11)

1. **Cold launch (<1s):** Launch `ct-app` release binary -> frameless transparent rounded window + shell prompt render within `1000ms` with zero stderr errors.
2. **Concurrent AI CLIs & reflow:** Run `claude`, `codex`, `agy`, and `bash` in 4 panes; drag window edges and splitters -> clean reflow and `stty size` matches terminal grid.
3. **TUI, Unicode & Vietnamese IME:** Run `less`, `vi`, 24-bit RGB gradient, emoji, box-drawing, Nerd Font glyphs, and type `"Tiếng Việt"` via `ibus-unikey` Telex -> exact rendering without double-commit; `Shift+Enter` inserts newline in `claude`/`codex`.
4. **Throughput & idle budget:** Run `yes | head -n 500000` and 50MB `cat` -> `>=30fps` and responsive input; 4 idle panes `<2%` CPU over 10s.
5. **Zero orphan processes:** Run `sleep 300`, close pane (`Ctrl+Shift+W`) -> `pgrep -f "sleep 300"` exits `1` and zero `Z` zombies remain.
6. **Status bar accuracy:** Compare CPU % and RAM used against `htop` -> within `±5%` CPU and `±0.2G` RAM, updating every `1s`.
7. **Per-workspace & `4 · Terminal` persistence:** Customize ratios, titles, icons, and `4 · Terminal` sub-tabs across two workspaces, switch back and forth, quit, and relaunch -> exact state restored for each workspace.

## Open Questions

1. **Live interactive checks (`NEEDS HUMAN VERIFICATION`):** Visual pixel-match vs `docs/reference/target.png`, interactive Wayland drag/8-edge resize feel, live `ibus-unikey` Telex typing (`"Tiếng Việt"`), live `Shift+Enter` in `claude`/`codex`/`agy`, and side-by-side `htop` comparison.
2. **Live verification of R3–R6:** Interactive Wayland settings editing, live `claude`/`codex` JSONL status transitions, `notify-send` desktop alerts, and multi-pane task execution require human verification on a live desktop session.
3. **Shared Context R7.0 Native CLI Pilot Authorization:** Live interactive tests against external providers (`codex`, `agy`, `claude`, `gemini`) require user approval for disposable account/quota usage and optional session-only MCP configuration before native E2E capabilities can move from `NOT VERIFIED` to `GO`/`CONDITIONAL GO`.

## Changelog

- 2026-12-31: **R11 Phase Zero — Kiểm toán kiến trúc Shared Runtime** — Đối chiếu source và caller thực tế từ R7–R10.2; tạo `docs/shared-runtime/01-current-architecture-audit.md` tới `04-baseline-results.md`; xác nhận kiến trúc hiện tại chia sẻ tài liệu theo thread chứ chưa lưu full conversation stream; reconciled MCP protocol fallback và test tại `b66d764`; full check PASS (`134` tests, `1` ignored) và workspace build PASS. Không thay đổi locked decisions.

- 2026-12-31: **R10.1 Shared Context Integration Completion & Production Readiness (`CONDITIONAL GO`: Gates 1–4 PASS, Gate 5 `NOT VERIFIED`)** — Audited all 122 original tasks (`b80aaff`: `R10.1-AUDIT.md`, `R10.1-TASKS.md`, 46 corrective tasks), verified all 9 independent findings plus 5 additional gaps, and delivered full production integration (`996dbd1`, `b478cab`, `735aa89`, `1330a2b`, `496c594`): production `SharedContextHost` lazy UDS IPC + serialized per-workspace `ContextWorker` wired into `CtTerminalApp`, workspace-unique managed pane launch (`agy --no-server`) with single-claim `TryManagedBind` + Linux `/proc/<pid>/stat` start-time verification & pane-close SQLite grant revocation, zero-flag `ct-context-mcp` default socket discovery + real Manual Pairing UI (128-bit fingerprint, Approve Thread / 1-Doc / Reject, restart-free recovery), fail-closed Enable/Disable & split `workspace_epoch`/`refresh_seq`/`preview_seq`, complete cross-workspace draft & `SavedContextState` isolation, real SQLite persistence & DB conversation-binding enforcement in `--ingest-hook`, minimal scoped MCP collab tools (`context_task_list`, `context_task_update`, `context_claim`) with in-TX fencing/thread/write checks + UI Claims & Inbox wiring, timeline keyset pagination + `.overflow_y_scroll()`, single-snapshot `export_thread_markdown`, lightweight 2s revision live sync, production-path E2E suites (`111/111` workspace tests + `29/29` spike tests PASS), independent 7-role review with all P0/P1 findings fixed & regression-tested, and rebuilt Linux tarball + Fedora RPM.
- 2026-12-31: **Independent Security/Code Review Fixes + Final Release/Docs (`R10-008`)** — Resolved all 2 P0 and 13 P1 independent review findings (`d491a22`): `unsafe fn read_inherited_pipe_fd` + `fstat(S_ISFIFO)` + `pipe2(O_CLOEXEC)` + `SO_PEERCRED` checks, compact 63-char filter/epoch-bound MAC cursors (`<= 256` MCP limit), `single_doc` multi-page pagination, `ContextWorker::shutdown` deadlock fix, multi-match & ANSI/bidi-split secret blocking, custom serde ID validation, `read:list` search oracle & cross-audience version-probe closures, `verify_actor_scope` on handoff tasks/claims/summaries, sanitized/secret-redacted Git diff capture, atomic `restore_verified_backup` rename + schema version check, MCP `outputSchema` + one-shot `--stable-op-key`, GPUI Enable/Disable race fix, and SHA-256 UUID provider event keys. Verified `102/102` workspace tests (`+1` explicit 10k bench), `29/29` spike tests, Linux tarball (`21M`) & Fedora RPM (`16M`) bundling `ct-terminal` + `ct-context-mcp`, and published final docs (`USER-GUIDE`, `PROVIDER-SETUP`, `TEST-REPORT`, `SECURITY-REVIEW`, `FINAL-REVIEW`).
- 2026-12-31: **R10 Vietnamese FTS5 Search & Template Summaries (`a73f70b`)** — Pinned `unicode-normalization =0.1.26`, added Vietnamese NFC/NFD + `Đ/đ -> d` folding (`search_norm.rs`), SQLite schema v4 migration (`entry_fts` FTS5 + `thread_summary_cache`) with same-TX upsert/purge-on-delete and `rebuild_search_index()`, L0–L3 UTF-8 budgets and deterministic zero-LLM `ThreadSummary` (`summary.rs`, `store_summary.rs`), UI `"L1 Summary"` & `"Rebuild Index"` buttons in `9 · Agents`, `--ingest-hook` CLI wiring in `ct-context-mcp`, and release benchmarks proving `16.5x` speedup on 10k entries (`179.33 ms -> 10.89 ms`).
- 2026-12-31: **R9.1–R9.4 Provider-Specific Auto Publish (`crates/ct-core`, `crates/ct-context-mcp`)** — Implemented opt-in, disabled-by-default Level 3 hook ingestion framework with explicit version allowlist, per-version kill switch reverting to Level 2, conversation/turn proof, provider-event deduplication, and secret blocking: R9.1 Codex `Stop`, R9.2 Claude `Stop` (rejecting `StopFailure`/`SubagentStop`/`stop_hook_active`), R9.3 Agy explicitly enforced `UNSUPPORTED` (never reading `transcriptPath`, plus `--no-server` guard), R9.4 Gemini `AfterAgent` (rejecting `AfterModel`/retries), bounded `hook_cli.rs` stdin evaluator, and regression suite (`91/91` workspace tests green; live native CLI Level 3 pilots remain `NOT VERIFIED`).
- 2026-12-31: **R8.2 Task Management & Agent Handoff (`crates/ct-core`, `crates/ct-app`)** — Implemented 12-state handoff state machine (`Draft`..`Disputed`), SQLite v3 migration (`agent_task`, `task_attempt` with `one_active_attempt` partial unique index, `task_event`), conditional CAS accept + lease + monotonic `fencing_token`, duplicate handoff idempotency (`dedupe_key`), max hop depth (`5`) & cycle detection, disconnect/expiry -> `Blocked`, cancel-request vs confirmed-stop, human-only `Verified`/`Disputed` verification, Agent Inbox UI inside `9 · Agents → Shared Context` (leaving `5 · Tasks` untouched, zero auto-Enter), and concurrent dual-receiver CAS tests (`89/89` workspace tests green).
- 2026-12-31: **R8.1 Git Evidence & Advisory File Claims (`crates/ct-core`, `crates/ct-app`)** — Implemented strictly read-only Git repo/worktree identity probe (`--no-optional-locks`, external diff/textconv disabled), baseline/working-tree SHA-256 manifest snapshots with bounded diffs, `is_incomplete` / `is_unstable` detection, pre/post interval delta preserving user dirty files, stale review detection on branch/HEAD/file drift, SQLite v2 migration (`evidence_snapshot`, `file_claim` partial unique index), advisory file claims with explicit non-OS-lock disclaimer & case-insensitive path conflict warnings, UI `"Git Snapshot"` action in `9 · Agents → Shared Context`, and integration tests (`86/86` workspace tests green).
- 2026-12-31: **R7.3 Production MCP Adapter, Bootstrap Pairing & Packaging (`crates/ct-context-mcp`, `crates/ct-core`)** — Added pure-Rust `ct-context-mcp` stdio server (zero Tokio/rmcp bloat) implementing exact `MCP-CONTRACT.md` `context_search`, `context_read`, `context_publish`, and conditional `context_pair_info` backed by per-workspace SQLite `ContextStore`; added 256-bit single-use bootstrap capability (`bootstrap.rs`), `0700`/`0600` UDS + `SO_PEERCRED` + `/proc` ancestry + inherited pipe FD handoff (`platform_ipc.rs`, `bootstrap_ipc.rs`), read-only provider setup template generator (`provider_setup.rs`), multi-process `Codex → Agy → Claude → Agy` SQLite E2E + `SIGKILL` crash recovery + PTY survival tests (`84/84` workspace tests green), and bundled `ct-context-mcp` into Linux/RPM/DEB/Arch/macOS/Windows packaging scripts. Native interactive CLI pilot remains `NOT VERIFIED`.
- 2026-12-31: **R7.2 Shared Context UI (`crates/ct-app`, `crates/ct-terminal-view`, `crates/ct-core`)** — Extended `9 · Agents` with `Monitor | Shared Context` mode switcher (`ContextPanelView`: opt-in Enable/Disable keeping DB unopened when disabled, Threads sidebar with Create/Archive/Restore, Timeline search + kind filters, Plain-text Preview with provenance/parents/history/1-doc 60s approval/2-step tombstone Delete, Level 1 Manual Share composer with on-demand focused-pane selection pull, Agent-to-Thread grant & revoke panel, one-way Markdown export), persisted per-workspace opt-in state (`SavedContextState`) in session TOML, added minimal Active Thread badge to `pane_tile.rs`, and guarded all async callbacks by workspace generation (`79/79` workspace tests green, zero PTY injection, all files `<= 300` lines).
- 2026-12-31: **R7.1 Shared Context Core (`crates/ct-core/src/context/`)** — Implemented production per-workspace SQLite `ContextStore` (bundled `rusqlite =0.44.0` with verified SQLite `>= 3.51.3` WAL-reset fix, `sha2 =0.11.3`, `getrandom =0.4.4`, dev `tempfile =3.27.0`), typed opaque identities & workspace registry, strict `STORAGE.md` v1 schema with triggers (`sequential_version`, `immutable_entry`, `one_head`), single workspace revision allocator, atomic CAS supersede with ACL inheritance, multi-level idempotency receipts & 5-min duplicate detection, bounded dependency freshness evaluator, UTF-8 pagination with epoch/watermark-bound cursors, tombstone delete, online backup & epoch-rotating verified restore, corrupt DB quarantine, atomic one-way Markdown export, bounded off-UI `ContextWorker`, and integration test suites (`79/79` workspace tests green, all files `<= 300` lines).
- 2026-12-31: **R7.0 Corrective Implementation (`spikes/context/`) — CONDITIONAL GO** — Addressed all independent review findings (`P0-01..P0-03`, `P1-01..P1-06`, `P2`): added temporary harness-owned UDS `SharedOracleServer` proving cross-process `Codex → Agy → Claude → Agy` handoff and cross-process lost-ACK restart replay, fixed unauthorized & non-atomic supersede with ACL inheritance and unique `STORAGE.md` `entry.id` per version, blocked stale reviews on actionable reads and publish parents (adding explicit `read_historical`), wired inherited-FD + UDS `SO_PEERCRED` + `/proc` ancestry bootstrap directly to MCP data path, separated `SpikeClock::Fake`/`System` with cursor TTL pruning, added bounded MCP frame reading and `-32002` pre-init guard, refactored session identity into policy vs detection tests, fixed `native_pilot_dryrun.sh` prepare/cleanup lifecycle, and enforced `<= 300` lines across all 39 spike `.rs` files (`29/29` spike tests + `65/65` workspace tests green; `1.6 MiB` release binary; Native Pilot still `NOT VERIFIED`, Agy Level 3 `NO-GO`).
- 2026-12-31: **R7.0 Technical Spike (`spikes/context/`) — CONDITIONAL GO** — Built independent Rust spike crate + real `ct-context-spike-mcp` stdio binary (`1.1 MiB` release, zero new unapproved crates), executed deterministic & OS-level suites A/B/D/E/F-oracle/G-synthetic/H (`18/18` tests passing, zero clippy warnings, zero leaks, zero PTY bytes injected, zero orphans), created disposable dry-run harness `spikes/context/harness/native_pilot_dryrun.sh`, and published `spikes/context/RESULTS.md` answering all 20 questions. Live native CLI E2E turns remain `NOT VERIFIED` pending explicit user approval for external provider calls/quota; Agy Level 3 auto-publish marked `NO-GO`.
- 2026-12-31: **Integrate Shared Context MVP V2 roadmap into `PLAN.md`** — Committed `docs/shared-context/` design specifications and added R7.0–R10 milestones, checklists, acceptance gates, and technical risks to `PLAN.md`; excluded `spikes/context` from the main Cargo workspace for the independent R7.0 spike.

- 2026-12-18: **Add GitHub Actions multi-OS build & release workflow** — Added `.github/workflows/build.yml` to build Windows (`ct-terminal.exe` in `.zip` + optional installer), macOS (`.dmg` + `.tar.gz`), and Linux (`.deb`, `.rpm`, `.pkg.tar.zst`, `.tar.gz`) on push/dispatch/tags, and fixed non-Linux `#[cfg]` unused-import/dead-code guards in `pty/platform.rs`, `pty/workers.rs`, `views/ports.rs`, and `views/agents_proc.rs`.

- 2026-12-18: **Add cross-platform build & packaging scripts (Linux, macOS, Windows)** — Added unified `scripts/build.sh` plus `scripts/build-linux.sh` (universal `.tar.gz` with `install.sh`/`uninstall.sh`, `.rpm`, `.deb`, and Arch `.pkg.tar.zst`), `packaging/arch/PKGBUILD`, `scripts/build-macos.sh` + `packaging/macos/Info.plist` (`.app` + `.dmg` + `.tar.gz`), and `scripts/build-windows.ps1` + `packaging/windows/ct-terminal.iss` (portable `.zip` + optional Inno Setup `.exe`); verified all 4 Linux packages build cleanly into `dist/`.

- 2026-12-18: **Fix terminal selection stickiness, link hover underline, and terminal UX** — Fixed stuck mouse selection after releasing outside the pane/window via `on_mouse_up_out` and `MouseMoveEvent::dragging()` guard (`view.rs`, `view_mouse.rs`); added `links.rs` to detect and underline hovered `http://`/`https://` and OSC 8 links with `CursorStyle::PointingHand` (`links.rs`, `snapshot.rs`, `canvas.rs`); added accurate `Side::Left`/`Side::Right` cell-half selection, Linux PRIMARY selection copy on drag finish, `Shift+drag` mouse-mode bypass, clear-selection + scroll-to-bottom on typing/IME commit, `Shift+PageUp/PageDown/Home/End` keyboard scrollback, fractional pixel scroll accumulator, SGR right-click/drag/motion forwarding, subtle right-edge scrollback thumb, and fixed off-screen cursor painting when scrolled up (`65` workspace tests green).

- 2026-12-18: **Remove Default Panes completely** — Removed `default_panes` / `PaneTemplateConfig` from `AppConfig` and validation (`config_types.rs`, `config.rs`, `config_tests.rs`), deleted the `Default Panes` settings tab (`menu_view.rs`, `menu_lists.rs`, `menu_actions.rs`), and made new workspaces start with zero panes (clean empty `1 · Home` state; legacy `[[defaultPanes]]` in existing `config.toml` ignored harmlessly).

- 2026-12-18: **Clean Home empty state** — Removed the `+ New Terminal` button from `1 · Home`'s empty state (`home_layout.rs`) and updated the message to reflect agent launching.

- 2026-12-18: **Add Workspace folder picker** — Added `+ Add Workspace…` in the topbar workspace popover (`workspace_picker.rs`, `popovers.rs`) and `Browse…` in `0 · Menu -> Workspaces` (`menu_lists.rs`, `menu_actions.rs`) backed by GPUI's native `prompt_for_paths` directory chooser, auto-deriving unique workspace names, saving `config.toml` atomically, syncing `MenuView`/`ReviewView`, and switching immediately (`61` workspace tests green).

- 2026-12-18: **Remove pane icon/watermark picker** — Deleted `crates/ct-app/src/pane_picker.rs` and removed the header icon click popover and icon/watermark picker state (`pane_tile.rs`, `home_view.rs`, `home_actions.rs`, `main.rs`).

- 2026-12-18: **Disable double-click pane header rename** — Removed double-click inline rename mode from `1 · Home` pane headers (`pane_tile.rs`, `home_view.rs`, `home_actions.rs`) so pane headers always stay as static titles.

- 2026-12-18: **Allow closing last Home pane** — Show the pane close (`×`) button on single named/agent panes in `1 · Home` (`pane_tile.rs`), terminate and remove the last pane instead of restarting it (`home_actions.rs`), render an empty-state view with `+ New Terminal` and preserved shortcut focus (`home_layout.rs`, `home_view.rs`), and allow empty `SessionState.panes` persistence (`config.rs`, `config_types.rs`, `config_tests.rs`; `60` workspace tests green).

- 2026-12-17: **Neutral white UI chrome** — Updated `ThemeTokens::from_preset` in `crates/ct-app/src/theme.rs` to derive UI borders, active text/tabs, hover/active surfaces, focus glow, and cursor from `text_primary` (soft neutral white on dark themes) instead of cyan/blue accents to reduce eye strain while preserving full ANSI terminal colors.

- 2026-12-17: **Unload background workspace** — Added per-workspace `Unload` button and `Unload all background (N)` action in the workspace popover (`popovers.rs`, `app_shortcuts.rs`, `config.rs::save_workspace_session_only`) to save session state, terminate/reap PTYs, and free RAM for background cached workspaces on demand.

- 2026-12-17: **Fix workspace switch reload** — Added per-workspace live view caching in `crates/ct-app/src/app_workspaces.rs` so switching workspaces (or clicking the active workspace) swaps live `HomeView`, `TerminalView`, `FilesView`, `GitView`, `TasksView`, and `ReviewView` entities without killing PTYs or reloading views; saves and terminates all cached workspaces cleanly on quit (`59` workspace tests green).

- 2026-12-16: **Packaging** — Added Fedora RPM packaging (`packaging/rpm/ct-terminal.spec`, `packaging/linux/com.congthang.ct-terminal.desktop`, `scripts/build-rpm.sh`) building `dist/ct-terminal-0.1.0-1.fc44.x86_64.rpm` using a btrfs `rpmbuild` topdir.

- 2026-12-16: **R6** — Implemented `5 · Tasks` project task runner following commit `8dd9b0e` (`tasks_parse.rs`, `tasks.rs`, `tasks_view.rs`, `tasks_render.rs`, `tasks_output.rs`): auto-detects `package.json` (`pnpm`/`yarn`/`bun`/`npm`), `Makefile`, `justfile`, `Cargo.toml`, and `scripts/*.sh`; executes off-UI with bounded stdout/stderr capture, exit status, duration, and SIGTERM stop; adds `"→ Pane"` to paste command into the focused pane without pressing Enter; removed obsolete `placeholder_view.rs` (`57` workspace tests green).

- 2026-12-16: **R5** — Implemented `8 · Review` read-only agent diff reviewer (`review.rs`, `review_tests.rs`, `review_view.rs`, `review_render.rs`, `review_diff.rs`): reuses `git` CLI layer for combined uncommitted diffs (staged/unstaged/untracked), parses unified hunks with FNV-1a content hashes, persists per-file & per-hunk reviewed marks per workspace in `SessionState.review` with automatic hash-change invalidation, filters `All`/`Unreviewed`, and exports Markdown review summaries to clipboard (`55` workspace tests green).

- 2026-12-16: **R4** — Implemented `9 · Agents` live monitor (`agents_monitor.rs`, `agents_proc.rs`, `agents_records.rs`, `agents_view.rs`, `agents_render.rs`, `agents_rows.rs`, `app_agents.rs`): PATH catalog quick-launch, Linux `/proc` + `tcgetpgrp` + exit-code inspection, defensive read-only Claude Code & Codex JSONL session readers with `"limited"` / `"process-level only"` fidelity labels, grouped `1 · Home`/`4 · Terminal` pane jump, `"Next Waiting"` shortcut (`Ctrl+Shift+A`), and opt-in hidden-pane alert + local `notify-send` (`53` workspace tests green).

- 2026-12-16: **R3** — Built full `0 · Menu` settings editor (`menu_view.rs`, `menu_actions.rs`, `menu_general.rs`, `menu_lists.rs`, `menu_palette.rs`, `menu_shortcuts.rs`, `shortcuts_edit.rs`): profile/title/avatar preview & validation, workspace add/remove/default, default panes templates, font size stepper, `force_dom_renderer` override, 44-palette live picker, shortcuts editor with normalized conflict detection & reset-to-default, atomic `save_config`, and live apply across `HomeView`/`TerminalView` (`48` workspace tests green).

- 2026-12-16: **R1/R2** — Synced `PLAN.md` backlog & design notes for GPUI, verified R1 audit bugs (active-view status dot + bg badge, `unsafe` isolation in `pty/platform.rs`, FIFO `Shift+Enter`, font-zoom sync) and R2 persistence (`sessions/<slug>.toml`, legacy `session.toml` auto-migration, `4 · Terminal` state), and added regression tests (`45` workspace tests green).

- 2026-12-16: **Multi-theme Palette Picker (`0 · Menu`)** — Restored and expanded live theming in GPUI (`theme_presets.rs`, `theme_presets_modern.rs`, `theme_presets_classic.rs`, `views/menu_view.rs`, `theme.rs`): **44 system/developer palettes** (12 primary matching GNOME Ptyxis — Campbell, Dracula, GNOME, High Contrast, Horizon, Linux, Nord, Solarized, Tango, VS Code, XTerm + Cyan Neon — plus 32 extended dark/light palettes toggled via `Show All Palettes` or search filter), live 1-frame UI + all-PTY ANSI palette switching, Nord default matching existing `session.toml`, persisted per workspace (`42` tests passing).
- 2026-12-16: **G6** — Completed parity gate and full legacy cleanup: removed all pre-migration JS/TS/web UI and legacy backend directories, finalized `assets/`, rewrote `scripts/check.sh` (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, file length `<= 300`), updated `PLAN.md` and `docs/CODING_RULES.md` for pure-Rust GPUI conventions, verified release binary launch and zero leftover legacy references.
- 2026-12-16: **G5** — Completed persistence & config parity + audit gap fixes (`config.rs`, `config_types.rs`, `config_tests.rs`, `terminal_persist.rs`, `app.rs`, `app_shortcuts.rs`, `topbar.rs`): per-workspace sessions under `~/.config/ct-terminal/sessions/<slug>.toml` with legacy `session.toml` auto-migration, `4 · Terminal` group/sub-tab persistence, 350ms debounced save + flush-on-quit/switch, native `avatar_path` resolution (`40` workspace tests green).
- 2026-12-16: **G4** — Ported `2 · Files`, `3 · Git`, `4 · Terminal`, `6 · Docker`, `7 · Ports`, and `syntax.rs` (3 tests) to GPUI; kept `5/8/9/0` placeholders; fixed active-view status dot + background-jobs badge and bidirectional font zoom sync (`37` workspace tests green).
- 2026-12-16: **G3** — Built GPUI window chrome, topbar, multi-pane tiling (`columns`, `grid-2x2`, `main-stack`, `single`), 6px splitters clamped ≥260px, popovers, close confirmation modal, and live 1s status bar (`34` workspace tests green).
- 2026-12-16: **G2** — Implemented `crates/ct-terminal-view` (`alacritty_terminal 0.26.0` + `portable-pty`, batched per-line `TextRun` GPU painting, selection/copy/paste/links, Wayland `EntityInputHandler` IME preedit, exit/restart banner, FIFO `Shift+Enter` + `is_exited` guard) and `ct-core/src/opener.rs` (`33` workspace tests green).
- 2026-12-16: **G1** — Restructured into 3-crate Cargo workspace (`ct-core`, `ct-terminal-view`, `ct-app`), isolated `SIGTERM` in `pty/platform.rs`, ported `layout.rs` (8 tests) & `shortcuts.rs` (3 tests), preserved all 17 backend tests (`28` tests green).
- 2026-12-16: **G0 GO** — Completed GPUI `0.3.0` feasibility spike in `spikes/gpui/` on Fedora 44 (Wayland + XWayland + Vulkan 1.4, Rust `1.100.1`): `290–512 ms` debug launch, `0.37–3.57 ms/frame` paint under `yes` flood, `14.0 MB/s` debug `50MB cat`, `0.20%` idle CPU for 4 PTY panes, `119` font families registered from embedded TTFs.
