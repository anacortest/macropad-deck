import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Gestures} from './contacts.js';

// Touch hides Mutter's pointer, while the virtual mouse shows it again.
// Keep pointer focus for clicks and draw the current sprite once in Shell.
function stableCursor(seat) {
    const tracker = global.backend.get_cursor_tracker();
    const apps = new Gio.Settings({schema_id: 'org.gnome.desktop.a11y.applications'});
    const magnifier = 'screen-magnifier-enabled';
    let actor, positionId, imageId, zoomId, timer, inhibited = false;
    function move() {
        const [x, y] = global.get_pointer();
        actor.set_position(x, y);
    }
    function image() {
        const texture = tracker.get_sprite();
        actor.visible = !!texture;
        if (!texture)
            return;
        const [x, y] = tracker.get_hot();
        const scale = tracker.get_scale();
        actor.content = Clutter.TextureContent.new_from_texture(texture, null);
        actor.set_size(texture.get_width() * scale, texture.get_height() * scale);
        actor.set_translation(-x, -y, 0);
    }
    function stop() {
        if (!actor)
            return;
        if (timer)
            GLib.Source.remove(timer);
        if (positionId)
            tracker.disconnect(positionId);
        if (imageId)
            tracker.disconnect(imageId);
        if (zoomId)
            apps.disconnect(zoomId);
        timer = positionId = imageId = zoomId = 0;
        actor.destroy();
        actor = null;
        if (inhibited)
            tracker.uninhibit_cursor_visibility();
        inhibited = false;
        seat.uninhibit_unfocus();
    }
    function update(active) {
        if (!actor) {
            if (!active || apps.get_boolean(magnifier))
                return;
            actor = new Clutter.Actor({name: 'macro-deck-pointer', reactive: false});
            seat.inhibit_unfocus();
            Main.uiGroup.add_child(actor);
            image();
            if (!actor.visible)
                return stop();
            move();
            positionId = tracker.connect('position-invalidated', move);
            imageId = tracker.connect('cursor-changed', image);
            zoomId = apps.connect('changed::' + magnifier, stop);
            tracker.inhibit_cursor_visibility();
            inhibited = true;
        }
        // Bridge short gaps between strokes. Also recover from a missing touch-up.
        if (timer)
            GLib.Source.remove(timer);
        timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, active ? 3000 : 250, () => {
            timer = 0;
            stop();
            return GLib.SOURCE_REMOVE;
        });
    }
    return {update, stop};
}

