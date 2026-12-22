import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

function call(object, method, ...args) {
    return new Promise((resolve, reject) => {
        object[method + '_async'](...args, (source, result) => {
            try {
                resolve(source[method + '_finish'](result));
            } catch (error) {
                reject(error);
            }
        });
    });
}

export class Channel {
    constructor() {
        this.cancel = new Gio.Cancellable();
        this.pending = Promise.resolve();
        this.serial = 0;
    }

    async open() {
        const path = GLib.build_filenamev([GLib.get_user_runtime_dir(), 'macro-deck.sock']);
        const address = Gio.UnixSocketAddress.new(path);
        this.connection = await call(new Gio.SocketClient(), 'connect', address, this.cancel);
        if (this.cancel.is_cancelled()) {
            this.close();
            throw new Error('Cancelled');
        }
        this.input = new Gio.DataInputStream({base_stream: this.connection.get_input_stream()});
    }

    async read() {
        const [bytes] = await call(this.input, 'read_line', GLib.PRIORITY_DEFAULT, this.cancel);
        if (bytes === null)
            throw new Error('Daemon disconnected');
        return JSON.parse(new TextDecoder().decode(bytes));
    }

    send(message) {
        const bytes = new TextEncoder().encode(JSON.stringify({id: ++this.serial, ...message}) + '\n');
        this.pending = this.pending.then(() => call(this.connection.get_output_stream(),
            'write_all', bytes, GLib.PRIORITY_DEFAULT, this.cancel));
        return this.pending;
    }

    close() {
        this.cancel.cancel();
        this.connection?.close(null);
    }
}
