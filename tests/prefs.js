import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

Gio.resources_register(Gio.Resource.load('/usr/share/gnome-shell/org.gnome.Shell.Extensions.src.gresource'));
const home = GLib.get_home_dir();
const path = home + '/ext';
const {default: Prefs} = await import('file://' + path + '/prefs.js');

function* tree(widget) {
    yield widget;
    for (let child = widget.get_first_child(); child; child = child.get_next_sibling())
        yield* tree(child);
}

async function until(test) {
    for (let i = 0; i < 80; i++) {
        if (test())
            return;
        await new Promise(done => GLib.timeout_add(GLib.PRIORITY_DEFAULT, 40, () => {
            done();
            return GLib.SOURCE_REMOVE;
        }));
    }
    throw new Error('Timed out waiting for ' + test);
}

Adw.init();
const window = new Adw.PreferencesWindow();
Prefs.prototype.fillPreferencesWindow.call({path}, window);
window.present();
const row = title => [...tree(window)].find(widget => widget.title === title);
const ready = () => row('Dock').sensitive;
await until(() => row('Reconnect')?.visible);
const daemon = Gio.Subprocess.new(['target/release/macro-deckd', '--mock', '--headless',
    '--config', home + '/test.json'], Gio.SubprocessFlags.NONE);
try {
    await until(() => GLib.file_test(home + '/macro-deck.sock', GLib.FileTest.EXISTS));
    row('Reconnect').emit('activated');
    await until(ready);
    for (const [title, property, value] of [
        ['Profile button layout', 'selected', 1],
        ['Show profile icons', 'active', false],
        ['Profile', 'selected', 1],
        ['Profile', 'selected', 0],
    ]) {
        row(title)[property] = value;
        await until(ready);
        if (row(title)[property] !== value)
            throw new Error('Unexpected value for ' + title);
    }
    row('Open Editor').emit('activated');
    await until(() => Gio.DBus.session.call_sync('org.freedesktop.DBus', '/org/freedesktop/DBus',
        'org.freedesktop.DBus', 'NameHasOwner', new GLib.Variant('(s)', ['org.local.MacroDeck.Settings']),
        null, Gio.DBusCallFlags.NONE, 1000, null).deepUnpack()[0]);
    print('Preferences reconnect, controls and editor launch passed');
} finally {
    window.close();
    daemon.force_exit();
}
