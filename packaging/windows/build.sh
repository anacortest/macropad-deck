#!/usr/bin/env bash
# Package the Windows GNU target from a Linux build host.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(cat packaging/version)
numeric=${version%%-*}
out="$PWD/target/windows-installer"
mkdir -p "$out"
source packaging/release-paths.sh
if [[ $# == 0 ]]; then
    cargo build --locked --release --target x86_64-pc-windows-gnu -p macro-deck-windows
    set -- "${CARGO_TARGET_DIR:-target}/x86_64-pc-windows-gnu/release/macro-deck-windows.exe"
fi
exe=$(realpath -e "$1")
x86_64-w64-mingw32-objdump -f "$exe" | grep -q 'file format pei-x86-64' || {
    echo 'Expected a 64-bit Windows executable' >&2
    exit 1
}
stage=$(mktemp -d "$out/build.XXXXXX")
trap 'rm -rf "$stage"' EXIT
x86_64-w64-mingw32-strip --strip-debug -o "$stage/MacroDeck.exe" "$exe"
name="MacroDeck-$version-windows-x64-setup.exe"
src="$PWD/packaging/windows"
cp LICENSE "$stage/LICENSE.txt"
(
    cd "$stage"
    printf '#define APP_VERSION "%s"\n#define FILE_VERSION %s,0\n' "$version" "${numeric//./,}" > version.h
    for component in Uninstall Setup; do
        defines=()
        if [[ "$component" == Uninstall ]]; then defines=(-DREMOVE_APP); fi
        cat version.h "$src/setup.rc" > resources.rc
        x86_64-w64-mingw32-windres -I "$src" "${defines[@]}" resources.rc -O coff -o resources.o
        x86_64-w64-mingw32-gcc -std=c17 -Wall -Wextra -Werror -Os -s -mwindows -municode \
            -include version.h "${defines[@]}" "$src/setup.c" resources.o -o "$component.exe" \
            -lole32 -luuid -lshell32 -ladvapi32
    done
    check_release_paths Setup.exe
    cp "$src/README.md" INSTALL.md
    zip -q -X "$stage/portable.zip" MacroDeck.exe LICENSE.txt INSTALL.md
    mv portable.zip "$out/MacroDeck-$version-windows-x64-portable.zip"
    mv Setup.exe "$out/$name"
)
cd "$out"
for artifact in "$name" "MacroDeck-$version-windows-x64-portable.zip"; do
    sha256sum "$artifact" | tee "$artifact.sha256"
done
