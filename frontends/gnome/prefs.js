import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import Gtk from 'gi://Gtk';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';
import {Channel} from './client.js';

export default class MacroDeckPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const page = new Adw.PreferencesPage({title: 'Macro Deck'});
        window.add(page);
        const quick = new Adw.PreferencesGroup({title: 'Dock', sensitive: false});
        page.add(quick);
        const layout = new Adw.ComboRow({
            title: 'Profile button layout',
            model: Gtk.StringList.new(['Grid', 'Compact', 'Detailed', 'Text']),
        });
        const icons = new Adw.SwitchRow({title: 'Show profile icons'});
        const profile = new Adw.ComboRow({
            title: 'Profile',
            subtitle: 'Automatic follows the focused application. Choosing a profile locks it.',
        });
        for (const row of [layout, icons, profile])
            quick.add(row);

        const tools = new Adw.PreferencesGroup();
        page.add(tools);
        const retry = new Adw.ButtonRow({title: 'Reconnect', visible: false});
        tools.add(retry);
        const editor = new Adw.ButtonRow({title: 'Open Editor', end_icon_name: 'window-new-symbolic'});
        tools.add(editor);
        tools.description = 'Configure monitors, trackpad, shortcuts, profiles and imports in the Macro Deck editor.';
        editor.connect('activated', () => {
            try {
                const child = Gio.Subprocess.new(['/usr/bin/python3', '-B', this.path + '/settings.py'],
                    Gio.SubprocessFlags.NONE);
                child.wait_check_async(null, (proc, result) => {
                    try {
                        proc.wait_check_finish(result);
                    } catch (error) {
                        if (!closed)
                            window.add_toast(new Adw.Toast({title: 'Editor failed to start. Check the user journal.'}));
                    }
                });
            } catch (error) {
                window.add_toast(new Adw.Toast({title: error.message}));
            }
        });

        const modes = ['grid', 'compact', 'detailed', 'text'];
        let closed = false;
        let channel;
        let instance;
        let ids;
        window.connect('close-request', () => {
            closed = true;
            channel?.close();
            return false;
        });

        async function request(cmd, args = {}) {
            await channel.send({cmd, ...args});
            const reply = await channel.read();
            if (reply.error)
                throw new Error(reply.error.message);
            return reply.result;
        }

        // Serialize changes and read back the daemon's accepted values.
        async function refresh(cmd, args) {
            if (closed || (cmd && !quick.sensitive))
                return;
            quick.sensitive = false;
            retry.visible = false;
            editor.sensitive = false;
            channel = new Channel();
            try {
                await channel.open();
                const {primary} = await request('status');
                if (cmd && primary === instance)
                    await request(cmd, {instance_id: primary, ...args});
                instance = primary;
                const state = await request('state', {instance_id: primary});
                if (closed)
                    return;
                layout.selected = modes.indexOf(state.view_mode);
                icons.active = state.show_icons;
                ids = ['@auto', ...state.profiles.map(p => p.id)];
                profile.model = Gtk.StringList.new(['Automatic', ...state.profiles.map(p => p.title)]);
                profile.selected = state.pinned ? Math.max(0, ids.indexOf(state.stack[0])) : 0;
                quick.description = 'Changes apply immediately.';
                quick.sensitive = true;
                editor.sensitive = true;
            } catch (error) {
                if (!closed) {
                    quick.description = 'Start Macro Deck and reconnect. ' + error.message;
                    retry.visible = true;
                }
            } finally {
                channel.close();
            }
        }
        layout.connect('notify::selected', () => refresh('appearance', {view_mode: modes[layout.selected]}));
        icons.connect('notify::active', () => refresh('appearance', {show_icons: icons.active}));
        profile.connect('notify::selected', () => refresh('select_profile', {profile: ids[profile.selected]}));
        retry.connect('activated', () => refresh());
        refresh();
    }
}
