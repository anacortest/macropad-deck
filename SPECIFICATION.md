# Specification: Stacked Macro Sidebar (`macro-deck`)

## 1. Architecture Overview

To support both Hyprland and GNOME Shell on Wayland without duplicating business logic, split the system into **three decoupled layers**:

```text
┌─────────────────────────────────────────────────────────────────┐
│                     UI Frontends (Thin Views)                   │
│   Hyprland: Quickshell / AGS          GNOME: Shell Extension    │
│   (wlr-layer-shell, submaps)          (St/Mutter, addChrome)    │
└───────────────────────────────┬─────────────────────────────────┘
                                │ Unix Socket (JSON-RPC / NDJSON)
┌───────────────────────────────▼─────────────────────────────────┐
│                   Core Daemon (`macro-deckd`)                   │
│  • Config Loader & Hot-Reloader (YAML/JSON/TOML + validation)   │
│  • Instance Manager (multi-monitor, docking, pass-through)      │
│  • Navigation Stack Engine (per-instance + global pin)          │
│  • Window Rule Matcher, Pinned Bar & Macro Scheduler            │
└───────────────┬───────────────────────────────┬─────────────────┘
                │ Compositor Adapter            │ Input Adapter
┌───────────────▼───────────────┐ ┌─────────────▼─────────────────┐
│  Active Window & WM Control   │ │   Virtual Input / Gestures    │
│  • Hyprland socket2 + hyprctl │ │  • ydotoold / uinput daemon   │
│  • GNOME DBus / Mutter Bridge │ │  • Compositor send_shortcut   │
└───────────────────────────────┘ └───────────────────────────────┘
```

---

## 2. Functional Requirements

### FR-1: Multi-Instance & Multi-Monitor Management

* Each sidebar instance has a unique, immutable `id` (e.g., `main_bar`, `side_pad`) and optional human-readable `label`.
* **Output Binding Policies:**
  * `pinned_output`: Match by **EDID/serial fingerprint first**, connector name (`DP-2`, `HDMI-A-1`) second. Never rely on array indices.
  * `primary`: Use the current desktop primary monitor, including after a primary display change.
  * `active_output`: Automatically migrate the instance to the monitor containing the focused window, including when that window moves without a focus change.
  * Expose all three modes in GNOME quick settings and Appearance. List active display names and connectors, show resolution and primary status in the editor and preserve offline selections on refresh. Save the selected connector in `match` and an optional SHA-256 `fingerprint` of the newline-separated vendor, product and serial. Never store raw serials. Resolve duplicate fingerprints by connector.
  * `fallback`: Ordered fallback chain (`["primary", "any"]`) if a pinned display disconnects.
* **Hotplug Resilience:** Debounce monitor add/remove events (`300-500 ms`), retain navigation stacks and pinned items in memory across disconnects, and compute all tile metrics in **logical pixels** respecting per-output fractional scaling.

### FR-2: Placement & Input Modes

* `docked` reserves an exclusive strut on the assigned output. Configure `placement.edge` per instance as `left`, `right` (default), `top` or `bottom`. Side docks use `width_px`; horizontal docks use `height_px`. Respect the desktop panel, monitor boundaries and logical scaling. Reposition without resetting the profile, stack, lock or pins. The dock edge and trackpad position are independent.
* `floating`: Non-exclusive surface positioned at `(x, y)` relative to the assigned output (normalized `0.0-1.0` or logical `px`).
* `overlay_interactive`: Renders above normal windows (and fullscreen if permitted by compositor) while accepting pointer/touch hits only on the sidebar geometry.
* `overlay_passthrough` (Ghost Mode): Renders above windows with an **empty input region** so all clicks/drags pass through to underlying apps. Must be toggleable via hotkey/IPC (`set_passthrough`) or configured with selective hit-rect punching (buttons interactive, margins pass-through).
* **Idle Behavior:** Optional `idle_opacity` (`0.0-1.0`) triggered after `idle_after_ms` of no interaction; restores to `1.0` on hover, key-nav, or action dispatch.

### FR-3: Stacked Panel Navigation

