#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' Cargo.toml)"
ARCH="$(uname -m)"
TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/ct-terminal/target}"
WORK_DIR="${CT_BUILD_WORKDIR:-$HOME/.cache/ct-terminal/pkg-work}"
DIST_DIR="$ROOT_DIR/dist"
BIN_PATH="$TARGET_DIR/release/ct-app"
RUNTIME_BIN_PATH="$TARGET_DIR/release/ct-runtime"
MCP_BIN_PATH="$TARGET_DIR/release/ct-context-mcp"
DESKTOP_SRC="$ROOT_DIR/packaging/linux/com.congthang.ct-terminal.desktop"
ICON_SRC="$ROOT_DIR/assets/icon.png"

usage() {
  cat <<EOF
Usage: $(basename "$0") [--target auto|all|tarball|rpm|deb|arch] [--skip-build]

Targets:
  auto     Build universal .tar.gz + every distro package supported by installed tools (default)
  all      Build tarball, rpm, deb, and arch packages
  tarball  Universal Linux .tar.gz with install.sh / uninstall.sh
  rpm      Fedora/RHEL/openSUSE .rpm (requires rpmbuild)
  deb      Debian/Ubuntu .deb (uses dpkg-deb or ar)
  arch     Arch/Manjaro .pkg.tar.zst (uses makepkg or tar --zstd)
EOF
}

TARGET="auto"
SKIP_BUILD=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --target)
      TARGET="${2:-}"
      shift 2
      ;;
    --skip-build)
      SKIP_BUILD=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

deb_arch() {
  case "$ARCH" in
    x86_64) echo "amd64" ;;
    aarch64) echo "arm64" ;;
    *) echo "$ARCH" ;;
  esac
}

build_binary() {
  if [[ "$SKIP_BUILD" -eq 0 ]]; then
    echo "==> Building release binaries (ct-app + ct-runtime + ct-context-mcp v${VERSION}, ${ARCH})..."
    cargo build --release -p ct-app -p ct-context-mcp
  fi
  if [[ ! -f "$BIN_PATH" ]]; then
    echo "ERROR: release binary not found at $BIN_PATH" >&2
    exit 1
  fi
  if [[ ! -f "$RUNTIME_BIN_PATH" ]]; then
    echo "ERROR: runtime binary not found at $RUNTIME_BIN_PATH" >&2
    exit 1
  fi
  if [[ ! -f "$MCP_BIN_PATH" ]]; then
    echo "ERROR: MCP binary not found at $MCP_BIN_PATH" >&2
    exit 1
  fi
}

package_tarball() {
  local stage="$WORK_DIR/tarball/ct-terminal-${VERSION}-linux-${ARCH}"
  rm -rf "$stage"
  mkdir -p "$stage" "$DIST_DIR"
  install -m 0755 "$BIN_PATH" "$stage/ct-terminal"
  install -m 0755 "$RUNTIME_BIN_PATH" "$stage/ct-runtime"
  install -m 0755 "$MCP_BIN_PATH" "$stage/ct-context-mcp"
  install -m 0644 "$DESKTOP_SRC" "$stage/com.congthang.ct-terminal.desktop"
  install -m 0644 "$ICON_SRC" "$stage/ct-terminal.png"
  cat > "$stage/install.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
SRC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
if [[ "${1:-}" == "--system" ]]; then
  PREFIX="/usr/local"
fi
install -Dm755 "$SRC_DIR/ct-terminal" "$PREFIX/bin/ct-terminal"
install -Dm755 "$SRC_DIR/ct-runtime" "$PREFIX/bin/ct-runtime"
install -Dm755 "$SRC_DIR/ct-context-mcp" "$PREFIX/bin/ct-context-mcp"
sed "s|Exec=/usr/bin/ct-terminal|Exec=$PREFIX/bin/ct-terminal|g" \
  "$SRC_DIR/com.congthang.ct-terminal.desktop" \
  > "$SRC_DIR/.desktop.tmp"
install -Dm644 "$SRC_DIR/.desktop.tmp" "$PREFIX/share/applications/com.congthang.ct-terminal.desktop"
rm -f "$SRC_DIR/.desktop.tmp"
install -Dm644 "$SRC_DIR/ct-terminal.png" "$PREFIX/share/icons/hicolor/512x512/apps/ct-terminal.png"
echo "Installed ct-terminal to $PREFIX/bin/ct-terminal"
EOF
  cat > "$stage/uninstall.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
PREFIX="${PREFIX:-$HOME/.local}"
if [[ "${1:-}" == "--system" ]]; then
  PREFIX="/usr/local"
fi
rm -f "$PREFIX/bin/ct-terminal" \
      "$PREFIX/bin/ct-runtime" \
      "$PREFIX/bin/ct-context-mcp" \
      "$PREFIX/share/applications/com.congthang.ct-terminal.desktop" \
      "$PREFIX/share/icons/hicolor/512x512/apps/ct-terminal.png"
echo "Removed ct-terminal from $PREFIX"
EOF
  chmod +x "$stage/install.sh" "$stage/uninstall.sh"

  local out="$DIST_DIR/ct-terminal-${VERSION}-linux-${ARCH}.tar.gz"
  tar -C "$WORK_DIR/tarball" -czf "$out" "ct-terminal-${VERSION}-linux-${ARCH}"
  echo "==> Built Linux tarball: $out"
}

package_rpm() {
  if ! command -v rpmbuild >/dev/null 2>&1; then
    echo "==> Skipping RPM (rpmbuild not installed)"
    return 0
  fi
  local args=()
  if [[ "$SKIP_BUILD" -eq 1 ]]; then
    args+=(--skip-build)
  fi
  bash "$ROOT_DIR/scripts/build-rpm.sh" "${args[@]}"
}

