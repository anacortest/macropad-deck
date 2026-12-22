#!/usr/bin/env bash
# Run only in a private session. Use software rendering and isolated settings.
set -eu
if [[ ${1:-} != --private ]]; then
    root=$(mktemp -d)
    trap 'rm -rf "$root"' EXIT
    cat > "$root/bus.conf" <<'BUS'
<busconfig>
  <type>session</type><listen>unix:tmpdir=/tmp</listen>
  <policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/></policy>
</busconfig>
BUS
    env -i HOME="$root" PATH=/usr/bin LANG=C.UTF-8 XDG_RUNTIME_DIR="$root" \
      XDG_DATA_HOME="$root/data" XDG_CONFIG_HOME="$root/config" GSETTINGS_BACKEND=keyfile \
      GTK_A11Y=none LIBGL_ALWAYS_SOFTWARE=1 dbus-run-session --config-file="$root/bus.conf" -- bash "$0" --private
    exit
fi
[[ $HOME == "$XDG_RUNTIME_DIR" && -e $HOME/bus.conf ]] || exit 1
ext=$XDG_DATA_HOME/gnome-shell/extensions/macro-deck@local
mkdir -p "$ext"
unzip -qo target/macro-deck@local.shell-extension.zip -d "$ext"
# Observe the real actors in the temporary copy only.
sed -i "s/console.error('Macro Deck render failed')/console.error('Macro Deck render failed', error, error.stack)/" "$ext/extension.js"
sed -i '/disable() {/a\        console.log("Deck disabled");' "$ext/extension.js"
sed -i '/this._keys();/i\        if (state.panel.id === "test_tools") this._grid = true;' "$ext/extension.js"
sed -i '/this._keys();/a\        console.log("Deck rendered", state.panel.id, this._rail.width, this._bindings.size, state.view_mode);' "$ext/extension.js"
gsettings set org.gnome.shell enabled-extensions "['macro-deck@local']"
gsettings set org.gnome.shell disable-user-extensions false
gsettings set org.gnome.shell welcome-dialog-last-shown-version 99.0
python3 - <<'PYTEST'
import json, os, pathlib
js = pathlib.Path(os.environ["HOME"]+"/data/gnome-shell/extensions/macro-deck@local/extension.js")
# Check native session method names but never execute any power operation.
js.write_text(js.read_text().replace("SystemActions.getDefault().activate", "sessionStub.activate").replace(
    "function windowCommand(", """
const sessionStub = new Proxy({}, {
    get(_target, method) {
        if (typeof SystemActions.getDefault()[method] !== 'function')
            throw new Error('Missing GNOME method ' + method);
        return () => console.log('Deck session stub', method);
    },
});
function windowCommand(""").replace("this._keys();", """
        this._keys();
        if (state.panel.id === 'wm_root' && state.pinned) {
            const layout = Main.layoutManager;
            const primary = layout.primaryMonitor;
            const second = layout.monitors.find(m => m.index !== primary.index);
            const on = m => this._rail.x === m.x + m.width - this._rail.width && this._rail.y ===
                m.y + (m === primary ? Main.panel.height : 0);
            const policy = state.output_policy;
            if (policy.mode === 'pinned_output' && policy.match === 'missing' && on(primary))
                console.log('Deck monitor fallback');
            if (policy.mode === 'pinned_output' && policy.match === output(second.index) && on(second)) {
                console.log('Deck monitor selected');
                if (this._nav.get_n_children() !== 4)
                    throw Error('Unexpected secondary monitor toolbar button');
                const expand = this._nav.get_first_child();
                if (!this._testedExpand) {
                    this._testedExpand = true;
                    expand.emit('clicked', 1);
                } else if (this._fullscreen && this._rail.width === second.width && this._rail.height === second.height) {
                    console.log('Deck fills secondary');
                    this._testedRestore = true;
                    expand.emit('clicked', 1);
                } else if (this._testedRestore && this._rail.width === 220) {
                    console.log('Deck restored width');
                }
            }
            if (policy.mode === 'active_output' && this._window?.get_title() === 'Deck Focus Test') {
                if (on(primary) && !this._moved) {
                    this._moved = true;
                    this._window.move_to_monitor(second.index);
                } else if (this._moved && on(second))
                    console.log('Deck monitor followed');
            }
            if (policy.mode === 'primary' && on(primary))
                console.log('Deck monitor primary');
        }
        if (!this._keyboardTest) {
            this._keyboardTest = Main.keyboard.connect('visibility-changed', () => {
                if (Main.keyboard.visible)
                    console.log('Deck keyboard visible');
            });
        }
        if (state.panel.id === "test_tools") {
            Main.overview.hide();
            const branch = this._content.get_child_at_index(1);
            if (branch?.has_style_class_name('deck-inline') && branch.get_first_child().text === 'Tools')
                console.log('Deck inline Tools');
            const profileTile = this._profileStrip.get_child().get_first_child();
            if (profileTile.width === this._content.get_first_child().get_first_child().width && profileTile.width > 34)
                console.log('Deck profile size matches');
            console.log('Deck groups', this._globalItems.get_n_children(),
                this._profileStrip.get_child().get_n_children());
        }
        if (this._pad && this._lastEdge !== state.placement.edge) {
            this._lastEdge = state.placement.edge;
            const edge = this._lastEdge;
            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 240, () => {
                const [x,y] = this._pad.get_transformed_position();
                const seat = global.stage.get_context().get_backend().get_default_seat();
                const [gx,gy] = this._globalPanel.get_transformed_position();
                const [px,py] = this._profilePanel.get_transformed_position();
                const globalTile = this._globalItems.get_first_child().get_first_child();
                const tile = this._content.get_first_child().get_first_child();
                const aligned = this._flat ? gx < px && px < x && py === gy : py > gy;
                if (aligned && tile.width === 56 && globalTile.width === 48)
                    console.log('Deck aligned', edge);
                if (this._pad.width > 0 && this._pad.height > 0)
                    console.log('Deck placed', edge, this._rail.x, this._rail.y, this._rail.width, this._rail.height);
                if (edge === 'bottom') {
                    const tracker = global.backend.get_cursor_tracker();
                    const pointer = () => Main.uiGroup.get_children().find(actor => actor.name === 'macro-deck-pointer');
                    this._touch = seat.create_virtual_device(Clutter.InputDeviceType.TOUCHSCREEN_DEVICE);
                    const now = GLib.get_monotonic_time();
                    this._touch.notify_touch_down(now, 0, x+20, y+20);
                    this._touch.notify_touch_motion(now+10000, 0, x+50, y+20);
                    let firstPointer, firstX;
                    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 65, () => {
                        firstPointer = pointer();
                        firstX = firstPointer?.x;
                        this._touch.notify_touch_motion(GLib.get_monotonic_time(), 0, x+75, y+20);
                        return GLib.SOURCE_REMOVE;
                    });
                    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 150, () => {
                        this._touch.notify_touch_up(GLib.get_monotonic_time(), 0);
                        return GLib.SOURCE_REMOVE;
                    });
                    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 200, () => {
                        const cursor = pointer();
                        const [px, py] = global.get_pointer();
                        if (cursor?.visible && cursor === firstPointer && cursor.x !== firstX &&
                            cursor.content && !cursor.reactive && !tracker.get_pointer_visible() &&
                            cursor.x === px && cursor.y === py)
                            console.log('Deck stable pointer');
                        else
                            console.log('Deck pointer check', !!cursor, cursor?.visible, tracker.get_pointer_visible(),cursor?.x === px,cursor?.y === py);
                        console.log('Deck touch', this._pad.get_first_child().text);
                        const pair = zoom => {
                            const t = GLib.get_monotonic_time();
                            this._touch.notify_touch_down(t, 0, x+40, y+18);
                            this._touch.notify_touch_down(t, 1, x+85, y+18);
                            if (!zoom)
                                this._touch.notify_touch_motion(t+10000, 0, x+40, y+40);
                            this._touch.notify_touch_motion(t+11000, 1, x+(zoom ? 115 : 85), y+(zoom ? 18 : 40));
                            this._touch.notify_touch_up(t+20000, 0);
                            this._touch.notify_touch_up(t+21000, 1);
                        };
                        pair(false);
                        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 200, () => {
                            console.log('Deck pair', this._pad.get_first_child().text);
                            pair(true);
                            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 200, () => {
                                console.log('Deck pair', this._pad.get_first_child().text);
                                this._header.get_first_child().emit('clicked', 1);
                                console.log('Deck chooser', this._content.get_n_children());
                                this._header.get_first_child().emit('clicked', 1);
                                this._nav.get_last_child().emit('clicked', 1);
                                if (this._help && this._content.get_first_child().text === 'Real mode')
                                    console.log('Deck help opened');
                                this._nav.get_last_child().emit('clicked', 1);
                                const target = new St.Button({label: 'Click target', reactive:true, width:140, height:80});
                                target.set_position(300,300);
                                Main.layoutManager.addTopChrome(target);
                                let clicks = 0;
                                target.connect('clicked', () => clicks++);
                                seat.warp_pointer(340,340);
                                const later = (delay, fn) => GLib.timeout_add(GLib.PRIORITY_DEFAULT,delay,() => {
                                    fn();
                                    return GLib.SOURCE_REMOVE;
                                });
                                const down = () => this._touch.notify_touch_down(GLib.get_monotonic_time(), 0, x+50, y+20);
                                const up = () => this._touch.notify_touch_up(GLib.get_monotonic_time(), 0);
                                later(100,down);
                                later(135,() => this._touch.notify_touch_motion(GLib.get_monotonic_time(), 0, x+58, y+20));
                                later(175,up);
                                later(300,() => { if (clicks === 1) console.log('Deck tap clicked'); });
                                later(480,() => {
                                    if (!pointer() && tracker.get_pointer_visible())
                                        console.log('Deck native pointer restored');
                                });
                                later(550,down);
                                later(610,up);
                                later(710,down);
                                later(770,up);
                                later(1100,() => { if (clicks === 2) console.log('Deck double tap clicked once'); });
                                let copies = 0;
                                const capture = global.stage.connect('captured-event', (_stage, event) => {
                                    if (event.type() === Clutter.EventType.KEY_PRESS &&
                                        event.get_key_symbol() === Clutter.KEY_c &&
                                        (event.get_state() & Clutter.ModifierType.CONTROL_MASK)) {
                                        copies++;
                                        return Clutter.EVENT_STOP;
                                    }
                                    return Clutter.EVENT_PROPAGATE;
                                });
                                later(1200, () => target.grab_key_focus());
                                later(1250,down);
                                later(1950,up);
                                later(2090,() => {
                                    global.stage.disconnect(capture);
                                    if (clicks === 2 && copies === 1 && this._pad.get_first_child().text === 'copy')
                                        console.log('Deck hold copied without click');
                                    target.destroy();
                                });
                                Main.overview.hide();
                                GLib.timeout_add(GLib.PRIORITY_DEFAULT, 700, () => {
                                    Main.overview.connect('shown', () => console.log('Deck overview shown'));
                                    Main.overview.connect('hidden', () => console.log('Deck overview hidden'));
                                    console.log('Deck overview ready');
                                    return GLib.SOURCE_REMOVE;
                                });
                                return GLib.SOURCE_REMOVE;
                            });
                            return GLib.SOURCE_REMOVE;
                        });
                        return GLib.SOURCE_REMOVE;
                    });
                }
                return GLib.SOURCE_REMOVE;
            });
        }
        if (state.panel.id === 'wm_root' && state.pinned && !this._editorTest) {
            this._editorTest = true;
            const original = global.display.focus_window;
            const launch = () => {
                if (!this._quick)
                    this._nav.get_last_child().get_previous_sibling().emit('clicked', 1);
                this._content.get_first_child().emit('clicked', 1);
                return GLib.SOURCE_REMOVE;
            };
            let first = null;
            const signal = global.display.connect('notify::focus-window', () => {
                const win = global.display.focus_window;
                if (win?.get_gtk_application_id() !== 'org.local.MacroDeck.Settings')
                    return;
                if (first === null) {
                    first = win;
                    console.log('Deck editor opened');
                    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 400, () => {
                        win.minimize();
                        Main.activateWindow(original);
                        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 500, launch);
                        return GLib.SOURCE_REMOVE;
                    });
                } else if (win === first) {
                    global.display.disconnect(signal);
                    console.log('Deck editor restored');
                    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 200, () => {
                        win.delete(global.get_current_time());
                        if (this._quick)
                            this._nav.get_last_child().get_previous_sibling().emit('clicked', 1);
                        return GLib.SOURCE_REMOVE;
                    });
                }
            });
            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1000, launch);
        }
        if (state.panel.id === 'wm_root' && !this._pointer) {
            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 700, () => {
                Main.overview.hide();
                return GLib.SOURCE_REMOVE;
            });
            const focused = global.display.focus_window;
            this._pointer = global.stage.get_context().get_backend().get_default_seat()
                .create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1400, () => {
                const lock = this._header.get_child_at_index(1);
                const [x,y] = lock.get_transformed_position();
                global.stage.get_context().get_backend().get_default_seat().warp_pointer(640, 400);
                this._pointer.notify_absolute_motion(GLib.get_monotonic_time(), Math.floor(x + lock.width/2), Math.floor(y + lock.height/2));
                GLib.timeout_add(GLib.PRIORITY_DEFAULT, 100, () => {
                    this._pointer.notify_button(0, 1, Clutter.ButtonState.PRESSED);
                    this._pointer.notify_button(0, 1, Clutter.ButtonState.RELEASED);
                    return GLib.SOURCE_REMOVE;
                });
                GLib.timeout_add(GLib.PRIORITY_DEFAULT, 400, () => {
                    if (focused && global.display.focus_window === focused && this._state.pinned)
                        console.log('Deck click preserved focus');
                    return GLib.SOURCE_REMOVE;
                });
                return GLib.SOURCE_REMOVE;
            });
        }
"""))
assert js.read_text().count("sessionStub.activate") == 5
import sys
sys.path.insert(0,"tests")
from sample_profile import sample
config = sample()
config["globals"]["log_level"]="debug"
config["pinned_items"] = [{"id":"test_pin","scope":"global_pinned","label":"Test","action":{"type":"stack_op","op":"home"}}]
config["window_rules"].insert(0, {"match_title":"Deck Focus Test","root_panel":"wm_root"})
config["panels"]["wm_root"]["buttons"].append({
    "id":"workspace_test","label":"First","action":{"type":"wm_command","cmd":"focus_workspace","value":1}})