* Each instance maintains an independent **navigation stack** (`string[]` of panel IDs).
* Operations: `push(panel_id)`, `pop()`, `pop_to_root()`, `replace_root(panel_id)`.
* Keep a non-scrolling title row in all view modes, including Grid. Example layout is `GNOME › Workspaces ▾ | [Lock] [Home] [Back]`. Truncate long breadcrumbs before obscuring the controls. Home returns to the current profile root and Back pops one level. Both are harmless at the root.
* Clicking the profile title opens a drop-down with profile names, icons, current selection and Automatic. Choosing a profile loads its root and locks it. Automatic releases the lock and evaluates the focused window again. Dismiss without changing state on cancellation. Preserve keyboard focus in the target application.
* Set `globals.submenu_mode` to `page` or `inline`. Existing configurations default to page. A panel can override the default with its own `submenu_mode`. Omit the field for inheritance.
* Inline navigation inserts a labeled, color-accented block below the opener row and moves subsequent rows down. Highlight the opener, collapse on repeat and replace a sibling branch atomically. Keep one branch open per instance. Activating an ancestor button dismisses its inline descendants immediately and runs the selected action once. Global, profile and pinned shortcuts and header controls dismiss the whole inline branch on the current page. Preserve explicit navigation, confirmation checks and the return policy for actions inside the submenu. Use the existing stack for Back, Home, locking, focus changes and depth limits. Show the page breadcrumb and separate inline titles.
* Include visible ancestors and their expanded button IDs in `inline_parents`. Accept button IDs from those panels with the same confirmation policy. Assign slots and keyboard hints to the deepest panel. Page boundaries hide ancestors and reject their buttons.
* **Return after action.** A submenu's `return_to_root` boolean defaults to false. A panel button may inherit it (field absent), force Home (true), or stay (false). After successful dispatch, return immediately to the root of the originating profile, preserving its lock. Keep the menu open on failure, rejected confirmation or cancellation. Never override explicit stack/profile navigation, a newer selection or a focus-driven profile change. A sequence counts as one action. Toolbar and pinned buttons do not inherit submenu behavior.
* Enable this option on the GNOME Workspaces panel so selecting a workspace returns home. Allow individual controls, such as repeated workspace moves, to opt out.
* **Cycle/Orphan Safety:** Daemon rejects or warns on config load if a `push` target does not exist or exceeds max stack depth (default `8`).

### FR-4: Pinned Application Shortcuts & Commands (Dock / Pin Strip)

* Users can **pin** application launchers, shortcuts, or shell commands so they remain accessible regardless of active-window auto-follow or submenu depth.
* **Pin Scope:**
  * `global_pinned`: Persists across all instances, monitors, and panel stack depths.
  * `instance_pinned`: Persists on a specific sidebar instance (e.g., dedicated macropad) across panel stack depths.
  * `app_pinned`: Pinned to a specific `app_id`/class and shown whenever that application is the target window.
* **Pin Management Operations:**
  * Runtime `pin_item` / `unpin_item` / `reorder_pinned` via UI context menu, CLI, or IPC.
  * Support pinning **existing buttons** from any panel, **`.desktop` application launchers**, **key combos/gestures**, and **arbitrary commands** (`exec` with `args`, `cwd`, `env`, and optional `notify_on_error`).
  * **Persistence:** User-pinned items can be saved to a dedicated state/overlay file (e.g., `~/.local/state/macro-deck/pins.json`) or merged declaratively in config so hot-reloads do not wipe user pins.
  * **Layout:** Render pinned items in a dedicated **Pin Strip** (top/bottom dock or collapsible rail) with optional dedicated key hints (e.g., `F1-F6` or `Alt+1-6`) so they do not collide with the active panel's `1-9` slots.

### FR-5: Active Window Tracking & Focus Preservation

* **Zero Focus Stealing:** Interacting with the sidebar via mouse or touch **must never move keyboard focus** away from the target application.
* **Target Window Scope:**
  * `focused_global`: Track whichever window has global focus across all monitors (essential for dedicated macropad screens).
  * `focused_on_output`: Track the last-focused window on the sidebar's own monitor.
* **Auto-Follow & Pin:**
  * When unpinned, changing active window evaluates `window_rules` (regex match on `app_id`/`class` and `title`) and updates the stack root.
  * When **Pinned** (stack lock), focus changes do not alter the visible panel stack.
  * **Drag Safety:** Pause auto-follow while any primary pointer button is held.

