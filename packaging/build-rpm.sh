#!/usr/bin/env bash
set -euo pipefail

# Universe Motion Studio (.rpm) packaging script for Fedora / BlazeOS.
# Resolves repository root dynamically without hardcoded home paths.
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FRONTEND_DIR="$REPO_ROOT/universe-motion-studio-dec-15-2026-11-04-09-pm"
RPM_TOPDIR="$REPO_ROOT/target/rpmbuild"

if ! command -v rpmbuild >/dev/null 2>&1; then
  echo "rpmbuild not found. Install with: sudo dnf install rpm-build" >&2
  exit 1
fi

echo "[1/3] Building frontend production bundle..."
npm --prefix "$FRONTEND_DIR" run build

echo "[2/3] Building Rust release binary (universe-studio-tauri with embedded frontend)..."
CFLAGS="${CFLAGS:-} -ffile-prefix-map=${HOME}=/build -fmacro-prefix-map=${HOME}=/build" \
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${HOME}=/build --remap-path-prefix=${HOME}/.cargo=/cargo" \
  cargo build --release -p universe-studio-tauri --features custom-protocol --manifest-path "$REPO_ROOT/Cargo.toml"
strip -s "$REPO_ROOT/target/release/universe-studio-tauri"

echo "[3/3] Assembling .rpm package with rpmbuild..."
rm -rf "$RPM_TOPDIR"
mkdir -p "$RPM_TOPDIR"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}

cp "$REPO_ROOT/target/release/universe-studio-tauri" "$RPM_TOPDIR/SOURCES/universe-studio-tauri"
cp "$REPO_ROOT/packaging/com.blazeos.universemotionstudio.desktop" "$RPM_TOPDIR/SOURCES/"
cp "$REPO_ROOT/src-tauri/icons/icon.png" "$RPM_TOPDIR/SOURCES/icon.png"
cp "$REPO_ROOT/LICENSE" "$RPM_TOPDIR/SOURCES/LICENSE"
cp "$REPO_ROOT/packaging/universe-motion-studio.spec" "$RPM_TOPDIR/SPECS/"

rpmbuild \
  --define "_topdir $RPM_TOPDIR" \
  -bb "$RPM_TOPDIR/SPECS/universe-motion-studio.spec"

echo "Generated RPM artifacts:"
find "$RPM_TOPDIR/RPMS" -name '*.rpm' -print
