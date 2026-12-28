// The modal dialog edits a private Deck. Approved imports are saved immediately.
// Cancel discards only the remaining draft edits. Child dialogs borrow the same draft.
use super::*;
use crate::{exchange, model::defaults};
use macro_deck_core::Deck;

const LABEL: i32 = 0;
const HEADING: i32 = 1;
const FIELD: i32 = 2;
const CHOICE: i32 = 3;
const CHECK: i32 = 4;
const BUTTON: i32 = 5;
const LIST: i32 = 6;
unsafe extern "C" {
    fn settings_dialog(draft: *mut c_void) -> bool;
    fn pref_clear(page: i32);
    fn pref_control(
        kind: i32,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        title: *const u16,
        selected: i32,
    );
    fn pref_entry(id: i32, name: *const u16, selected: bool);
    fn pref_status(text: *const u16);
    fn pref_read(id: i32, kind: i32, text: *mut u16, n: i32) -> i32;
}
struct Setting {
    id: i32,
    path: String,
    choices: Vec<V>,
    old: V,
}
struct Draft<'a> {
    live: &'a mut Model,
    model: Model,
    page: i32,
    fields: Vec<Setting>,
    root: String,
    panel: String,
    panels: Vec<String>,
    selected: usize,
    extra: bool,
    baseline: V,
    message: String,
}
fn control(kind: i32, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, checked: bool) {
    unsafe { pref_control(kind, id, x, y, w, h, wide(label).as_ptr(), checked as i32) }
}
fn label(y: i32, s: &str) {
    control(LABEL, 400, 120, y, 350, 21, s, false)
}
fn title(y: i32, s: &str) {
    control(HEADING, 401, 120, y, 350, 17, s, false)
}
fn button(id: i32, x: i32, y: i32, w: i32, s: &str) {
    control(BUTTON, id, x, y, w, 19, s, false)
}
fn entry(id: i32, s: &str, selected: bool) {
    unsafe { pref_entry(id, wide(s).as_ptr(), selected) }
}
fn status(s: &str) {
    unsafe { pref_status(wide(s).as_ptr()) }
}
fn options(id: i32, x: i32, y: i32, w: i32) {
    control(CHOICE, id, x, y, w, 135, "", false)
}
fn display(v: &V) -> String {
    if let Some(s) = v.as_str() {
        let mut s = s.replace('_', " ");
        if let Some(first) = s.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        s
    } else {
        v.to_string()
    }
}
fn path(key: &str) -> String {
    if key.starts_with("globals/") {
        format!("/{key}")
    } else {
        format!("/instances/0/{key}")
    }
}
impl Draft<'_> {
    fn exchange(&mut self, save: bool) -> R<()> {
        let mut path = vec![0u16; 32768];
        if save {
            fill("Profile.macrodeck", &mut path)?;
        }
        if !unsafe { bundle_path(path.as_mut_ptr(), path.len() as u32, save) } {
            return Ok(());
        }
        let path = PathBuf::from(decode(&path));
        if save {
            let path = crate::exchange::export_path(path);
            crate::exchange::export(self.model.deck.config(), &self.root, &path)
                .map_err(|e| format!("Cannot export to {}. {e}", path.display()))?;
            self.message = format!("Exported {}", path.display());
            let message = wide(&format!(
                "Saved to {}\n\nShow in File Explorer?",
                path.display()
            ));
            if unsafe { reveal_export(wide(&path.to_string_lossy()).as_ptr(), message.as_ptr()) } {
                Command::new("explorer.exe")
                    .arg("/select,")
                    .arg(&path)
                    .spawn()
                    .map_err(|e| format!("Saved, but could not open Explorer. {e}"))?;
            }
        } else {
            return self.import_file(&path);
        }
        Ok(())
    }
    fn import_file(&mut self, path: &std::path::Path) -> R<()> {
        let (_, meta, data) = exchange::review(&self.model, path)?;
        let info = serde_json::to_string_pretty(&json!({"manifest":meta,"profile":data})).unwrap();
        if form(2, text(&meta["root"]), text(&meta["author"]), &info)?.is_some() {
            exchange::install(self.live, &mut self.model, &mut self.baseline, &meta, &data)?;
            let root = text(&meta["root"]);
            self.select(root.to_owned())?;
            let title = text(&data["panels"][root]["title"]);
            self.message = format!("{title} installed.");
            if self.model.deck.config() != &self.baseline {
                self.message.push_str(" Other changes remain unsaved.");
            }
        }
        Ok(())
    }

    fn select(&mut self, root: String) -> R<()> {
        let id = self.model.deck.primary_id().to_owned();
        self.model.deck.select(&id, &root)?;
        self.panel = root.clone();
        self.root = root;
        self.extra = false;
        self.selected = 0;
        Ok(())
    }
    fn field(&mut self, col: i32, y: i32, key: &str, name: &str, values: V) {
        let x = 120 + col * 181;
        let id = 100 + self.fields.len() as i32;
        let path = path(key);
        let old = self
            .model
            .deck
            .config()
            .pointer(&path)
            .cloned()
            .unwrap_or_else(|| {
                if key == "trackpad/horizontal_position" {
                    json!("right")
                } else {
                    defaults().pointer(&path).cloned().unwrap_or(V::Null)
                }
            });
        let choices = list(&values).to_vec();
        if old.is_boolean() {
            control(CHECK, id, x, y + 11, 170, 17, name, old == true);
        } else {
            control(LABEL, 400, x, y, 172, 11, name, false);
            if choices.is_empty() {
                control(FIELD, id, x, y + 12, 166, 16, &display(&old), false)
            } else {
                options(id, x, y + 12, 166);
                for v in &choices {
                    entry(id, &display(v), v == &old)
                }
            }
        }
        self.fields.push(Setting {
            id,
            path,
            choices,
            old,
        });
    }
    fn collect(&mut self) -> R<()> {
        let mut c = self.model.deck.config().clone();
        for field in &self.fields {
            let mut buf = [0u16; 80];
            let kind = if field.old.is_boolean() {
                CHECK
            } else if field.choices.is_empty() {
                FIELD
            } else {
                CHOICE
            };
            let n = unsafe { pref_read(field.id, kind, buf.as_mut_ptr(), 80) };
            let value = match kind {
                CHECK => json!(n == 1),
                CHOICE => field
                    .choices
                    .get(n as usize)
                    .ok_or("Select a value")?
                    .clone(),
                _ => serde_json::from_str::<V>(decode(&buf).trim())
                    .ok()
                    .filter(V::is_number)
                    .ok_or_else(|| format!("Enter a number for {}", field.path))?,
            };
            if value != field.old {
                let (parent, key) = field.path.rsplit_once('/').unwrap();
                if let Some(obj) = c.pointer_mut(parent) {
                    obj[key] = value;
                } else {
                    let (base, group) = parent.rsplit_once('/').ok_or("Missing configuration")?;
                    c.pointer_mut(base).ok_or("Missing configuration")?[group][key] = value;
                }
            }
        }
        if &c != self.model.deck.config() {
            self.model.save(c)?
        }
        Ok(())
    }
    fn appearance(&mut self) {
        title(12, "Appearance");
        label(35, "Dock position and dimensions");
        self.field(
            0,
            51,
            "placement/edge",
            "Screen edge",
            json!(["right", "left", "top", "bottom"]),
        );
        self.field(1, 51, "placement/fullscreen", "Full screen", V::Null);
        self.field(0, 84, "placement/width_px", "Side width (px)", V::Null);
        self.field(
            1,
            84,
            "placement/height_px",
            "Top or bottom height (px)",
            V::Null,
        );
        title(121, "Profile buttons");
        self.field(
            0,
            145,
            "globals/view_mode",
            "Layout",
            json!(["grid", "compact", "detailed", "text"]),
        );
        self.field(
            1,
            145,
            "globals/button_size_px",
            "Size (0 for auto, 36-128 px)",
            V::Null,
        );
        self.field(0, 179, "placement/columns", "Columns (1-32)", V::Null);
        self.field(
            1,
            179,
            "globals/submenu_mode",
            "Open submenus",
            json!(["inline", "page"]),
        );
        self.field(0, 211, "globals/show_icons", "Show icons", V::Null);
        self.field(1, 211, "auto_follow", "Follow focused app", V::Null);
        self.field(0, 238, "pin_strip/enabled", "Show pins", V::Null);
        label(
            261,
            "Use the expand or restore button next to Start on the dock.",
        );
    }
    fn trackpad(&mut self) {
        title(12, "Trackpad");
        self.field(0, 30, "trackpad/enabled", "Enable trackpad", V::Null);
        self.field(1, 30, "trackpad/trail", "Show temporary trail", V::Null);
        self.field(
            0,
            64,
            "trackpad/position",
            "On side docks",
            json!(["bottom", "top", "left", "right"]),
        );
        self.field(
            1,
            64,
            "trackpad/horizontal_position",
            "On top or bottom docks",
            json!(["left", "right"]),
        );
        self.field(
            0,
            98,
            "trackpad/sensitivity",
            "Pointer speed (0.1-10)",
            V::Null,
        );
        self.field(
            1,
            98,
            "trackpad/acceleration",
            "Acceleration (0-4)",
            V::Null,
        );
        self.field(0, 132, "trackpad/size_px", "Size (64-600 px)", V::Null);
        title(171, "One-finger gestures");
        let actions = json!([
            "none",
            "left_click",
            "double_click",
            "right_click",
            "middle_click",
            "copy",
            "paste",
            "cut",
            "select_all",
            "undo"
        ]);
        self.field(0, 193, "trackpad/tap", "Tap", actions.clone());
        self.field(1, 193, "trackpad/double_tap", "Double tap", actions.clone());
        self.field(0, 226, "trackpad/hold", "Hold", actions);
        self.field(
            1,
            226,
            "trackpad/double_tap_ms",
            "Double tap (150-600 ms)",
            V::Null,
        );
        control(LABEL, 400, 120, 263, 104, 13, "Hold (300-2000 ms)", false);
        let id = 100 + self.fields.len() as i32;
        let old = self.model.deck.config()["instances"][0]["trackpad"]["hold_ms"].clone();
        control(FIELD, id, 225, 260, 61, 15, &display(&old), false);
        self.fields.push(Setting {
            id,
            path: path("trackpad/hold_ms"),
            old,
            choices: vec![],
        });
    }
    fn profile_picker(&self) {
        options(80, 120, 38, 172);
        for id in self.model.deck.profiles() {
            entry(
                80,
                text(&self.model.deck.config()["panels"][id]["title"]),
                id == self.root,
            )
        }
    }
    fn buttons_path(&self) -> String {
        let escape = |s: &str| s.replace('~', "~0").replace('/', "~1");
        if self.page == 11 {
            "/toolbar".into()
        } else if self.extra {
            format!("/profiles/{}/toolbar", escape(&self.root))
        } else {
            format!("/panels/{}/buttons", escape(&self.panel))
        }
    }
    fn buttons(&mut self) -> R<()> {
        let c = self.model.deck.config();
        if self.page == 11 {
            title(12, "Global shortcuts");
            label(
                35,
                "These buttons stay visible when the active profile changes.",
            );
            self.field(
                0,
                59,
                "globals/global_view_mode",
                "Layout",
                json!(["grid", "compact", "detailed", "text"]),
            );
            self.field(
                1,
                59,
                "globals/global_button_size_px",
                "Size (0 for auto, 36-128 px)",
                V::Null,
            );
        } else {
            title(12, "Profiles");
            self.profile_picker();
            button(20, 300, 36, 82, "New profile");
            button(21, 387, 36, 83, "Edit profile");
            self.panels = exchange::reachable(c, &self.root, &c["profiles"][&self.root])?
                .into_iter()
                .collect();
            options(81, 120, 64, 172);
            entry(81, "Profile toolbar", self.extra);
            for p in &self.panels {
                entry(
                    81,
                    text(&c["panels"][p]["title"]),
                    !self.extra && *p == self.panel,
                )
            }
            button(22, 300, 62, 82, "New submenu");
            button(23, 387, 62, 83, "Delete profile");
            let rule = list(&c["window_rules"])
                .iter()
                .find(|r| r["root_panel"] == self.root);
            label(
                87,
                &format!(
                    "Executable rule     {}",
                    rule.map_or("Manual selection", |r| text(&r["match_executable"]))
                ),
            );
        }
        control(LIST, 90, 120, 108, 350, 121, "", false);
        let buttons = list(
            self.model
                .deck
                .config()
                .pointer(&self.buttons_path())
                .unwrap_or(&V::Null),
        );
        self.selected = self.selected.min(buttons.len().saturating_sub(1));
        for (n, b) in buttons.iter().enumerate() {
            let a = &b["action"];
            let action = ["combo", "cmd", "panel", "type"]
                .iter()
                .find_map(|k| a[*k].as_str())
                .unwrap_or("");
            entry(
                90,
                &format!("  {}.   {}      {}", n + 1, text(&b["label"]), action),
                n == self.selected,
            )
        }
        for (i, name) in ["Add", "Edit", "Move up", "Move down", "Remove"]
            .iter()
            .enumerate()
        {
            button(31 + i as i32, 120 + 71 * i as i32, 236, 66, name)
        }
        label(262, "Select an item to edit it, or double-click its name.");
        Ok(())
    }
    fn render(&mut self) -> R<()> {
        self.fields.clear();
        unsafe { pref_clear(self.page) }
        match self.page {
            10 => self.appearance(),
            11 | 12 => self.buttons()?,
            13 => self.trackpad(),
            14 => {
                title(12, "Exchange");
                self.profile_picker();
                button(40, 303, 36, 80, "Export...");
                button(41, 390, 36, 80, "Import...");
                label(
                    62,
                    "Extract the suite ZIP first. Browse for a .macrodeck file or paste its full path below.",
                );
                control(FIELD, 91, 120, 84, 260, 17, "", false);
                button(48, 390, 83, 80, "Import path");
                title(115, "Restore defaults");
                label(
                    140,
                    "Choose which built-in profiles to restore. Custom profiles and appearance settings are preserved.",
                );
                button(42, 120, 173, 100, "Windows");
                button(43, 226, 173, 100, "Clipboard");
                button(44, 332, 173, 137, "All built-ins");
                button(46, 120, 200, 100, "File Explorer");
                button(47, 226, 200, 100, "Microsoft Edge");
                label(
                    235,
                    "Install saves a profile immediately. Use Save changes for restores and other edits.",
                );
            }
            _ => {
                title(12, "Diagnostics");
                label(
                    45,
                    "Configuration passes validation. The overlay uses the Windows shell AppBar work area.",
                );
                label(
                    82,
                    &format!(
                        "Profiles     {}        Panels     {}",
                        self.model.deck.profiles().len(),
                        self.model.deck.config()["panels"]
                            .as_object()
                            .unwrap()
                            .len()
                    ),
                );
                label(
                    112,
                    &format!("Configuration file     {}", self.model.path.display()),
                );
                button(45, 120, 151, 121, "Open data folder");
            }
        }
        status(&self.message);
        Ok(())
    }
    fn action(&mut self, id: i32, arg: i32) -> R<bool> {
        self.message.clear();
        self.model.status.clear();
        if id == 16 {
            let cfg = read(&self.model.path)?;
            self.model.save(cfg.clone())?;
            self.baseline = cfg;
            self.select("default_root".into())?;
            self.message = "Reloaded from disk".into();
        } else {
            self.collect()?;
            if id == 1 {
                if read(&self.model.path)? != self.baseline {
                    return Err("Configuration changed on disk. Reload first.".into());
                }
                return Ok(true);
            }
            match id {
                10..=15 => {
                    self.page = id;
                    self.selected = 0;
                }
                80 => {
                    let root = self
                        .model
                        .deck
                        .profiles()
                        .get(arg as usize)
                        .ok_or("Select a profile")?
                        .to_string();
                    self.select(root)?;
                }
                81 => {
                    self.extra = arg == 0;
                    if !self.extra {
                        self.panel = self
                            .panels
                            .get((arg - 1) as usize)
                            .ok_or("Select a panel")?
                            .clone()
                    }
                    self.selected = 0;
                }
                20 => {
                    self.model.editor("newprofile", "")?;
                    let key = text(&self.model.snapshot()["stack"][0]).to_owned();
                    self.select(key)?;
                }
                21..=23 => self.edit_profile(id)?,
                31..=35 => {
                    let n = if id == 31 {
                        0
                    } else {
                        usize::try_from(arg).map_err(|_| "Select a button first")?
                    };
                    self.selected = n;
                    let scope = if self.page == 11 {
                        "global"
                    } else if self.extra {
                        "extra"
                    } else {
                        "panel"
                    };
                    if id <= 32 {
                        let slot = if id == 31 {
                            "new".into()
                        } else {
                            n.to_string()
                        };
                        self.model.editor(&format!("{scope}:{slot}"), &self.panel)?;
                    } else {
                        let mut c = self.model.deck.config().clone();
                        let b = c
                            .pointer_mut(&self.buttons_path())
                            .and_then(V::as_array_mut)
                            .ok_or("Select a button")?;
                        if n >= b.len() {
                            return Err("Select a button".into());
                        }
                        if id == 35 {
                            b.remove(n);
                        } else {
                            let dest = if id == 33 {
                                n.saturating_sub(1)
                            } else {
                                (n + 1).min(b.len() - 1)
                            };
                            b.swap(n, dest);
                            self.selected = dest
                        }
                        self.model.save(c)?;
                    }
                }
                40 | 41 => self.exchange(id == 40)?,
                48 => {
                    let mut buf = vec![0u16; 32768];
                    unsafe { pref_read(91, FIELD, buf.as_mut_ptr(), buf.len() as i32) };
                    let input = decode(&buf);
                    let path = PathBuf::from(input.trim().trim_matches('"'));
                    if !path.is_absolute() || !path.is_file() {
                        return Err("Paste the full path of an existing profile file.".into());
                    }
                    self.import_file(&path)?;
                }
                42..=44 | 46..=47 => {
                    exchange::restore(
                        &mut self.model,
                        match id {
                            42 => "default_root",
                            43 => "clipboard",
                            44 => "all",
                            _ => crate::applications::ROOTS[(id - 46) as usize],
                        },
                    )?;
                    self.message = "Restore staged".into()
                }
                45 => {
                    Command::new("explorer.exe")
                        .arg(self.model.path.parent().unwrap())
                        .spawn()
                        .map_err(|e| e.to_string())?;
                }
                _ => return Ok(false),
            }
        }
        if self.message.is_empty() {
            self.message = if self.model.deck.config() != &self.baseline {
                "Unsaved changes".into()
            } else {
                self.model.status.clone()
            }
        }
        self.render()?;
        Ok(false)
    }
    fn edit_profile(&mut self, cmd: i32) -> R<()> {
        let mut c = self.model.deck.config().clone();
        let root = &self.root;
        match cmd {
            21 => {
                let rule = list(&c["window_rules"])
                    .iter()
                    .position(|v| v["root_panel"] == *root && v["match_executable"].is_string());
                let pattern = rule.map_or("", |i| text(&c["window_rules"][i]["match_executable"]));
                if let Some((name, pattern, desc)) = form(
                    4,
                    text(&c["panels"][root]["title"]),
                    pattern,
                    text(&c["profiles"][root]["description"]),
                )? {
                    if name.trim().is_empty() {
                        return Err("Enter a profile name".into());
                    }
                    c["panels"][root]["title"] = json!(name);
                    c["profiles"][root]["description"] = json!(desc);
                    if let Some(i) = rule {
                        if pattern.is_empty() {
                            c["window_rules"].as_array_mut().unwrap().remove(i);
                        } else {
                            c["window_rules"][i]["match_executable"] = json!(pattern);
                        }
                    } else if !pattern.is_empty() {
                        if c["window_rules"].is_null() {
                            c["window_rules"] = json!([])
                        }
                        c["window_rules"]
                            .as_array_mut()
                            .unwrap()
                            .push(json!({"root_panel":root,"match_executable":pattern}));
                    }
                }
            }
            22 => {
                if let Some((name, icon, mode)) = form(5, "", "", "inline")? {
                    if name.trim().is_empty() || !matches!(mode.trim(), "page" | "inline") {
                        return Err("Enter a name and choose page or inline".into());
                    }
                    let key = format!(
                        "panel_{}",
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap()
                            .as_nanos()
                    );
                    c["panels"][&key] =
                        json!({"title":name,"submenu_mode":mode.trim(),"buttons":[]});
                    let parent = if self.extra { root } else { &self.panel };
                    c["panels"][parent]["buttons"].as_array_mut().unwrap().push(json!({"id":key,"label":name,"icon":icon,"action":{"type":"stack_op","op":"push","panel":key}}));
                    self.model.save(c)?;
                    self.panel = key;
                    self.extra = false;
                    return Ok(());
                }
            }
            _ => {
                if !defaults()["profiles"][root].is_null() {
                    return Err("Built-in profiles cannot be deleted".into());
                }
                if !self.model.deck.profiles().contains(&root.as_str()) {
                    return Err("Choose a profile".into());
                }
                c["profiles"]
                    .as_object_mut()
                    .ok_or("No profiles")?
                    .remove(root);
                if let Some(rules) = c["window_rules"].as_array_mut() {
                    rules.retain(|v| v["root_panel"] != *root)
                }
                let mut owned = exchange::reachable(&c, root, &V::Null)?;
                for other in self
                    .model
                    .deck
                    .profiles()
                    .into_iter()
                    .filter(|s| *s != root)
                {
                    for k in exchange::reachable(&c, other, &c["profiles"][other])? {
                        owned.remove(&k);
                    }
                }
                for k in owned {
                    c["panels"].as_object_mut().unwrap().remove(&k);
                }
                self.model.save(c)?;
                return self.select("default_root".into());
            }
        }
        self.model.save(c)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn settings_event(ptr: *mut Draft, id: i32, value: i32) -> bool {
    let draft = unsafe { &mut *ptr };
    match draft.action(id, value) {
        Ok(done) => done,
        Err(e) => {
            status(&e);
            false
        }
    }
}
pub(super) fn open(m: &mut Model) -> R<()> {
    let mut model = Model::open(m.path.clone())?;
    model.draft = true;
    let baseline = model.deck.config().clone();
    let root = text(&m.snapshot()["stack"][0]).to_owned();
    let mut draft = Draft {
        live: m,
        model,
        baseline,
        page: 10,
        fields: vec![],
        root: String::new(),
        panel: String::new(),
        panels: vec![],
        selected: 0,
        extra: false,
        message: String::new(),
    };
    draft.select(root)?;
    if unsafe { settings_dialog((&raw mut draft).cast()) } {
        let updated = draft.model.deck.config().clone();
        draft.live.save_from_settings(updated, &draft.baseline)?;
        m.status = "Settings saved".into();
    }
    Ok(())
}

#[repr(C)]
struct ButtonForm {
    base: Form,
    choices: *const u16,
    index: i32,
    guard: i32,
    home: i32,
}
unsafe extern "C" {
    fn button_dialog(button: *mut ButtonForm) -> bool;
}
pub(super) fn button_edit(b: &mut V, deck: &Deck) -> R<bool> {
    let d = defaults();
    let mut choices = vec![("Custom shortcut or advanced action".to_owned(), V::Null)];
    for panel in d["panels"].as_object().unwrap().values() {
        for item in list(&panel["buttons"]) {
            let a = &item["action"];
            if a["type"] != "stack_op" {
                choices.push((
                    format!("{}  /  {}", text(&panel["title"]), text(&item["label"])),
                    a.clone(),
                ));
            }
        }
    }
    for p in deck.profiles() {
        choices.push((
            format!("Profile  /  {}", text(&deck.config()["panels"][p]["title"])),
            json!({"type":"select_profile","profile":p}),
        ));
    }
    for (p, panel) in deck.config()["panels"].as_object().unwrap() {
        choices.push((
            format!("Open panel  /  {}", text(&panel["title"])),
            json!({"type":"stack_op","panel":p,"op":"push"}),
        ));
    }
    let names: Vec<u16> = choices
        .iter()
        .flat_map(|(name, _)| wide(&name.replace('\0', " ")))
        .chain([0])
        .collect();
    let a = &b["action"];
    let mut data = ButtonForm {
        base: Form {
            name: [0; 256],
            icon: [0; 256],
            action: [0; 16384],
            mode: 0,
            review: std::ptr::null(),
        },
        choices: names.as_ptr(),
        index: choices
            .iter()
            .position(|(_, value)| value == a)
            .unwrap_or(0) as i32,
        guard: (b["safe_lock"] == true) as i32,
        home: match b["return_to_root"].as_bool() {
            Some(true) => 1,
            Some(false) => 2,
            None => 0,
        },
    };
    fill(text(&b["label"]), &mut data.base.name)?;
    fill(text(&b["icon"]), &mut data.base.icon)?;
    let value = if a.is_null() {
        String::new()
    } else if a["type"] == "shortcut" {
        text(&a["combo"]).into()
    } else {
        serde_json::to_string_pretty(a).unwrap()
    };
    fill(&value.replace('\n', "\r\n"), &mut data.base.action)?;
    if !unsafe { button_dialog(&mut data) } {
        return Ok(false);
    }
    let value = decode(&data.base.action);
    b["label"] = json!(decode(&data.base.name));
    b["icon"] = json!(decode(&data.base.icon));
    b["action"] = if data.index > 0 {
        choices
            .get(data.index as usize)
            .ok_or("Select an action")?
            .1
            .clone()
    } else if value.trim().starts_with('{') {
        serde_json::from_str(&value).map_err(|e| format!("Invalid JSON: {e}"))?
    } else {
        json!({"type":"shortcut","combo":value.trim()})
    };
    b["safe_lock"] = json!(
        data.guard == 1
            || matches!(
                text(&b["action"]["cmd"]),
                "restart" | "power_off" | "logout" | "suspend" | "switch_user" | "lock_screen"
            )
    );
    if data.home == 0 {
        b.as_object_mut().unwrap().remove("return_to_root");
    } else {
        b["return_to_root"] = json!(data.home == 1)
    }
    Ok(true)
}