### FR-6: Action Execution & Touchpad Emulation

* Supported action types:
  * `shortcut` injects a key chord, including `Ctrl+Alt+Shift+Space`. Press modifiers before the final key and release keys in reverse order, including cleanup on failure. A button activation binding is separate from the chord it emits.
  * `launch_app`: Launch by `.desktop` ID or executable path (with optional focus/workspace routing).
  * `exec`: Run a command (`argv[]`, `cwd`, `env`, `detach: true`).
  * `sequence`: Ordered list of actions with configurable `delay_ms` between steps.
  * `wm_command`: Backend-agnostic WM intents (`focus_workspace`, `move_window_to_workspace`, `toggle_float`, `close_window`, `exec`).
  * `gesture`: Synthetic touchpad/pointer emulation (`scroll`, `hscroll`, `zoom`/pinch, `swipe_left`, `swipe_right`) with configurable `delta`, `steps`, and `interval_ms`.
  * `modifier_toggle`: Sticky/one-shot `Ctrl`, `Alt`, `Shift`, `Super` that automatically clears after the next dispatched action (unless locked).
  * `stack_op`: `push`, `pop`, `home`.
  * `select_profile` selects a profile or automatic matching (FR-8).
* **Safe-Lock Guard:** Buttons flagged `safe_lock: true` require explicit confirmation. The GNOME preview uses a second activation within 600 ms. See FR-10 for future gesture bindings.

### FR-7: Keyboard-First Navigation

* Every visible panel button maps to a slot key (`1-9`, `0`, or custom key hint); pinned items support optional dedicated bindings.
* Dedicated navigation bindings:
  * Enter/exit modal grid mode (e.g., `Super+M`).
  * `Backspace` pops stack; `Escape` exits modal mode or resets to root.
* Show key-hint badges (`[1]`, `[2]`, `[Bksp]`) automatically when modal keyboard navigation is active.
* **Modifier Release Hygiene:** Before injecting a `shortcut` or `gesture` triggered by a hotkey, wait for or explicitly release held trigger modifiers (`Super`, `Alt`) to avoid stuck keys or unintended chords.

### FR-8: Fixed toolbar and profile shortcuts

- Side docks stack GNOME, Settings and Help on a single row followed by a separator, independently scrollable global shortcuts and top pins, the profile title with Lock, Home and Back, profile shortcuts, scrolling profile content and the optional trackpad. Keep application-specific pins with the profile. Honor explicit bottom pin placement.
- Top and bottom docks arrange the global controls, profile and optional trackpad side by side. Keep profile tools visible across submenu changes, use the displayed profile when locked and refresh on selection. Always retain access to Help, Settings, GNOME and the profile lock. Help shows the current execution mode, navigation, keyboard controls, profile installation and touchscreen requirements. Close it with Help or Escape.
- Allow users to add, edit, reorder and remove buttons in either toolbar from the editor. Each has a unique ID, accessible label, icon, optional key hint, confirmation setting and a normal action. Use `select_profile` with `profile` set to a root ID to select and lock it, or `@auto` to resume matching.
- Accept theme, desktop, local, Unicode and bundled icons on profile entries and toolbar buttons. Export profile icons and extras with the profile. Exclude global tools. Include toolbar actions in trust review and validation, including nested commands. Never execute an imported action during installation.
- State snapshots include the merged `toolbar` array, `global_toolbar_count` and available profile IDs, titles and icons. Resolve toolbar buttons through `trigger_button` without consuming panel slots. Reject stale or hidden buttons. Honor mock mode, safe-lock and key-release handling.

- Size profile shortcuts using the profile grid metrics. Allow horizontal scrolling on overflow. Start the shared shortcut strip empty. Group Magnifying Lens, Zoom in, Zoom out and Normal size under GNOME → Accessibility.
- Default `placement.fullscreen` to false. On a secondary monitor, offer a maximize/restore arrow and an Appearance setting. Fill the monitor without reserving the entire display as a strut. Preserve dock dimensions and revert to them on the primary monitor, including after disconnection.

### FR-9: On-screen trackpad

