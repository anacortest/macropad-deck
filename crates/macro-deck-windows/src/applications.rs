// Windows 11 and Edge keyboard shortcuts, grouped in rows of four.
use crate::model::shortcut;
use macro_deck_core::list;
use serde_json::{Value as V, json};

pub const ROOTS: [&str; 2] = ["windows_explorer", "windows_edge"];

type Key = (&'static str, &'static str, &'static str, &'static str);
const NAVIGATION: &[Key] = &[
    ("back", "Back", "Alt+Left", "U+E72B"),
    ("forward", "Forward", "Alt+Right", "U+E72A"),
    ("refresh", "Refresh", "F5", "U+E72C"),
    ("address", "Address", "Alt+D", "U+E71B"),
];
const EXPLORER: &[Key] = &[
    ("up", "Up folder", "Alt+Up", "U+E74A"),
    ("search", "Search", "Ctrl+E", "U+E721"),
    ("folder", "New folder", "Ctrl+Shift+N", "U+E8F4"),
    ("window", "New window", "Ctrl+N", "U+E78B"),
    ("cut", "Cut", "Ctrl+X", "U+E8C6"),
    ("copy", "Copy", "Ctrl+C", "U+E8C8"),
    ("paste", "Paste", "Ctrl+V", "U+E77F"),
    ("rename", "Rename", "F2", "U+E8AC"),
    ("all", "Select all", "Ctrl+A", "U+E8B3"),
    ("undo", "Undo", "Ctrl+Z", "U+E7A7"),
    ("preview", "Preview", "Alt+P", "U+E890"),
    ("properties", "Properties", "Alt+Enter", "U+E946"),
];
const EDGE: &[Key] = &[
    ("new", "New tab", "Ctrl+T", "U+E710"),
    ("prev", "Prev tab", "Ctrl+Shift+Tab", "U+E76B"),
    ("next", "Next tab", "Ctrl+Tab", "U+E76C"),
    ("close", "Close tab", "Ctrl+W", "U+E8BB"),
    ("reopen", "Reopen", "Ctrl+Shift+T", "U+E7A7"),
    ("duplicate", "Duplicate", "Ctrl+Shift+K", "U+E8C8"),
    ("private", "InPrivate", "Ctrl+Shift+N", "U+E72E"),
    ("mute", "Mute tab", "Ctrl+M", "U+E74F"),
    ("find", "Find", "Ctrl+F", "U+E721"),
    ("favorite", "Favorite", "Ctrl+D", "U+E734"),
    ("history", "History", "Ctrl+H", "U+E81C"),
    ("downloads", "Downloads", "Ctrl+J", "U+E896"),
    ("in", "Zoom in", "Ctrl+=", "U+E8A3"),
    ("out", "Zoom out", "Ctrl+-", "U+E71F"),
    ("reset", "Reset zoom", "Ctrl+0", "U+E71E"),
    ("read", "Read aloud", "Ctrl+Shift+U", "U+E8E8"),
];

pub fn install(c: &mut V) -> bool {
    let mut changed = false;
    for (root, title, pattern, description, keys) in [
        (
            ROOTS[0],
            "File Explorer",
            "(?i)^explorer[.]exe$",
            "Folder navigation and file management",
            EXPLORER,
        ),
        (
            ROOTS[1],
            "Microsoft Edge",
            "(?i)^msedge[.]exe$",
            "Web navigation, tabs and reading",
            EDGE,
        ),
    ] {
        // Never replace a customized profile, including a deliberately removed rule.
        if !c["panels"][root].is_null() || !c["profiles"][root].is_null() {
            continue;
        }
        let buttons: Vec<_> = NAVIGATION
            .iter()
            .chain(keys)
            .map(|(id, label, combo, icon)| shortcut(&format!("{root}_{id}"), label, combo, icon))
            .collect();
        c["panels"][root] = json!({"title":title,"buttons":buttons});
        c["profiles"][root] = json!({"description":description});
        let mut rules = list(&c["window_rules"]).to_vec();
        rules.push(json!({"root_panel":root,"match_executable":pattern}));
        c["window_rules"] = V::Array(rules);
        changed = true;
    }
    changed
}
