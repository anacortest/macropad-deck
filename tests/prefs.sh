#!/usr/bin/env bash
# Run the packaged preferences against a temporary daemon, never the user's socket.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp config/example.json "$tmp/test.json"
unzip -qo target/macro-deck@local.shell-extension.zip -d "$tmp/ext"
cat > "$tmp/bus.conf" <<'BUS'
<busconfig>
  <type>session</type><listen>unix:tmpdir=/tmp</listen>
  <policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/></policy>
</busconfig>
BUS
libdir=$(dirname "$(find /usr/lib /usr/lib64 -name libshew-0.so -print -quit 2>/dev/null)")
env -i HOME="$tmp" PATH=/usr/bin LANG=C.UTF-8 XDG_RUNTIME_DIR="$tmp" GTK_A11Y=none \
    GSETTINGS_BACKEND=memory GI_TYPELIB_PATH="$libdir/girepository-1.0" LD_LIBRARY_PATH="$libdir" \
    xvfb-run -a dbus-run-session --config-file="$tmp/bus.conf" -- timeout 20 gjs -m tests/prefs.js
