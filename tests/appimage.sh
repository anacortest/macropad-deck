#!/usr/bin/env bash
# Native runner smoke test. Never connect to a real desktop control socket.
set -euo pipefail
cd "$(dirname "$0")/.."
image="$PWD/target/MacroDeck-$(cat packaging/version)-$(uname -m).AppImage"
tmp=$(mktemp -d)
trap 'if [[ -n ${pid:-} ]]; then kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; fi; rm -rf "$tmp"' EXIT
export HOME=$tmp XDG_RUNTIME_DIR=$tmp XDG_CONFIG_HOME=$tmp/config XDG_STATE_HOME=$tmp/state XDG_DATA_HOME=$tmp/data
cd "$tmp"
"$image" --appimage-extract >/dev/null
run="$tmp/squashfs-root/AppRun"
"$run" --help
"$run" --mock --headless &
pid=$!
for i in {1..100}; do test -S "$tmp/macro-deck.sock" && break; sleep .05; done
"$run" --ctl status | python3 -c 'import json,sys; assert json.load(sys.stdin)["mock"]'
"$run" --ctl validate "$XDG_CONFIG_HOME/macro-deck/config.json"
"$run" --ctl trigger-button primary_rail gnome_open_macros
"$run" --ctl trigger-button primary_rail demo
