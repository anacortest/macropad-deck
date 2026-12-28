# Using Macro Deck on Wayland

Run the commands below from the repository root for a source build. With a per-user installation, replace `target/release/` with `~/.local/bin/`.

## GNOME Shell 51 preview

- The preview shows the first configured instance on any of the four display edges. It can stay on a specific display, use the primary monitor or follow the focused window. Docked mode reserves space. Other placements currently use the same edge geometry without a reservation. Multiple simultaneous rails, pass-through and floating coordinates are pending.
- Use Back, Home or Lock to control the panel. Press guarded buttons twice within 600 ms. The Global editor lists configuration pins separately from toolbar actions. Use Remove and Save changes to delete a configuration pin. Runtime pins are managed through the CLI.
- **Super+Shift+M** toggles keyboard navigation independently of the layout. Use the displayed hints to trigger buttons, Backspace to go back and Escape to leave the grid. Existing Shell shortcuts can prevent registration of conflicting keys.
- The extension sends `focus_window` reports over the Unix socket. A separate `gnome_bridge` connection handles `wm_command` requests and acknowledges them by ID. Mock mode simulates these commands. In real mode, `focus_workspace` and `move_window_to_workspace` use a one-based `value`, and `workspace_rel` takes a signed offset. GNOME maps `toggle_float` to maximize/restore. `close_window` requests that the focused window close.

## Appearance and profiles

Use the fixed toolbar to return Home, go Back, open settings or lock the current profile. Select GNOME from the profile chooser to open GNOME controls. Home returns to its root. Choose **Activities Overview** in the first row to show open windows just like pressing Super (the Windows key). Press it again to return. **Applications** opens the app grid. The GNOME profile in the example includes the native switcher, app grid, workspaces, tiling, monitors, system controls, media, capture and clipboard. Half-screen tiling resizes the window to its work area. Capture opens the native UI for confirmation. Media, brightness and clipboard shortcuts require a working ydotool backend and supporting hardware or applications.

- Choose **Grid** for square icon tiles, **Compact** for icons with captions, **Detailed** for descriptions, or **Text** for the classic layout. **Hide icons** forces text for profile tiles. Global shortcuts have their own display settings. Hover for a label and shortcut. The fixed toolbar and mock indicator remain available.
- In **GNOME Extensions → Macro Deck → Preferences** (or `gnome-extensions prefs macro-deck@local`), change the profile layout, show or hide icons, or choose a profile. Choose **Automatic** to resume following the focused window. Use **Open Editor** for the full settings, including monitors, trackpad and profile exchange. If Macro Deck is stopped, start it and choose **Reconnect**.
- Use Settings → Open editor, or run `/usr/bin/python3 frontends/gnome/settings.py` with the daemon running. Requires Python 3, PyGObject, GTK 4 and Libadwaita. The daemon must be running the same version as the extension. The Appearance tab previews the selected panel. Profiles supports creating, copying and deleting profiles, submenus, rule fields, shortcut recording, sequences, icons and drag-and-drop ordering. Duplicates start without rules to avoid masking the original.
- Quick changes and approved imports save immediately. Editor changes use **Apply to draft** then **Save changes**. Reload discards the draft. These operations replace the active JSON file on disk after validation, including in mock mode. Use a private copy of the example. If an external edit conflicts, reload first.
- Set a button's `icon` to a theme name, `desktop:org.gnome.Settings.desktop`, an absolute PNG/SVG path, or `emoji:★`. Omitting the icon uses the launcher's desktop ID or an action fallback. Bundle export includes local image files.
- Select a root to lock it or choose Automatic profile. Use `macro-deckctl select-profile primary_rail default_root` and `macro-deckctl select-profile primary_rail @auto` from the terminal.

### Fixed controls and navigation

- Click the title above the panel to choose a profile or return to automatic matching. Home returns to the current root and Back pops a level. Lock sits beside the profile title. The shared shortcuts and top pins have a separate scrolling area. Profile shortcuts and application pins stay below the title. Open **Help** in the top row for mode, navigation, keyboard and gesture guidance. Press Escape or Help again to close it.
- Add shared actions in **Global** and profile-specific actions in **Profiles → Profile toolbar**. Use `select_profile` for direct profile switches, or `shortcut` to send a chord like `Ctrl+Alt+Shift+Space`. Key hints control how you activate the button in keyboard mode. They are separate from the emitted keys. The profile icon appears in the title chooser.
- Select a submenu and enable **Return home after an action**. Each button can inherit the menu setting or override it with **Home** or **Stay**. The example Workspaces panel returns home after selecting a workspace and stays open for repeated window moves.