json.dump(config,open(os.environ["HOME"]+"/test.json","w"))
PYTEST
target/release/macro-deckd --headless --config "$HOME/test.json" &
daemon=$!
gnome-shell --wayland --wayland-display deck-test --headless --no-x11 --virtual-monitor 1280x800 --virtual-monitor 1024x768 > "$HOME/log" 2>&1 &
shell=$!
trap 'kill "$shell" "$daemon" 2>/dev/null || true; wait || true' EXIT
await_log() {
    for i in {1..55}; do
        if grep -q "$1" "$HOME/log"; then return; fi
        if ! kill -0 "$shell" 2>/dev/null; then break; fi
        sleep .1
    done
    grep -E "Deck|JS ERROR|extension.js|trackpad.js|contacts.js" "$HOME/log"
    exit 1
}
await_log 'Deck rendered default_root 220 1 grid'
target/release/macro-deckctl mock-focus test-app
await_log 'Deck rendered test_root'
target/release/macro-deckctl trigger-button primary_rail test_open
await_log 'Deck rendered test_tools 220 9'
await_log 'Deck groups 1 5'
await_log 'Deck inline Tools'
await_log 'Deck profile size matches'
sleep .6
WAYLAND_DISPLAY=deck-test zenity --info --title="Deck Focus Test" --text="Window for focus testing" &
app=$!
await_log 'Deck rendered wm_root'
await_log 'Deck click preserved focus'
target/release/macro-deckctl trigger-button primary_rail workspace_test
target/release/macro-deckctl state primary_rail | python3 -c 'import json,sys; assert "Deck Focus Test" in json.load(sys.stdin)["active_window"]["title"]'
target/release/macro-deckctl doctor | python3 -c 'import json,sys; assert json.load(sys.stdin)["daemon"]["bridge_connected"]'
target/release/macro-deckctl logs | python3 -c 'import json,sys; events=[json.loads(line)["event"] for line in sys.stdin]; assert {"ui":"connected"} in events and "navigation" in events'
await_log 'Deck editor opened'
await_log 'Deck editor restored'
sleep .6
set_output() {
    PYTHONPATH="$ext" /usr/bin/python -B - "$1" <<'PYTEST'
import profiles,settings,sys
outputs=settings.monitor_choices()
assert len(outputs)==2,outputs
secondary=next(policy for name,policy in outputs.items() if not name.endswith("Primary"))
policy={"selected":secondary, "missing":{"mode":"pinned_output","match":"missing"},
        "active":{"mode":"active_output"}, "primary":{"mode":"primary"}}[sys.argv[1]]
profiles.rpc("appearance",instance_id="primary_rail",output_policy=policy)
PYTEST
}
set_output selected
await_log 'Deck monitor selected'
await_log 'Deck fills secondary'
await_log 'Deck restored width'
set_output missing
await_log 'Deck monitor fallback'
set_output active
await_log 'Deck monitor followed'
set_output primary
await_log 'Deck monitor primary'
target/release/macro-deckctl select-profile primary_rail default_root
target/release/macro-deckctl trigger-button primary_rail gnome_open_system
for pair in power_off:PowerOff restart:Restart logout:Logout switch_user:SwitchUser suspend:Suspend; do
    target/release/macro-deckctl trigger-button primary_rail "gnome_${pair%:*}" --confirmed
    await_log "Deck session stub activate${pair#*:}"
