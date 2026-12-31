# 07 — Remaining Risks & Unverified Environments

## Platforms / Environments Not Verified Locally
- **macOS & Windows builds/installers:** Packaging scripts (`build-macos.sh`, `build-windows.ps1`, `ct-terminal.iss`, `Info.plist`) and GitHub Actions workflow are updated and syntax-checked where possible, but live macOS/Windows runtime execution is `NOT VERIFIED` on this Linux Fedora host.
- **Live Native Provider Pilots (quota-consuming):** No live external API calls consuming provider quota (`claude`, `codex`, `agy`, `gemini`) are executed during this refactor, per explicit authorization boundary. All provider parsing, sync, and delivery flows are verified via deterministic fixtures and multi-process SQLite/CLI tests.
- **Live Wayland Interactive UI / Vietnamese IME (`ibus-unikey`):** Visual pixel parity, interactive drag/resize, and live IME composition require human verification in a desktop session.

## Architectural Risks Tracked During Refactor
- **MCP Feature Flag Split (M7):** Ensuring both default build (`--no-default-features` / default) and `--all-features` / `--features mcp` compile and pass all tests cleanly without breaking existing installations.
- **Multi-instance Session Attribution (M5):** When two panes of the same provider are open in the same workspace and the provider's native session files do not carry a pane-specific identifier, attribution must remain conservative and never guess from display name or ambiguous timestamps.
