// SPDX-License-Identifier: GPL-3.0-or-later
import Clutter from 'gi://Clutter';
import * as SystemActions from 'resource:///org/gnome/shell/misc/systemActions.js';
import * as AltTab from 'resource:///org/gnome/shell/ui/altTab.js';
import * as Screenshot from 'resource:///org/gnome/shell/ui/screenshot.js';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {trackpad} from './trackpad.js';
import {Channel} from './client.js';

const EDITOR_ID = 'org.local.MacroDeck.Settings';

function output(index) {
    const logical = global.backend.get_monitor_manager().get_logical_monitors()
        .find(m => m.get_number() === index);
    return logical?.get_monitors()[0]?.get_connector() ?? '';
}

function connectedOutputs() {
    const outputs = [];
    for (const logical of global.backend.get_monitor_manager().get_logical_monitors()) {
        for (const monitor of logical.get_monitors()) {
            const connector = monitor.get_connector();
            const serial = monitor.get_serial();
            const policy = {mode: 'pinned_output', match: connector, fallback: ['primary', 'any']};
            if (serial && !['unknown', '0', '0x00000000'].includes(serial.toLowerCase())) {
                const identity = [monitor.get_vendor(), monitor.get_product(), serial].join('\n');
                policy.fingerprint = GLib.compute_checksum_for_string(GLib.ChecksumType.SHA256, identity, -1);
            }
            outputs.push({index: logical.get_number(), name: monitor.get_display_name(), policy});
        }
    }
    return outputs;
}

function pinnedOutput(outputs, policy) {
    if (!policy || policy.mode === 'primary' || policy.mode === 'active_output')
        return null;
    const matches = outputs.filter(o => policy.fingerprint && o.policy.fingerprint === policy.fingerprint);
    if (matches.length === 1)
        return matches[0];
    return outputs.find(o => o.policy.match === policy.match);
}

// Read GNOME's current preferences at activation so changes in Settings are respected.
function accessibilitySettings() {
    const apps = new Gio.Settings({schema_id: 'org.gnome.desktop.a11y.applications'});
    const ui = new Gio.Settings({schema_id: 'org.gnome.desktop.a11y.interface'});
    const zoom = new Gio.Settings({schema_id: 'org.gnome.desktop.a11y.magnifier'});
    const toggles = new Map([
        ['magnifying_lens', [zoom, 'lens-mode', true, false, apps]],
        ['screen_keyboard', [apps, 'screen-keyboard-enabled']],
        ['high_contrast', [ui, 'high-contrast']],
        ['reduced_motion', [ui, 'reduced-motion', 'reduce', 'no-preference']],
    ]);
    const magnifier = 'screen-magnifier-enabled';
    function set(settings, key, value) {
        if (!settings.set_boolean(key, value))
            throw new Error('GNOME could not change ' + key);
    }
    function activate(cmd) {
        if (cmd === 'magnifying_lens') {
            const enable = !(apps.get_boolean(magnifier) && zoom.get_boolean('lens-mode'));
            if (enable && zoom.get_double('mag-factor') <= 1 && !zoom.set_double('mag-factor', 1.25))
                throw new Error('GNOME could not change the magnification level');
            set(zoom, 'lens-mode', enable);
            set(apps, magnifier, enable);
            return;
        }
        if (toggles.has(cmd)) {
            const [settings, key, on = true, off = false] = toggles.get(cmd);
            const enabled = settings.get_value(key).unpack() !== on;
            if (typeof on === 'string') {
                if (!settings.set_string(key, enabled ? on : off))
                    throw new Error('GNOME could not change ' + key);
            } else {
                set(settings, key, enabled);
            }
            if (cmd === 'screen_keyboard') {
                if (enabled)
                    Main.keyboard.open(Main.layoutManager.focusIndex);
                else
                    Main.keyboard.close();
            }
            return;
        }
        const active = apps.get_boolean(magnifier);
        const factor = active ? zoom.get_double('mag-factor') : 1;
        const next = Math.min(32, factor + (cmd === 'screen_zoom_in' ? 0.25 : -0.25));
        if (cmd === 'screen_zoom_off' || next <= 1) {
            if (active)
                set(apps, magnifier, false);
            return;
        }
        if (!zoom.set_double('mag-factor', next))
            throw new Error('GNOME could not change the magnification level');
        if (!active)
            set(apps, magnifier, true);
    }
    return {toggles, activate};
}