### Tile size and inline submenus

- **Global** controls the shared section. **Appearance** controls profile buttons. Each supports Grid, Compact, Detailed and Text independently. In Grid and Compact, disable **Auto size** to set a square tile size from 36 to 128 logical pixels. The dock fits as many columns as possible. Profile shortcuts above the panel follow the profile grid size and scroll horizontally when crowded. Text and Detailed use natural row heights.
- **Appearance → Open submenus** sets the default. **Profiles → Panel → When opened as submenu** sets an override on the selected panel. Choose **inherit** to use the default, **page** to replace the grid or **inline** to insert a highlighted group below the opening row. Existing configurations default to page. The example uses inline.
- Press the highlighted opener again to collapse its branch, or open a sibling to switch branches. Pressing another parent button closes its expanded children and runs that button in one tap. Global, profile and pinned shortcuts close all inline menus on the current page. Keyboard slots target the deepest visible panel. Back closes one level and Home returns to the profile root.

### GNOME controls

- **System** includes Lock screen, Switch User, Log Out, Suspend, Restart and Power Off. Press twice within 600 ms to confirm. GNOME controls availability and any further prompts. Suspend can take effect immediately after confirmation.
- With **Automatic** selected, focusing GNOME Calendar shows 16 buttons for events, search, calendar management, navigation, month and week views, and help. Each action uses one shortcut from Calendar 51. **Shortcuts** sends Ctrl+Shift+/ for Ctrl+? on a US keyboard. Adjust it in the editor if your layout differs. To add Calendar to an existing setup, use **Profiles → Restore defaults → GNOME Calendar**, then confirm and save.
- The default GNOME layout follows the primary monitor. The shared shortcut strip starts empty. Find Magnifying Lens, Zoom in, Zoom out and Normal size under **GNOME → Accessibility**. **Magnifying Lens** turns pointer-following magnification on or off. It reuses your zoom level above 100%, otherwise it starts at 125%. The icon highlights only while both zoom and lens mode are active.
- **Accessibility** controls the whole desktop. On-screen keyboard enables and opens the GNOME keyboard on the focused monitor. Press again to disable it. Zoom in starts at 125% and changes magnification in 25 percentage point steps. Zoom out at 125% or Normal size turns magnification off. High contrast and Reduce motion toggle GNOME preferences. Highlighted toggles are on. These preferences persist after closing Macro Deck.
- **Macros** groups the example commands, modifiers and gesture actions. **Clipboard** and **Capture** include copy and screenshot controls. The default configuration has no preinstalled pins.

### Optional application profiles

Open a repository below and follow its build instructions. Each suite provides a separate file for each application. Choose one icon theme per application when both GNOME and Windows packages are available.

