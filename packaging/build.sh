#!/usr/bin/env bash
# Build an archive for the current host architecture and C runtime.
set -euo pipefail
cd "$(dirname "$0")/.."
for tool in cargo python3 gnome-extensions zip tar gzip sha256sum objdump; do
    command -v "$tool" >/dev/null || { echo "Missing build tool: $tool" >&2; exit 1; }
done
source packaging/release-paths.sh
cargo build --release --locked
check_release_paths target/release/macro-deck{d,ctl}
bash tests/package.sh
target/release/macro-deckctl validate config/example.json
version=$(python3 -c 'import json;print(json.load(open("frontends/gnome/metadata.json"))["version"])')
name=macro-deck-v$version-linux-$(uname -m)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
out=$stage/$name
mkdir -p "$out"/{bin,editor,hyprland}
install -m755 target/release/macro-deck{d,ctl} packaging/macro-deck "$out/bin/"
install -m755 packaging/install.py "$out/"
cp LICENSE config/example.json target/macro-deck@local.shell-extension.zip packaging/INSTALL.md "$out/"
uname -m > "$out/arch.txt"
cp frontends/gnome/{profiles,settings}.py "$out/editor/"
cp frontends/hyprland/shell.qml "$out/hyprland/"
objdump -T "$out"/bin/macro-deck{d,ctl} | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1 > "$out/glibc.txt"
tar --sort=name --mtime=@0 --owner=0 --group=0 -C "$stage" -czf "target/$name.tar.gz" "$name"
(cd target && sha256sum "$name.tar.gz" >"$name.tar.gz.sha256")
echo "Built target/$name.tar.gz ($(cat "$out/glibc.txt"))"