done
target/release/macro-deckctl stack-op primary_rail home
# Only change the private GNOME session's keyfile backend.
[[ $GSETTINGS_BACKEND == keyfile && $XDG_CONFIG_HOME == "$HOME/config" ]]
deck_action() { target/release/macro-deckctl trigger-button primary_rail "gnome_$1"; }
check_pref() {
    for attempt in {1..30}; do
        if [[ $(gsettings get "org.gnome.desktop.a11y.$1" "$2") == "$3" ]]; then return; fi
        sleep .1
    done
    echo "Expected $1 $2 to be $3"
    exit 1
}
deck_action open_accessibility
gsettings set org.gnome.desktop.a11y.magnifier lens-mode true
gsettings set org.gnome.desktop.a11y.magnifier mag-factor 1.0
deck_action magnifying_lens
check_pref magnifier lens-mode true
check_pref applications screen-magnifier-enabled true
check_pref magnifier mag-factor 1.25
deck_action magnifying_lens
check_pref magnifier lens-mode false
check_pref applications screen-magnifier-enabled false
deck_action screen_keyboard
check_pref applications screen-keyboard-enabled true
await_log "Deck keyboard visible"
deck_action screen_keyboard
check_pref applications screen-keyboard-enabled false
deck_action screen_zoom_in
check_pref applications screen-magnifier-enabled true
check_pref magnifier mag-factor 1.25
deck_action screen_zoom_in
check_pref magnifier mag-factor 1.5
deck_action magnifying_lens
check_pref magnifier lens-mode true
check_pref applications screen-magnifier-enabled true
check_pref magnifier mag-factor 1.5
deck_action screen_zoom_out
check_pref magnifier mag-factor 1.25
deck_action screen_zoom_off
check_pref applications screen-magnifier-enabled false
deck_action high_contrast
check_pref interface high-contrast true
deck_action high_contrast
check_pref interface high-contrast false
deck_action reduced_motion
check_pref interface reduced-motion "'reduce'"
deck_action reduced_motion
check_pref interface reduced-motion "'no-preference'"
target/release/macro-deckctl stack-op primary_rail home
for style in compact detailed text grid; do
    PYTHONPATH="$ext" python3 -B -c "import profiles;profiles.rpc('appearance',view_mode='$style')"
    await_log "Deck rendered default_root 220 [0-9]* $style"
