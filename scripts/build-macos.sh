#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "ERROR: scripts/build-macos.sh must be run on macOS." >&2
  exit 1
fi

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' Cargo.toml)"
ARCH="$(uname -m)"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"
DIST_DIR="$ROOT_DIR/dist"
APP_BUNDLE="$DIST_DIR/CT Terminal.app"
BIN_PATH="$TARGET_DIR/release/ct-app"
RUNTIME_BIN_PATH="$TARGET_DIR/release/ct-runtime"
MCP_BIN_PATH="$TARGET_DIR/release/ct-context-mcp"

echo "==> Building release binaries (ct-app + ct-runtime + ct-context-mcp v${VERSION}, macOS ${ARCH})..."
cargo build --release -p ct-app -p ct-context-mcp

if [[ ! -f "$BIN_PATH" || ! -f "$RUNTIME_BIN_PATH" || ! -f "$MCP_BIN_PATH" ]]; then
  echo "ERROR: release binaries not found under $TARGET_DIR/release" >&2
  exit 1
fi

rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"

install -m 0755 "$BIN_PATH" "$APP_BUNDLE/Contents/MacOS/ct-terminal"
install -m 0755 "$RUNTIME_BIN_PATH" "$APP_BUNDLE/Contents/MacOS/ct-runtime"
install -m 0755 "$MCP_BIN_PATH" "$APP_BUNDLE/Contents/MacOS/ct-context-mcp"
sed "s/__APP_VERSION__/${VERSION}/g" "$ROOT_DIR/packaging/macos/Info.plist" \
  > "$APP_BUNDLE/Contents/Info.plist"

if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET="$(mktemp -d)/AppIcon.iconset"
  mkdir -p "$ICONSET"
  for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$ROOT_DIR/assets/icon.png" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "$sz2" "$sz2" "$ROOT_DIR/assets/icon.png" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
  rm -rf "$(dirname "$ICONSET")"
fi

TAR_OUT="$DIST_DIR/ct-terminal-${VERSION}-macos-${ARCH}.tar.gz"
tar -C "$DIST_DIR" -czf "$TAR_OUT" "CT Terminal.app"
echo "==> Built macOS app archive: $TAR_OUT"

if command -v hdiutil >/dev/null 2>&1; then
  DMG_OUT="$DIST_DIR/ct-terminal-${VERSION}-macos-${ARCH}.dmg"
  DMG_STAGE="$(mktemp -d)"
  cp -R "$APP_BUNDLE" "$DMG_STAGE/"
  ln -s /Applications "$DMG_STAGE/Applications"
  rm -f "$DMG_OUT"
  hdiutil create -volname "CT Terminal" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT" >/dev/null
  rm -rf "$DMG_STAGE"
  echo "==> Built macOS DMG: $DMG_OUT"
fi
