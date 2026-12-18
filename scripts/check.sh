#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/home/congthang/.cache/ct-terminal/target}"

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

check_file_lengths() {
  local bad
  bad="$(find crates -name '*.rs' -exec wc -l {} + | awk '$2 != "total" && $1 > 300 { print $1 " " $2 }')"
  if [[ -n "$bad" ]]; then
    printf 'Files exceeding 300 lines:\n%s\n' "$bad" >&2
    return 1
  fi
}

run_step "cargo fmt" cargo fmt --all --check
run_step "cargo clippy" cargo clippy --workspace --all-targets -- -D warnings
run_step "cargo test" cargo test --workspace
run_step "file length <= 300" check_file_lengths

printf 'CHECK PASSED: cargo fmt, clippy, cargo test, file-length<=300\n'
