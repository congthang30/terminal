# ct-terminal — Engineering Plan

Single source of truth for building `ct-terminal`. Reference screenshot: `docs/reference/target.png` (`1672x941`).

## Goal & scope

- Desktop multi-pane terminal workspace (Linux Wayland + X11 first; cross-platform-structured) for running AI coding CLIs (`claude`, `codex`, Antigravity CLI, `bash`) side by side.
- Visual spec: frameless near-black rounded window with neon-cyan accents, top navigation bar, dynamic `1..N` resizable terminal panes with user-chosen titles/icons, and a live bottom status bar.
- Built on Tauri 2 (Rust) + Vite + vanilla TypeScript + CSS variables + `xterm.js` + `portable-pty`, persisted via `~/.config/ct-terminal/config.toml`.
- Out of scope (for now): plugin system, SSH/remote sessions, tabs inside panes, vertical splits within a column (beyond layout presets), kitty/sixel image protocols, auto-update, Windows/macOS packaging.

## Decisions (locked)

| Decision | Value | Why |
| --- | --- | --- |
| App name | `ct-terminal` | Short, CLI/config-friendly slug |
| Bundle ID | `com.congthang.ct-terminal` | Reverse-DNS identifier for Tauri 2 |
| Config & session path | `~/.config/ct-terminal/config.toml` + `session.toml` | User-editable TOML config separate from transient session geometry |
| Target platforms | Linux first (Wayland + X11); OS code isolated in `platform.rs` | Primary host runs Wayland (`wayland-0` + XWayland `:0`), keeps future ports clean |
| Workspace filesystem | `/run/media/congthang/Data` is `exfat` (`/dev/sda3`) | Verified via `findmnt -T .`; exFAT lacks POSIX symlinks and exec bits |
| Rust build dir | `CARGO_TARGET_DIR=/home/congthang/.cache/ct-terminal/target` | `/home` is NVMe `btrfs` (75.8G free, full POSIX); only `/boot` (990M) is `ext4` |
| Frontend `npm` on exFAT | `npm install --no-bin-links` + explicit `node ./node_modules/...` scripts | Avoids `EPERM`/`ENOSYS` symlink failures in `node_modules/.bin` on `exfat` |
| Backend stack | Tauri `2.13.1` (`tauri-build 2.8.1`), `portable-pty 0.9.0`, `sysinfo 0.40.5`, `serde 1.0.230`, `serde_json 1.0.157`, `toml 1.2.3+spec-1.1.0`, `thiserror 2.0.21`, `anyhow 1.0.105`, `tracing 0.1.45`, `tracing-subscriber 0.3.24`, `tracing-appender 0.2.6`, `dirs 7.0.0`, `libc 0.2.191` | Verified latest stable on crates.io (2026-12-16); minimal, boring crates |
| Tauri plugins | `tauri-plugin-opener 2.7.3`, `tauri-plugin-clipboard-manager 2.5.0` (JS `2.7.3` / `2.5.0`) | Click-to-open links and copy/paste with minimal capabilities |
| Frontend stack | Vite `8.4.4`, TypeScript `7.0.2`, Vitest `5.1.2`, `@tauri-apps/api 2.13.0`, `@tauri-apps/cli 2.13.1`, vanilla TS + CSS variables | Verified latest via `npm view`; zero UI framework overhead |
| TS linter & formatter | Biome (`@biomejs/biome 2.6.11`, `biome.json`) | Single fast Rust binary for TS/CSS lint + format; zero ESLint/Prettier plugin bloat |
| Terminal emulator | `@xterm/xterm 6.0.0`, `@xterm/addon-webgl 0.19.0`, `@xterm/addon-fit 0.11.0`, `@xterm/addon-web-links 0.12.0` | Native DEC 2026 support in v6.0.0; no custom VT parser |
| Renderer fallback chain | `@xterm/addon-webgl` (WebGL2) -> built-in DOM renderer | `@xterm/addon-canvas 0.7.0` requires `@xterm/xterm ^5.0.0` and was removed in v6.0.0 |
| System GTK/WebKit | `webkit2gtk-4.1 2.54.3`, `gtk+-3.0 3.24.52`, Node `22.23.5`, Rust `1.99.1` | Verified installed on host; `WEBKIT_DISABLE_DMABUF_RENDERER=1` fallback if blank window |
| Font bundling | Bundled JetBrains Mono + Symbols Nerd Font Mono (WOFF2 in `src/assets/fonts/`) | Neither font is installed system-wide (`fc-list` verified) |

## UI spec

Pixel verification reference: `docs/reference/target.png` (`1672x941`). All values live as CSS custom properties in `src/styles/theme.css`.

### Window & chrome
- Frameless, transparent outer surface (`decorations: false`, `transparent: true`), default `1672x941`, minimum `1100x650`, outer corner radius `14px`.
- Outer horizontal workspace inset: `9px` left/right; bottom margin below status bar: `12px` (or `20px` visual breathing room to match screenshot `y=918..941`).
- Custom drag region on non-interactive top-bar zones; 8-direction invisible edge/corner resize strips (`6px` edge, `12px` corner) calling `startResizeDragging`.

### Design tokens (`src/styles/theme.css`)
| Token | Value | Usage |
| --- | --- | --- |
| `--bg-window` | `#0c0d11` | Window, topbar, pane, and statusbar base fill |
| `--bg-pane-header` | `#0c0d11` | Pane header strip |
| `--bg-overlay` | `#11151c` | Dropdowns, popovers, inline exit banner |
| `--accent-cyan` | `#22d3ee` | Active tab, profile name, pane titles, ready dot |
| `--accent-cyan-bright` | `#5ef2ff` | Hover/focused highlight text & crisp glow core |
| `--border-cyan` | `#1b9bb5` | Base 1px neon-cyan frame border |
| `--border-focused` | `#4fd1e5` | Focused pane border & active splitter |
| `--border-unfocused` | `#2d4a54` | Unfocused pane border & inactive splitter |
| `--border-subtle` | `#2a3038` | Pane header bottom rule & vertical bar dividers |
| `--glow-focused` | `0 0 10px rgba(34, 211, 238, 0.22)` | Focused pane subtle neon halo |
| `--text-primary` | `#f4f8fa` | App title, status bar values, right topbar icons |
| `--text-muted` | `#9bb0b8` | Inactive nav tabs (`2..0`), secondary labels |
| `--text-dim` | `#64748b` | Subtle hints, placeholder copy |
| `--status-ready` | `#22d3ee` | Status dot: Ready |
| `--status-busy` | `#f59e0b` | Status dot: Busy (active foreground job / heavy output) |
| `--status-error` | `#ef4444` | Status dot: Error (pane non-zero exit / IPC failure) |
| `--watermark-opacity` | `0.06` | Centered SVG logo layer beneath transparent xterm |
| `--radius-window` | `14px` | Outer window frame |
| `--radius-panel` | `12px` | Tiled workspace outer container |
| `--radius-statusbar` | `10px` | Bottom status bar pill |
| `--font-mono` | `'JetBrains Mono', 'Symbols Nerd Font Mono', monospace` | UI chrome and terminal cells |
| `--font-size-title` | `16px` | Top bar title (`font-weight: 700; letter-spacing: 0.4em`) |
| `--font-size-profile` | `14px` | Top bar profile name (`font-weight: 600`) |
| `--font-size-tab` | `13px` | Nav tabs (`1 · Home` .. `0 · Menu`) |
| `--font-size-pane-hdr` | `13px` | Pane header label (`font-weight: 600`) |
| `--font-size-status` | `13px` | Bottom status bar text |
| `--font-size-term` | `13px` | Default xterm cell font size (configurable) |
| `--topbar-height` | `85px` | Top bar height (`y=0..85`) |
| `--pane-header-height` | `35px` | Pane header height (`y=86..121`) |
| `--statusbar-height` | `52px` | Bottom status bar height (`y=865..918`) |
| `--pane-min-width` | `260px` | Minimum width per column during resize/split |

