# Developing Macro Deck

Run these commands from the repository root. See [the specification](SPECIFICATION.md) for design goals and [the Wayland guide](docs/USAGE.md) for implemented behavior.

## Project map

| Path | Responsibility |
| --- | --- |
| `crates/macro-deck-core` | Configuration, profiles, navigation, matching and diagnostics |
| `crates/macro-deck-protocol` | Linux client and daemon messages |
| `crates/macro-deckd`, `crates/macro-deckctl` | Linux daemon, input and desktop integration, CLI |
| `frontends/gnome` | GNOME Shell extension and Python GTK editor |
| `frontends/hyprland` | Quickshell panel |
| `crates/macro-deck-windows` | Standalone Windows dock, Rust application logic and Win32 UI |
| `config`, `community` | Schemas, examples and a reference profile |
| `tests`, `packaging` | Integration checks and per-user distribution |

## Linux build

Use a current stable Rust toolchain supporting edition 2024, Cargo, a C compiler and linker, and the dependencies in Cargo.lock. The first build may fetch crates. For packaging, install Bash, Python 3, GNOME extension tools, GNU binutils, zip, tar, gzip and sha256sum. See [desktop runtime requirements](packaging/INSTALL.md#runtime-requirements) separately.

```sh
cargo build --release --locked
target/release/macro-deckctl validate config/example.json
bash packaging/build.sh
```

The packaging script builds the Linux release, the GNOME extension and the example profile. It writes a per-architecture tarball and checksum under `target/`. Build on a distribution with a glibc version no newer than the oldest intended target. The archive records its minimum glibc version. Verify and install using [the Linux guide](packaging/INSTALL.md). Both packaging scripts assume Cargo's default target layout.

## Try a mock session

Use a fresh terminal. These temporary paths isolate this daemon from the desktop socket, pins, logs and configuration. Leave it running while testing.

```sh
work=$(mktemp -d)
echo "$work"
cp config/example.json "$work/config.json"
HOME="$work" XDG_RUNTIME_DIR="$work" XDG_STATE_HOME="$work" \
  XDG_CONFIG_HOME="$work" XDG_DATA_HOME="$work" \
  target/release/macro-deckd --mock --headless --config "$work/config.json"
```

In a second terminal at the repository root, replace the example path with the printed directory.

```sh
export XDG_RUNTIME_DIR=/path/to/temporary/directory
export PATH="$PWD/target/release:$PATH"
macro-deckctl status
macro-deckctl trigger-button primary_rail gnome_open_macros
macro-deckctl trigger-button primary_rail demo
macro-deckctl stack-op primary_rail home
macro-deckctl audit
macro-deckctl watch primary_rail
```

Stop the watcher and daemon with Ctrl+C. Remove the temporary directory after reviewing any output. `--headless` skips desktop detection and startup checks. Keep `--mock` enabled to simulate actions. Editor and pin changes still write to disk. To test the installed desktop UI, use the normal launcher with `--mock` on the session socket.

## Tests

Use rustfmt and Clippy from the toolchain that built the workspace.

```sh
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --release --locked
bash tests/package.sh
gjs -m tests/contacts.js
xvfb-run -a /usr/bin/python3 -B tests/profiles.py
python3 tests/diagnostics.py
python3 tests/smoke.py
python3 tests/startup.py
```

Use a Python interpreter with PyGObject, GTK 4 and libadwaita. The editor tests use Xvfb and xauth. The smoke suite executes temporary scripts and records shortcut arguments. The diagnostics tests use temporary logs and reports.

Run these desktop checks separately when their dependencies are available.

```sh
python3 tests/desktop.py
bash tests/prefs.sh
bash tests/gnome.sh
bash tests/hyprland.sh
```

- The desktop launcher test needs a graphical session and gtk-launch. It creates a temporary application and checks for its marker file.
- The preferences test loads the packaged GNOME Shell 51 preferences with GJS and Xvfb. It checks reconnect, layout, icons, profile locking and editor startup on a private session bus.
- The GNOME test starts a private headless Shell session. It needs the extension ZIP from `tests/package.sh`, GNOME Shell 51, Zenity, Python, unzip, GSettings, D-Bus and software rendering. Let the script create the private session.
- The Hyprland test also needs the Linux archive from `packaging/build.sh`, Hyprland and Quickshell. It runs a nested compositor. Set `HYPR_TEST_PREFIX` for a separate installation prefix.

For manual GNOME testing, install the matching daemon and extension together. Enable the extension after signing back in. It reconnects after daemon restarts. Confirm that tapping a tile preserves application focus, switching windows follows profiles, locking keeps the selected profile, and disabling the extension releases desktop space.

## Windows cross-compilation

On Linux, use the [Windows GNU Rust target](https://doc.rust-lang.org/rustc/platform-support/windows-gnu.html) and MinGW-w64. Put the x86_64-w64-mingw32 versions of gcc, windres, objdump and strip on PATH. The packaging script also needs Bash, Python 3, GNU core utilities and awk. With rustup, add the target once. This step downloads its standard library.

```sh
rustup target add x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
cargo test --locked -p macro-deck-windows
cargo build --locked --release --target x86_64-pc-windows-gnu -p macro-deck-windows
bash packaging/windows/build.sh
```

The standalone executable is `target/x86_64-pc-windows-gnu/release/macro-deck-windows.exe`. The [installer script](packaging/windows/README.md) rebuilds with path remapping and creates a per-user installer and SHA-256 file under `target/windows-installer/`. The Linux test run covers the platform-independent logic. Test the actual Win32 UI and installer on Windows.

### Windows verification

Use a Windows 11 x64 PC or a VM with UEFI, virtual TPM 2.0 and licensed media. Check the [Windows guest requirements](https://learn.microsoft.com/en-us/windows/whats-new/windows-11-requirements). Transfer the installer to a test account, then verify install, launch, upgrade, removal and settings retention. Check [dock behavior](docs/WINDOWS.md) with a maximized window on each edge. Exercise light and dark themes, profile switching, shortcuts and cancellation with disposable data.

Validate hardware touch separately. A QEMU mouse tablet cannot supply independent touch contacts. If using [USB passthrough](https://libvirt.org/formatdomain.html#host-device-assignment), verify the device association before detaching anything from the host. Test scaling, reconnects and multi-display placement with the intended hardware.

## Release builds

Set `packaging/version` to the release identifier without the leading v. The GNOME extension revision remains independent. Build Linux on native x86-64 and ARM64 runners with `bash packaging/build.sh`, then use [appimagetool](https://github.com/AppImage/appimagetool) for the corresponding AppImage. Specify the path to the host appimagetool binary and a verified [type 2 runtime](https://github.com/AppImage/type2-runtime) matching the target CPU. With the runtime omitted the tool may download one automatically.

```sh
export APPIMAGETOOL=/path/to/appimagetool
export APPIMAGETOOL_RUNTIME_FILE=/path/to/runtime-$(uname -m)
bash packaging/appimage/build.sh
bash tests/appimage.sh
```

For cross-compilation, build the host Linux packages first so that the native CLI can validate the sample. With the ARM64 Rust standard library, GCC cross-linker and target sysroot available, use

```sh
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
LINUX_TARGET=aarch64-unknown-linux-gnu bash packaging/build.sh
APPIMAGETOOL_RUNTIME_FILE=/path/to/runtime-aarch64 bash packaging/appimage/build.sh aarch64
```

Run the native AppImage test on each target before release. It extracts the image and exercises mock IPC with temporary settings. Check the glibc versions in both archives against the release notes. The AppImage uses the same system services and Python stack as the tarball.

Build Windows with `bash packaging/windows/build.sh`. Gather the Linux archives, AppImages and extension ZIP in `target/` and the Windows installer and portable ZIP in `target/windows-installer/`. Run `bash packaging/collect.sh` and `python3 tests/release.py`. The release directory is `target/releases/v<version>/`. Attach its seven assets and SHA256SUMS to the GitHub prerelease and use [the release notes](packaging/RELEASE.md). The extension ZIP is for manual installation, separate from GNOME review.

## Release checks

Build from a clean checkout with the committed lockfile. Both packaging scripts source `packaging/release-paths.sh` to replace build paths and reject binaries containing the current home or build directory. Review the final artifacts for local identifiers and secrets before distributing them. Check each checksum from the directory containing its artifact. Publish only tested files and state the supported platforms, known limitations and signing status. See [Publishing](docs/PUBLISHING.md).
