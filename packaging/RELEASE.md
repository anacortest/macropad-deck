# Macro Deck 0.1.0 beta 1

This preview supports GNOME Shell 51 on Wayland, an experimental Hyprland 0.57+ panel and Windows 11 x64. Start with disposable documents. The dock sends real input unless you select Linux mock mode.

## Linux

Choose one package for your CPU. Use x86_64 for Intel or AMD 64-bit PCs and aarch64 for 64-bit ARM. These beta builds require glibc 2.39+ on x86-64 or 2.34+ on ARM64. Place the desired files and SHA256SUMS in an empty directory, run `sha256sum --check --ignore-missing SHA256SUMS`, and confirm each downloaded file is listed as OK. The AppImage and tarball contain the same daemon and CLI. Both require the desktop session, system Python 3, GTK and input services listed in packaging/INSTALL.md. The AppImage is a lightweight package and needs a working AppImage runtime environment.

Make the AppImage executable and run it from a terminal. Replace the filename for ARM64.

```sh
chmod +x MacroDeck-0.1.0-beta.1-x86_64.AppImage
./MacroDeck-0.1.0-beta.1-x86_64.AppImage --help
```

**GNOME only** — run the AppImage with `--install-gnome-extension` to install or replace the bundled extension. Sign out and back in, then run `gnome-extensions enable macro-deck@local`. The separate Shell extension ZIP is an alternative manual installation for the same frontend. It requires the companion application.

**Hyprland** — install Quickshell 0.3 and hyprctl. The launcher selects the bundled panel automatically.

Run the image with `--check` to check dependencies, `--mock` to simulate actions or no options for real input. Use `--ctl doctor` for diagnostics. With no existing configuration the launcher creates a user copy of the defaults. To install into your user directory instead, extract the tarball and follow INSTALL.md.

## Windows

Choose the per-user setup executable or extract the portable ZIP and run MacroDeck.exe. Both builds share the same user settings. Close any running copy before starting another. These test builds are unsigned.

## Verification and limitations

The Linux x86-64 build passed isolated GNOME Shell tests and mock startup. ARM64 validation used QEMU user-mode emulation with the extracted AppImage payload. The ARM desktop UI, Hyprland session and Windows GUI have not been retested on these exact builds. The GNOME frontend is for manual installation and has not been approved by GNOME Extensions.