### Region layout & states
- **Top bar (`85px`)**: left `40x40` pixel-art avatar (`image-rendering: pixelated`, `border-radius: 6px`, configurable path) + `"Cong Thang IT"` (`--accent-cyan`) + chevron-down (opens workspace/profile dropdown); `1px x 42px` vertical divider (`--border-subtle`) at `x~259`; stacked title `"C O N G  T H A N G  I T"` over single-row nav tabs `1 · Home`, `2 · Files`, `3 · Git`, `4 · Terminal`, `5 · Tasks`, `6 · Docker`, `7 · Ports`, `8 · Review`, `9 · Agents`, `0 · Menu` (active `--accent-cyan`, inactive `--text-muted`); right icon buttons (`20x20` SVGs, `14px` gap): add pane (`+`), layout grid, hamburger menu, close `X`.
- **Home view (`y=85..864`)**: rounded container (`--radius-panel`, `1px solid --border-unfocused`) holding `1..N` panes. Starts with `1` pane by default on first run; adding panes (`+` button or `Ctrl+Shift+T`) dynamically tiles new columns (e.g. 4 panes like `Files`/`Claude`/`Codex`/`GPU` in `target.png`) and persists the user's open panes in `session.toml`. Splitters are `1px` visible cyan lines with a `6px` invisible hit target (`col-resize` / `row-resize`).
- **Pane header (`35px`)**: optional `16x16` cyan SVG icon (clickable to pick icon) + user-chosen label (double-click inline rename) + subtle `1px solid --border-subtle` bottom rule. Focused pane shows brighter `--border-focused`, `--accent-cyan-bright` title, and `--glow-focused`; unfocused panes dim to `--border-unfocused` and `0.8` header opacity.
- **Pane body**: layered stack — (1) optional faint centered SVG watermark (`opacity: 0.06`, `pointer-events: none`), (2) `xterm.js` mount with transparent background, (3) inline bottom banner on process exit: `[exited: code N] — Enter to restart`.
- **Bottom status bar (`52px`)**: rounded box (`--radius-statusbar`, `1px solid --border-unfocused`, `4px` gap below pane container). Left: `10px` status dot + status label (`Ready` / `Busy` / `Error`) | divider | folder icon + workspace root path (configurable, independent of pane `cwd`). Right: terminal icon + `$SHELL` basename (`bash`) | divider | CPU icon + `XX%` | divider | RAM icon + `X.XG` | divider | clock icon + local `HH:MM`.

## Architecture

### Backend modules (`src-tauri/src/`)
- `pty`: owns `PtyManager` (`HashMap<PaneId, PtySession>`), spawns interactive login `$SHELL` via `portable-pty`, one blocking reader thread per pane, writes stdin bytes, resizes PTY (`SIGWINCH`), kills process group and reaps child, queries foreground job status.
- `config`: loads/saves `~/.config/ct-terminal/config.toml` and `session.toml` via `serde` + `toml`; atomic temp-file rename write; creates defaults on first run.
- `sysstats`: single background thread polling `sysinfo` every `1000ms`, computing CPU %, RAM used bytes, shell name, and emitting `sysstats:update` event.
- `commands`: thin `#[tauri::command]` layer delegating strictly to `AppState` managers; zero business logic.
- `state`: thread-safe `AppState` (`Arc<Mutex<PtyManager>>`, `Arc<RwLock<AppConfig>>`, `SysStatsHandle`).
- `error` / `logging`: `thiserror` `AppError` (serialized to `{ code, message }`), `tracing-appender` daily rotating file log under `~/.local/share/ct-terminal/logs/` (never logs PTY stdin/stdout).

### Frontend modules (`src/`)
- `styles/theme.css`: single source of truth for all design tokens.
- `layout.ts`: pure functions for pane trees/presets (`columns`, `2x2`, `main-stack`, `single`), ratio clamping against `260px` min width, splitter drag deltas; covered by Vitest unit tests.
- `components/`: `window-chrome.ts`, `topbar.ts`, `statusbar.ts`, `pane.ts`, `layout-picker.ts`.
- `views/`: `home.ts` (tiled pane host, focus/zoom), `placeholder.ts` (tabs `2..0` in M0–M4; real views added in M5+).
- `ipc.ts`: typed wrappers around `invoke` and `Channel<ArrayBuffer>` + event listeners.