- Each instance may enable a dedicated trackpad. The default is off. On side docks configure `trackpad.position` as left, right, top or bottom relative to the scrolling content. On horizontal docks use `trackpad.horizontal_position` set to left or right (default). Allow configurable size, pointer sensitivity and an optional transient path trail. Keep the toolbar and header accessible.
- Expose `trackpad.stable_cursor` (default true) under pointer movement. In real mode, keep a single non-interactive pointer at the desktop cursor position during touch gestures and for 250 ms between strokes. Release cursor control on cancellation, pad destruction or inactivity. Defer to GNOME when magnification is active or stabilization is off. Keep this independent of trails.
- Configure `sensitivity` (0.1–10, default 2.2) and velocity-dependent `acceleration` (0–4, default 1.2, zero for constant gain).
- Map `tap`, `double_tap` and `hold` independently to none, left, right, middle or double click, copy, paste, cut, select all or undo. The example maps them to left click, left click and copy. Omitted alternate actions are disabled. Configure `double_tap_ms` (150–600, default 280) and `hold_ms` (300–2000, default 550).
- Tolerate finger jitter below 12 logical pixels. A hold fires once and consumes release. Count nearby taps within 40 pixels as a pair within the configured interval. Equal bindings fire once immediately. A different enabled double-tap binding defers the single action. Prevent pointer clicks inside the pad.
- One touch moves the pointer relatively. A short stationary tap clicks at the pointer. Two fingers scroll along either axis or pinch to zoom. A three-finger swipe switches workspaces horizontally or opens/closes Activities vertically. Dispatch at most one workspace or overview action per swipe. Cancel on interrupted contact and suppress accidental taps after a multi-finger gesture.
- Use distinct temporary trail colors per contact and a fading mouse path over the pad. Never record coordinates in logs or reports. Mock mode displays feedback without moving the pointer, clicking, changing workspaces or emitting key events. Real gestures require a compositor input backend and independent touch contacts.

### FR-10: Alternate button actions (future Milestone 5)

- Optionally assign independent long-press and double-tap actions to a button. Configure hold duration, double-tap window and contact debounce delay. Allow per-button overrides of global timing defaults. Existing buttons retain immediate single activation when no alternate action is configured.
- Fire at most one action per recognized interaction. Suppress contact bounce, cancel a hold on drag or cancellation, and defer the single action only when needed to disambiguate a double tap. Never send an extra single action after a hold or double tap.
- Preserve safe-lock confirmation. An alternate gesture cannot also confirm the primary action. Keep the current confirmation mechanism until this milestone. Test threshold boundaries with mouse and touch, cancellation, and exactly-once dispatch.

## 3. Non-Functional Requirements

| Category | Target |
| :--- | :--- |
| **Input Latency** | `< 25 ms` from button press / submap key to action dispatch (excluding intentional macro delays) |
| **Memory Footprint** | Daemon `< 30 MB` RSS; UI layer `< 80 MB` RSS per instance |
| **Hot Reload** | Config edits apply within `250 ms` without resetting pinned stacks or user-pinned items |
| **Crash Recovery** | If UI crashes, daemon retains stack and pin state; UI reconnects to socket with exponential backoff |
| **Security** | Unix socket created in `$XDG_RUNTIME_DIR/macro-deck.sock` with mode `0600`; zero `sudo` required at runtime |
| **Observability** | In-memory ring buffer of last `20` dispatched events (`timestamp`, `instance_id`, `action`, `target_app`, `result`) |

---

## 4. Configuration Schema (JSON)