export function trackpad(options, mock, swipe) {
    const area = new St.Widget({style_class: 'deck-pad', reactive: true, can_focus: false,
        accessible_name: 'Trackpad', clip_to_allocation: true});
    function schedule(delay, fn) {
        let source = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delay, () => {
            source = 0;
            try {
                fn();
            } catch (error) {
                cursor?.stop();
                gestures.cancel();
                Main.notify('Trackpad unavailable', error.message);
            }
            return GLib.SOURCE_REMOVE;
        });
        return () => {
            if (source)
                GLib.Source.remove(source);
            source = 0;
        };
    }
    const gestures = new Gestures(options, schedule, dispatch);
    const seat = global.stage.get_context().get_backend().get_default_seat();
    const cursor = !mock && options.stable_cursor !== false ? stableCursor(seat) : null;
    let cancelSecondClick;
    area.connect('destroy', () => {
        cursor?.stop();
        gestures.cancel();
        cancelSecondClick?.();
    });
    let pointer, keyboard;
    const hint = new St.Label({text: mock ? 'Trackpad · Mock' : 'Trackpad · Touch', style_class: 'deck-caption'});
    hint.set_position(8, 6);
    area.add_child(hint);
    const colors = ['#89b4ff', '#94edca', '#ffc87c', '#ea95d1'];
    function trail(event, id) {
        if (!options.trail)
            return;
        const [x, y] = event.get_coords();
        const [ox, oy] = area.get_transformed_position();
        const dot = new St.Widget({width: 10, height: 10,
            style: 'border-radius: 5px; background-color: ' + colors[Math.abs(id) % colors.length] + ';'});
        dot.set_position(x - ox - 5, y - oy - 5);
        area.add_child(dot);
        dot.ease({opacity: 0, duration: 460, onComplete: () => dot.destroy()});
    }
    const clicks = new Map([['left_click', 1], ['double_click', 1], ['middle_click', 2], ['right_click', 3]]);
    const shortcuts = new Map([['copy', 46], ['paste', 47], ['cut', 45], ['select_all', 30], ['undo', 44]]);
    function click(button) {
        const [x, y] = global.get_pointer();
        const [ox, oy] = area.get_transformed_position();
        if (x >= ox && x < ox + area.width && y >= oy && y < oy + area.height) {
            hint.text = 'Move pointer off pad';
            return false;
        }
        const now = GLib.get_monotonic_time();
        pointer.notify_button(now, button, Clutter.ButtonState.PRESSED);
        pointer.notify_button(now + 1, button, Clutter.ButtonState.RELEASED);
        return true;
    }
    function dispatch(action) {
        if (!action || action.kind === 'none')
            return;
        const {kind, dx, dy, delta, direction} = action;
        hint.text = (mock ? 'Mock · ' : '') + (direction ?? kind).replaceAll('_', ' ');
        if (mock)
            return;
        if (kind === 'swipe')
            return swipe(direction);
        pointer ??= seat.create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
        const now = GLib.get_monotonic_time();
        if (kind === 'move') {
            pointer.notify_relative_motion(now, dx, dy);
        } else if (clicks.has(kind)) {
            if (click(clicks.get(kind)) && kind === 'double_click') {
                cancelSecondClick?.();
                cancelSecondClick = schedule(65, () => click(1));
            }
        } else if (shortcuts.has(kind)) {
            keyboard ??= seat.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
            const key = shortcuts.get(kind);
            keyboard.notify_key(now, 29, Clutter.KeyState.PRESSED);
            try {
                keyboard.notify_key(now + 1, key, Clutter.KeyState.PRESSED);
                keyboard.notify_key(now + 2, key, Clutter.KeyState.RELEASED);
            } finally {
                keyboard.notify_key(now + 3, 29, Clutter.KeyState.RELEASED);
            }
        } else {
            const D = Clutter.ScrollDirection;
            const dir = kind === 'horizontal' ? (delta > 0 ? D.RIGHT : D.LEFT) : (delta > 0 ? D.UP : D.DOWN);
            const zoom = kind === 'zoom';
            if (zoom) {
                keyboard ??= seat.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
                keyboard.notify_key(now, 29, Clutter.KeyState.PRESSED);
            }
            try {
                pointer.notify_discrete_scroll(now + 1, dir, Clutter.ScrollSource.WHEEL);
            } finally {
                if (zoom)
                    keyboard.notify_key(now + 2, 29, Clutter.KeyState.RELEASED);
            }
        }
    }
    const phases = new Map([[Clutter.EventType.TOUCH_BEGIN, 'begin'],
        [Clutter.EventType.TOUCH_UPDATE, 'move'], [Clutter.EventType.TOUCH_END, 'end'],
        [Clutter.EventType.TOUCH_CANCEL, 'cancel']]);
    area.connect('touch-event', (_actor, event) => {
        const id = event.get_event_sequence().get_slot();
        const phase = phases.get(event.type());
        if (phase === 'move' || phase === 'begin')
            trail(event, id);
        try {
            gestures.update(phase, id, ...event.get_coords(), event.get_time());
            if (phase === 'cancel')
                cursor?.stop();
            else
                cursor?.update(gestures.contacts.points.size > 0);
        } catch (error) {
            cursor?.stop();
            gestures.cancel();
            Main.notify('Trackpad unavailable', error.message);
        }
        return Clutter.EVENT_STOP;
    });
    area.connect('motion-event', (_actor, event) => {
        if (gestures.contacts.points.size === 0)
            trail(event, 0);
        return Clutter.EVENT_PROPAGATE;
    });
    return area;
}