### IPC contract
| Command / Channel | Request Payload | Response / Stream |
| --- | --- | --- |
| `pty_spawn` | `{ paneId, cols, rows, cwd?, shell?, startupCmd?, onOutput: Channel<InvokeResponseBody> }` | `{ pid: u32 }` |
| `pty_write` | Raw binary body (`Uint8Array` / `InvokeBody::Raw`) + header `x-pane-id` | `()` |
| `pty_resize` | `{ paneId, cols: u16, rows: u16 }` | `()` |
| `pty_kill` | `{ paneId }` | `()` |
| `pty_has_foreground_jobs` | `{ paneIds?: string[] }` | `{ busyPaneIds: string[] }` |
| `pty_get_cwd` | `{ paneId }` | `string \| null` |
| `config_load` / `config_save` | `()` / `{ config: AppConfig }` | `AppConfig` / `()` |
| `session_load` / `session_save` | `()` / `{ session: SessionState }` | `SessionState` / `()` |
| `sysstats_snapshot` | `()` | `{ shell, cpuPercent, ramUsedBytes, ramTotalBytes }` |
| `ports_list` | `()` | `PortEntry[]` (`protocol`, `address`, `port`, `state`, `pid`, `processName`, `commandLine`) |
| `ports_kill_pid` | `{ pid: u32 }` | `()` |
| `docker_list` | `()` | `DockerContainer[]` (`id`, `name`, `image`, `state`, `status`, `ports`, `project`) |
| `docker_container_action` | `{ containerId, action: "start" \| "stop" \| "restart" }` | `()` |
| `docker_container_logs` | `{ containerId, tail?: u32 }` | `string` |
| `files_list_dir` | `{ workspaceRoot, dirPath, showHidden: bool }` | `FileEntry[]` (`name`, `path`, `isDir`, `isHidden`, `sizeBytes`, `extension`) |
| `files_read_preview` | `{ workspaceRoot, filePath }` | `FilePreview` (`path`, `sizeBytes`, `isBinary`, `isTruncated`, `content`) |
| `agents_list_available` | `()` | `AgentCliPreset[]` (`id`, `name`, `command`, `icon`, `watermark`, `isInstalled`, `resolvedPath`) |
| `git_overview` / `git_file_diff` / `git_commit_diff` / `git_stage_toggle` / `git_commit` / `git_checkout_branch` / `git_sync` | `{ workspaceRoot, ... }` | `GitOverview` / diff `string` / `()` |
| Event `pty:exit` | — | `{ paneId: string, exitCode: number \| null }` |
| Event `sysstats:update` | — | `{ shell, cpuPercent, ramUsedBytes, ramTotalBytes }` |

### PTY output data flow
1. PTY reader thread reads raw bytes (`read(&mut [0u8; 16384])`) from `portable-pty` master FD.
2. Coalescer batches consecutive chunks up to `64KB` or `8ms` flush interval.
3. Sends `Channel::send(InvokeResponseBody::Raw(bytes))` — zero JSON/base64 serialization.
4. Frontend `Channel.onmessage` appends `Uint8Array` to per-pane ring/queue and schedules a single `requestAnimationFrame` drain (<=60fps, capped per frame with backpressure) into `terminal.write(chunk)`.
5. On EOF/error, reader thread waits on child exit status and emits `pty:exit`.

## File tree

```text
/run/media/congthang/Data/Terminal/
├── PLAN.md                          # Single source of truth (this file)
├── AGENTS.md                        # Agent workflow & pointer to coding rules
├── CLAUDE.md                        # Identical copy of AGENTS.md for Claude Code
├── docs/
│   ├── CODING_RULES.md              # Mandatory coding, error, and bug-fix rules
│   └── reference/target.png         # Target UI screenshot (1672x941)
├── scripts/
│   └── check.sh                     # Unified CI/local check runner (fmt/clippy/test/tsc/biome/vitest)
├── rustfmt.toml                     # Rustfmt defaults (edition 2024)
├── biome.json                       # Biome 2.6.11 TS/CSS linter & formatter config
├── package.json                     # Frontend deps & exFAT-safe npm scripts
├── tsconfig.json                    # Strict TypeScript config (noEmit check)
├── vite.config.ts                   # Vite bundler config for Tauri 2
├── vitest.config.ts                 # Vitest config for pure layout unit tests
├── index.html                       # App shell HTML entry
├── .cargo/config.toml               # Sets build.target-dir on btrfs cache path
├── src/
│   ├── main.ts                      # App bootstrap, global shortcut router, view mount
│   ├── ipc.ts                       # Typed Tauri invoke, binary Channel, and events
│   ├── state.ts                     # Workspace, pane metadata, focus, and view state
│   ├── layout.ts                    # Pure tiling geometry, splitter math, layout presets
│   ├── layout.test.ts               # Vitest unit tests for layout.ts
│   ├── styles/
│   │   ├── theme.css                # All design tokens (colors, spacing, fonts, glows)
│   │   ├── fonts.css                # @font-face declarations for bundled WOFF2 fonts
│   │   └── app.css                  # Window chrome, topbar, panes, splitters, statusbar
│   ├── components/
│   │   ├── window-chrome.ts         # Frameless drag guards & 8-edge resize strips
│   │   ├── topbar.ts                # Avatar/profile dropdown, title, nav tabs, actions
│   │   ├── statusbar.ts             # Status dot, workspace root, shell/CPU/RAM/clock
│   │   ├── pane.ts                  # Pane header, rename/icon, watermark, xterm, exit banner
│   │   └── layout-picker.ts         # Grid icon layout preset popover
│   ├── views/
│   │   ├── home.ts                  # Multi-pane tiled view, draggable splitters, zoom
│   │   └── placeholder.ts           # Styled "Coming soon" view for tabs 2–0 (M0–M4)
│   └── assets/
│       ├── fonts/                   # Bundled JetBrains Mono + Symbols Nerd Font Mono WOFF2
│       ├── avatar-placeholder.png   # 40x40 pixel-art placeholder avatar
│       └── icons.ts                 # Built-in monochrome SVGs (pane icons, UI, watermarks)
└── src-tauri/
    ├── Cargo.toml                   # Rust crates & strict clippy lint config
    ├── build.rs                     # tauri-build script
    ├── tauri.conf.json              # Frameless 1672x941, min 1100x650, strict CSP
    ├── capabilities/default.json    # Minimal window, clipboard, and opener permissions
    ├── icons/                       # Application icons
    └── src/
        ├── main.rs                  # Thin binary entry point
        ├── lib.rs                   # Tauri builder, logging init, state & close guard
        ├── error.rs                 # AppError (thiserror, IPC-serializable)
        ├── logging.rs               # File-only tracing subscriber (never logs PTY bytes)
        ├── state.rs                 # Shared AppState container
        ├── commands.rs              # Thin #[tauri::command] surface
        ├── config.rs                # TOML config & session state persistence
        ├── sysstats.rs              # 1s off-UI sysinfo poller & event emitter
        └── pty/
            ├── mod.rs               # PtyManager (spawn/write/resize/kill/busy-check)
            ├── session.rs           # Single PTY, reader thread, binary Channel pump
            └── platform.rs          # OS-isolated PGID signal/reap & tcgetpgrp check
```

## Terminal requirements