```json
{
  "version": 1,
  "globals": {
    "max_stack_depth": 8,
    "default_key_hints": ["1", "2", "3", "4", "5", "6", "7", "8", "9"],
    "hotplug_debounce_ms": 400,
    "audit_buffer_size": 20,
    "pins_state_path": "~/.local/state/macro-deck/pins.json"
  },
  "toolbar": [],
  "profiles": {
    "default_root":{"icon":"view-app-grid-symbolic"}
  },
  "instances": [
    {
      "id": "primary_rail",
      "label": "Main Sidebar",
      "output_policy": {"mode":"primary"},
      "placement": {
        "mode": "docked",
        "edge": "right",
        "width_px": 220,
        "height_px": 260,
        "columns": 2,
        "floating_xy": null,
        "z_layer": "overlay",
        "input_passthrough": false,
        "idle_opacity": 0.85,
        "idle_after_ms": 5000
      },
      "pin_strip": {
        "enabled": true,
        "position": "top",
        "allow_runtime_pin": true
      },
      "target_window_policy": "focused_global",
      "auto_follow": true,
      "stack_policy": "per_instance"
    }
  ],
  "pinned_items": [],
  "window_rules": [],
  "panels": {
    "default_root": {
      "title": "System",
      "buttons": [
        { "id": "b_back", "label": "Back", "icon": "go-previous", "action": { "type": "shortcut", "combo": "Alt+Left" } },
        { "id": "b_win", "label": "Window", "icon": "window", "action": { "type": "stack_op", "op": "push", "panel": "wm_root" } }
      ]
    },
    "wm_root": {
      "title": "Window",
      "buttons": [
        { "id": "wm_float", "label": "Float", "action": { "type": "wm_command", "cmd": "toggle_float" } },
        { "id": "wm_ws_next", "label": "WS +1", "action": { "type": "wm_command", "cmd": "workspace_rel", "value": 1 } }
      ]
    }
  }
}
```

---

## 5. IPC Protocol (Newline-Delimited JSON)

Transport: `$XDG_RUNTIME_DIR/macro-deck.sock` (mode `0600`).

### Client -> Daemon Commands

```json
{"id": 1, "cmd": "subscribe", "instance_id": "primary_rail"}
{"id": 2, "cmd": "trigger_slot", "instance_id": "primary_rail", "slot": 1}
{"id": 3, "cmd": "trigger_button", "instance_id": "primary_rail", "button_id": "tab_close"}
{"id": 4, "cmd": "stack_op", "instance_id": "primary_rail", "op": "pop"}
{"id": 5, "cmd": "set_pin", "instance_id": "primary_rail", "pinned": true}
{"id": 6, "cmd": "pin_item", "item": {"id": "pin_git_status", "scope": "global_pinned", "label": "Git Status", "action": {"type": "exec", "argv": ["notify-send", "Git", "Checking..."], "detach": true}}}
{"id": 7, "cmd": "unpin_item", "item_id": "pin_git_status"}
{"id": 8, "cmd": "reorder_pinned", "scope": "global_pinned", "ordered_ids": []}
{"id": 9, "cmd": "set_passthrough", "instance_id": "primary_rail", "enabled": true}
{"id": 10, "cmd": "set_mode", "instance_id": "primary_rail", "mode": "floating"}
{"id": 11, "cmd": "replay_last", "instance_id": "primary_rail"}
{"id": 12, "cmd": "reload_config"}
```

### Daemon -> Client State Snapshot Event

Example after importing the optional Firefox profile.

```json
{
  "event": "state_update",
  "instance_id": "primary_rail",
  "active_window": { "app_id": "firefox", "title": "Docs - Mozilla Firefox", "output": "DP-1" },
  "pinned": false,
  "passthrough": false,
  "mode": "docked",
  "stack": ["firefox_root", "firefox_tabs"],
  "pinned_items": [],
  "active_modifiers": ["Ctrl"],
  "key_nav_active": true,
  "panel": {
    "id": "firefox_tabs",
    "title": "Tabs",
    "buttons": [
      { "slot": 1, "key": "1", "id": "tab_new", "label": "New", "safe_lock": false },
      { "slot": 2, "key": "2", "id": "tab_close", "label": "Close", "safe_lock": false }
    ]
  }
}
```

---

## 6. Compositor Implementation Guidelines

### Desktop detection, packaging and startup

* Ship a per-user archive containing the native binaries, both frontends, editor, defaults and dependency guide with a separate SHA-256 checksum. Record architecture and glibc requirements. Validate before installation and preserve user configuration on upgrade.
* Detect GNOME or Hyprland from the active Wayland session. Check the display, desktop tools, frontend, editor, shortcut backend and launcher dependencies before real desktop startup. Return a nonzero exit code and actionable errors on failure. Support explicit headless operation and mock testing. Expose checks through the CLI and diagnostics.
* Resolve unmatched windows and automatic selection to `default_root` on GNOME or `hyprland_root` on Hyprland. Application rules and profile locks take priority. Supply the Hyprland profile for existing installations without rewriting the configuration on startup.

### Hyprland Backend

