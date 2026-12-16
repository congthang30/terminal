#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/home/congthang/.cache/ct-terminal/target}"
MANIFEST="src-tauri/Cargo.toml"

CURRENT_STEP="init"
on_err() {
  local exit_code=$?
  printf 'CHECK FAILED at step [%s] (exit %d)\n' "$CURRENT_STEP" "$exit_code" >&2
  exit "$exit_code"
}
trap on_err ERR

run_step() {
  CURRENT_STEP="$1"
  shift
  "$@"
}

run_node_bin() {
  local bin_path="$1"
  local fallback_cmd="$2"
  shift 2
  if [[ -x "$bin_path" ]]; then
    "$bin_path" "$@"
  elif [[ -f "$bin_path" ]]; then
    node "$bin_path" "$@"
  elif command -v "$fallback_cmd" >/dev/null 2>&1; then
    "$fallback_cmd" "$@"
  else
    printf 'Missing tool: %s (install frontend dependencies in M0)\n' "$fallback_cmd" >&2
    return 127
  fi
}

run_step "cargo fmt" cargo fmt --manifest-path "$MANIFEST" --check
run_step "cargo clippy" cargo clippy --manifest-path "$MANIFEST" --all-targets -- -D warnings
run_step "cargo test" cargo test --manifest-path "$MANIFEST"
run_step "tsc" run_node_bin "node_modules/typescript/bin/tsc" "tsc" --noEmit
run_step "biome" run_node_bin "node_modules/@biomejs/biome/bin/biome" "biome" check .
run_step "vitest" run_node_bin "node_modules/vitest/vitest.mjs" "vitest" run --passWithNoTests

printf 'CHECK PASSED: cargo fmt, clippy, cargo test, tsc, biome, vitest\n'