| Profile repository | Packages |
| --- | --- |
| [GNOME Files (Nautilus)](https://github.com/anacortest/macropad-nautilus) | `nautilus.macrodeck` |
| [Firefox](https://github.com/anacortest/macropad-firefox) | `firefox.macrodeck` |
| [Visual Studio Code](https://github.com/anacortest/macropad-vscode) | `vscode.macrodeck` |
| [Microsoft Office](https://github.com/anacortest/macropad-office) | `word.macrodeck`, `excel.macrodeck`, `powerpoint.macrodeck` |
| [LibreOffice](https://github.com/anacortest/macropad-libreoffice) | `writer.macrodeck`, `calc.macrodeck`, `impress.macrodeck` |

Under **Settings → Open editor → Exchange**, import the file, review the shortcuts and approve installation. Choose **Automatic** to follow the focused application. For example, to install VS Code from the terminal, review `macro-deckctl import-profile vscode.macrodeck` and repeat with `--approve` to install. Its Command Palette button sends Ctrl+Shift+P.

Existing application profiles survive upgrades and **Restore defaults**. If a profile already appears in Profiles, keep using that copy. Import rejects duplicate IDs.

### Choose the dock monitor

Open **Settings → Monitor** on the dock to move it immediately. Alternatively, use **Settings → Open editor → Appearance → Monitor**, choose a display by name, connector and resolution, then **Save changes**. **Refresh displays** rescans without discarding other edits.

- Choose a named display to keep the dock there while working on a different monitor. If it disconnects, the dock moves to the primary monitor and returns when the display reconnects. A device fingerprint is preferred when the display reports a usable serial number. Connector names serve as a fallback.
- On a secondary display, use the toolbar arrow to fill the display. **Restore dock** brings back the saved width or height. You can also set **Fullscreen on secondary monitor** under Appearance. The dock uses its normal size on the primary display, including during disconnects.
- **Primary monitor** follows GNOME’s primary display setting. **Follow focused window** moves the dock when the focused window changes monitors.
- These settings move the single dock. Profile selection still follows the focused app unless locked. The GNOME profile’s Monitors buttons move the application window.

### Dock and trackpad

Under **Appearance**, choose a dock edge, adjust side width or horizontal height, then optionally enable the trackpad. Side docks stack global controls, profile controls and content, with the trackpad below by default. Choose any trackpad edge under **Trackpad → Position on side docks**. Top and bottom docks use side-by-side sections. **On horizontal docks** places the pad to the left or right of the profile. Save changes to apply them. Mock mode only displays gesture feedback.

Under **Settings → Open editor → Appearance → Trackpad**, adjust **Pointer speed** for fine movement and **Acceleration** for fast strokes. Set acceleration to zero for constant speed. The example uses 2.2 speed and 1.2 acceleration.

**Stabilize cursor** is on by default. GNOME can hide the pointer for touch input and show it again for emulated mouse motion. During a gesture, Macro Deck draws the pointer using GNOME’s cursor image, then hands it back to GNOME 250 ms after the last finger lifts. Turn this off to use native cursor handling throughout. GNOME handles the pointer while desktop magnification is active. The trail switch only controls the fading marks on the pad.

- Tap clicks at the desktop pointer. Move the pointer off the pad first. Slight finger movement is fine.
- Double-tap within 280 ms clicks once in the example. When both gestures have the same action, the first tap fires immediately. Choosing a different double-tap action delays the single tap until the window expires.
- Hold one finger still for 550 ms to send Ctrl+C to the focused app. Lifting your finger won’t click. Configure all three actions and both timing windows independently.

Use a touchscreen for relative pointer motion, two-finger vertical or horizontal scrolling and pinch zoom (Ctrl+wheel). Swipe three fingers left/right for next/previous workspace, up for Activities and down to dismiss it. Window managers may reserve some gestures. A mouse can demonstrate the optional fading trail. Mouse hover does not synthesize extra pointer movement. The trackpad is disabled by default.

### How application recognition works

GNOME reports focused-window metadata and title changes to the daemon. To inspect the target rather than the terminal, run `sleep 3 && target/release/macro-deckctl inspect-window` and focus the application. The editor offers the same three-second delay under Diagnostics. The result includes the window title, so review it before sharing. The reported profile is the automatic match even when a manual selection is locked.

| Priority | Rule | Window field | GNOME source |
| --- | --- | --- | --- |
| 1 | match_desktop | desktop_id | Shell window tracker desktop file ID |
| 2 | match_gtk | gtk_id | GTK application identifier |
| 3 | match_app | app_id | WM class or Wayland app identifier, falling back to GTK ID |
| 4 | match_executable | executable | Basename of /proc/PID/exe when readable |
| 5 | match_title | title | Current window title |

Each rule uses Rust regex syntax. For an exact match use anchors, e.g. `^org[.]gnome[.]TextEditor$`. Add `(?i)` for case-insensitive matching. All populated fields in one rule must match. Use separate rules for alternatives. The highest-priority field in a rule determines its rank, with file order breaking ties. Put a title-specific rule before a generic rule with the same application field. Missing identifiers cannot match. A browser page can only be distinguished by its reported window title. No URLs or history are queried. Future backends can send the same fields, leaving unavailable identifiers empty.

The first matching rule selects its `root_panel`. With no match, the daemon uses `default_root` on GNOME or `hyprland_root` on Hyprland. Profiles without rules can be selected manually. Locking a profile preserves its stack while actions still target the focused window.

### Sharing profiles

Use Exchange in the editor, or `target/release/macro-deckctl export-profile default_root desktop.macrodeck` with the daemon running. The destination must be new. Review an import with `target/release/macro-deckctl import-profile FILE`, then repeat with `--approve` only for a trusted package. Installation never executes macros. See the [community guide and example](../community/README.md) for the ZIP format, permissions, scripts and Git workflow.

## Hyprland preview

Launch the installed `macro-deck` command from the active Hyprland session. It starts the daemon and a Quickshell layer panel without keyboard focus. The daemon detects the desktop from XDG_CURRENT_DESKTOP and uses HYPRLAND_INSTANCE_SIGNATURE to find socket2. On Hyprland the fallback is `hyprland_root`, supplied automatically for older configurations. On GNOME it is `default_root`. Existing application rules still take priority. Hyprland maps the active window class to `match_app` and the title to `match_title`. Use `macro-deckctl inspect-window` to inspect the match. Clear the profile lock with Automatic.

This preview supports switching windows, floating, fullscreen, workspaces 1–4, shared shortcuts, pins, profile selection and editing. It uses a scrolling list with page navigation. Trackpad gestures, inline groups, GNOME accessibility controls and keyboard submaps are outside this first panel. Select a pinned connector in the configuration or use active_output. The shared editor’s monitor discovery currently requires Mutter.

## Restore built-in profiles

In **Profiles → Restore defaults**, select a built-in or **All built-in profiles**, then **Restore…**. Confirm the draft and choose **Save changes** or **Reload** to discard. This restores bundled panels, profile metadata, shortcut bars and matching rules. Your global toolbar, pins, custom profiles and instance settings stay in place. A conflict with a shared customized panel stops restoration. A deleted built-in can be restored from this list.

The CLI requires approval and saves immediately. For example, run `macro-deckctl restore-profile default_root --approve` or `macro-deckctl restore-profile @all --approve`.

## Configuration and state

The default configuration is `$XDG_CONFIG_HOME/macro-deck/config.json` (normally under `~/.config`). Start from [the example](../config/example.json). With no explicit `globals.pins_state_path`, user pins live in `$XDG_STATE_HOME/macro-deck/pins.json` (normally under `~/.local/state`). The example explicitly sets this path. Validation checks the configured pins file too.

- Use globally unique button and pin IDs. Match rules run by identifier priority, then file order, falling back to the desktop profile. A changed root resets the stack. Lock it with `macro-deckctl set-pin primary_rail true`. Unlock with `false`.
- Use `macro-deckctl pin-item '{"id":"hello","label":"Hello","scope":"global_pinned","action":{"type":"exec","argv":["notify-send","Hello"]}}'`. Trigger by ID. Use `unpin-item hello` to remove it. Only user pins can be reordered, with all user IDs for that scope in the desired order. Config pins stay first in each scope.
- The daemon polls the config every 100 ms. Invalid edits leave the previous state active. Use `reload-config` for immediate diagnostics. A daemon restart resets navigation and locks. Reconnecting clients get the current state.
- The CLI supports hyphenated and underscore command names. See `macro-deckctl --help` and [the IPC examples](../SPECIFICATION.md). The socket uses one JSON object per line, up to 1 MiB per request. Replies contain `id` and either `result` or `error.message`. A subscription receives an acknowledgement followed by snapshots.

## External actions

- `exec` passes `argv` directly. Use an explicit interpreter for shell syntax. Optional fields include `cwd`, `env` and `detach`. Attached commands report completion status. Detached commands report only the spawned PID. Standard input and output are disconnected.
- `launch_app` accepts a `desktop_id` via GTK's GIO-backed `gtk-launch`, or an absolute executable `path` and optional `args`. Example apps must be installed locally.
- `shortcut` needs `ydotool` and a reachable `ydotoold` socket. Set `YDOTOOL_SOCKET` before starting the daemon if necessary. Shortcuts use Linux key codes with US physical key positions. They go to the actual focused window, even while the panel is locked. Simulated focus only selects panels. The daemon checks held modifiers on readable input devices and times out after two seconds. If devices are inaccessible, release modifiers yourself before dispatch.
- To try a real shortcut, focus an editor with text selected, open GNOME → Clipboard and press Copy. This changes the clipboard.
- GNOME window commands require the running Shell extension. The first Hyprland implementation uses native dispatchers for the actions below.

## Sequences, modifiers and pointer gestures

Start the sample daemon with `--mock` and try these from the default panel. The simulated results show Linux key codes and wheel coordinates.

```sh
macro-deckctl mock-focus unknown
macro-deckctl trigger-button primary_rail gnome_open_macros
macro-deckctl trigger-button primary_rail select_copy
macro-deckctl trigger-button primary_rail shift_once
macro-deckctl state primary_rail
macro-deckctl trigger-button primary_rail scroll_down
macro-deckctl trigger-button primary_rail swipe_right
```

- A `sequence` runs its `actions` in order, waiting `delay_ms` (default 0) between completed steps. Nested sequences work. Detached commands complete on spawn. The first failure stops the sequence and reports its step number. Earlier steps keep their effects. Another trigger on the same instance returns a busy error until dispatch completes. Other instances and state requests remain available.
- A `modifier_toggle` takes `modifier` (Ctrl, Alt, Shift or Super) and optional `locked` (default false). Repeat the same toggle to clear it. A one-shot modifier is consumed by the next non-toggle action, including the first such step of a sequence. Only shortcuts and gestures apply it physically. Multiple modifiers can be combined. Locked modifiers remain active across actions and valid reloads until toggled off or the daemon restarts. Snapshots expose `active_modifiers` and its subset `locked_modifiers`.
- A `gesture` sends `steps` wheel events (default 1) with `interval_ms` between them (default 15). Each event uses an integer `delta` (default 1). Positive vertical values scroll up and positive horizontal values scroll right before desktop scrolling preferences. Use `scroll`, `hscroll`, `zoom` (Ctrl+vertical wheel), or `swipe_left` and `swipe_right` (directional horizontal wheel using the magnitude of delta). Wheel input follows the pointer. Apps requiring native multi-finger gestures may ignore these events.
- Use 1–256 steps or actions per list, 0–60000 ms for delays, and a nonzero delta from -120 to 120. Mock mode preserves sequence delays and returns each gesture plan immediately.

## Diagnostics and reporting bugs

From the repository root, run these commands after reproducing an issue.

```sh
target/release/macro-deckctl doctor
target/release/macro-deckctl logs | tail -30
target/release/macro-deckctl report-bug
```

- `doctor` prints a JSON health summary and suggestions. It checks dependency availability, the daemon socket mode and response, the GNOME user extension and bridge, and whether the CLI can connect to the ydotool socket. It sends no synthetic input. A stopped daemon is reported as unavailable. Config validity describes the daemon's most recent load attempt.
- `logs` prints retained events in chronological order, including after a daemon restart. Times are Unix milliseconds. For live output, run `tail -F "${XDG_STATE_HOME:-$HOME/.local/state}/macro-deck/logs/events.jsonl"`.
- `report-bug` works offline and prints the path to a private local archive under `$XDG_STATE_HOME/macro-deck/reports` (normally `~/.local/state/macro-deck/reports`). It uses GNU tar and gzip. No report is sent or posted. Archives remain until you delete them.

The archive contains `doctor.json`, filtered `events.jsonl` and a blank `BUG.md` template. To inspect the contents, run `tar -tzf PATH` and `tar -xOzf PATH events.jsonl`. Reports omit command arguments, configuration, environment values, application IDs, window titles, keyboard combinations, raw errors, system journals and the detailed in-memory audit buffer. Event timing and categories can still reveal usage patterns. Review the report before sharing. Use [BUGS.md](../BUGS.md) to report a problem.

### Log settings

Choose **Diagnostics → Logging level** in the editor and save changes, or set `globals.log_level` in your configuration. Valid changes apply on reload. Each level includes the preceding levels.

| Level | Events |
| --- | --- |
| `off` | No new events while this configuration is active |
| `error` | Action failures, rejected reloads, UI render and window command failures |
| `warn` | Rejected requests, missing confirmation, conflicting keyboard bindings |
| `info` (default) | Daemon and bridge lifecycle, successful reloads, action types and durations |
| `debug` | Focus, subscriptions, navigation, pin edits, UI buttons and keyboard mode |

The daemon keeps the current log and three backups of up to 1 MiB each. New files use mode 0600. Startup configuration errors use the default level before a valid configuration is available. The GNOME extension forwards events when connected. For disconnected Shell errors check `journalctl -b /usr/bin/gnome-shell | grep -i 'macro deck'`. The separate `audit` command still shows detailed in-memory results that can contain sensitive data.
