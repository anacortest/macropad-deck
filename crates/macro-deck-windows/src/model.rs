use macro_deck_core::{Deck, R, list, read};
use serde_json::{Value as V, json};
use std::{fs, path::PathBuf, time::Instant};

fn original() -> V {
    let mut c: V = serde_json::from_str(include_str!("../../../config/example.json")).unwrap();
    for section in ["panels", "profiles"] {
        c[section]
            .as_object_mut()
            .unwrap()
            .remove("gnome_calendar_root");
    }
    c["globals"]["pins_state_path"] = json!("~/AppData/Local/MacroDeck/pins.json");
    c["globals"]["view_mode"] = json!("compact");
    c["globals"]["global_button_size_px"] = json!(48);
    let i = &mut c["instances"][0];
    i["placement"]["columns"] = json!(4);
    i["placement"]["width_px"] = json!(344);
    i["trackpad"]["enabled"] = json!(true);
    i["trackpad"]["double_tap"] = json!("double_click");
    i["trackpad"]["hold"] = json!("right_click");
    c["panels"]["default_root"]["title"] = json!("Windows");
    c["profiles"]["default_root"]["description"] = json!("Windows desktop and window controls");
    c["profiles"]["clipboard"] = json!({"description":"Text editing"});
    c["window_rules"] =
        json!([{"root_panel":"clipboard","match_executable":"(?i)^notepad[.]exe$"}]);
    for panel in c["panels"].as_object_mut().unwrap().values_mut() {
        let buttons = panel["buttons"].as_array_mut().unwrap();
        for b in buttons {
            b.as_object_mut().unwrap().remove("description");
            match b["label"].as_str().unwrap() {
                "GNOME Settings" => b["label"] = json!("Settings"),
                "Activities" | "Activities Overview" => b["label"] = json!("Task view"),
                "Applications" => b["label"] = json!("Start"),
                "Windows" => b["label"] = json!("Window"),
                "Redo" => b["action"]["combo"] = json!("Ctrl+Y"),
                "Demo" => {
                    b["label"] = json!("Notepad");
                    b["action"] = json!({"type":"wm_command","cmd":"notepad"})
                }
                "Accessibility settings" => {
                    b["action"] = json!({"type":"wm_command","cmd":"accessibility"})
                }
                _ => (),
            }
        }
    }
    c["toolbar"] = json!([
        {"id":"voice","label":"Voice typing","icon":"mic","action":{"type":"shortcut","combo":"Super+H"}},
        {"id":"lens","label":"Magnifier","action":{"type":"wm_command","cmd":"magnifying_lens"}},
        {"id":"zoom_in","label":"Zoom in","action":{"type":"wm_command","cmd":"screen_zoom_in"}},
        {"id":"zoom_out","label":"Zoom out","action":{"type":"wm_command","cmd":"screen_zoom_out"}}
    ]);
    c
}
pub(crate) fn shortcut(id: &str, label: &str, combo: &str, icon: &str) -> V {
    json!({"id":format!("windows_{id}"),"label":label,"icon":icon,"action":{"type":"shortcut","combo":combo}})
}
pub fn defaults() -> V {
    let mut c = original();
    let panels = c["panels"].as_object_mut().unwrap();
    panels.remove("monitors");
    let buttons = panels.get_mut("default_root").unwrap()["buttons"]
        .as_array_mut()
        .unwrap();
    let index = buttons
        .iter()
        .position(|b| b["action"]["panel"] == "monitors")
        .unwrap();
    buttons.splice(
        index..=index,
        [
            shortcut("files", "Files", "Super+E", "U+E8B7"),
            shortcut("search", "Search", "Super+S", "U+E721"),
            shortcut("snap", "Snap layouts", "Super+Z", "U+ECA5"),
            shortcut("tasks", "Task Manager", "Ctrl+Shift+Escape", "U+E9D9"),
        ],
    );
    let work = panels.get_mut("workspaces").unwrap()["buttons"]
        .as_array_mut()
        .unwrap();
    work.retain(|b| b["action"]["cmd"] == "workspace_rel");
    let mut close = shortcut("close_desktop", "Close desktop", "Super+Ctrl+F4", "U+E8BB");
    close["safe_lock"] = json!(true);
    work.extend([
        shortcut("new_desktop", "New desktop", "Super+Ctrl+D", "U+E710"),
        close,
    ]);
    panels.get_mut("desktop").unwrap()["buttons"]
        .as_array_mut()
        .unwrap()
        .extend([
            shortcut("run", "Run", "Super+R", "U+E756"),
            shortcut("quick", "Quick links", "Super+X", "U+E700"),
            shortcut("emoji", "Emoji", "Super+.", "U+E76E"),
            shortcut("minimize_all", "Minimize all", "Super+M", "U+E921"),
            shortcut("restore_all", "Restore all", "Super+Shift+M", "U+E923"),
        ]);
    let media = panels.get_mut("media").unwrap()["buttons"]
        .as_array_mut()
        .unwrap();
    media.retain(|b| {
        !matches!(
            text(&b["action"]["combo"]),
            "BrightnessDown" | "BrightnessUp"
        )
    });
    media.push(shortcut("mixer", "Mixer", "Super+Ctrl+V", "U+E9E9"));
    panels.get_mut("clipboard").unwrap()["buttons"]
        .as_array_mut()
        .unwrap()
        .extend([
            shortcut("history", "History", "Super+V", "U+E81C"),
            shortcut("plain", "Plain paste", "Ctrl+Shift+V", "U+E8A5"),
        ]);
    crate::applications::install(&mut c);
    c
}
// Only replace shipped panels that the user has left intact.
fn migrate(c: &mut V) -> bool {
    let old = original();
    let new = defaults();
    let mut changed = crate::applications::install(c);
    for name in [
        "default_root",
        "desktop",
        "media",
        "clipboard",
        "workspaces",
    ] {
        if c["panels"][name] == old["panels"][name] {
            c["panels"][name] = new["panels"][name].clone();
            changed = true;
        }
    }
    changed
}
#[derive(Clone, Debug)]
pub struct Item {
    pub section: i32,
    pub level: i32,
    pub icon: u16,
    pub label: String,
    pub hint: String,
    pub op: String,
    pub active: bool,
}
impl Item {
    fn new(section: i32, icon: u16, label: &str, op: &str, active: bool) -> Self {
        Self {
            section,
            icon,
            label: label.into(),
            op: op.into(),
            active,
            level: 0,
            hint: String::new(),
        }
    }
}
fn glyph(b: &V) -> u16 {
    let icon = text(&b["icon"]);
    if let Some(hex) = icon.strip_prefix("U+")
        && let Ok(v) = u16::from_str_radix(hex, 16)
    {
        return v;
    }
    match text(&b["label"]) {
        "Switch apps" => 0xe7c4,
        "Window" => 0xe8a7,
        "Task view" => 0xf0e2,
        "Start" => 0xe782,
        "Desktop" => 0xe8a9,
        "Workspaces" => 0xf246,
        "Monitors" => 0xe7f4,
        "System" => 0xe7e8,
        "Accessibility" => 0xe776,
        "Media" => 0xe8d6,
        "Capture" => 0xe722,
        "Clipboard" => 0xe77f,
        "Macros" => 0xe945,
        "Copy" => 0xe8c8,
        "Cut" => 0xe8c6,
        "Paste" => 0xe77f,
        "Select all" => 0xe8b3,
        "Undo" => 0xe7a7,
        "Redo" => 0xe7a6,
        "Voice typing" => 0xe720,
        "Zoom in" => 0xe8a3,
        "Zoom out" => 0xe71f,
        "Magnifier" | "Magnifying Lens" => 0xe721,
        "Normal size" => 0xe73f,
        "On-screen keyboard" => 0xe765,
        "High contrast" => 0xe793,
        "Reduce motion" => 0xe769,
        "Minimize" => 0xe921,
        "Maximize" => 0xe922,
        "Restore" => 0xe923,
        "Fullscreen" => 0xe740,
        "Always on top" => 0xe718,
        "Tile left" | "Previous" | "Move left" | "Previous monitor" | "Swipe left"
        | "Previous app" | "Back" => 0xe72b,
        "Tile right" | "Next" | "Move right" | "Next monitor" | "Swipe right" => 0xe72a,
        "Close" => 0xe8bb,
        "Volume down" => 0xe993,
        "Volume up" => 0xe995,
        "Mute" => 0xe74f,
        "Play / pause" => 0xe768,
        "Previous track" => 0xe892,
        "Next track" => 0xe893,
        "Dim" | "Brighten" => 0xe706,
        "Lock screen" | "Ctrl lock" => 0xe72e,
        "Switch User" => 0xe77b,
        "Log Out" => 0xf3b1,
        "Suspend" => 0xe708,
        "Restart" => 0xe777,
        "Power Off" => 0xe7e8,
        "Settings" | "Accessibility settings" => 0xe713,
        "Notifications" => 0xe7f4,
        "Quick Settings" => 0xe9e9,
        "Screenshot" => 0xe722,
        "Select area" => 0xe8c8,
        "Screen recording" => 0xe714,
        "Show desktop" => 0xe7f4,
        "Shift once" => 0xe752,
        "Notepad" => 0xe70f,
        "Scroll down" => 0xe74b,
        _ if b["action"]["cmd"] == "focus_workspace" => 0xf246,
        _ => {
            if b["action"]["type"] == "stack_op" {
                0xe8b7
            } else {
                0xe8a5
            }
        }
    }
}
pub fn text(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn tile(b: &V, s: &V, section: i32, level: i32, expanded: &V) -> Item {
    let a = &b["action"];
    let mut t = Item::new(
        section,
        glyph(b),
        text(&b["label"]),
        &format!("button:{}", text(&b["id"])),
        b["id"] == *expanded
            || list(&s["active_modifiers"]).contains(&a["modifier"])
            || a["profile"] == s["stack"][0],
    );
    t.level = level;
    t.hint = if matches!(text(&a["cmd"]), "move_relative" | "focus_workspace") {
        "Choose desktop in Task view".into()
    } else if b["safe_lock"] == true {
        "Press twice to confirm".into()
    } else if a["type"] == "stack_op" {
        "Open submenu".into()
    } else if a["combo"].is_string() {
        text(&a["combo"]).replace("Super", "Win")
    } else {
        text(&b["description"]).into()
    };
    t
}
fn add_panel(items: &mut Vec<Item>, s: &V, level: usize) {
    let parents = list(&s["inline_parents"]);
    let p = parents.get(level).unwrap_or(&s["panel"]);
    for b in list(&p["buttons"]) {
        items.push(tile(b, s, 3, level as i32, &p["expanded"]));
        if b["id"] == p["expanded"] && level < parents.len() {
            let mut heading = Item::new(
                4,
                0,
                text(&parents.get(level + 1).unwrap_or(&s["panel"])["title"]),
                "",
                false,
            );
            heading.level = (level + 1) as i32;
            items.push(heading);
            add_panel(items, s, level + 1);
        }
    }
}
pub struct Model {
    pub deck: Deck,
    pub draft: bool,
    pub path: PathBuf,
    pub page: String,
    pub items: Vec<Item>,
    pub status: String,
    pub pending: Option<(String, Instant)>,
    #[cfg(windows)]
    pub running: Option<crate::win::Macro>,
}
impl Model {
    pub fn open(path: PathBuf) -> R<Self> {
        let cfg = if path.exists() {
            read(&path)?
        } else {
            defaults()
        };
        let deck = Deck::load(cfg, None)?;
        let mut m = Self {
            deck,
            draft: false,
            path,
            page: String::new(),
            items: vec![],
            status: String::new(),
            pending: None,
            #[cfg(windows)]
            running: None,
        };
        let mut upgraded = m.deck.config().clone();
        if !m.path.exists()
            || (migrate(&mut upgraded) && Deck::load(upgraded.clone(), Some(&m.deck)).is_ok())
        {
            m.save(upgraded)?
        }
        m.rebuild();
        Ok(m)
    }
    pub fn save(&mut self, cfg: V) -> R<()> {
        if self.draft {
            self.deck = Deck::load(cfg, Some(&self.deck))?;
            return Ok(());
        }
        let deck = self.persist(cfg, self.deck.config(), false)?;
        self.deck = deck;
        Ok(())
    }
    // A settings draft may have been reloaded since the live dock was opened.
    pub fn save_from_settings(&mut self, cfg: V, baseline: &V) -> R<()> {
        self.deck = self.persist(cfg, baseline, true)?;
        Ok(())
    }
    fn persist(&self, cfg: V, expected: &V, require_existing: bool) -> R<Deck> {
        if (require_existing || self.path.is_file()) && read(&self.path)? != *expected {
            return Err("Config changed. Reload first.".into());
        }
        let d = Deck::load(cfg, Some(&self.deck))?;
        let tmp = self.path.with_extension("tmp");
        fs::create_dir_all(self.path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&tmp, serde_json::to_vec_pretty(d.config()).unwrap())
            .and_then(|_| fs::rename(tmp, &self.path))
            .map_err(|e| e.to_string())?;
        Ok(d)
    }
    pub fn snapshot(&self) -> V {
        self.deck.snapshot(self.deck.primary_id()).unwrap()
    }
    pub fn rebuild(&mut self) {
        let s = self.snapshot();
        let mut v = vec![];
        let mut add =
            |section, icon, label, op, active| v.push(Item::new(section, icon, label, op, active));
        add(0, 0xe782, "Windows", "windows", false);
        let full = s["placement"]["fullscreen"] == true;
        add(
            0,
            if full { 0xe73f } else { 0xe740 },
            if full { "Restore dock" } else { "Full screen" },
            "set:placement/fullscreen",
            full,
        );
        add(0, 0xe713, "Settings", "settings", self.page == "settings");
        add(0, 0xe897, "Help", "help", self.page == "help");
        add(0, 0xe8bb, "Close dock", "close", false);
        let count = s["global_toolbar_count"].as_u64().unwrap() as usize;
        let mut extras = vec![];
        let mut bottom = vec![];
        for (i, b) in list(&s["toolbar"]).iter().enumerate() {
            if i < count {
                v.push(tile(b, &s, 1, 0, &V::Null))
            } else {
                extras.push(tile(b, &s, 3, 0, &V::Null))
            }
        }
        if s["pin_strip"]["enabled"] != false {
            for b in list(&s["pinned_items"]) {
                if s["pin_strip"]["position"] == "bottom" {
                    bottom.push(tile(b, &s, 3, 0, &V::Null))
                } else if b["scope"] == "app_pinned" {
                    extras.push(tile(b, &s, 3, 0, &V::Null))
                } else {
                    v.push(tile(b, &s, 1, 0, &V::Null))
                }
            }
        }
        let crumbs = list(&s["breadcrumbs"]);
        let title = crumbs[..crumbs.len() - list(&s["inline_parents"]).len()]
            .iter()
            .map(text)
            .collect::<Vec<_>>()
            .join(" › ");
        let locked = s["pinned"] == true;
        v.push(Item::new(
            2,
            0xe70d,
            &title,
            "profiles",
            self.page == "profiles",
        ));
        v.push(Item::new(
            2,
            if locked { 0xe72e } else { 0xe785 },
            if locked { "Unlock" } else { "Lock" },
            "lock",
            locked,
        ));
        v.push(Item::new(2, 0xe80f, "Home", "home", false));
        v.push(Item::new(2, 0xe72b, "Back", "back", false));
        match self.page.as_str() {
            "profiles" => {
                v.push(Item::new(5, 0xe72c, "Automatic", "profile:@auto", !locked));
                for p in list(&s["profiles"]) {
                    v.push(Item::new(
                        5,
                        0xe8b7,
                        text(&p["title"]),
                        &format!("profile:{}", text(&p["id"])),
                        p["id"] == s["stack"][0],
                    ))
                }
            }
            "help" => {
                for line in [
                    "Using Macro Deck",
                    "Choose a profile from the title.",
                    "Lock keeps it when focus changes.",
                    "Home resets. Back goes up a level.",
                    "Tap twice on guarded actions.",
                    "Scroll with wheel or a touch drag.",
                    "Touchpad",
                    "Slide to move. Tap to click.",
                    "Two fingers scroll or pinch.",
                    "Swipe three to change desktops.",
                    "Settings",
                    "Choose a settings category.",
                    "Use Exchange to share profiles.",
                    "Save changes to update the dock.",
                ] {
                    v.push(Item::new(
                        if line.contains('.') { 6 } else { 4 },
                        0,
                        line,
                        "",
                        false,
                    ))
                }
            }
            _ => {
                v.extend(extras);
                add_panel(&mut v, &s, 0);
                v.extend(bottom)
            }
        }
        self.items = v;
    }
    pub fn toggle_full(&mut self) -> R<()> {
        let mut c = self.deck.config().clone();
        let p = &mut c["instances"][0]["placement"];
        p["fullscreen"] = json!(p["fullscreen"] != true);
        self.save(c)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrade_preserves_custom_panels() {
        let mut c = original();
        c["panels"]["clipboard"]["title"] = json!("My tools");
        assert!(migrate(&mut c));
        let root = list(&c["panels"]["default_root"]["buttons"]);
        assert!(!root.iter().any(|b| b["action"]["panel"] == "monitors"));
        assert!(root.iter().any(|b| b["action"]["combo"] == "Super+E"));
        assert_eq!(c["panels"]["clipboard"]["title"], "My tools");
        assert!(!migrate(&mut c));
        Deck::load(c, None).unwrap();
    }
    #[test]
    fn application_defaults_follow_focus() {
        let mut deck = Deck::load(defaults(), None).unwrap();
        for (exe, root) in [
            ("Explorer.EXE", "windows_explorer"),
            ("msedge.exe", "windows_edge"),
            ("msedgewebview2.exe", "default_root"),
            ("", "default_root"),
        ] {
            deck.focus(&json!({"executable":exe})).unwrap();
            assert_eq!(deck.inspect()["profile"], root);
        }
    }

    #[test]
    fn application_upgrade_keeps_user_rules_and_edits() {
        let mut c = original();
        c["window_rules"]
            .as_array_mut()
            .unwrap()
            .push(json!({"root_panel":"clipboard","match_executable":"^msedge[.]exe$"}));
        assert!(migrate(&mut c));
        c["panels"]["windows_edge"]["buttons"][0]["label"] = json!("My back button");
        c["window_rules"]
            .as_array_mut()
            .unwrap()
            .retain(|r| r["root_panel"] != "windows_explorer");
        assert!(!migrate(&mut c));
        assert_eq!(
            c["panels"]["windows_edge"]["buttons"][0]["label"],
            "My back button"
        );
        let mut deck = Deck::load(c, None).unwrap();
        deck.focus(&json!({"executable":"msedge.exe"})).unwrap();
        assert_eq!(deck.inspect()["profile"], "clipboard");
        deck.focus(&json!({"executable":"explorer.exe"})).unwrap();
        assert_eq!(deck.inspect()["profile"], "default_root");
    }

    #[test]
    fn settings_focus_and_navigation() {
        let path = std::env::temp_dir().join(format!("deck-win-test-{}.json", std::process::id()));
        let mut m = Model::open(path.clone()).unwrap();
        assert!(m.status.is_empty() && m.pending.is_none());
        assert_eq!(
            m.items
                .iter()
                .filter(|i| i.section == 1 && i.icon != 0)
                .count(),
            4
        );
        assert!(
            m.items
                .iter()
                .any(|i| i.op == "set:placement/fullscreen" && !i.active)
        );
        m.toggle_full().unwrap();
        m.rebuild();
        assert!(
            m.items
                .iter()
                .any(|i| i.op == "set:placement/fullscreen" && i.active)
        );
        assert_eq!(
            read(&path).unwrap()["instances"][0]["placement"]["fullscreen"],
            true
        );
        m.toggle_full().unwrap();
        let id = m.deck.primary_id().to_owned();
        m.deck.focus(&json!({"executable":"Notepad.exe"})).unwrap();
        assert_eq!(m.snapshot()["stack"][0], "clipboard");
        m.deck.select(&id, "default_root").unwrap();
        let (a, _, _) = m
            .deck
            .trigger(&id, &json!({"button_id":"gnome_open_workspaces"}))
            .unwrap();
        m.deck.navigate(&id, &a).unwrap();
        m.rebuild();
        assert!(
            m.items
                .iter()
                .any(|i| i.level == 1 && i.label == "Previous")
        );
        let (_, _, collapsed) = m
            .deck
            .trigger(&id, &json!({"button_id":"zoom_in"}))
            .unwrap();
        assert!(collapsed);
        assert!(
            m.snapshot()["inline_parents"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        fs::remove_file(path).unwrap();
    }
}
