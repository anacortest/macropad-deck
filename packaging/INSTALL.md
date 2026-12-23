# Macro Deck per-user preview

Macro Deck is distributed under the GNU GPL version 3 or later (`GPL-3.0-or-later`). See `LICENSE` in the archive.

Build with `bash packaging/build.sh` from the source tree. You need Rust 2024 edition with Cargo, a C linker, Python 3, GNOME extension tools, GNU binutils, zip, tar, gzip and sha256sum. The build uses Cargo.lock and includes both desktop frontends, the CLI, daemon, GTK editor and sample configuration. It does not install system packages.

## Runtime requirements

This archive targets one Linux CPU architecture. Check the architecture in the filename and minimum glibc version in `glibc.txt`. The binaries also need libgcc_s. Build on the oldest supported distribution to lower the glibc requirement. Other architectures and musl distributions need their own builds.

| Purpose | Requirements |
| --- | --- |
| Desktop | Wayland session with XDG_RUNTIME_DIR, WAYLAND_DISPLAY, XDG_CURRENT_DESKTOP, desktop session bus |
| GNOME | GNOME Shell 51, gnome-extensions and the bundled macro-deck@local extension |
| Hyprland preview | Hyprland 0.57+ with Lua dispatchers, hyprctl, HYPRLAND_INSTANCE_SIGNATURE, socket2, Quickshell 0.3 with matching Qt 6 libraries |
| Editor | /usr/bin/python3 (3.10+ recommended), PyGObject, GTK 4.10+, libadwaita 1.5+ and their introspection data |
| Launchers and shortcuts | gtk-launch from GTK 3, ydotool and a running ydotoold with /dev/uinput access. Set YDOTOOL_SOCKET for a nonstandard socket. |
| Optional tools | tar and gzip for bug reports, notify-send for the example notification, applications and executables referenced by your profiles |

On Arch the common packages include gtk3, gtk4, libadwaita, python-gobject and ydotool. On Debian-family systems look for libgtk-3-bin, python3-gi, gir1.2-gtk-4.0, gir1.2-adw-1 and ydotool. Check the versions available for your release. Do not run Macro Deck as root.

## Install

Download the archive and SHA256SUMS. For a local build, check the individual .sha256 file instead. In a directory containing only the chosen archive and release checksum list, run

```sh
sha256sum --check --ignore-missing SHA256SUMS
tar -xzf macro-deck-*.tar.gz
cd macro-deck-v*-linux-*/
./install.py --check
./install.py
```

Check mode probes dependencies and validates the current or sample configuration before writing anything. A failed runtime check exits with status 2. Run inside the target session. Existing configuration and pins are preserved. Installation replaces Macro Deck program files in ~/.local/bin and the macro-deck subdirectory of XDG_DATA_HOME (normally ~/.local/share). The configuration defaults to ~/.config/macro-deck/config.json.

On GNOME log out and back in after installation or upgrade, then run `gnome-extensions enable macro-deck@local`. On Hyprland the launcher starts Quickshell alongside the daemon. If switching from Hyprland to GNOME for the first time, rerun the installer in GNOME to install the extension.

Start `~/.local/bin/macro-deck --mock` for a test, stop with Ctrl+C, then run `~/.local/bin/macro-deck` for real actions. A single daemon owns the user socket. If you already run a user service, restart it instead of launching a second daemon. For a service shared across desktops set ExecStart to %h/.local/bin/macro-deck and ensure the session environment is imported before startup. The installer does not change autostart.

Run `~/.local/bin/macro-deckd --check` to repeat runtime checks and `~/.local/bin/macro-deckctl doctor` for JSON diagnostics. If GNOME reports the extension installed but disconnected, check that it is enabled in the current Shell session. Socket tests do not send keystrokes or certify device permissions.

## Remove

Stop the launcher or user service. On GNOME disable and uninstall macro-deck@local with gnome-extensions. Remove macro-deck, macro-deckctl and macro-deckd from ~/.local/bin and the installed editor, hyprland and extension archive under the application data directory. Keep config, imported assets, pins and logs until you have backed up any content you want.