* **UI:** Quickshell or AGS/Astal using `wlr-layer-shell`.
  * Set `keyboard_interactivity: none` so clicks never steal focus.
  * For `docked`, reserve the width on side edges or the height on horizontal edges, `layer: top` (or `overlay`).
  * For `overlay_passthrough`: set surface input region to empty (`cairo_region_create()` / empty mask).
* **Window Tracking:** Read initial state from `hyprctl activewindow -j` and stream live events from `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/.socket2.sock` (`activewindow>>`, `focusedmon>>`, `monitoradded>>`, `monitorremoved>>`).
* **Keyboard Submap:**

  ```ini
  bind = SUPER, M, submap, macro_grid
  submap = macro_grid
  bind = , 1, exec, macro-deckctl trigger_slot primary_rail 1
  bind = , 2, exec, macro-deckctl trigger_slot primary_rail 2
  bind = , BackSpace, exec, macro-deckctl stack_op primary_rail pop
  bind = , Escape, submap, reset
  submap = reset
  ```
* **Action Dispatch:** Use `hyprctl dispatch` for WM commands (`togglefloating`, `workspace`), `sendshortcut` for native Wayland key binds where supported, `gtk-launch` / `gio launch` for `.desktop` apps, detached process spawning for commands, and `ydotool` / `uinput` for cross-app shortcuts and touchpad scroll/zoom gestures.

### GNOME Shell Backend

* **UI:** GNOME Shell Extension (`metadata.json` targeting current GNOME Shell API).
  * For `docked`: `Main.layoutManager.addChrome(panel, { affectsStruts: true, trackFullscreen: false })`.
  * For `floating` / `overlay_passthrough`: `affectsStruts: false`; toggle `reactive: false` on root container for full pass-through (or leave `reactive: true` only on child `St.Button` widgets).
  * Always set `can_focus: false` on every button and container to prevent focus theft.
* **Window Tracking:** Listen to `global.display.connect('notify::focus-window', ...)` and read `win.get_wm_class()`, `win.get_title()`, and `win.get_monitor()`.
* **Keyboard Navigation:** Register modal keybindings with `Main.wm.addKeybinding(...)` (`Shell.ActionMode.NORMAL`); swap active bindings dynamically when entering/exiting grid mode.
* **Action Dispatch:** Execute WM ops and `.desktop` app launches via Mutter/Shell APIs inside the extension (or daemon bridge); run detached commands via daemon `exec` adapter; send synthetic keyboard combos and touchpad gestures over the daemon's `uinput`/`ydotool` adapter.

### Input Injection (`uinput` / `ydotoold`) Setup

* Create a udev rule so no `sudo` is needed:

  ```udev
  KERNEL=="uinput", GROUP="input", MODE="0660", OPTIONS+="static_node=uinput"
  ```
* Add the user to the `input` group and run `ydotoold` as a systemd user service.
* Implement a small **key-up watchdog** in the daemon: if a macro fails mid-sequence, automatically send key-up for all pressed modifiers (`Ctrl`, `Alt`, `Shift`, `Super`).

---

## 7. Implementation Milestones

1. **Milestone 1 - Rust daemon and CLI with real actions.** Build `macro-deckd` and `macro-deckctl` in a Cargo workspace. Implement strict JSON validation, hot reload, navigation stacks, persistent user pins, Unix socket IPC and simulated window tracking. Support real actions from the CLI as described below.
2. **Milestone 2 - Advanced input and macros.** Add delayed sequences, sticky modifiers, scroll, zoom and swipe gestures.
3. **Milestone 3 - GNOME Shell frontend.** Build the GJS sidebar and pin strip, integrate focus tracking, keyboard navigation and GNOME window management through the Shell bridge.
4. **Milestone 4 - Hyprland frontend.** Build the Quickshell sidebar and pin strip, integrate socket2 tracking, submaps, output hotplug and Hyprland window management.
5. **Milestone 5 - Polish and optional press gestures.** Implement FR-10. Add `overlay_passthrough` toggle, idle opacity, drag-safety pause, runtime pin/unpin/reorder UI, audit replay buffer, and visual button feedback.

---

### Milestone 1 action contract

The CLI triggers configured buttons by slot or ID through the daemon. Both GNOME and Hyprland sessions use the same action definitions without requiring a sidebar or compositor-specific window management adapter.

