#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' Cargo.toml)"
TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/ct-terminal/target}"
TOPDIR="${RPM_TOPDIR:-$HOME/.cache/ct-terminal/rpmbuild}"
DIST_DIR="$ROOT_DIR/dist"

case "${1:-}" in
  "")
    echo "==> Building release binaries (ct-app + ct-context-mcp v${VERSION})..."
    cargo build --release -p ct-app -p ct-context-mcp
    ;;
  --skip-build) ;;
  *)
    echo "Usage: $(basename "$0") [--skip-build]" >&2
    exit 2
    ;;
esac

BIN_PATH="$TARGET_DIR/release/ct-app"
RUNTIME_BIN_PATH="$TARGET_DIR/release/ct-runtime"
MCP_BIN_PATH="$TARGET_DIR/release/ct-context-mcp"
if [[ ! -f "$BIN_PATH" || ! -f "$RUNTIME_BIN_PATH" || ! -f "$MCP_BIN_PATH" ]]; then
  echo "ERROR: release binaries not found in $TARGET_DIR/release" >&2
  exit 1
fi

rm -rf "$TOPDIR"
mkdir -p "$TOPDIR"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS} "$DIST_DIR"

echo "==> Packaging RPM via rpmbuild..."
rpmbuild -bb "$ROOT_DIR/packaging/rpm/ct-terminal.spec" \
  --define "_topdir $TOPDIR" \
  --define "app_version $VERSION" \
  --define "bin_path $BIN_PATH" \
  --define "runtime_bin_path $RUNTIME_BIN_PATH" \
  --define "mcp_bin_path $MCP_BIN_PATH" \
  --define "desktop_path $ROOT_DIR/packaging/linux/com.congthang.ct-terminal.desktop" \
  --define "icon_path $ROOT_DIR/assets/icon.png"

RPM_FILE="$(find "$TOPDIR/RPMS" -name '*.rpm' -type f | head -n 1)"
if [[ -z "$RPM_FILE" ]]; then
  echo "ERROR: no RPM produced under $TOPDIR/RPMS" >&2
  exit 1
fi

OUT_RPM="$DIST_DIR/$(basename "$RPM_FILE")"
cp -f "$RPM_FILE" "$OUT_RPM"

echo "==> Built RPM: $OUT_RPM"
rpm -qip "$OUT_RPM"
echo "==> Contents:"
rpm -qlp "$OUT_RPM"
