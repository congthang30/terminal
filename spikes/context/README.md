# R7.0 Technical Spike (`spikes/context/`)

Independent proof-of-concept crate excluded from the main `ct-terminal` Cargo workspace. Uses only crates already pinned in the root repository (`libc`, `serde`, `serde_json`, `thiserror`, dev-only `portable-pty`) and touches zero production crates, production storage, or real AI CLI configs.

## Modes of `ct-context-spike-mcp`

- **Temporary Shared Oracle IPC server (test/pilot harness only, NOT a production daemon):**
  `ct-context-spike-mcp --oracle-server <socket-path> [--real-clock]`
- **MCP stdio adapter connected to Shared Oracle:**
  `ct-context-spike-mcp --oracle-socket <socket-path> [--bootstrap-fd <fd> --app-run-id <id> --launch-id <id>] [--inline-schema] [--real-clock]`

## Run Verification

```bash
export CARGO_TARGET_DIR=/home/congthang/.cache/ct-terminal/target
cargo fmt --manifest-path spikes/context/Cargo.toml --check
cargo clippy --manifest-path spikes/context/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path spikes/context/Cargo.toml
cargo build --release --manifest-path spikes/context/Cargo.toml --bin ct-context-spike-mcp
```

## Lifecycle-Managed Native Pilot Harness (No Auto Provider Calls)

```bash
# Dry-run (prints commands, writes nothing to disk)
bash spikes/context/harness/native_pilot_dryrun.sh --dry-run

# Prepare persistent disposable session dir (only after user approval for native pilot)
bash spikes/context/harness/native_pilot_dryrun.sh --prepare /tmp/ct-spike-pilot-session
# ... run start-oracle.sh and session-only CLI commands ...
# Clean up when finished:
/tmp/ct-spike-pilot-session/cleanup.sh
```

See [RESULTS.md](RESULTS.md) for corrective findings, full Group A–H + cross-process evidence, 20-question answers, and calibrated gate verdicts.
