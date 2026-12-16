#!/usr/bin/env bash
set -euo pipefail

# Universe Motion Studio (.rpm) packaging helper for Fedora / BlazeOS.
# Resolves repository root dynamically without hardcoded home paths.
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FRONTEND_DIR="$REPO_ROOT/universe-motion-studio-dec-15-2026-11-04-09-pm"

if ! command -v rpmbuild >/dev/null 2>&1; then
  echo "rpmbuild not found. Install with: sudo dnf install rpm-build" >&2
  exit 1
fi

if ! cargo tauri --version >/dev/null 2>&1; then
  echo "cargo-tauri CLI not found. Install with: cargo install tauri-cli --version '^2'" >&2
  exit 1
fi

echo "Building frontend bundle..."
npm --prefix "$FRONTEND_DIR" ci --prefer-offline || npm --prefix "$FRONTEND_DIR" install
npm --prefix "$FRONTEND_DIR" run build

echo "Building Tauri 2 .rpm package..."
cd "$REPO_ROOT/src-tauri"
cargo tauri build --bundles rpm

echo "Generated RPM artifacts:"
find "$REPO_ROOT/target/release/bundle/rpm" -maxdepth 2 -name '*.rpm' -print 2>/dev/null || true
