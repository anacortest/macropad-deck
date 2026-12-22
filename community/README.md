# Contributing profiles

Share a single .macrodeck file or contribute an unpacked directory here through Git. Use a short directory name, stable globally unique panel/button IDs and a license covering both your macros and artwork. Do not include private paths, passwords or credentials.

The [Text Editor example](text-editor/) contains a manifest, rules, a root panel and a portable SVG. Build the example from the repository root.

```sh
mkdir -p target
(cd community/text-editor && zip -q ../../target/text-editor.macrodeck manifest.json profile.json README.md LICENSE icons/*)
```

With a mock daemon running, preview the package and read the complete actions before approval.

```sh
target/release/macro-deckctl import-profile target/text-editor.macrodeck
target/release/macro-deckctl import-profile target/text-editor.macrodeck --approve
target/release/macro-deckctl select-profile primary_rail community_text_editor
target/release/macro-deckctl select-profile primary_rail @auto
```

The first invocation prints a review and exits with a nonzero status because it did not install anything. Only pass `--approve` for a file you trust. Mock mode still saves imports. For scripted actions use an explicit interpreter such as `{"type":"exec","argv":["/bin/sh","-c","notify-send 'Hello'"]}`. Code runs with your user permissions when invoked outside mock mode. Approval does not sandbox a profile. No code runs during import.

## Format 1

- Use ZIP, a maximum of 128 members, 1 MiB per file, 8 MiB uncompressed total, and 10 MiB compressed. Add files directly without directory entries. Include UTF-8 manifest.json and profile.json. README.md, LICENSE and icons/NAME.svg or icons/NAME.png are optional. Icon names use letters, numbers, underscores and hyphens.
- Declare format, root, author, version, description, dependencies, applications and compatibility as in the example. Dependencies are informational. The applications array must match the ordered rule objects without root_panel. Use an empty array for manual profiles.
- The manifest can include a profile icon and a toolbar array of buttons. Toolbar actions appear in the approval review. The global toolbar stays local. A select_profile action needs its destination profile on the receiving system, unless it targets @auto or the imported profile itself.
- The profile contains only panels and window_rules. Each rule targets the profile root. Every subpanel must be reachable by a stack action. The receiver validates the merged configuration and rejects ID conflicts. Exporting default_root prefixes its IDs with shared_gnome_ for side-by-side installation.
- Files written to the local icon store use content-derived names. Deleting a profile leaves shared icons intact. User pins and global settings are excluded. Exported actions retain arguments and environment settings. Inspect them before sharing.
- To submit a profile, fork the project, add your directory and open a pull request on your Git host. Include application version, desktop, matching test and an explanation of executable actions. The project does not automatically publish or download profiles.
