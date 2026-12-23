#!/usr/bin/env bash
# Package the same tested Linux payload in a read-only AppDir.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(cat packaging/version)
arch=${1:-$(uname -m)}
case "$arch" in x86_64|aarch64) ;; *) echo "Unsupported architecture: $arch" >&2; exit 1;; esac
name=macro-deck-v$version-linux-$arch
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
tar -xzf "target/$name.tar.gz" -C "$tmp"
payload=$tmp/$name
test "$(cat "$payload/arch.txt")" = "$arch"
app=$tmp/MacroDeck.AppDir
mkdir -p "$app/usr/share"
cp packaging/appimage/{AppRun,macro-deck.desktop,macro-deck.svg} "$app/"
ln -s macro-deck.svg "$app/.DirIcon"
mv "$payload/bin" "$app/usr/bin"
mv "$payload" "$app/usr/share/macro-deck"
rm "$app/usr/share/macro-deck/install.py"
if [[ -n ${APPDIR_OUTPUT:-} ]]; then
    test ! -e "$APPDIR_OUTPUT"
    mv "$app" "$APPDIR_OUTPUT"
    exit 0
fi
export ARCH="$arch"
args=()
if [[ -n ${APPIMAGETOOL_RUNTIME_FILE:-} ]]; then args+=(--runtime-file "$APPIMAGETOOL_RUNTIME_FILE"); fi
"${APPIMAGETOOL:-appimagetool}" "${args[@]}" "$app" "target/MacroDeck-$version-$arch.AppImage"
