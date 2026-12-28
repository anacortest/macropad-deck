# Macro Deck

[![Donate with PayPal](https://img.shields.io/badge/Donate-PayPal-003087?logo=paypal&logoColor=white)](https://www.paypal.com/donate/?hosted_button_id=B9X7MVK25XRS6)

Macro Deck is an on-screen macropad for touchscreens and desktop displays. It keeps shortcuts near your hand while the application you’re using keeps keyboard focus. Open Files and the dock can show folder navigation and file actions. Switch to a browser and the same space can show tab controls.

![Macro Deck on GNOME expands the Workspaces menu, switches from Files to Firefox, hides button labels and shows two-finger scrolling.](docs/media/macro-deck.gif)

*This GNOME demo uses the optional Files and Firefox profiles. [Learn how to use the dock](docs/USAGE.md).*

## Goals

- Make everyday actions easy to reach with large buttons, keyboard navigation and a configurable touch trackpad.
- Follow the focused application automatically, with a lock for workflows that span several windows.
- Keep shared controls visible across profiles. Let people customize layouts and exchange profiles after reviewing their actions.

## Choose a desktop

| Platform | What to expect |
| --- | --- |
| GNOME Shell 51 on Wayland | Shell extension, Rust daemon, GTK editor, touch gestures, desktop actions and a GNOME Calendar profile |
| Hyprland 0.57+ on Wayland | Experimental Quickshell panel with profiles and window controls. Touch gestures and inline groups are pending. |
| Windows 11 x64 | Native preview with reserved dock space, settings, File Explorer and Edge profiles. See [Windows features and limits](docs/WINDOWS.md). |

## Install on Linux

Use a regular desktop account in a Wayland session. Check the [runtime requirements](packaging/INSTALL.md#runtime-requirements), including GTK, the desktop frontend and the input service for shortcuts.

Download the AppImage or tarball for your architecture and the release’s `SHA256SUMS`. See [the beta release guide](packaging/RELEASE.md) for AppImage setup and GNOME extension installation.

For the tarball, run these commands from a directory containing only the selected archive and `SHA256SUMS`. If you [build locally](Development.md#linux-build), use `sha256sum -c macro-deck-*.tar.gz.sha256` for the individual checksum instead.

```sh
sha256sum --check --ignore-missing SHA256SUMS
tar -xzf macro-deck-*.tar.gz
cd macro-deck-v*-linux-*/
./install.py --check
./install.py
```

Continue only if the checksum and dependency checks pass. The installer preserves existing settings. On GNOME, sign out and back in, then run `gnome-extensions enable macro-deck@local`. On Hyprland the launcher starts the panel.

Try `~/.local/bin/macro-deck --mock` first. The dock simulates actions while settings and pin edits still save. Stop it with Ctrl+C and run `~/.local/bin/macro-deck` to enable real actions. See [installation and removal](packaging/INSTALL.md) for troubleshooting.

## Install on Windows

Run the Windows x64 setup executable from a trusted release and confirm installation for your account. Launch **Macro Deck** from Start. For a portable copy, extract the Windows ZIP and run `MacroDeck.exe`. The Windows preview sends real input. Try it first with disposable text in Notepad. See [installer details](packaging/windows/README.md) for upgrades and removal.

## Set up your dock

On GNOME, open **GNOME Extensions → Macro Deck → Preferences → Open Editor** or use **Settings → Open editor** on the dock. On Windows, open **Settings**. Use **Profiles** to edit buttons and **Exchange** to import a `.macrodeck` archive. Review actions before approving a profile. Choose **Automatic** to follow the active application.

- [Wayland controls, profiles and diagnostics](docs/USAGE.md)
- [Create and share profiles](community/README.md)
- [Report a problem](BUGS.md)
- [Build, test and cross-compile](Development.md) · [Project specification](SPECIFICATION.md)

## Optional application profiles

| Profile repository | Shortcuts |
| --- | --- |
| [GNOME Files (Nautilus)](https://github.com/anacortest/macropad-nautilus) | Folder navigation, tabs and hidden files |
| [Firefox](https://github.com/anacortest/macropad-firefox) | Tabs, bookmarks, Reader View and zoom |
| [Visual Studio Code](https://github.com/anacortest/macropad-vscode) | Command Palette |
| [Microsoft Office](https://github.com/anacortest/macropad-office) | Word, Excel and PowerPoint |
| [LibreOffice](https://github.com/anacortest/macropad-libreoffice) | Writer, Calc and Impress |

Follow each repository’s instructions to build the files, then [import the profiles](docs/USAGE.md#optional-application-profiles) you want to use.

## License

Macro Deck can be redistributed and modified under the [GNU General Public License](LICENSE), version 3 or any later version (`GPL-3.0-or-later`). The [example text editor profile and its icon](community/text-editor/LICENSE) retain their CC0 1.0 dedication.
