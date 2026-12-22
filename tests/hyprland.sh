#!/usr/bin/env bash
# Exercise the packaged launcher and real socket2 events in a private nested desktop.
set -eu
if [[ ${1:-} != --private ]]; then
    root=$(mktemp -d)
    trap 'rm -rf "$root"' EXIT
    sed -n '/^<busconfig>/,/^<\/busconfig>/p' tests/gnome.sh > "$root/bus.conf"
    env -i HOME="$root" PATH=/usr/bin LANG=C.UTF-8 XDG_RUNTIME_DIR="$root" \
      XDG_DATA_HOME="$root/data" XDG_CONFIG_HOME="$root/config" GSETTINGS_BACKEND=keyfile \
      GTK_A11Y=none LIBGL_ALWAYS_SOFTWARE=1 HYPR_TEST_PREFIX="${HYPR_TEST_PREFIX:-/usr}" \
      dbus-run-session --config-file="$root/bus.conf" -- bash "$0" --private
    exit
fi
[[ $HOME == "$XDG_RUNTIME_DIR" && -e $HOME/bus.conf ]] || exit 1
gnome-shell --wayland --wayland-display deck-test --headless --no-x11 \
    --virtual-monitor 1280x800 >"$HOME/gnome.log" 2>&1 &
parent=$!
cleanup() {
    if [[ $? != 0 ]]; then tail -20 "$HOME"/*.log || true; fi
    kill ${app:-} ${input:-} ${launcher:-} ${hy:-} "$parent" 2>/dev/null || true
    wait || true
}
trap cleanup EXIT
for i in {1..70}; do test -S "$HOME/deck-test" && break; sleep .1; done
test -S "$HOME/deck-test"
export WAYLAND_DISPLAY=deck-test XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=Hyprland
usr=$HYPR_TEST_PREFIX
export LD_LIBRARY_PATH=$usr/lib PATH=$usr/bin:/usr/bin QML_IMPORT_PATH=$usr/lib/qt6/qml
export QT_PLUGIN_PATH=$usr/lib/qt6/plugins:/usr/lib/qt6/plugins XDG_DATA_DIRS=$usr/share:/usr/share
echo 'hl.monitor({output="", mode="preferred", position="auto", scale=1})' >"$HOME/test.lua"
Hyprland -c "$HOME/test.lua" >"$HOME/hypr.log" 2>&1 &
hy=$!
for i in {1..70}; do test -S "$HOME/wayland-1" && break; sleep .1; done
export HYPRLAND_INSTANCE_SIGNATURE=$(basename "$HOME"/hypr/*)
export WAYLAND_DISPLAY=wayland-1 QT_QUICK_BACKEND=software
for i in {1..70}; do hyprctl -j monitors >/dev/null 2>&1 && break; sleep .1; done
# Provide a private datagram endpoint. The test only dispatches compositor actions.
python3 -c 'import socket,time,os
s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM)
s.bind(os.path.join(os.environ["HOME"],".ydotool_socket"))
time.sleep(60)' &
input=$!
version=$(python3 -c 'import json;print(json.load(open("frontends/gnome/metadata.json"))["version"])')
name=macro-deck-v$version-linux-$(uname -m)
tar -C "$HOME" -xzf "target/$name.tar.gz"
"$HOME/$name/install.py" --check
test ! -e "$HOME/.local/bin/macro-deck"
"$HOME/$name/install.py"
file=$XDG_CONFIG_HOME/macro-deck/config.json
python3 - "$file" <<'PY'
import json,sys
p=sys.argv[1]
c=json.load(open(p))
c["panels"]["dialog_root"]={"title":"Test dialog","buttons":[]}
c["window_rules"].append({"match_app":"^zenity$","root_panel":"dialog_root"})
json.dump(c,open(p,"w"))
PY
cp "$file" "$HOME/before"
"$HOME/$name/install.py"
cmp "$file" "$HOME/before"
"$HOME/.local/bin/macro-deck" >"$HOME/panel.log" 2>&1 &
launcher=$!
ctl() { "$HOME/.local/bin/macro-deckctl" "$@"; }
for i in {1..80}; do hyprctl layers |grep -q 'namespace: macro-deck' && break; sleep .1; done
hyprctl layers |grep 'namespace: macro-deck'
ctl state primary_rail |python3 -c 'import json,sys;assert json.load(sys.stdin)["stack"]==["hyprland_root"]'
ctl trigger-button primary_rail hypr_ws2
sleep .25
hyprctl -j activeworkspace |python3 -c 'import json,sys;assert json.load(sys.stdin)["id"]==2'
GSK_RENDERER=cairo zenity --info --title="Macro Deck test" --text="Window for matching" >"$HOME/client.log" 2>&1 &
app=$!
for i in {1..80}; do ctl inspect-window |grep -q dialog_root && break; sleep .1; done
ctl inspect-window |python3 -c 'import json,sys;s=json.load(sys.stdin);assert s["profile"]=="dialog_root" and s["window"]["output"]=="WAYLAND-1",s'
ctl select-profile primary_rail hyprland_root
ctl trigger-button primary_rail hypr_float
ctl trigger-button primary_rail hypr_full
ctl trigger-button primary_rail hypr_next
echo "Hyprland package, panel, dispatch and window tracking passed"
