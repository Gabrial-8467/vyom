#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
PREFIX="${VYOM_PREFIX:-$HOME/.local/bin}"

echo "Building Vyom release binary..."
cd "$REPO_ROOT"
cargo build --release

mkdir -p "$PREFIX"
cp -f "$REPO_ROOT/target/release/vyom" "$PREFIX/vyom"
chmod +x "$PREFIX/vyom"

IDE_SHARE="${XDG_DATA_HOME:-$HOME/.local/share}/vyom/ide"
mkdir -p "$IDE_SHARE"
cp -f "$REPO_ROOT/ide/vyom_ide.py" "$IDE_SHARE/vyom_ide.py"
cp -f "$REPO_ROOT/ide/vyom.lang" "$IDE_SHARE/vyom.lang"
chmod +x "$IDE_SHARE/vyom_ide.py"

echo "Installed vyom to $PREFIX/vyom"
echo "Installed Vyom Desktop IDE to $IDE_SHARE"

if [[ "$(uname -s)" == "Linux" ]]; then
  ICON_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"
  mkdir -p "$ICON_DIR"
  rm -f "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps/vyom-ide.svg"
  cp -f "$REPO_ROOT/assets/vyomm.png" "$ICON_DIR/vyom-ide.png"

  APPS_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
  mkdir -p "$APPS_DIR"
  cat > "$APPS_DIR/vyom-ide.desktop" <<EOF
[Desktop Entry]
Version=1.0
Type=Application
Name=Vyom IDE
Comment=Desktop IDE for the Vyom programming language
Exec=$PREFIX/vyom ide %F
Icon=vyom-ide
Terminal=false
Categories=Development;IDE;
StartupNotify=true
StartupWMClass=dev.vyom.IDE
EOF

  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS_DIR" 2>/dev/null || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor" 2>/dev/null || true
  echo "Installed desktop entry to $APPS_DIR/vyom-ide.desktop"
fi
if [[ ":$PATH:" != *":$PREFIX:"* ]]; then
  echo "Note: Add $PREFIX to your PATH:"
  echo "  export PATH=\"$PREFIX:\$PATH\""
fi
echo "Verify with: vyom --version"
