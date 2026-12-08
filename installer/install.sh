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

echo "Installed vyom to $PREFIX/vyom"
if [[ ":$PATH:" != *":$PREFIX:"* ]]; then
  echo "Note: Add $PREFIX to your PATH:"
  echo "  export PATH=\"$PREFIX:\$PATH\""
fi
echo "Verify with: vyom --version"
