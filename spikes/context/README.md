# R7.0 Technical Spike (`spikes/context/`)

Independent proof-of-concept crate excluded from the main `ct-terminal` Cargo workspace. Uses only dependencies already pinned in the root repository (`serde`, `serde_json`, `thiserror`, `libc`, `portable-pty`) and touches zero production storage, UI, or real AI CLI configs.

## Run Verification

```bash
export CARGO_TARGET_DIR=/home/congthang/.cache/ct-terminal/target
cargo fmt --manifest-path spikes/context/Cargo.toml --check
cargo clippy --manifest-path spikes/context/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path spikes/context/Cargo.toml -- --nocapture
```

## Disposable Native Pilot Template (Dry-Run Only)

```bash
bash spikes/context/harness/native_pilot_dryrun.sh
```

See [RESULTS.md](RESULTS.md) for full Group A–H evidence, 20-question answers, compatibility matrix, and gate verdicts.
