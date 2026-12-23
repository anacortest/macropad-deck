#!/usr/bin/env bash
# Build natively by default. Cross-build with LINUX_TARGET and a target linker.
set -euo pipefail
cd "$(dirname "$0")/.."
for tool in cargo python3 gnome-extensions zip tar gzip sha256sum readelf; do
    command -v "$tool" >/dev/null || { echo "Missing build tool: $tool" >&2; exit 1; }
done
source packaging/release-paths.sh
arch=$(uname -m)
bin=target/release
args=()
if [[ -n ${LINUX_TARGET:-} ]]; then
    case "$LINUX_TARGET" in
        x86_64-unknown-linux-gnu|aarch64-unknown-linux-gnu) ;;
        *) echo "Unsupported Linux target: $LINUX_TARGET" >&2; exit 1 ;;
    esac
    arch=${LINUX_TARGET%%-*}
    bin=target/$LINUX_TARGET/release
    args+=(--target "$LINUX_TARGET")
fi
cargo build --release --locked -p macro-deckd -p macro-deckctl "${args[@]}"
check_release_paths "$bin"/macro-deck{d,ctl}
bash tests/package.sh
if [[ $arch == "$(uname -m)" ]]; then
    "$bin/macro-deckctl" validate config/example.json
else
    "${HOST_CTL:-target/release/macro-deckctl}" validate config/example.json
fi
version=$(cat packaging/version)
name=macro-deck-v$version-linux-$arch
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
out=$stage/$name
mkdir -p "$out"/{bin,editor,hyprland}
install -m755 "$bin"/macro-deck{d,ctl} packaging/macro-deck "$out/bin/"
install -m755 packaging/install.py "$out/"
cp LICENSE config/example.json target/macro-deck@local.shell-extension.zip packaging/INSTALL.md "$out/"
echo "$arch" > "$out/arch.txt"
cp frontends/gnome/{profiles,settings}.py "$out/editor/"
cp frontends/hyprland/shell.qml "$out/hyprland/"
readelf -V "$out"/bin/macro-deck{d,ctl} | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1 > "$out/glibc.txt"
tar --sort=name --mtime=@0 --owner=0 --group=0 -C "$stage" -czf "target/$name.tar.gz" "$name"
(cd target && sha256sum "$name.tar.gz" >"$name.tar.gz.sha256")
echo "Built target/$name.tar.gz ($(cat "$out/glibc.txt"))"
