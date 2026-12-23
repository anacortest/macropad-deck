#!/usr/bin/env bash
# Assemble a complete matching set. Never include old artifacts via wildcards.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(cat packaging/version)
out=target/releases/v$version
mkdir -p "$out"
assets=()
for arch in x86_64 aarch64; do
    assets+=("target/macro-deck-v$version-linux-$arch.tar.gz" "target/MacroDeck-$version-$arch.AppImage")
done
assets+=("target/windows-installer/MacroDeck-$version-windows-x64-setup.exe"
         "target/windows-installer/MacroDeck-$version-windows-x64-portable.zip"
         "target/macro-deck@local.shell-extension.zip")
for asset in "${assets[@]}"; do
    test -s "$asset" || { echo "Missing $asset" >&2; exit 1; }
done
cp "${assets[@]}" "$out/"
(cd "$out"; sha256sum "${assets[@]##*/}" > SHA256SUMS; sha256sum -c SHA256SUMS)