1. **Real PTY**: Each pane spawns `$SHELL` as an interactive login shell (`-l`) with configurable `cwd`, optional `startup_cmd`, `TERM=xterm-256color`, `COLORTERM=truecolor`.
2. **TUI fidelity**: Truecolor (24-bit), alt screen, `10_000`-line scrollback, SGR mouse reporting, bracketed paste, focus reporting, OSC 8 hyperlinks, OSC 0/2 titles (ignored for user label unless explicitly bound), wide CJK/emoji, box-drawing + Nerd Font glyphs, cursor styles, native DEC mode 2026 (`CSI ? 2026 h/l` in `@xterm/xterm 6.0.0`, verifying scroll-yank behavior under `claude`/`codex`).
3. **Resize**: `ResizeObserver` -> debounced `fitAddon.fit()` -> `pty_resize(cols, rows)` -> `SIGWINCH`; deduplicate unchanged `(cols, rows)`; `stty size` matches after every resize.
4. **Throughput**: Binary Tauri `Channel` (`InvokeResponseBody::Raw`), `<=60fps` `rAF` drain, bounded batching (`64KB`/`8ms`); `yes` and `cat` of a 50MB file keep UI responsive (`>=30fps`).
5. **Input & IME**: Vietnamese Telex/VNI via `ibus`/`fcitx` works in every pane (`event.isComposing || event.keyCode === 229` never intercepted); `"Tiếng Việt"` commits accurately.
6. **Shift+Enter & Clipboard**: `Shift+Enter` sends `\x1b\r` via `attachCustomKeyEventHandler` (verified in Claude Code & Codex CLI); `Ctrl+Shift+C`/`V` copy/paste, middle-click primary/clipboard paste, Ctrl+click / click web-links open via `tauri-plugin-opener`.
7. **Lifecycle**: Pane close terminates entire process group (`SIGTERM` -> `200ms` -> `SIGKILL` on `-pgid`) and reaps child (`wait()`, zero zombies). App close prompts confirmation if any pane has a foreground job (`tcgetpgrp != shell_pgid`). Process exit keeps pane open with inline `[exited: code N] — Enter to restart`.

## Shortcuts

All shortcuts are user-configurable under `[shortcuts]` in `~/.config/ct-terminal/config.toml`.

| Action | Default | Config key (`[shortcuts]`) |
| --- | --- | --- |
| New pane | `Ctrl+Shift+T` | `new_pane` |
| Close focused pane | `Ctrl+Shift+W` | `close_pane` |
| Focus previous pane | `Ctrl+Shift+Left` | `focus_prev_pane` |
| Focus next pane | `Ctrl+Shift+Right` | `focus_next_pane` |
| Toggle zoom focused pane | `Ctrl+Shift+Z` | `zoom_pane` |
| Zoom terminal font in | `Ctrl+=` / `Ctrl++` / `Ctrl+WheelUp` | `zoom_in` |
| Zoom terminal font out | `Ctrl+-` / `Ctrl+WheelDown` | `zoom_out` |
| Reset terminal font size | `Ctrl+0` | `zoom_reset` |
| Switch view `Home`..`Agents` (`1`..`9`) | `Alt+1` .. `Alt+9` | `view_1` .. `view_9` |
| Switch view `Menu` (`0`) | `Alt+0` | `view_0` |
| Copy selection | `Ctrl+Shift+C` | `copy` |
| Paste clipboard | `Ctrl+Shift+V` | `paste` |
| Insert newline in AI CLI prompt | `Shift+Enter` | `newline_sequence` (default `"\u001b\r"`) |

## Risks & mitigations

