mod settings;
use crate::{
    model::{Model, text},
    pad::{Event, Pad},
};
use macro_deck_core::{R, list, read};
use serde_json::{Value as V, json};
use std::{env, ffi::c_void, path::PathBuf, process::Command, time::Instant};
struct App {
    m: Model,
    pad: Pad,
    focus: V,
}
unsafe extern "C" {
    fn run_dock(state: *mut c_void) -> i32;
    fn add_item(
        section: i32,
        level: i32,
        icon: u16,
        name: *const u16,
        hint: *const u16,
        active: bool,
    );
    fn options(data: *const i32, monitor: *const u16, status: *const u16);
    fn chord(keys: *const u16, n: i32) -> bool;
    fn desktop(cmd: *const u16) -> bool;
    fn mouse(kind: i32, x: i32, y: i32) -> bool;
    fn alert(s: *const u16);
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn string(p: *const u16, len: i32) -> String {
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len as usize) })
}
pub fn run() {
    let Some(base) = env::var_os("LOCALAPPDATA") else {
        return;
    };
    let path = PathBuf::from(base).join("MacroDeck/config.json");
    let model = match Model::open(path) {
        Ok(m) => m,
        Err(e) => {
            unsafe { alert(wide(&e).as_ptr()) };
            return;
        }
    };
    let mut app = App {
        m: model,
        pad: Pad::default(),
        focus: V::Null,
    };
    // All callbacks execute on the window thread while this frame is live.
    let result = unsafe { run_dock((&raw mut app).cast()) };
    if result != 0 {
        std::process::exit(result)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn focus(
    ptr: *mut App,
    p: *const u16,
    n: i32,
    title: *const u16,
    len: i32,
) -> bool {
    let a = unsafe { &mut *ptr };
    let exe = string(p, n).to_lowercase();
    let next = json!({"app_id":exe,"executable":exe,"title":string(title,len)});
    if a.focus == next {
        return false;
    }
    if a.focus["executable"] != next["executable"] {
        a.m.pending = None;
    }
    let old = a.m.snapshot();
    a.focus = next;
    let _ = a.m.deck.focus(&a.focus);
    let s = a.m.snapshot();
    let changed = s["stack"] != old["stack"] || s["pinned_items"] != old["pinned_items"];
    if changed {
        a.m.pending = None;
        a.m.status.clear()
    }
    changed
}
fn number(v: &V, default: i32) -> i32 {
    v.as_i64().unwrap_or(default as i64) as i32
}
fn index(v: &V, choices: &[&str]) -> i32 {
    choices
        .iter()
        .position(|s| *s == text(v))
        .unwrap_or_default() as i32
}
#[unsafe(no_mangle)]
unsafe extern "C" fn refresh(ptr: *mut App) {
    let m = &mut unsafe { &mut *ptr }.m;
    m.rebuild();
    let s = m.snapshot();
    let p = &s["placement"];
    let t = &s["trackpad"];
    let o = &s["output_policy"];
    let edge = ["right", "bottom", "left", "top"];
    let modes = ["grid", "compact", "detailed", "text"];
    let args = [
        index(&p["edge"], &edge),
        number(&p["width_px"], 344),
        number(&p["height_px"], 260),
        number(&p["columns"], 4),
        if s["show_icons"] == false {
            3
        } else {
            index(&s["view_mode"], &modes)
        },
        number(&s["button_size_px"], 0),
        index(&s["global_view_mode"], &modes),
        number(&s["global_button_size_px"], 48),
        if t["enabled"] == true {
            number(&t["size_px"], 140)
        } else {
            0
        },
        index(
            if p["fullscreen"] != true && matches!(text(&p["edge"]), "bottom" | "top") {
                &t["horizontal_position"]
            } else {
                &t["position"]
            },
            &edge,
        ),
        (t["trail"] != false) as i32,
        (p["fullscreen"] == true) as i32,
        (o["mode"] == "active_output") as i32,
    ];
    unsafe {
        options(
            args.as_ptr(),
            wide(text(&o["match"])).as_ptr(),
            wide(&m.status).as_ptr(),
        )
    }
    for item in &m.items {
        unsafe {
            add_item(
                item.section,
                item.level,
                item.icon,
                wide(&item.label).as_ptr(),
                wide(&item.hint).as_ptr(),
                item.active,
            )
        }
    }
}
fn key(k: &str) -> R<u16> {
    Ok(match k.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => 17,
        "shift" => 16,
        "alt" => 18,
        "super" => 91,
        "left" => 37,
        "up" => 38,
        "right" => 39,
        "down" => 40,
        "tab" => 9,
        "enter" => 13,
        "esc" | "escape" => 27,
        "backspace" => 8,
        "delete" => 46,
        "home" => 36,
        "`" => 192,
        "\\" => 220,
        "end" => 35,
        "space" => 32,
        "volumeup" => 175,
        "volumedown" => 174,
        "mute" => 173,
        "playpause" => 179,
        "nexttrack" => 176,
        "previoustrack" => 177,
        "print" => 44,
        "=" => 187,
        "-" => 189,
        "[" => 219,
        "]" => 221,
        ";" => 186,
        "," => 188,
        "." => 190,
        "/" => 191,
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
            s.as_bytes()[0].to_ascii_uppercase() as u16
        }
        s if s.starts_with('f') && matches!(s[1..].parse::<u16>(), Ok(1..=12)) => {
            111 + s[1..].parse::<u16>().unwrap()
        }
        _ => return Err(format!("Unsupported key {k}")),
    })
}
fn keys(s: &str, mods: &[String]) -> R<()> {
    let mut keys = vec![];
    for token in mods.iter().map(String::as_str).chain(s.split('+')) {
        let k = key(token)?;
        if !keys.contains(&k) {
            keys.push(k)
        }
    }
    if unsafe { chord(keys.as_ptr(), keys.len() as i32) } {
        Ok(())
    } else {
        Err("Input blocked or keys held".into())
    }
}
fn system(cmd: &str, value: &V) -> R<()> {
    let prev = value.as_i64().unwrap_or(1) < 0;
    let combo = match cmd {
        "overview" => "Super+Tab",
        "apps" => "Super",
        "switch_apps" | "previous_app" => "Alt+Tab",
        "show_desktop" => "Super+D",
        "fullscreen" => "F11",
        "close_window" => "Alt+F4",
        "tile_left" => "Super+Left",
        "tile_right" => "Super+Right",
        "monitor_rel" => {
            if prev {
                "Super+Shift+Left"
            } else {
                "Super+Shift+Right"
            }
        }
        "workspace_rel" => {
            if prev {
                "Super+Ctrl+Left"
            } else {
                "Super+Ctrl+Right"
            }
        }
        "screen_keyboard" => "Super+Ctrl+O",
        "screen_zoom_in" => "Super+=",
        "screen_zoom_out" => "Super+-",
        "screen_zoom_off" => "Super+Esc",
        "high_contrast" => "Alt+Shift+Print",
        "accessibility" => "Super+U",
        "settings" => "Super+I",
        "notifications" => "Super+N",
        "quick_settings" => "Super+A",
        "screenshot" => "Super+Print",
        "area" => "Super+Shift+S",
        "record" => "Super+Alt+R",
        "notepad" => {
            return Command::new("notepad.exe")
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string());
        }
        "focus_workspace" | "move_relative" => {
            return Err("Use Task view to choose a desktop".into());
        }
        _ => {
            return if unsafe { desktop(wide(cmd).as_ptr()) } {
                Ok(())
            } else {
                Err("Unavailable on this Windows PC".into())
            };
        }
    };
    keys(combo, &[])
}
fn motion(e: Event) -> R<()> {
    let (kind, x, y) = match e {
        Event::Action("none") => return Ok(()),
        Event::Move(x, y) => (0, x, y),
        Event::Wheel(axis, d) => (1 + axis, d, 0),
        Event::Swipe(dir) => {
            return keys(
                match dir {
                    "up" => "Super+Tab",
                    "down" => "Super+D",
                    "left" => "Super+Ctrl+Left",
                    _ => "Super+Ctrl+Right",
                },
                &[],
            );
        }
        Event::Action(action) => match action {
            "left_click" => (4, 0, 0),
            "double_click" => (5, 0, 0),
            "right_click" => (6, 0, 0),
            "middle_click" => (7, 0, 0),
            _ => {
                return keys(
                    match action {
                        "copy" => "Ctrl+C",
                        "paste" => "Ctrl+V",
                        "cut" => "Ctrl+X",
                        "undo" => "Ctrl+Z",
                        _ => "Ctrl+A",
                    },
                    &[],
                );
            }
        },
    };
    if unsafe { mouse(kind, x, y) } {
        Ok(())
    } else {
        Err("Pointer input failed".into())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn contact(
    ptr: *mut App,
    phase: u32,
    id: u32,
    x: i32,
    y: i32,
    time: u32,
) -> bool {
    let a = unsafe { &mut *ptr };
    let c = &a.m.deck.config()["instances"][0]["trackpad"];
    for e in a.pad.update(c, phase, id, (x, y), time) {
        if let Err(msg) = motion(e) {
            a.m.status = msg
        }
    }
    a.pad.active()
}
// Delayed actions run on the window thread without blocking paint or input.
pub struct Macro {
    steps: std::collections::VecDeque<(u64, V)>,
    due: Instant,
    token: Option<u64>,
}
impl Macro {
    fn append(&mut self, delay: u64, action: &V) -> R<()> {
        if self.steps.len() >= 4096 {
            return Err("Macro too long".into());
        }
        match text(&action["type"]) {
            "sequence" => {
                for (n, step) in list(&action["actions"]).iter().enumerate() {
                    self.append(
                        if n == 0 {
                            delay
                        } else {
                            action["delay_ms"].as_u64().unwrap_or_default()
                        },
                        step,
                    )?;
                }
            }
            "gesture" if !text(&action["kind"]).starts_with("swipe") => {
                let mut step = action.clone();
                step["steps"] = json!(1);
                for n in 0..number(&action["steps"], 1) {
                    self.steps.push_back((
                        if n == 0 {
                            delay
                        } else {
                            action["interval_ms"].as_u64().unwrap_or(0)
                        },
                        step.clone(),
                    ))
                }
            }
            _ => self.steps.push_back((delay, action.clone())),
        }
        Ok(())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn tick(ptr: *mut App) -> bool {
    let m = &mut unsafe { &mut *ptr }.m;
    if m.running.as_ref().is_none_or(|r| r.due > Instant::now()) {
        return false;
    }
    if let Err(e) = m.advance() {
        m.status = e
    }
    true
}
fn launch(a: &V) -> R<()> {
    let (path, args) = if a["type"] == "exec" {
        let argv = list(&a["argv"]);
        (text(&argv[0]), &argv[1..])
    } else {
        (text(&a["path"]), list(&a["args"]))
    };
    let exe = PathBuf::from(path);
    if !exe.is_absolute() || !path.to_ascii_lowercase().ends_with(".exe") || !exe.is_file() {
        return Err("Select an absolute Windows .exe path".into());
    }
    let details = serde_json::to_string_pretty(a).unwrap();
    if form(3, path, "Windows executable", &details)?.is_none() {
        return Err("Cancelled".into());
    }
    let mut cmd = Command::new(exe);
    cmd.args(args.iter().map(text));
    if let Some(dir) = a["cwd"].as_str() {
        cmd.current_dir(dir);
    }
    if let Some(vars) = a["env"].as_object() {
        for (k, v) in vars {
            cmd.env(k, text(v));
        }
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}
impl Model {
    fn advance(&mut self) -> R<()> {
        let Some(mut job) = self.running.take() else {
            return Ok(());
        };
        while let Some((_, a)) = job.steps.pop_front() {
            self.execute(&a)?;
            if let Some((delay, _)) = job.steps.front()
                && *delay > 0
            {
                job.due = Instant::now() + std::time::Duration::from_millis(*delay);
                self.running = Some(job);
                return Ok(());
            }
        }
        let id = self.deck.primary_id().to_owned();
        self.deck.finish_trigger(&id, job.token);
        Ok(())
    }
    fn execute(&mut self, a: &V) -> R<()> {
        let id = self.deck.primary_id().to_owned();
        match text(&a["type"]) {
            "stack_op" => self.deck.navigate(&id, a),
            "select_profile" => self.deck.select(&id, text(&a["profile"])),
            "modifier_toggle" => self.deck.toggle_modifier(&id, a),
            "shortcut" => keys(text(&a["combo"]), &self.deck.take_modifiers(&id)?),
            "wm_command" => system(text(&a["cmd"]), &a["value"]),
            "exec" | "launch_app" => launch(a),
            "gesture" => {
                let d = number(&a["delta"], 1);
                let e = match text(&a["kind"]) {
                    "scroll" => Event::Wheel(0, d),
                    "hscroll" => Event::Wheel(1, d),
                    "zoom" => Event::Wheel(2, d),
                    "swipe_left" => return motion(Event::Swipe("left")),
                    _ => return motion(Event::Swipe("right")),
                };
                for _ in 0..number(&a["steps"], 1) {
                    motion(e)?
                }
                Ok(())
            }
            _ => Err("Requires an approved Windows action".into()),
        }
    }
    fn activate(&mut self, idx: usize) -> R<()> {
        let item = self.items.get(idx).ok_or("Unknown button")?;
        let op = item.op.clone();
        let label = item.label.clone();
        let id = self.deck.primary_id().to_string();
        let confirmed = self
            .pending
            .take()
            .is_some_and(|(k, t)| k == op && t.elapsed().as_millis() <= 600);
        self.status.clear();
        let s = self.snapshot();
        if let Some(b) = op.strip_prefix("button:") {
            let (action, token, _) = match self
                .deck
                .trigger(&id, &json!({"button_id":b,"confirmed":confirmed}))
            {
                Err(e) if e == "confirmation required" => {
                    self.pending = Some((op, Instant::now()));
                    return Err(format!("Tap again · {label}"));
                }
                res => res?,
            };
            let mut job = Macro {
                steps: Default::default(),
                due: Instant::now(),
                token,
            };
            job.append(0, &action)?;
            self.running = Some(job);
            self.advance()?;
            if action["type"] != "stack_op" {
                self.status = label
            }
            return Ok(());
        }
        let parent = &s["inline_parents"][0];
        if parent.is_object() && op != "back" {
            self.deck.navigate(
                &id,
                &json!({"op":"collapse","ancestor_depth":parent["depth"],"revision":s["revision"]}),
            )?;
        }
        if op == "set:placement/fullscreen" {
            return self.toggle_full();
        }
        if let Some(k) = op.strip_prefix("profile:") {
            self.page.clear();
            return self.deck.select(&id, k);
        }
        match op.as_str() {
            "lock" => self.deck.lock(&id, &json!({"pinned":s["pinned"]!=true})),
            "settings" => {
                self.page.clear();
                settings::open(self)
            }
            "help" | "profiles" => {
                self.page = if self.page == op { String::new() } else { op };
                Ok(())
            }
            "back" | "home" | "windows" => {
                let page = !self.page.is_empty();
                self.page.clear();
                if op == "back" && page {
                    return Ok(());
                }
                let cmd = if op == "windows" && s["stack"][0] != "default_root" {
                    if s["panel"]["id"] == "default_root" || parent["id"] == "default_root" {
                        return Ok(());
                    }
                    json!({"op":"push","panel":"default_root"})
                } else {
                    json!({"op":if op=="back"{"pop"}else{"home"}})
                };
                self.deck.navigate(&id, &cmd)
            }
            _ => Ok(()),
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn activate(ptr: *mut App, idx: i32) -> bool {
    let app = unsafe { &mut *ptr };
    let m = &mut app.m;
    if m.items.get(idx as usize).is_some_and(|i| i.op == "close") {
        return true;
    }
    m.running = None;
    let old = m.deck.config()["instances"][0]["trackpad"].clone();
    if let Err(e) = m.activate(idx as usize) {
        m.status = e
    }
    if old != m.deck.config()["instances"][0]["trackpad"] {
        app.pad = Pad::default()
    }
    false
}

#[repr(C)]
struct Form {
    name: [u16; 256],
    icon: [u16; 256],
    action: [u16; 16384],
    mode: i32,
    review: *const u16,
}
unsafe extern "C" {
    fn edit_form(form: *mut Form) -> bool;
    fn bundle_path(path: *mut u16, capacity: u32, save: bool) -> bool;
    fn reveal_export(path: *const u16, message: *const u16) -> bool;
}
fn decode(s: &[u16]) -> String {
    String::from_utf16_lossy(s.split(|c| *c == 0).next().unwrap_or_default())
}
fn fill(s: &str, buf: &mut [u16]) -> R<()> {
    let data = wide(s);
    if data.len() > buf.len() || s.contains('\0') {
        return Err("Field too long for editor".into());
    }
    buf[..data.len()].copy_from_slice(&data);
    Ok(())
}
fn form(mode: i32, name: &str, icon: &str, action: &str) -> R<Option<(String, String, String)>> {
    let details = wide(&action.replace('\n', "\r\n"));
    let mut f = Form {
        review: details.as_ptr(),
        name: [0; 256],
        icon: [0; 256],
        action: [0; 16384],
        mode,
    };
    fill(name, &mut f.name)?;
    fill(icon, &mut f.icon)?;
    if !matches!(mode, 2 | 3) {
        fill(&action.replace('\n', "\r\n"), &mut f.action)?;
    }
    Ok(if unsafe { edit_form(&mut f) } {
        Some((decode(&f.name), decode(&f.icon), decode(&f.action)))
    } else {
        None
    })
}
impl Model {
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
            crate::exchange::export(
                self.deck.config(),
                text(&self.snapshot()["stack"][0]),
                &path,
            )
            .map_err(|e| format!("Cannot export to {}. {e}", path.display()))?;
            self.status = format!("Exported {}", path.display());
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
        let (cfg, meta, data) = crate::exchange::review(self, path)?;
        let info = serde_json::to_string_pretty(&json!({"manifest":meta,"profile":data})).unwrap();
        if form(2, text(&meta["root"]), text(&meta["author"]), &info)?.is_some() {
            self.save(cfg)?;
            self.status = "Profile staged. Choose Save changes to install.".into();
        }
        Ok(())
    }
    fn editor(&mut self, op: &str, panel: &str) -> R<()> {
        let mut c = self.deck.config().clone();
        if op == "newprofile" {
            if let Some((name, exe, desc)) = form(1, "", "", "")? {
                if name.trim().is_empty() || exe.trim().is_empty() {
                    return Err("Enter a name and executable".into());
                }
                let id = format!("app_{}", exe.to_lowercase());
                if !c["panels"][&id].is_null() {
                    return Err("Profile already exists".into());
                }
                c["panels"][&id] = json!({"title":name,"buttons":[]});
                c["profiles"][&id] = json!({"description":desc});
                if c["window_rules"].is_null() {
                    c["window_rules"] = json!([])
                }
                let pattern = format!("(?i)^{}$", regex::escape(exe.trim()));
                c["window_rules"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"root_panel":id,"match_executable":pattern}));
                self.save(c)?;
                let rail = self.deck.primary_id().to_owned();
                self.deck.select(&rail, &id)?;
                self.status = "New profile".into();
            }
            return Ok(());
        }
        let (scope, index) = op.split_once(':').ok_or("Unknown control")?;
        let root = self.snapshot()["stack"][0].clone();
        let key = text(&root);
        let buttons = match scope {
            "global" => &mut c["toolbar"],
            "extra" => &mut c["profiles"][key]["toolbar"],
            _ => &mut c["panels"][panel]["buttons"],
        };
        if buttons.is_null() {
            *buttons = json!([])
        }
        let buttons = buttons.as_array_mut().ok_or("Expected buttons")?;
        let slot = if index == "new" {
            buttons.len()
        } else {
            index.parse().map_err(|_| "Invalid index")?
        };
        let mut b=buttons.get(slot).cloned().unwrap_or_else(||json!({"id":format!("custom_{}",std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())}));
        if settings::button_edit(&mut b, &self.deck)? {
            if slot == buttons.len() {
                buttons.push(b)
            } else {
                buttons[slot] = b
            }
            self.save(c)?;
            self.status = "Button saved".into()
        }
        Ok(())
    }
}
