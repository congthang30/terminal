#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OS="$(uname -s)"

case "$OS" in
  Linux)
    exec bash "$ROOT_DIR/scripts/build-linux.sh" "$@"
    ;;
  Darwin)
    exec bash "$ROOT_DIR/scripts/build-macos.sh" "$@"
    ;;
  MINGW*|MSYS*|CYGWIN*)
    exec powershell.exe -ExecutionPolicy Bypass -File "$ROOT_DIR/scripts/build-windows.ps1" "$@"
    ;;
  *)
    echo "ERROR: unsupported host OS '$OS'" >&2
    exit 1
    ;;
esac