done
for edge in left right top bottom; do
    PYTHONPATH="$ext" python3 -B - "$edge" <<'PY'
import copy,sys,profiles
base=profiles.rpc("get_config")
cfg=copy.deepcopy(base)
cfg["globals"].update(global_view_mode="compact",global_button_size_px=48,button_size_px=56)
inst=cfg["instances"][0]
inst["placement"]["edge"]=sys.argv[1]
inst["trackpad"].update(enabled=True,position=sys.argv[1])
profiles.rpc("save_config",base=base,config=cfg)
PY
    await_log "Deck placed $edge"
    await_log "Deck aligned $edge"
done
await_log "Deck touch move"
await_log "Deck stable pointer"
await_log "Deck native pointer restored"
await_log "Deck pair scroll"
await_log "Deck pair zoom"
await_log "Deck chooser 5"
await_log "Deck help opened"
await_log "Deck tap clicked"
await_log "Deck double tap clicked once"
await_log "Deck hold copied without click"
await_log "Deck overview ready"
for expected in shown hidden; do
    target/release/macro-deckctl trigger-button primary_rail gnome_activities
    await_log "Deck overview $expected"
done
target/release/macro-deckctl trigger-button primary_rail gnome_switch_apps
sleep 1
target/release/macro-deckctl trigger-button primary_rail gnome_apps
gsettings set org.gnome.shell enabled-extensions "[]"
await_log "Deck disabled"
kill "$app"
grep 'Deck ' "$HOME/log"
if grep -E 'JS ERROR|JS WARNING|CRITICAL' "$HOME/log" | grep -v 'org.gnome.Shell.CalendarServer was not provided'; then exit 1; fi
