# Macro Deck test installer

Copy the single setup executable to a Windows 11 x64 PC. Close any running Macro Deck window, open Setup and confirm installation for the current account. The test installer is unsigned. Verify its SHA-256 against the build output before running it.

The installer writes to `%LOCALAPPDATA%\Programs\Macro Deck`, creates a Start menu shortcut and registers in Installed apps for the current user. Setup offers to launch the dock. Run Setup again with the dock closed to update. Administrator access and a separate Rust installation are unnecessary. Profile exchange uses Windows tar.

To uninstall, close the dock and select **Settings → Apps → Installed apps → Macro Deck → Uninstall**. Profiles, pins and settings remain in `%LOCALAPPDATA%\MacroDeck`. Windows temporary storage may retain the small uninstall helper until cleanup.

## Portable ZIP

Extract the ZIP into its own folder and start `MacroDeck.exe`. No installation or registration is required. Preferences still live in `%LOCALAPPDATA%\MacroDeck`. Run only one instance of the dock. Delete the extracted folder to remove the portable build.

## Build on Linux

With zip, Rust's x86_64-pc-windows-gnu target and MinGW-w64 GCC, binutils and windres available, run the following from the repository root.

```sh
packaging/windows/build.sh
cd target/windows-installer
sha256sum -c *.sha256
```

To package a previously built Windows release with local paths remapped (source `packaging/release-paths.sh` before compiling), pass its executable path as the only argument to the script. Use an executable matching the version of the Windows crate in this checkout. The installer includes the executable, uninstall helper and GPL license text. The installer does not include local settings, logs or VM files.