function windowCommand({cmd, value}, accessibility) {
    const win = global.display.focus_window;
    const manager = global.workspace_manager;
    const now = global.get_current_time();
    const windows = () => global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null);
    switch (cmd) {
    case 'magnifying_lens':
    case 'screen_keyboard':
    case 'high_contrast':
    case 'reduced_motion':
    case 'screen_zoom_in':
    case 'screen_zoom_out':
    case 'screen_zoom_off':
        return accessibility.activate(cmd);
    case 'switch_apps': {
        const popup = new AltTab.AppSwitcherPopup();
        if (!popup.show(false, 'switch-applications', 0))
            popup.destroy();
        return;
    }
    case 'previous_app': {
        const tracker = Shell.WindowTracker.get_default();
        const previous = windows().find(w => !win || tracker.get_window_app(w) !== tracker.get_window_app(win));
        if (!previous)
            throw new Error('No previous application');
        return Main.activateWindow(previous);
    }
    case 'apps': return Main.overview.showApps();
    case 'overview': return Main.overview.toggle();
    case 'show_desktop':
        for (const w of windows().filter(w => w.showing_on_its_workspace() && w.located_on_workspace(manager.get_active_workspace())))
            w.minimize();
        return;
    case 'settings': return Shell.AppSystem.get_default().lookup_app('org.gnome.Settings.desktop').activate();
    case 'quick_settings': return Main.panel.statusArea.quickSettings.menu.toggle();
    case 'notifications': return Main.panel.statusArea.dateMenu.menu.toggle();
    case 'power_off': return SystemActions.getDefault().activatePowerOff();
    case 'restart': return SystemActions.getDefault().activateRestart();
    case 'logout': return SystemActions.getDefault().activateLogout();
    case 'switch_user': return SystemActions.getDefault().activateSwitchUser();
    case 'suspend': return SystemActions.getDefault().activateSuspend();
    case 'lock_screen': return Main.screenShield.lock(true);
    case 'record':
        if (Main.screenshotUI.screencast_in_progress)
            return Main.screenshotUI.stopScreencast();
        return Screenshot.showScreenRecordingUI();
    case 'area':
    case 'screenshot':
        return Main.screenshotUI.open().then(() => {
            if (cmd === 'area')
                Main.screenshotUI._selectionButton.checked = true;
            else
                Main.screenshotUI._screenButton.checked = true;
        });
    }
    if (['workspace_rel', 'focus_workspace', 'move_relative', 'move_window_to_workspace'].includes(cmd)) {
        const relative = cmd === 'workspace_rel' || cmd === 'move_relative';
        const index = relative ? manager.get_active_workspace_index() + value : value - 1;
        if (!Number.isInteger(index) || index < 0 || index >= manager.n_workspaces)
            throw new Error('Workspace unavailable');
        const workspace = manager.get_workspace_by_index(index);
        if (!cmd.startsWith('move_'))
            return workspace.activate(now);
        if (!win)
            throw new Error('No focused window');
        return win.change_workspace(workspace);
    }
    if (!win)
        throw new Error('No focused window');
    switch (cmd) {
    case 'toggle_float': return win.is_maximized() ? win.unmaximize() : win.maximize();
    case 'maximize': return win.maximize();
    case 'restore':
        if (win.is_fullscreen())
            win.unmake_fullscreen();
        return win.unmaximize();
    case 'minimize': return win.minimize();
    case 'fullscreen': return win.is_fullscreen() ? win.unmake_fullscreen() : win.make_fullscreen();
    case 'above': return win.is_above() ? win.unmake_above() : win.make_above();
    case 'tile_left':
    case 'tile_right': {
        const area = win.get_work_area_for_monitor(win.get_monitor());
        const half = Math.floor(area.width / 2);
        win.unmaximize();
        return win.move_resize_frame(true, area.x + (cmd === 'tile_right' ? half : 0), area.y, half, area.height);
    }
    case 'monitor_rel': {
        const count = Main.layoutManager.monitors.length;
        if (count < 2 || ![-1, 1].includes(value))
            throw new Error('Another monitor is required');
        return win.move_to_monitor((win.get_monitor() + value + count) % count);
    }
    case 'close_window': return win.delete(now);
    default: throw new Error('Unsupported GNOME command: ' + cmd);
    }
}
export default class MacroDeck extends Extension {
    enable() {
        this._accessibility = accessibilitySettings();
        this._delay = 250;
        this._bindings = new Map();
        this._signals = [];
        this._listen(global.display, 'notify::focus-window', () => this._focus());
        this._listen(global.display, 'accelerator-activated', (_d, id) => this._bindings.get(id)?.());
        this._listen(global.display, 'window-entered-monitor', (_display, _index, win) => {
            if (win === this._window)
                this._focus();
        });
        this._listen(Main.layoutManager, 'monitors-changed', () => {
            if (this._hotplug)
                GLib.Source.remove(this._hotplug);
            const delay = Math.max(300, Math.min(500, this._state?.hotplug_debounce_ms ?? 400));
            this._hotplug = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delay, () => {
                this._hotplug = 0;
                this._focus();
                if (this._state)
                    this._render();
                return GLib.SOURCE_REMOVE;
            });
        });
        this._connect();
    }

    _listen(object, signal, callback) {
        this._signals.push([object, object.connect(signal, callback)]);
    }

    _connect() {
        const session = {ui: new Channel(), bridge: new Channel()};
        this._session = session;
        for (const task of [this._watch(session), this._bridge(session)])
            task.catch(() => {
                if (session === this._session && this._instance)
                    console.warn('Macro Deck connection ended');
                this._disconnect(session);
            });
    }

    async _watch(session) {
        const ui = session.ui;
        await ui.open();
        await ui.send({cmd: 'status'});
        const {result} = await ui.read();
        if (session !== this._session)
            return;
        this._instance = result.primary;
        this._mock = result.mock;
        this._log('connected');
        await ui.send({cmd: 'subscribe', instance_id: this._instance});
        this._focus();
        while (session === this._session) {
            const msg = await ui.read();
            if (session !== this._session)
                return;
            if (msg.event === 'state_update') {
                this._delay = 250;
                this._state = msg;
                try {
                    this._render();
                } catch (error) {
                    console.error('Macro Deck render failed');
                    await ui.send({cmd: 'ui_event', event: 'render_failed'});
                    throw error;
                }
            } else if (msg.error) {
                if (!this._state || msg.id === null)
                    throw new Error(msg.error.message);
                Main.notify('Macro Deck', msg.error.message);
            }
        }
    }

    async _bridge(session) {
        const channel = session.bridge;
        await channel.open();
        await channel.send({cmd: 'gnome_bridge'});
        while (session === this._session) {
            const msg = await channel.read();
            if (session !== this._session || msg.event !== 'wm_command')
                continue;
            const reply = {id: msg.id};
            try {
                await windowCommand(msg.action, this._accessibility);
                reply.result = 'ok';
            } catch (error) {
                this._log('window_command_failed');
                reply.error = error.message;
            }
            await channel.send(reply);
        }
    }

    _disconnect(session) {
        if (session !== this._session)
            return;
        this._reset();
        this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, this._delay, () => {
            this._timer = 0;
            this._connect();
            return GLib.SOURCE_REMOVE;
        });
        this._delay = Math.min(8000, this._delay * 2);
    }

    _log(event) {
        this._send('ui_event', {event});
    }

    _send(cmd, args = {}) {
        const session = this._session;
        if (session && this._instance)
            session.ui.send({cmd, instance_id: this._instance, ...args})
                .catch(() => this._disconnect(session));
    }

    _focus() {
        if (this._window)
            this._window.disconnect(this._titleSignal);
        this._window = global.display.focus_window;
        const win = this._window;
        if (!win) {
            this._send('focus_window', {app_id: ''});
            return;
        }
        let executable = '';
        try {
            executable = GLib.path_get_basename(GLib.file_read_link('/proc/' + win.get_pid() + '/exe'));
        } catch { /* Sandboxed or short-lived client. */ }
        const report = () => this._send('focus_window', {
            desktop_id: Shell.WindowTracker.get_default().get_window_app(win)?.get_id() ?? '',
            gtk_id: win.get_gtk_application_id() ?? '', executable,
            app_id: win.get_wm_class() || win.get_gtk_application_id() || '',
            title: win.get_title() ?? '', output: output(win.get_monitor()),
        });
        this._titleSignal = win.connect('notify::title', report);
        report();
        this._position();
    }

    _monitor() {
        const layout = Main.layoutManager;
        const policy = this._state.output_policy;
        const index = policy?.mode === 'active_output'
            ? this._window?.get_monitor()
            : pinnedOutput(connectedOutputs(), policy)?.index;
        const fallback = policy?.fallback?.[0] === 'any' ? layout.monitors[0] : layout.primaryMonitor;
        return layout.monitors.find(m => m.index === index) ?? fallback ?? layout.monitors[0];
    }

    _position() {
        if (!this._rail)
            return;
        const layout = Main.layoutManager;
        const monitor = this._monitor();
        if (!monitor)
            return;
        if (this._fullscreen !== this._isFullscreen(monitor))
            return this._render();
        const place = this._state.placement;
        const edge = place?.edge ?? 'right';
        const flat = ['top', 'bottom'].includes(edge);
        const top = monitor === layout.primaryMonitor ? Main.panel.height : 0;
        const width = flat || this._fullscreen ? monitor.width : Math.min(monitor.width, Math.max(180, place?.width_px || 220));
        const height = Math.min(monitor.height - top, flat && !this._fullscreen ? Math.max(190, place?.height_px || 260) : monitor.height);
        this._rail.set_position(monitor.x + (edge === 'right' ? monitor.width - width : 0),
            monitor.y + (edge === 'bottom' ? monitor.height - height : top));
        this._rail.set_size(width, height);
        this._flat = flat;
        this._globalWidth = flat ? Math.min(300, Math.floor(width * 0.26)) : width - 20;
        this._globalPanel.width = this._globalWidth;
        this._profileWidth = width - 32 - (flat ? this._globalWidth + 18 : 0);
        this._usableHeight = Math.max(50, height - (flat ? 62 : 112));
        this._usableWidth = this._profileWidth;
        if (this._pad) {
            const size = this._state.trackpad.size_px ?? 140;
            if (this._padBeside) {
                this._pad.width = Math.min(size, Math.floor(this._usableWidth * 0.48));
                this._usableWidth -= this._pad.width + 6;
                if (flat)
                    this._profileWidth = this._usableWidth;
            }
        }
        this._profileSide = this._metrics(this._usableWidth, 'grid', this._state.button_size_px).side;
        if (this._profileStrip.visible)
            this._usableHeight = Math.max(50, this._usableHeight - this._profileSide - 16);
        this._globalLimit = Math.max(48, Math.floor(flat ? height - 78 : height * 0.28));
    }

    _bind(key, callback) {
        const id = global.display.grab_accelerator(key, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT);
        if (!id) {
            this._log('binding_conflict');
            return;
        }
        Main.wm.allowKeybinding(Meta.external_binding_name_for_action(id), Shell.ActionMode.NORMAL);
        this._bindings.set(id, callback);
    }

    _clearBindings() {
        for (const id of this._bindings.keys()) {
            Main.wm.allowKeybinding(Meta.external_binding_name_for_action(id), Shell.ActionMode.NONE);
            global.display.ungrab_accelerator(id);
        }
        this._bindings.clear();
    }

    _keys() {
        this._clearBindings();
        this._bind('<Super><Shift>m', () => {
            this._quick = this._help = false;
            this._chooser = false;
            this._grid = !this._grid;
            this._log(this._grid ? 'grid_enter' : 'grid_exit');
            this._render();
        });
        if (this._chooser || this._help) {
            this._bind('Escape', () => { this._chooser = this._help = false; this._render(); });
            return;
        }
        if (!this._grid)
            return;
        this._bind('Escape', () => { this._grid = false; this._log('grid_exit'); this._render(); });
        this._bind('BackSpace', () => this._send('stack_op', {op: 'pop'}));
        for (const item of [...this._state.panel.buttons, ...this._state.pinned_items, ...(this._state.toolbar ?? [])]) {
            const key = item.key ?? item.key_hint;
            if (key)
                this._bind(key.replace(/(Ctrl|Alt|Shift|Super)\+/gi, '<$1>'), () => this._trigger(item));
        }
    }

    _trigger(item) {
        this._log('button');
        const confirmed = this._armed === item.id && GLib.get_monotonic_time() < this._until;
        if (item.safe_lock && !confirmed) {
            this._log('confirmation');
            this._armed = item.id;
            this._until = GLib.get_monotonic_time() + 600000;
            Main.notify('Macro Deck', 'Press again to confirm ' + item.label);
            return;
        }
        this._armed = null;
        this._send('trigger_button', {button_id: item.id, confirmed});
    }

    _icon(item, size) {
        const name = item.icon || (item.action?.type === 'select_profile'
            ? this._state.profiles.find(p => p.id === item.action.profile)?.icon || 'folder-symbolic' : '');
        if (name.startsWith('emoji:') || /[^\x00-\x7f]/.test(name) && !name.includes('/'))
            return new St.Label({text: name.replace(/^emoji:/, ''), style: 'font-size: ' + size + 'px;'});
        if (name.startsWith('/') && /\.(svg|png)$/i.test(name) && GLib.file_test(name, GLib.FileTest.IS_REGULAR))
            return new St.Icon({gicon: new Gio.FileIcon({file: Gio.File.new_for_path(name)}), icon_size: size});
        const desktop = item.action?.desktop_id ?? name.replace(/^desktop:/, '');
        if ((!name || name.startsWith('desktop:')) && desktop) {
            const app = Shell.AppSystem.get_default().lookup_app(desktop);
            if (app)
                return app.create_icon_texture(size);
            if (name.startsWith('desktop:'))
                return new St.Icon({icon_name: 'application-x-executable-symbolic', icon_size: size});
        }
        const fallback = {stack_op: 'folder-symbolic', exec: 'utilities-terminal-symbolic',
            launch_app: 'application-x-executable-symbolic', shortcut: 'input-keyboard-symbolic',
            gesture: 'input-touchpad-symbolic', sequence: 'media-playlist-consecutive-symbolic'};
        return new St.Icon({icon_name: name || fallback[item.action?.type] || 'system-run-symbolic',
            fallback_icon_name: 'image-missing-symbolic', icon_size: size});
    }

    _button(parent, item, callback, mode = 'text', side = 0, active = false) {
        const shortcut = item.action?.combo;
        const key = item.key || item.key_hint;
        const info = [item.label, item.description, shortcut, key ? '[' + key + ']' : null]
            .filter(Boolean).join(' · ');
        const button = new St.Button({can_focus: false, x_expand: !side, accessible_name: info,
            style_class: 'deck-button' + (active ? ' deck-active' : '') + (side ? ' deck-square' : '')});
        const box = new St.BoxLayout({orientation: mode === 'compact' ? Clutter.Orientation.VERTICAL :
            Clutter.Orientation.HORIZONTAL, style_class: 'deck-face'});
        const hint = this._grid && key ? '[' + key + ']' : '';
        if (mode !== 'text' && !(hint && mode === 'grid' && (side < 54 || hint.length > 4)))
            box.add_child(this._icon(item, side ? Math.max(14, Math.min(34, side * 0.43)) : 22));
        if (mode !== 'grid' || hint) {
            const label = new St.Label({text: mode === 'grid' ? hint :
                [hint, item.label, mode === 'detailed' ? item.description : ''].filter(Boolean).join(' '),
            style_class: mode === 'compact' ? 'deck-caption' : ''});
            if (mode === 'detailed') {
                label.clutter_text.line_wrap = true;
                label.clutter_text.ellipsize = 0;
            }
            box.add_child(label);
        }
        if (side)
            button.set_size(side, side);
        button.set_child(box);
        const toggle = item.action?.type === 'wm_command' && this._accessibility.toggles.get(item.action.cmd);
        if (toggle && !this._mock) {
            const [settings, pref, on = true, , magnifierApps] = toggle;
            const update = () => {
                if (settings.get_value(pref).unpack() === on &&
                    (!magnifierApps || magnifierApps.get_boolean('screen-magnifier-enabled')))
                    button.add_style_class_name('deck-active');
                else
                    button.remove_style_class_name('deck-active');
            };
            const id = settings.connect('changed::' + pref, update);
            const zoomId = magnifierApps?.connect('changed::screen-magnifier-enabled', update);
            button.connect('destroy', () => {
                settings.disconnect(id);
                if (zoomId)
                    magnifierApps.disconnect(zoomId);
            });
            update();
        }
        button.connect('clicked', callback);
        button.connect('notify::hover', () => {
            this._hideTip();
            if (!button.hover)
                return;
            this._tipDelay = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 450, () => {
                this._tipDelay = 0;
                const tip = new St.Label({text: info, style_class: 'deck-tip'});
                this._tip = tip;
                Main.layoutManager.addTopChrome(tip);
                const [x, y] = button.get_transformed_position();
                const monitor = Main.layoutManager.findMonitorForActor(button);
                const width = tip.get_preferred_width(-1)[1];
                tip.set_position(Math.max(monitor.x, Math.min(x, monitor.x + monitor.width - width)),
                    Math.max(monitor.y, y - 38));
                return GLib.SOURCE_REMOVE;
            });
        });
        parent.add_child(button);
        return button;
    }

    _hideTip() {
        if (this._tipDelay)
            GLib.Source.remove(this._tipDelay);
        this._tipDelay = 0;
        this._tip?.destroy();
        this._tip = null;
    }

    _metrics(width, mode, size, global = false) {
        const square = mode === 'grid' || mode === 'compact';
        const fit = side => Math.max(1, Math.floor((width + 6) / (side + 6)));
        if (!square)
            return {columns: fit(mode === 'detailed' ? 270 : 140), side: 0};
        if (size)
            return {columns: fit(size), side: Math.min(width, size)};
        if (this._fullscreen && !global && !this._flat) {
            const place = this._state.placement;
            const restored = Math.min(width, (place?.width_px || 220) - 32);
            const columns = Math.min(place?.columns ?? 2, Math.max(1, Math.floor((restored + 6) / 48)));
            const side = Math.min(128, Math.floor((restored + 6) / columns) - 6);
            return {columns: fit(side), side};
        }
        const columns = global || this._flat ? fit(global ? 44 : 68) :
            Math.min(fit(42), this._state.placement?.columns ?? 2);
        return {columns, side: Math.floor((width + 6) / columns) - 6};
    }

    _tiles(parent, items, mode, metrics, expanded = null, insert = null) {
        const {columns, side} = metrics;
        for (let i = 0; i < items.length; i += columns) {
            const row = new St.BoxLayout({style_class: 'deck-row'});
            parent.add_child(row);
            const group = items.slice(i, i + columns);
            for (const item of group) {
                const active = item.id === expanded ||
                    this._state.active_modifiers.includes(item.action?.modifier) ||
                    (item.action.type === 'select_profile' && item.action.profile === this._state.stack[0]);
                this._button(row, item, () => this._trigger(item), mode, side, active);
            }
            if (insert && group.some(item => item.id === expanded))
                insert();
        }
    }

    _panelTiles(mode, changed) {
        const panels = [...(this._state.inline_parents ?? []), this._state.panel];
        const render = (parent, level) => {
            const panel = panels[level];
            const width = Math.max(36, this._usableWidth - Math.min(2, level) * 14);
            const metrics = this._metrics(width, mode, this._state.button_size_px);
            this._tiles(parent, panel.buttons, mode, metrics, panel.expanded, () => {
                const child = panels[level + 1];
                const block = new St.BoxLayout({orientation: Clutter.Orientation.VERTICAL,
                    style_class: level < 2 ? 'deck-inline' : 'deck-content'});
                parent.add_child(block);
                const label = new St.Label({text: child.title, style_class: 'deck-branch'});
                block.add_child(label);
                render(block, level + 1);
                if (changed && level + 2 === panels.length) {
                    const handler = label.connect('notify::allocation', () => {
                        label.disconnect(handler);
                        const adjustment = this._scroll.vadjustment;
                        const y = label.get_transformed_position()[1] - this._content.get_transformed_position()[1];
                        if (y < adjustment.value || y + 72 > adjustment.value + adjustment.page_size)
                            adjustment.value = Math.max(0, y - 36);
                    });
                }
            });
        };
        render(this._content, 0);
    }

    _globalTiles(items) {
        const mode = this._state.global_view_mode ?? 'grid';
        const metrics = this._metrics(this._globalWidth - 10, mode, this._state.global_button_size_px ?? 44, true);
        const key = JSON.stringify([items, mode, metrics, this._grid, this._state.active_modifiers, this._state.stack[0]]);
        if (key !== this._globalKey) {
            this._globalKey = key;
            this._globalItems.destroy_all_children();
            this._tiles(this._globalItems, items, mode, metrics);
        }
        this._globalStrip.visible = items.length > 0;
        const natural = this._globalItems.get_preferred_height(this._globalWidth - 10)[1];
        const height = items.length ? Math.min(this._globalLimit, natural) : 0;
        this._globalStrip.height = height;
        if (!this._flat)
            this._usableHeight -= height + 6;
        if (this._pad && !this._padBeside)
            this._pad.height = Math.min(this._state.trackpad.size_px ?? 140, Math.floor(this._usableHeight * 0.48));
    }

    _shortcutStrip() {
        const strip = new St.ScrollView({x_expand: true, can_focus: false, style_class: 'deck-strip',
            hscrollbar_policy: St.PolicyType.AUTOMATIC, vscrollbar_policy: St.PolicyType.NEVER});
        strip.set_child(new St.BoxLayout({style_class: 'deck-row'}));
        this._profilePanel.add_child(strip);
        return strip;
    }

    _shortcuts(strip, items) {
        const row = strip.get_child();
        row.destroy_all_children();
        strip.visible = items.length > 0;
        const size = this._profileSide;
        for (const item of items) {
            const chosen = item.action.type === 'select_profile' && item.action.profile === this._state.stack[0];
            this._button(row, item, () => this._trigger(item), 'grid', size, chosen);
        }
    }

    _showHelp() {
        const section = (title, text) => {
            this._content.add_child(new St.Label({text: title, style_class: 'deck-heading'}));
            const label = new St.Label({text, style_class: 'deck-help'});
            label.clutter_text.line_wrap = true;
            label.clutter_text.ellipsize = 0;
            this._content.add_child(label);
        };
        section(this._mock ? 'Mock mode' : 'Real mode', this._mock
            ? 'Actions are simulated. Settings and pins are saved.'
            : 'Commands run immediately. Shortcuts go to the focused window, even with a locked profile.');
        section('Shortcuts', 'Global tools have their own section. Profile tools follow the title and lock. Hover over a button for its name and keys. Press a guarded action twice within 600 ms.');
        section('Monitor', 'Settings → Monitor moves the dock immediately. Choose a display, Primary monitor or Follow focused window. A disconnected display is remembered.');
        section('Profiles', 'Click the title to choose a profile. Automatic follows the focused app. Home opens the root. Back goes up one level.');
        section('Submenus', 'Inline menus expand below their row. Press the highlighted button again or use a control outside the submenu to collapse it. Choose page or inline in Appearance.');
        section('Accessibility', 'GNOME → Accessibility controls the on-screen keyboard, contrast, motion and desktop magnifier. Magnifying Lens turns pointer-following zoom on or off. Normal size turns it off. Highlighted toggles are on.');
        section('Power and session', 'Open GNOME → System. Press a session button twice within 600 ms to confirm. GNOME may ask for confirmation or restrict an action.');
        section('Application profiles', 'Install optional profiles in the editor under Exchange. Choose Automatic to follow the focused application.');
        section('Trackpad', 'Slide to move the pointer. To reduce blinking, enable Stabilize cursor under Appearance → Trackpad. Tap where your finger rests to click at the pointer. Set tap, double-tap, hold, speed and acceleration in Appearance. Use two fingers to scroll or pinch and three to swipe.');
        section('Secondary display', 'Use the toolbar arrow to fill the display. Restore returns to the saved dock size.');
        section('Customize', 'Settings → Open editor → Global or Profiles edits shortcuts. Appearance controls the dock, trackpad and trail.');
        section('Keyboard', 'Super+Shift+M shows key hints. Backspace goes back. Escape closes Help or exits keyboard mode.');
        this._button(this._content, {label: 'Close help'}, () => { this._help = false; this._render(); });
    }

    _openEditor() {
        // Wayland may leave a newly launched or reactivated GTK window in the background.
        // Only this explicit launcher should transfer focus away from the target app.
        const existing = global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null)
            .find(win => win.get_gtk_application_id() === EDITOR_ID);
        if (existing) {
            Main.activateWindow(existing);
            return;
        }
        if (this._editorMap)
            return;
        try {
            const child = Gio.Subprocess.new(['/usr/bin/python3', '-B', this.path + '/settings.py'],
                Gio.SubprocessFlags.NONE);
            const pid = Number(child.get_identifier());
            this._editorMap = global.window_manager.connect('map', (_wm, actor) => {
                const win = actor.meta_window;
                if (win.get_pid() !== pid && win.get_gtk_application_id() !== EDITOR_ID)
                    return;
                this._stopEditorWatch();
                Main.activateWindow(win);
            });
            this._editorTimeout = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 8, () => {
                this._editorTimeout = 0;
                this._stopEditorWatch();
                Main.notify('Macro Deck', 'Editor did not open. Check the user journal for settings.py errors.');
                return GLib.SOURCE_REMOVE;
            });
        } catch (error) {
            this._stopEditorWatch();
            Main.notify('Macro Deck', error.message);
        }
    }

    _stopEditorWatch() {
        if (this._editorMap)
            global.window_manager.disconnect(this._editorMap);
        if (this._editorTimeout)
            GLib.Source.remove(this._editorTimeout);
        this._editorMap = this._editorTimeout = 0;
    }

    _quickSettings() {
        const add = (label, fn, active = false) => this._button(this._content, {label}, fn, 'text', 0, active);
        add('Open editor…', () => this._openEditor());
        const policy = this._state.output_policy;
        const outputs = connectedOutputs();
        const selected = pinnedOutput(outputs, policy);
        const choose = outputPolicy => this._send('appearance', {output_policy: outputPolicy});
        const heading = text => this._content.add_child(new St.Label({text, style_class: 'deck-heading'}));
        heading('Monitor');
        add('Primary monitor', () => choose({mode: 'primary'}),
            policy?.mode === 'primary' || (!policy?.match && policy?.mode !== 'active_output'));
        add('Follow focused window', () => choose({mode: 'active_output'}), policy?.mode === 'active_output');
        for (const device of outputs) {
            const label = [device.name, device.policy.match].filter(Boolean).join(' · ');
            this._button(this._content, {label, icon: 'video-display-symbolic'},
                () => choose(device.policy), 'detailed', 0, selected === device);
        }
        if (!selected && policy?.mode === 'pinned_output')
            heading(policy.match + ' disconnected');
        heading('Appearance');
        for (const mode of ['grid', 'compact', 'detailed', 'text'])
            add(mode[0].toUpperCase() + mode.slice(1), () => this._send('appearance', {view_mode: mode}),
                this._state.view_mode === mode);
        add(this._state.show_icons ? 'Hide icons' : 'Show icons', () =>
            this._send('appearance', {show_icons: !this._state.show_icons}));
        const select = profile => {
            this._quick = false;
            this._send('select_profile', {profile});
        };
        add('Automatic profile', () => select('@auto'), !this._state.pinned);
        for (const profile of this._state.profiles)
            add('Lock · ' + profile.title, () => select(profile.id),
                this._state.pinned && this._state.stack[0] === profile.id);
    }

    _isFullscreen(monitor) {
        return !!this._state.placement?.fullscreen && !!monitor && monitor !== Main.layoutManager.primaryMonitor &&
            Main.layoutManager.monitors.length > 1;
    }

    _render() {
        this._hideTip();
        const state = this._state;
        const flat = ['top', 'bottom'].includes(state.placement?.edge);
        const monitor = this._monitor();
        this._fullscreen = this._isFullscreen(monitor);
        const layout = JSON.stringify([state.mode, state.placement?.edge, state.trackpad, this._mock, this._fullscreen]);
        if (!this._rail || this._layout !== layout) {
            this._rail?.destroy();
            this._layout = layout;
            const vertical = Clutter.Orientation.VERTICAL;
            const horizontal = Clutter.Orientation.HORIZONTAL;
            this._rail = new St.BoxLayout({orientation: flat ? horizontal : vertical,
                style_class: 'deck-rail', can_focus: false});
            this._globalPanel = new St.BoxLayout({orientation: vertical});
            this._rail.add_child(this._globalPanel);
            this._nav = new St.BoxLayout({style_class: 'deck-nav'});
            this._globalPanel.add_child(this._nav);
            this._globalPanel.add_child(new St.Widget({style_class: 'deck-rule'}));
            this._globalStrip = new St.ScrollView({can_focus: false, style_class: flat ? '' : 'deck-strip',
                hscrollbar_policy: St.PolicyType.NEVER, vscrollbar_policy: St.PolicyType.AUTOMATIC});
            this._globalItems = new St.BoxLayout({orientation: vertical, style_class: 'deck-content'});
            this._globalKey = null;
            this._globalStrip.set_child(this._globalItems);
            this._globalPanel.add_child(this._globalStrip);
            if (flat)
                this._rail.add_child(new St.Widget({style_class: 'deck-divider'}));
            const pad = state.trackpad;
            const position = flat ? pad?.horizontal_position ?? 'right' : pad?.position ?? 'bottom';
            this._padBeside = ['left', 'right'].includes(position);
            const body = new St.BoxLayout({x_expand: true, y_expand: true, style_class: 'deck-body',
                orientation: this._padBeside ? horizontal : vertical});
            this._profilePanel = new St.BoxLayout({orientation: vertical, x_expand: true, y_expand: true});
            this._rail.add_child(flat ? body : this._profilePanel);
            if (flat)
                body.add_child(this._profilePanel);
            this._header = new St.BoxLayout({style_class: 'deck-nav'});
            this._profilePanel.add_child(this._header);
            this._profileStrip = this._shortcutStrip();
            if (!flat)
                this._profilePanel.add_child(body);
            const scroll = new St.ScrollView({can_focus: false, x_expand: true, y_expand: true,
                hscrollbar_policy: St.PolicyType.NEVER, vscrollbar_policy: St.PolicyType.AUTOMATIC});
            this._scroll = scroll;
            (flat ? this._profilePanel : body).add_child(scroll);
            this._content = new St.BoxLayout({orientation: Clutter.Orientation.VERTICAL,
                style_class: 'deck-content'});
            scroll.set_child(this._content);
            this._pad = null;
            if (pad?.enabled) {
                this._pad = trackpad(pad, this._mock, direction => {
                    if (direction === 'up')
                        Main.overview.show();
                    else if (direction === 'down')
                        Main.overview.hide();
                    else {
                        const manager = global.workspace_manager;
                        const index = manager.get_active_workspace_index() + (direction === 'left' ? 1 : -1);
                        if (index >= 0 && index < manager.n_workspaces)
                            manager.get_workspace_by_index(index).activate(global.get_current_time());
                    }
                });
                body.insert_child_at_index(this._pad, ['left', 'top'].includes(position) ? 0 : 1);
            }
            Main.layoutManager.addChrome(this._rail, {
                affectsStruts: state.mode === 'docked' && !this._fullscreen, trackFullscreen: false,
            });
        }
        const toolbar = state.toolbar ?? [];
        const split = state.global_toolbar_count ?? toolbar.length;
        const globals = toolbar.slice(0, split);
        const extras = toolbar.slice(split);
        if (state.pin_strip?.enabled !== false && state.pin_strip?.position !== 'bottom') {
            for (const pin of state.pinned_items)
                (pin.scope === 'app_pinned' ? extras : globals).push(pin);
        }
        this._profileStrip.visible = extras.length > 0;
        this._position();
        this._globalTiles(globals);
        this._shortcuts(this._profileStrip, extras);
        const page = this._help ? 'help' : this._chooser ? 'chooser' : this._quick ? 'settings' :
            state.inline_parents?.[0]?.id ?? state.panel.id;
        const branch = JSON.stringify([page, state.stack]);
        const changed = branch !== this._branch;
        if (page !== this._page)
            this._scroll.vadjustment.value = 0;
        this._page = page;
        this._branch = branch;
        this._content.destroy_all_children();
        this._nav.destroy_all_children();
        this._header.destroy_all_children();
        const size = Math.min(34, Math.floor((this._rail.width - 44) / 4));
        const nav = (label, icon, fn, active = false) =>
            this._button(this._nav, {label, icon}, fn, 'grid', size, active);
        const navigate = (op, panel) => {
            this._help = this._quick = this._chooser = false;
            this._send('stack_op', {op, panel});
        };
        const inlinePage = state.inline_parents?.[0];
        const dismissInline = () => {
            if (inlinePage)
                this._send('stack_op', {op: 'collapse', ancestor_depth: inlinePage.depth, revision: state.revision});
        };
        const crumbs = state.inline_parents?.length ? state.breadcrumbs.slice(0, -state.inline_parents.length) : state.breadcrumbs;
        const title = new St.Button({label: crumbs.join(' › ') + ' ▾', x_expand: true,
            style_class: 'deck-title', can_focus: false, accessible_name: 'Choose profile: ' + state.breadcrumbs.join(' > ')});
        title.connect('clicked', () => {
            dismissInline();
            this._chooser = !this._chooser;
            this._help = this._quick = this._grid = false;
            this._render();
        });
        this._header.add_child(title);
        this._button(this._header, {label: state.pinned ? 'Unlock' : 'Lock',
            icon: state.pinned ? 'changes-prevent-symbolic' : 'changes-allow-symbolic'},
            () => { dismissInline(); this._send('set_pin', {pinned: !state.pinned}); }, 'grid', 26, state.pinned);
        this._button(this._header, {label: 'Home', icon: 'go-home-symbolic'}, () => navigate('home'), 'grid', 26);
        this._button(this._header, {label: 'Back', icon: 'go-previous-symbolic'}, () => navigate('pop'), 'grid', 26);
        if (monitor && monitor !== Main.layoutManager.primaryMonitor && Main.layoutManager.monitors.length > 1) {
            const edge = state.placement?.edge ?? 'right';
            const arrow = {right: 'previous', left: 'next', top: 'down', bottom: 'up'}[edge];
            nav(this._fullscreen ? 'Restore dock' : 'Fill this display',
                this._fullscreen ? 'view-restore-symbolic' : 'go-' + arrow + '-symbolic',
                () => { dismissInline(); this._send('appearance', {fullscreen: !this._fullscreen}); }, this._fullscreen);
        }
        this._nav.add_child(new St.Widget({x_expand: true}));
        nav('Settings', 'emblem-system-symbolic', () => {
            dismissInline();
            this._help = this._chooser = false;
            this._quick = !this._quick;
            this._grid = false;
            this._render();
        }, this._quick);
        nav('Help', 'help-browser-symbolic', () => {
            dismissInline();
            this._help = !this._help;
            this._chooser = this._quick = this._grid = false;
            this._render();
        }, this._help);
        const heading = text => this._content.add_child(new St.Label({text, style_class: 'deck-heading'}));
        if (this._mock)
            heading('MOCK');
        if (this._help) {
            this._showHelp();
        } else if (this._chooser) {
            const pick = profile => {
                this._chooser = false;
                this._send('select_profile', {profile});
            };
            this._button(this._content, {label: 'Automatic', icon: 'view-refresh-symbolic'},
                () => pick('@auto'), 'detailed', 0, !state.pinned);
            for (const profile of state.profiles)
                this._button(this._content, {label: profile.title, icon: profile.icon || 'folder-symbolic'},
                    () => pick(profile.id), 'detailed', 0, profile.id === state.stack[0]);
        } else if (this._quick) {
            this._quickSettings();
        } else {
            const mode = state.show_icons ? state.view_mode : 'text';
            this._panelTiles(mode, changed);
            if (state.pin_strip?.enabled !== false && state.pin_strip?.position === 'bottom' && state.pinned_items.length) {
                if (mode !== 'grid')
                    heading('PINNED');
                this._tiles(this._content, state.pinned_items, mode, this._metrics(this._usableWidth, mode, state.button_size_px));
            }
        }
        this._keys();
    }

    _reset() {
        this._hideTip();
        this._help = this._chooser = false;
        this._quick = false;
        const session = this._session;
        this._session = null;
        session?.ui.close();
        session?.bridge.close();
        this._clearBindings();
        this._grid = false;
        this._armed = null;
        this._instance = null;
        this._state = null;
        this._rail?.destroy();
        this._rail = this._content = null;
    }

    disable() {
        if (this._hotplug)
            GLib.Source.remove(this._hotplug);
        this._hotplug = 0;
        this._stopEditorWatch();
        if (this._timer)
            GLib.Source.remove(this._timer);
        this._timer = 0;
        for (const [object, id] of this._signals)
            object.disconnect(id);
        if (this._window)
            this._window.disconnect(this._titleSignal);
        this._window = null;
        this._reset();
    }
}