* **Commands (`exec`)** — Spawn executables and executable scripts directly from `argv`, preserving argument boundaries. Support `cwd`, `env` and detached execution. Shell syntax requires an explicit interpreter, for example `["/bin/sh", "-c", "date | logger"]`.
* **Applications (`launch_app`)** — Launch installed applications by desktop ID through GIO or by executable path with arguments. Workspace routing and focusing existing windows belong to the desktop milestones.
* **Keyboard shortcuts (`shortcut`)** — Send combinations such as `Ctrl+Shift+P` through `ydotoold` to the window with keyboard focus at dispatch time. Locking a panel freezes navigation only. Simulated focus events affect panel selection only. Wait for trigger modifiers to clear and release injected keys on failure.
* **Safety and feedback** — Enforce `safe_lock` before dispatch, including CLI triggers. Require explicit confirmation for guarded CLI actions. Report launch failures, unavailable input backends and unsupported action types through IPC and a nonzero CLI exit status. Never request sudo at runtime. Detached execution reports spawn status only.
* **Mock mode** — With `macro-deckd --mock`, simulate external actions and record dispatch results without launching processes, opening applications or injecting input. Keep navigation, validation and confirmation checks active.

## 8. Acceptance Test Checklist

### Milestone 1

* Trigger a configured command and executable script through the CLI. Verify arguments containing spaces, working directory, environment overrides and detached execution.
* Launch an installed application by desktop ID and by executable path with arguments. Repeat on GNOME and Hyprland when each session is available.
* Schedule a CLI trigger with a short delay, focus a text editor, then verify that `Ctrl+A` selects its text even with the panel locked. Verify no modifiers remain pressed.
* Verify that an unknown desktop ID, missing executable or unavailable input backend produces a clear CLI error and the daemon remains responsive.
* Verify that an unconfirmed guarded action has no side effects. Repeat the action tests in mock mode and verify simulated results without external effects.

### Desktop integration and full release

* Clicking any sidebar button leaves keyboard focus inside the previously active text editor/terminal (`Ctrl+C`/`Ctrl+V` lands in the app, not the sidebar).
* Pushing 2 submenus (`Root > A > B`), pressing `Backspace` returns to `A`, clicking `Home` returns to `Root`.
* Pinning an application shortcut or command remains visible across submenu navigation, auto-follow window switches, and daemon config reloads.
* With the optional Firefox and VS Code profiles installed, switching focus between Firefox and VS Code automatically switches the root panel when unpinned, and leaves the panel unchanged when **Pinned**.
* Unplugging a pinned secondary monitor moves the sidebar to the fallback monitor without losing the current stack state or pinned items.
* Enabling `overlay_passthrough` allows clicking directly through the sidebar onto underlying windows while hotkey/IPC macro triggers still execute.
* Triggering a `safe_lock: true` button with a single click is rejected until confirmed by a second activation within 600 ms in GNOME.
* From a locked profile, use a toolbar chord inside a submenu. Check that inline expansions collapse, page-style menus stay open and injected keys release in reverse order. Switch profiles from the title and verify extra tools change while global tools remain.
* Verify Workspaces returns home after a successful selection. Test a Stay override, failure, cancellation and navigation during a delayed action.
* Exercise all four dock edges and trackpad positions. Check reserved space, independent contacts, mock isolation, tap suppression after multi-touch, and trail expiry.

## 9. Desktop profiles and customization (Milestone 3 expansion)

These requirements extend the original GNOME preview. The daemon owns configuration, selection and validation. Each compositor supplies window metadata, resolves icons and implements native actions. Keep profile files portable across GNOME and Hyprland sessions.

### 3.1 Appearance and navigation

- Group Appearance controls by display and dock, profile buttons and navigation, trackpad, and draft preview. Separate these groups with horizontal dividers. Group trackpad placement, pointer movement and one-finger gestures together. Put logging level in Diagnostics.