| Risk | Likelihood | Mitigation | Verified in |
| --- | --- | --- | --- |
| Workspace on `exfat` breaks symlinks (`node_modules/.bin`) and slow/failing Cargo builds | High | Put `CARGO_TARGET_DIR` on NVMe `btrfs` (`/home/congthang/.cache/ct-terminal/target`); use `npm install --no-bin-links` + explicit Node script paths; stop immediately if `npm install` fails | M0 |
| WebKitGTK DMABUF blank/white window or WebGL2 failure on Wayland/X11 | Medium | Test launch immediately; document/support `WEBKIT_DISABLE_DMABUF_RENDERER=1`; wrap `@xterm/addon-webgl` with context-loss fallback to built-in v6 DOM renderer + config toggle | M0, M1 |
| High-throughput floods (`yes`, 50MB `cat`) & DEC 2026 scroll-yank (#5801) | Medium | Binary Tauri `Channel`, `8ms`/`64KB` backend batching, `rAF` frame-capped frontend drain; verify DEC 2026 under live `claude`/`codex` and add scroll-guard if needed | M1 |
| Vietnamese IME (`ibus`/`fcitx`) or `Shift+Enter` conflicts in WebKitGTK | Medium | Bypass all shortcut handlers when `event.isComposing \|\| event.keyCode === 229`; isolate `Shift+Enter` -> `\x1b\r` in `attachCustomKeyEventHandler`; live test Telex + `claude` + `codex` | M1 |
| Frameless rounded window drag & 8-edge resize on Wayland | Medium | Explicit 8-direction `startResizeDragging` edge/corner zones, topbar drag exclusion on buttons/dropdowns, verify transparency + radius on Wayland & XWayland | M0 |
| Orphan child processes, zombies, or `SIGWINCH` races on close/resize | Medium | Unix PGID kill (`SIGTERM` -> `200ms` -> `SIGKILL` to `-pgid`) + `wait()` in `pty/platform.rs`; `tcgetpgrp` busy check; debounced deduplicated `pty_resize` | M1, M2 |

## Milestones

### M0: Scaffold + static UI — Status: `Done (visual check: NEEDS HUMAN VERIFICATION)`
- **Goal**: Bootable Tauri 2 frameless window pixel-matching `docs/reference/target.png` with static dummy content.
- **Deliverables**: Repo scaffold, `.cargo/config.toml` (`btrfs` target dir), `theme.css` tokens, bundled fonts, topbar, 4 static dummy panes (`23/24/28/25%`), static status bar, frameless drag + 8-edge resize.
- **Tasks**:
  - [x] Configure `.cargo/config.toml` (`target-dir = "/home/congthang/.cache/ct-terminal/target"`) and verify `npm install --no-bin-links` on `exfat`
  - [x] Scaffold Tauri 2 + Vite + TypeScript + strict CSP + minimal capabilities (`1672x941`, min `1100x650`, frameless, transparent)
  - [x] Bundle JetBrains Mono + Symbols Nerd Font Mono WOFF2 and create `src/styles/theme.css` with all sampled tokens
  - [x] Build static topbar (pixelated avatar, profile name, title, `1..0` tabs, 3 right icons), 4 dummy panes with headers/dividers, and static bottom statusbar
  - [ ] Implement frameless drag region + 8-edge resize strips; verify window renders cleanly (code implemented & binary launches cleanly on Wayland; visual pixel-match & drag/resize/DMABUF check: NEEDS HUMAN VERIFICATION)
- **Definition of done**: `cargo clippy -- -D warnings`, `tsc --noEmit`, window launches and matches `docs/reference/target.png` visually.
- **Verify**: Run `npm run tauri:dev` (or with `WEBKIT_DISABLE_DMABUF_RENDERER=1`); capture window screenshot and compare side-by-side against `docs/reference/target.png`; drag topbar and resize all 8 edges.

### M1: One real PTY pane — Status: `Done (IME/Shift+Enter/WebGL live checks: NEEDS HUMAN VERIFICATION)`
- **Goal**: Full-fidelity single PTY pane (`xterm.js 6.0.0` <-> `portable-pty` over binary Tauri `Channel`).
- **Deliverables**: `pty/{mod,session,platform}.rs`, `commands.rs`, `error.rs`, `logging.rs`, `ipc.ts`, `components/pane.ts` with WebGL2 -> DOM fallback, resize, IME, `Shift+Enter`, copy/paste, links, exit/restart banner.
- **Tasks**:
  - [x] Implement `pty/platform.rs` (Unix PGID kill/reap, `tcgetpgrp`), `pty/session.rs` (reader thread + batched binary `Channel`), and `pty/mod.rs`
  - [x] Wire `pty_spawn`, `pty_write`, `pty_resize`, `pty_kill`, `pty_has_foreground_jobs` in `commands.rs`
  - [x] Mount `xterm.js` in `pane.ts` with `@xterm/addon-webgl` (fallback to DOM), `fit`, `web-links`, `10_000` scrollback, `allowTransparency: true`
  - [ ] Implement `Shift+Enter` (`\x1b\r`), `Ctrl+Shift+C/V`, middle-click paste, IME composition passthrough, debounced `ResizeObserver` -> `SIGWINCH`, and inline exit/restart banner (code implemented; PTY resize/exit/orphan/flood verified by Rust integration tests & 463ms live WebView spawn; live Telex IME & `Shift+Enter` inside `claude`/`codex`: NEEDS HUMAN VERIFICATION)
- **Definition of done**: `cargo clippy -- -D warnings`, `tsc --noEmit`, zero orphans on close, verified live with `claude`, `codex`, `stty size`, truecolor, `yes`, and `"Tiếng Việt"`.
- **Verify**: Launch app, run `stty size` before/after window resize, type `"Tiếng Việt"` via Telex, run `claude` and `codex` (test `Shift+Enter` newline), run `printf` 24-bit gradient, test `exit 42` -> press Enter to restart, check `pgrep` after close.

### M2: Multi-pane workspace — Status: `Done (interactive TUI reflow check: NEEDS HUMAN VERIFICATION)`
- **Goal**: Dynamic `1..N` tiled panes, draggable splitters, focus/zoom, rename/icon picker, layout presets, and shortcuts.
- **Deliverables**: `layout.ts` + `layout.test.ts` (Vitest), `views/home.ts`, `components/layout-picker.ts`, shortcut dispatcher, close confirmation for busy panes.
- **Tasks**:
  - [x] Implement pure layout engine (`columns`, `2x2`, `main-stack`, `single`, splitter drag clamping >= `260px`) + Vitest unit tests
  - [x] Wire dynamic pane creation (`Ctrl+Shift+T`), close (`Ctrl+Shift+W`), focus (`Ctrl+Shift+Left/Right`), zoom (`Ctrl+Shift+Z`)
  - [x] Add double-click inline pane rename and click-icon selector
  - [x] Add layout switcher popover (grid button) and app-close confirmation when `pty_has_foreground_jobs` is non-empty
- **Definition of done**: `cargo clippy -- -D warnings`, `tsc --noEmit`, `vitest run` passes, 4 live CLIs (`claude`, `codex`, `agy`, `bash`) resize smoothly side by side.
- **Verify**: Open 4 panes, drag every splitter, switch all 4 layout presets, zoom/unzoom, rename panes, run `sleep 60` and verify close prompt + zero zombies via `pgrep`.

### M3: Live status bar + view routing — Status: `Done (htop visual comparison & interactive tab switch: NEEDS HUMAN VERIFICATION)`
- **Goal**: Off-UI `sysinfo` telemetry every `1s` and working navigation across tabs `1..0`.
- **Deliverables**: `sysstats.rs`, live `components/statusbar.ts`, `views/placeholder.ts`, `Alt+0..9` tab switching without killing `Home` PTYs.
- **Tasks**:
  - [x] Implement `sysstats.rs` background 1s poller emitting `sysstats:update` (`shell`, CPU %, RAM used)
  - [x] Connect `statusbar.ts` to live stats, local `HH:MM` clock, configurable workspace root, and `Ready`/`Busy`/`Error` dot
  - [x] Wire `topbar.ts` tabs `1..0` + `Alt+0..9` shortcuts keeping `Home` view mounted/hidden so PTYs stay alive
- **Definition of done**: `cargo clippy -- -D warnings`, `tsc --noEmit`, CPU/RAM matches `htop` within a few %, switching tabs preserves running TUIs.
- **Verify**: Compare status bar CPU/RAM against `htop` under load; switch `Alt+2` -> `Alt+0` -> `Alt+1` and confirm running `claude`/`codex` panes stay intact.

### M4: Persistence, config & polish — Status: `Done (visual/IME/live-CLI human checks: NEEDS HUMAN VERIFICATION)`
- **Goal**: Full TOML config/session restore, workspace/profile switcher, focus glow, and watermarks.
- **Deliverables**: `config.rs`, workspace/profile dropdown in `topbar.ts`, per-pane watermark layer, customizable shortcuts from `config.toml`, visual polish pass.
- **Tasks**:
  - [x] Implement `config.rs` (`~/.config/ct-terminal/config.toml` + `session.toml`: workspaces, avatar path, default panes, startup commands, shortcuts, renderer override)
  - [x] Wire profile/workspace dropdown in `topbar.ts` to switch workspace root and restore workspace session
  - [x] Persist & restore layout preset, pane ratios, titles, icons, `cwd`, and optional watermarks on quit/relaunch
  - [ ] Final visual polish pass against `docs/reference/target.png` (focus glow, watermark opacity `0.06`, exit banner styling; CSS tokens & layers implemented, side-by-side visual match: NEEDS HUMAN VERIFICATION)
- **Definition of done**: `cargo clippy -- -D warnings`, `tsc --noEmit`, `vitest run`, all Acceptance Tests #1–#7 pass.
- **Verify**: Customize titles/widths/icons/shortcuts, quit, relaunch, confirm exact restoration and run full Acceptance Test suite #1–#7.

### M5+: Real views (one milestone per view) — Status: `Not started`
- **Goal**: Replace placeholder views `2..0` incrementally, one milestone per view after user confirmation.
- **Sequence**: `M5` Files (tree + preview) -> `M6` Git (`git2`: status/branch/diff) -> `M7` Tasks (auto-detect `package.json` scripts, `Makefile`, `justfile`, `Cargo.toml`, `scripts/*.sh`; 1-click run & exit status) -> `M8` Docker (`bollard`) -> `M9` Ports (listening sockets + PID) -> `M10` Review (agent diff review) -> `M11` Agents (AI CLI status) -> `M12` Menu (settings editor) + `Terminal` full-pane view.

## Acceptance tests

1. **Cold launch (<1s)**: Launch app -> 4 panes render and display shell prompts within `1000ms` of window ready.
2. **Concurrent AI CLIs & reflow**: Run `claude`, `codex`, Antigravity CLI (`agy`), and `bash` in 4 panes simultaneously; drag window edges and splitters -> all 4 reflow with zero garbled rows and `stty size` equals xterm `(rows cols)`.
3. **TUI & Unicode/IME fidelity**: Run `less`, `vi` (or `vim`/`btop`/`fzf` once installed), `printf` 24-bit RGB gradient, emoji (`🚀✅`), box-drawing (`┌─┐`), Nerd Font glyph, and type `"Tiếng Việt"` via Telex -> exact characters and truecolor render without corruption; `Shift+Enter` inserts newline in `claude` and `codex`.
4. **Throughput & idle budget**: Run `yes | head -n 500000` and `cat` of a 50MB file -> UI frame rate stays `>=30fps` and input remains responsive; with 4 idle shell panes, total app CPU usage stays `<2%` over 10s (`pidstat`/`ps`).
5. **Zero orphan processes**: Start `sleep 300` inside a pane, close pane with `Ctrl+Shift+W` -> `pgrep -f "sleep 300"` exits `1` (no matches) and `ps -o stat= -p <shell_pid>` shows no `Z` zombie.
6. **Status bar accuracy**: Compare bottom bar CPU % and RAM used against `htop` (or `/proc/meminfo`) -> within `±5%` CPU and `±0.2G` RAM, updating every `1s`.
7. **Session persistence**: Resize splitters to non-default ratios, rename panes, change icons, switch layout preset, quit, and relaunch -> identical layout, ratios (`±1%`), titles, icons, and workspace root restore automatically.

## Engineering rules

- Zero `unwrap()` or `expect()` outside `#[cfg(test)]` tests.
- Zero warnings on every milestone: `cargo clippy -- -D warnings` and `tsc --noEmit` must pass cleanly.
- No `unsafe` blocks unless strictly required and justified with an inline `// SAFETY:` comment (isolated to `pty/platform.rs`).
- Zero blocking I/O or heavy computation on the UI thread or Tauri main thread.
- Minimal Tauri capabilities (`capabilities/default.json`) and strict CSP in `tauri.conf.json`.
- No network requests from app code, no telemetry, no analytics.
- Never log terminal input or output bytes anywhere (`tracing` logs metadata/errors only).

## GPUI Migration — G0 Feasibility Spike Report (GO)

**Decision: GO** (items 1, 2, 4, 5 PASS; item 3 PASS for keyboard/`Shift+Enter`/clipboard/middle-click & GPUI `EntityInputHandler` Wayland `zwp_text_input_v3` architecture, PARTIAL / NEEDS HUMAN VERIFICATION for live interactive `ibus-unikey` Telex typing and live Wayland edge-drag feel).

### Host & Fedora 44 System Packages
- **Host:** Fedora 44 (`wayland-0` + XWayland `:0`), Vulkan `1.4.341` (`mesa-vulkan-drivers 26.2.7`), `ibus-daemon` + `ibus-engine-unikey`, Rust `1.100.1` (`gpui-macros 0.3.0` requires `str::trim_prefix`, stabilized in Rust `1.100`).
- **Required Fedora RPMs:** `vulkan-loader`, `vulkan-loader-devel`, `mesa-vulkan-drivers`, `wayland-devel`, `wayland-protocols-devel`, `libxkbcommon-devel`, `libxkbcommon-x11-devel`, `libxcb-devel`, `libX11-devel`, `fontconfig-devel`, `freetype-devel`, `libglvnd-devel`.

### New Dependencies & Licenses (all pinned exact)
| Crate / Asset | Version | License | Purpose |
| --- | --- | --- | --- |
| `gpui` | `=0.3.0` | `Apache-2.0` | GPU-accelerated native Rust UI framework |
| `gpui_platform` | `=0.3.0` | `Apache-2.0` | Wayland + X11 platform backend (`gpui_platform_linux 0.3.0`, `gpui_renderer_wgpu 0.3.0`, `wgpu 31.0.1`) |
| `alacritty_terminal` | `=0.26.0` | `Apache-2.0` | VT parser (`vte 0.15.0`) + grid + scrollback + selection + DEC 2026 (`StdSyncHandler`) |
| `JetBrainsMono-{Regular,SemiBold,Bold}.ttf` | official TTF | `OFL-1.1` | Bundled monospace UI & terminal font (full Latin + Vietnamese + box-drawing) |
| `SymbolsNerdFontMono-Regular.ttf` | existing asset | `MIT` | Bundled Nerd Font icon fallback |

### Emulator Crate Selection
- **Chosen: `alacritty_terminal = "=0.26.0"` (`Apache-2.0`)** — published cleanly on crates.io, pure Rust, zero C/Zig FFI build toolchain, native `vte 0.15.0` `StdSyncHandler` for DEC mode 2026, OSC 0/2 title events, OSC 8 `Hyperlink` cell metadata, truecolor (`Color::Spec`), alt screen, `10_000` scrollback, SGR mouse, bracketed paste, wide CJK/emoji (`Flags::WIDE_CHAR`), and cursor shapes (`CursorShape`). Verified in `spikes/gpui/src/terminal_snapshot.rs` unit test.
- **Rejected `wezterm-term`:** no official upstream crates.io release (only community forks `tattoy-wezterm-term`, `zeughaus-wezterm-term`), heavier dependency graph.
- **Rejected `libghostty-vt`:** requires external Zig/prebuilt C FFI bindings (`ghostty-vt-sys`), pre-1.0 FFI churn, less idiomatic Rust integration.

### G0 Spike Verification Results (`spikes/gpui/`)
| Item | Status | Evidence & Measured Numbers |
| --- | --- | --- |
| 1. Frameless transparent rounded window (`1672x941`, min `1100x650`), custom drag + 8-edge resize | **PASS** *(interactive drag/resize feel: NEEDS HUMAN VERIFICATION)* | `WindowBackgroundAppearance::Transparent`, `WindowDecorations::Client`, `start_window_move()`, double-click `zoom_window()`, all 8 `ResizeEdge` strips via `start_window_resize()`. Live Wayland boot `290–512 ms`, XWayland boot `446 ms`, zero stderr errors. |
| 2. Real PTY + `alacritty_terminal` batched per-line text runs | **PASS** | `TerminalEngine` + `TerminalCanvas` batches adjacent same-style cells into `TextRun`s per line (`shape_line` with `force_width: Some(cell_width)`). Unit test `evaluates_all_g0_terminal_protocol_features` passes (truecolor, alt screen, 10k scrollback, SGR mouse, bracketed paste, OSC 0/2/8, wide CJK/emoji, box-drawing, cursor styles, DEC 2026). |
| 3. Keyboard, `Shift+Enter`, `Ctrl+Shift+C/V`, middle-click paste, Vietnamese IME | **PARTIAL** *(live `ibus-unikey` Telex typing: NEEDS HUMAN VERIFICATION)* | `Shift+Enter` -> `\x1b\r`, `Ctrl+Shift+C/V`, middle-click primary/clipboard paste with bracketed paste, `EntityInputHandler` wired to GPUI `zwp_text_input_v3` (`replace_and_mark_text_in_range` renders inline preedit at cursor cell, `bounds_for_range` reports cursor rect, `replace_text_in_range` commits UTF-8 with NBSP normalization and no double-commit because printable keys fall through to `EntityInputHandler`). |
| 4. Throughput (`yes`, 50MB `cat`) & 4-idle-pane CPU | **PASS** | Debug build: `yes \| head -n 500000` live Wayland GPU paint `3.57 ms/frame` (>60fps budget), headless `187 ms` (`7.6 MB/s`, `0.45 ms` avg snapshot); `50MB cat` in `3.63 s` (`14.0 MB/s`, `200` 60Hz snapshots, `0.45 ms` avg snapshot); 4 idle PTY panes over `10.01 s` = **`0.20%` CPU** (budget `<2%`). |
| 5. Bundled fonts from embedded bytes | **PASS** | `include_bytes!` loads `JetBrainsMono-{Regular,SemiBold,Bold}.ttf` + `SymbolsNerdFontMono-Regular.ttf` via `cx.text_system().add_fonts(...)` (`119` font families registered cleanly). |

## Open questions

1. **Optional CLI tools for Acceptance Test #3**: `vim`, `btop`, and `fzf` are not currently installed in `$PATH` (`claude` and `codex` are present). Proposed default: verify with `less` + `vi`/`nano` + `claude` + `codex` + `agy`, and test `vim`/`btop`/`fzf` if you install them.
2. **WebKitGTK DMABUF behavior on this host's GPU + Wayland compositor**: Binary launches without GTK/WebKitGTK stderr errors, but visual output (non-blank window, transparent rounded corners, WebGL2 rendering) requires human visual inspection (`WEBKIT_DISABLE_DMABUF_RENDERER=1` fallback ready if blank).
3. **DEC 2026 scroll-yank (xterm.js issue #5801)**: `@xterm/xterm 6.0.0` supports DEC 2026 natively, but upstream noted scroll-yank when `ESC[2J` occurs inside BSU/ESU blocks. Proposed default: verify live with `claude`/`codex` in M1 and only add a lightweight workaround if scroll-yank reproduces.

## Changelog

- 2026-12-16: **G5** — Completed persistence & config parity + audit gap fixes (`config.rs`, `config_types.rs`, `config_tests.rs`, `terminal_persist.rs`, `app.rs`, `app_shortcuts.rs`, `topbar.rs`): atomic tmp+fsync+rename config/session save, 350ms debounced save + flush-on-quit/workspace-switch, per-workspace session isolation under `~/.config/ct-terminal/sessions/<slug>.toml` with automatic migration from legacy `session.toml` (fixing audit bug #6), full persistence & restore of `4 · Terminal` pane groups & sub-tabs (layout, ratios, active sub-tab, titles, live cwds), and native custom `avatar_path` resolution (`~/` expansion + direct file loading, no asset-protocol workaround). Added 3 new roundtrip/migration/avatar tests (`40` workspace tests green, every `.rs` file ≤ 300 lines).
- 2026-12-16: **G4** — Ported all active views (`2 · Files` lazy tree + search + dotfiles toggle + syntax-highlighted preview + native image preview, `3 · Git` CLI status/stage/unstage/commit/branch checkout/fetch/pull/push/log/colorized diff, `4 · Terminal` tiled pane groups + sub-tabs + live cwd inheritance + live OSC 0/2 tab titles + bidirectional font zoom sync fixing audit bug #5, `6 · Docker` CLI 3s poller/filters/start/stop/restart/logs drawer, `7 · Ports` `/proc` parser + filters + Open URL via `std::process::Command` (`xdg-open`/`open`/`cmd` in `ct-core/src/opener.rs`, zero extra crates) + SIGTERM via `pty/platform.rs`) and kept `5 · Tasks`, `8 · Review`, `9 · Agents`, `0 · Menu` as placeholders. Fixed audit bug #1 (active-view status dot + separate background-jobs badge across both `Home` and `Terminal`). Ported `syntax.rs` tokenizer + 3 tests (`37` workspace tests green, every `.rs` file ≤ 300 lines).
- 2026-12-16: **G3** — Built complete GPUI window chrome, topbar, multi-pane layout engine, and live status bar (`theme.rs`, `assets.rs`, `chrome.rs`, `nav.rs`, `topbar.rs`, `popovers.rs`, `statusbar.rs`, `pane_tile.rs`, `pane_picker.rs`, `home_view.rs`, `home_layout.rs`, `home_actions.rs`, `app.rs`, `app_shortcuts.rs`, `placeholder_view.rs`): frameless transparent rounded window with drag/double-click maximize/8-edge resize, native custom avatar path loading, profile/workspace switcher, layout & AI Agent launcher popovers, 1..N tiled panes with 6px splitters clamped ≥260px, focus/glow, zoom, inline rename, icon/watermark picker, close confirmation modal, active-view status dot + separate background-jobs badge, 1s off-UI `sysinfo` poller + local `HH:MM` clock, and `Alt+0..9` view routing keeping `HomeView` mounted. `34` Rust tests passing.
- 2026-12-16: **G2** — Implemented native GPUI terminal pane crate `crates/ct-terminal-view` (`session.rs`, `session_sink.rs`, `snapshot.rs`, `canvas.rs`, `view.rs`, `view_input.rs`, `input_encode.rs`, `palette.rs`) + `ct-core/src/opener.rs` (`xdg-open` URL opener): real login shell via `ct-core` PTY (`64KB/8ms` off-UI coalescing, PGID kill/reap, `has_foreground_job`, `current_cwd`), frame-capped drain, debounced deduplicated resize, batched per-line `TextRun` painting, selection/copy/paste/middle-click/OSC 8 & web links, Wayland `EntityInputHandler` inline preedit, inline exit/restart banner, and audit fix #3 (FIFO write queue + `is_exited` guard on `Shift+Enter` and all writes). `33` Rust tests passing across workspace.
- 2026-12-16: **G1** — Restructured into a 3-crate Cargo workspace (`crates/ct-core`, `crates/ct-terminal-view`, `crates/ct-app`; excluding legacy `src-tauri` and `spikes/gpui` until G6). Removed all Tauri types from `ct-core`, isolated `ports.rs` `SIGTERM` syscall inside `pty/platform.rs` (zero `unsafe` outside platform modules), ported `layout.ts` (8 tests) and `shortcuts.ts` (3 tests) to Rust, and preserved all 17 backend tests (`28` Rust tests passing in `ct-core`).
- 2026-12-16: **G0 GO** — Completed GPUI `0.3.0` (`gpui_platform 0.3.0`, `gpui_renderer_wgpu 0.3.0`, `alacritty_terminal 0.26.0`, `portable-pty 0.9.0`) feasibility spike in `spikes/gpui/` on Fedora 44 (Wayland + XWayland + Vulkan 1.4, Rust `1.100.1`): frameless transparent rounded window launches in `290–512 ms`, batched per-line text paint `0.37–3.57 ms/frame` during `yes | head -n 500000`, `50MB cat` at `14.0 MB/s` (debug) with `0.45 ms` avg snapshot, 4 idle PTY panes at `0.20%` CPU over 10s, bundled JetBrains Mono + Symbols Nerd Font Mono TTFs loaded from embedded bytes (`119` families). Live Wayland drag/8-edge resize and interactive `ibus-unikey` Telex typing marked NEEDS HUMAN VERIFICATION.
- 2026-12-16: Implemented Lazygit + GitLens style `3 · Git` view (`views/git.rs`, `views/git.ts`, `views/git-dom.ts`, `styles/git.css`) with branch switcher, stage/unstage, inline commit, fetch/pull/push, commit history log, and colorized unified diff viewer (zero new Cargo deps).
- 2026-12-16: Turned `+` / `Ctrl+Shift+T` into an AI Agent CLI launcher (`agy`, `claude`, `codex`, `opencode`, `gemini`, `aider`, `copilot`, `goose`, `Plain Shell`) with live PATH detection (`agents.rs`, `agent-picker.ts`), and implemented dedicated `4 · Terminal` standalone shell tab (`views/terminal.ts`).
- 2026-12-16: Implemented VS Code-style `2 · Files` explorer & preview (`src-tauri/src/views/files.rs`, `src/views/files.ts`, `src/views/files-dom.ts`, `src/styles/files.css`, `files_list_dir`/`files_read_preview` IPC) with lazy recursive tree, resizable sidebar, dotfiles toggle, code line numbers, and image preview.
- 2026-12-16: Implemented live `6 · Docker` view (`src-tauri/src/views/docker.rs`, `src/views/docker.ts`, `docker_list`/`docker_container_action`/`docker_container_logs` IPC) using `docker ps -a --format '{{json .}}'` with Running/All/Stopped filters, Start/Stop/Restart controls, and inline logs drawer (zero new Cargo deps).
- 2026-12-16: Implemented live `7 · Ports` view (`src-tauri/src/views/ports.rs`, `src/views/ports.ts`, `src/styles/views.css`, `ports_list`/`ports_kill_pid` IPC) listing all listening TCP/UDP ports with PID, process, command, search/protocol filters, Open URL, and Kill actions.
- 2026-12-16: Added terminal font zoom in/out/reset (`Ctrl+=`/`Ctrl++`, `Ctrl+-`, `Ctrl+0`, and `Ctrl+MouseWheel`) with live `fit()` + `SIGWINCH` resize across all panes (`8..32px`).
- 2026-12-16: Added `5 · Tasks` tab (replacing former `Monitor` slot) across nav tabs, shortcuts (`view_1..view_9`, `view_0`), config schema, and `PLAN.md` M5+ sequence.
- 2026-12-16: Removed `Monitor` tab cleanly across UI, shortcuts (`view_1..view_8`, `view_0`), config schema, and `PLAN.md`; renumbered `Docker..Agents` to `5..8`.
- 2026-12-16: Fixed stale `pty:exit` event emitted during intentional `PtySession::terminate()`/restart (`is_terminating` guard + regression test) and updated default initial session from 4 panes to 1 pane (`Terminal`) with `+` topbar button and per-pane `×` close button.
- 2026-12-16: Completed M4 persistence, config & polish (`config.rs`, `config_types.rs`, `persistence.ts`, `profile-switcher.ts`, configurable copy/paste/global shortcuts + `shortcuts.test.ts`); 6 Rust tests + 9 Vitest tests pass, zero files > 300 lines, cold launch 468ms, 10s steady-state idle CPU 1.70% with 4 live PTY panes; stopping before M5+.
- 2026-12-16: Completed M3 live status bar & view routing (`sysstats.rs` 1s background poller verified against `/proc/meminfo`, live `statusbar.ts`, `views/placeholder.ts`, `Alt+0..9` view switching preserving mounted `Home` PTYs).
- 2026-12-16: Completed M2 multi-pane workspace (`layout.ts`, 7 passing Vitest tests, `state.ts`, `shortcuts.ts`, `layout-picker.ts`, `pane-header-controls.ts`, `confirm-close.ts`, dynamic `views/home.ts` + `home-layout-dom.ts`); verified 4 concurrent PTY panes spawn in 455ms.
- 2026-12-16: Completed M1 real PTY pane (`pty/{mod,session,platform}.rs`, `commands.rs`, `error.rs`, `state.rs`, `ipc.ts`, `pane.ts`, `pane-terminal.ts`); updated IPC `pty_write` to raw binary + `x-pane-id`; 3 live PTY tests pass (`stty size`, `exit 42`, zero-orphan PGID kill, `yes` burst batching) and WebView spawned PTY in 463ms.
- 2026-12-16: Completed M0 scaffold & static UI (`scripts/check.sh` passed, `npm install --no-bin-links` verified on `exfat`, JetBrains Mono Latin+Vietnamese + Symbols Nerd Font Mono bundled, binary launches cleanly on Wayland; visual pixel-match marked NEEDS HUMAN VERIFICATION).
- 2026-12-16: Added `docs/CODING_RULES.md` and executable lint/format/check configs (`src-tauri/Cargo.toml`, `rustfmt.toml`, `tsconfig.json`, `biome.json`, `scripts/check.sh`); locked Biome `2.6.11` in Decisions; updated `AGENTS.md`/`CLAUDE.md`.
- 2026-12-16: Plan created (verified `exfat`/`btrfs` mounts, latest crate/npm versions, `@xterm/xterm 6.0.0` WebGL2->DOM renderer & native DEC 2026, sampled `docs/reference/target.png` tokens).