package_deb() {
  local darch
  darch="$(deb_arch)"
  local stage="$WORK_DIR/deb/root"
  rm -rf "$WORK_DIR/deb"
  mkdir -p "$stage/DEBIAN" \
    "$stage/usr/bin" \
    "$stage/usr/share/applications" \
    "$stage/usr/share/icons/hicolor/512x512/apps" \
    "$DIST_DIR"

  install -m 0755 "$BIN_PATH" "$stage/usr/bin/ct-terminal"
  install -m 0755 "$RUNTIME_BIN_PATH" "$stage/usr/bin/ct-runtime"
  install -m 0755 "$MCP_BIN_PATH" "$stage/usr/bin/ct-context-mcp"
  install -m 0644 "$DESKTOP_SRC" "$stage/usr/share/applications/com.congthang.ct-terminal.desktop"
  install -m 0644 "$ICON_SRC" "$stage/usr/share/icons/hicolor/512x512/apps/ct-terminal.png"

  local installed_kb
  installed_kb="$(du -sk "$stage/usr" | awk '{print $1}')"
  cat > "$stage/DEBIAN/control" <<EOF
Package: ct-terminal
Version: ${VERSION}-1
Section: utils
Priority: optional
Architecture: ${darch}
Installed-Size: ${installed_kb}
Maintainer: Cong Thang IT <23dh113302@st.huflit.edu.vn>
Depends: libvulkan1, libwayland-client0, libxkbcommon0, libxkbcommon-x11-0, libxcb1, libfontconfig1, xdg-utils
Homepage: https://github.com/congthang/ct-terminal
Description: GPU-accelerated native Rust multi-pane developer terminal & workspace
 ct-terminal is a GPU-accelerated, native Rust GPUI multi-pane developer
 terminal and workspace with embedded JetBrains Mono + Nerd Font symbols.
EOF

  local out="$DIST_DIR/ct-terminal_${VERSION}-1_${darch}.deb"
  if command -v dpkg-deb >/dev/null 2>&1; then
    dpkg-deb --root-owner-group --build "$stage" "$out"
  elif command -v ar >/dev/null 2>&1; then
    printf '2.0\n' > "$WORK_DIR/deb/debian-binary"
    tar -C "$stage/DEBIAN" --owner=0 --group=0 -czf "$WORK_DIR/deb/control.tar.gz" ./control
    tar -C "$stage" --owner=0 --group=0 -czf "$WORK_DIR/deb/data.tar.gz" ./usr
    rm -f "$out"
    ar rcs "$out" \
      "$WORK_DIR/deb/debian-binary" \
      "$WORK_DIR/deb/control.tar.gz" \
      "$WORK_DIR/deb/data.tar.gz"
  else
    echo "==> Skipping DEB (neither dpkg-deb nor ar installed)"
    return 0
  fi
  echo "==> Built DEB: $out"
}

package_arch() {
  local stage="$WORK_DIR/arch/root"
  rm -rf "$WORK_DIR/arch"
  mkdir -p "$stage/usr/bin" \
    "$stage/usr/share/applications" \
    "$stage/usr/share/icons/hicolor/512x512/apps" \
    "$DIST_DIR"

  install -m 0755 "$BIN_PATH" "$stage/usr/bin/ct-terminal"
  install -m 0755 "$RUNTIME_BIN_PATH" "$stage/usr/bin/ct-runtime"
  install -m 0755 "$MCP_BIN_PATH" "$stage/usr/bin/ct-context-mcp"
  install -m 0644 "$DESKTOP_SRC" "$stage/usr/share/applications/com.congthang.ct-terminal.desktop"
  install -m 0644 "$ICON_SRC" "$stage/usr/share/icons/hicolor/512x512/apps/ct-terminal.png"

  local size_bytes
  size_bytes="$(du -sb "$stage/usr" | awk '{print $1}')"
  local builddate
  builddate="$(date -u +%s)"

  cat > "$stage/.PKGINFO" <<EOF
pkgname = ct-terminal
pkgbase = ct-terminal
pkgver = ${VERSION}-1
pkgdesc = GPU-accelerated native Rust multi-pane developer terminal & workspace
url = https://github.com/congthang/ct-terminal
builddate = ${builddate}
packager = Cong Thang IT <23dh113302@st.huflit.edu.vn>
size = ${size_bytes}
arch = ${ARCH}
license = MIT
depend = vulkan-icd-loader
depend = wayland
depend = libxkbcommon
depend = libxkbcommon-x11
depend = libxcb
depend = fontconfig
depend = xdg-utils
EOF

  local out="$DIST_DIR/ct-terminal-${VERSION}-1-${ARCH}.pkg.tar.zst"
  if command -v zstd >/dev/null 2>&1; then
    tar -C "$stage" --owner=0 --group=0 -cf - .PKGINFO usr | zstd -q -T0 -f -o "$out"
    echo "==> Built Arch package: $out"
  else
    out="$DIST_DIR/ct-terminal-${VERSION}-1-${ARCH}.pkg.tar.xz"
    tar -C "$stage" --owner=0 --group=0 -cJf "$out" .PKGINFO usr
    echo "==> Built Arch package: $out"
  fi
}

build_binary

case "$TARGET" in
  auto)
    package_tarball
    package_rpm
    package_deb
    package_arch
    ;;
  all)
    package_tarball
    package_rpm
    package_deb
    package_arch
    ;;
  tarball) package_tarball ;;
  rpm) package_rpm ;;
  deb) package_deb ;;
  arch) package_arch ;;
  *)
    echo "ERROR: unknown target '$TARGET'" >&2
    usage >&2
    exit 1
    ;;
esac