- Configure profile tiles with `globals.view_mode` and global actions with `globals.global_view_mode`. Each supports `grid`, `compact`, `detailed` and `text`. The profile `show_icons` switch leaves global appearance unchanged.
- For Grid and Compact use `globals.button_size_px` and `globals.global_button_size_px` independently. Zero enables auto sizing. Fixed sizes are 36–128 logical pixels, clamped to available width with automatic wrapping. Only auto-sized profile tiles on side docks use the configured column count. Text and Detailed adapt to content height.
- Resolve theme names, application icons from desktop IDs, local SVG/PNG, Unicode/emoji and bundled icons. Give every button an accessible label, a fallback and a hover description including any shortcut.
- Keep the customizable action bar and the profile navigation row fixed above scrolling content. GNOME, settings and the profile lock stay accessible. Place Home and Back beside the title as specified in FR-3.

### 3.2 GNOME profile

- Provide application switching through the native switcher, previous app, Activities, native app grid, show desktop, window minimize/maximize/restore/fullscreen/always on top/tiling/close and monitor moves.
- Provide previous/next and numbered workspaces, moving windows between workspaces, lock, Settings, notifications, Quick Settings, volume, mute, brightness, media transport, screenshots, area capture, screen recording and clipboard shortcuts. Group sample gesture and modifier buttons in Macros. Keep the default pin list empty. List configuration pins separately from toolbar actions in Global and allow removal.
- System provides native GNOME Switch User, Log Out, Suspend, Restart and Power Off commands. Require confirmation and respect GNOME restrictions. Guard destructive actions. Report unsupported commands. Mock mode must not execute them.

- Provide a Magnifying Lens toggle in the GNOME Accessibility submenu (`wm_command` with `cmd` set to `magnifying_lens`). Reflect GNOME’s `org.gnome.desktop.a11y.magnifier` preference `lens-mode`, including external changes. Enable both lens mode and magnification with one press. Preserve an existing factor above 1× or use 1.25×. Disable both on the next press. Highlight only while both are enabled.
- Accessibility provides the GNOME on-screen keyboard, full desktop zoom in and out, normal size, high contrast, reduced motion and a link to GNOME accessibility settings. Use 25 percentage point steps up to 32×, disabling magnification at 100%. Reflect the GNOME toggle state and keep mock mode free of desktop preference changes.

### 3.3 Recognition and selection

- A profile is a root panel with its reachable subpanels and ordered window rules. Allow manual selection with locking and a return to automatic selection.
- Match the focused window by desktop application ID, GTK application ID, window class or Wayland app ID, executable basename, then window title. Use regexes, skip missing fields, preserve configuration order for ties and honor additional title constraints. Fall back to the GNOME default panel. Only use information supplied by the compositor, including titles for browser-specific rules. No browsing history or URL inspection.
- Provide `macro-deckctl inspect-window` for live identifiers, matched rule and profile. Do not copy these identifiers into diagnostic archives.

### 3.4 Settings

- Offer quick sidebar controls plus a GTK4/Libadwaita editor for global appearance, layout, automatic following, profile selection, rules, and diagnostics.
- Create, duplicate and delete profiles. Manage subpanels and buttons, reorder by drag and drop, choose icons, record shortcuts, edit sequences and preview changes. Validate before saving, preserve unrelated settings and reject stale edits. Keep user pins separate.

### 3.5 Community exchange

- Distribute GNOME Files, Firefox and VS Code as separate installable `.macrodeck` files, each in its own repository. Keep application panels, rules, toolbars and shortcuts out of built-in defaults. Preserve existing local copies on upgrades.
- Restore one or all built-in profiles from the bundled defaults. Require confirmation and support editor drafts. Preserve custom profiles, global controls, pins and dock settings. Reject conflicting shared panel edits.
- Import and export a single profile via the GUI and CLI. Use a versioned ZIP with the extension `.macrodeck`, containing manifest.json, profile.json, optional icons, README.md and LICENSE. The manifest declares author, version, application identifiers, description, dependencies and compatibility.
- Require explicit installation approval after review, including commands and scripts nested in sequences. Import never runs an action. Reject malformed or unsafe archives and ID collisions without overwriting installed profiles. Distribute by file sharing and a Git contribution directory. No automatic downloads or publishing.

### 3.6 Verification

Test all visual modes, fallback icons, GNOME controls, mock isolation, focus preservation, manual and automatic matching, atomic settings edits, archive round trips, approval and invalid imports. Document installation, recognition, contribution and desktop-specific limitations.
