#!/usr/bin/env bash
set -euo pipefail

PREFIX="${VYOM_PREFIX:-$HOME/.local/bin}"
if [[ -f "$PREFIX/vyom" ]]; then
  rm -f "$PREFIX/vyom"
  echo "Removed $PREFIX/vyom"
else
  echo "vyom not found in $PREFIX"
fi
