pub mod diagnostics;
#[cfg(unix)]
pub mod environment;
use regex::Regex;
use serde_json::{Value as V, json};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::{
    collections::{BTreeMap, HashSet},
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    sync::LazyLock,
};
pub type R<T> = Result<T, String>;
pub fn field<'a>(v: &'a V, k: &str) -> R<&'a str> {
    v[k].as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing or invalid {k}"))
}
pub fn list(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn expand(s: &str) -> PathBuf {
    if let Some(rest) = s.strip_prefix("~/") {
        PathBuf::from(
            env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default(),
        )
        .join(rest)
    } else {
        s.into()
    }
}
pub fn default_path(key: &str, fallback: &str, name: &str) -> PathBuf {
    env::var_os(key)
        .map(PathBuf::from)
        .unwrap_or_else(|| expand(fallback))
        .join("macro-deck")
        .join(name)
}
pub fn read(p: &Path) -> R<V> {
    serde_json::from_slice(&fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?)
        .map_err(|e| e.to_string())
}
static SCHEMA: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
    jsonschema::validator_for(
        &serde_json::from_str(include_str!("../../../config/schema.json")).unwrap(),
    )
    .unwrap()
});
const MATCH_FIELDS: [(&str, &str); 5] = [
    ("match_desktop", "desktop_id"),
    ("match_gtk", "gtk_id"),
    ("match_app", "app_id"),
    ("match_executable", "executable"),
    ("match_title", "title"),
];
struct Rule {
    rank: usize,
    index: usize,
    tests: Vec<(&'static str, Regex)>,
    root: String,
}
#[derive(Default)]
struct Rail {
    stack: Vec<String>,
    // Button used for each stack edge, including duplicate links to the same panel.
    openers: Vec<Option<String>>,
    revision: u64,
    locked: bool,
    modifiers: BTreeMap<String, bool>,
}
impl Rail {
    fn collapse_to(&mut self, depth: usize) {
        self.stack.truncate(depth);
        self.openers.truncate(depth - 1);
        self.revision = self.revision.wrapping_add(1);
    }
}
pub struct Deck {
    fallback: &'static str,
    cfg: V,
    rules: Vec<Rule>,
    rails: BTreeMap<String, Rail>,
    pins: Vec<V>,
    path: PathBuf,
    window: V,
}
fn validate(cfg: &V) -> R<Vec<Rule>> {
    SCHEMA
        .validate(cfg)
        .map_err(|e| format!("{}: {e}", e.instance_path()))?;
    let mut ids = HashSet::new();
    for i in list(&cfg["instances"]) {
        if !ids.insert(field(i, "id")?) {
            return Err("duplicate instance".into());
        }
    }
    let mut buttons = HashSet::new();
    for b in cfg["panels"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|p| list(&p["buttons"]))
        .chain(list(&cfg["pinned_items"]))
        .chain(list(&cfg["toolbar"]))
        .chain(
            cfg["profiles"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .flat_map(|p| list(&p["toolbar"])),
        )
    {
        let id = field(b, "id")?;
        if !buttons.insert(id) {
            return Err(format!("duplicate button or pin {id}"));
        }
        match b["scope"].as_str() {
            Some("instance_pinned") if !ids.contains(field(b, "instance_id")?) => {
                return Err(format!("unknown instance for {id}"));
            }
            Some("app_pinned") => {
                field(b, "app_id")?;
            }
            _ => {}
        }
        validate_action(cfg, id, &b["action"])?;
    }
    for name in cfg["profiles"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.keys())
    {
        panel(cfg, name)?;
    }
    let mut rules = Vec::new();
    for (index, r) in list(&cfg["window_rules"]).iter().enumerate() {
        let root = field(r, "root_panel")?;
        panel(cfg, root)?;
        let mut tests = Vec::new();
        let mut rank = MATCH_FIELDS.len();
        for (i, (key, attr)) in MATCH_FIELDS.iter().enumerate() {
            if let Some(pattern) = r[*key].as_str() {
                rank = rank.min(i);
                tests.push((*attr, Regex::new(pattern).map_err(|e| e.to_string())?));
            }
        }
        if tests.is_empty() || root == "@auto" {
            return Err(format!(
                "invalid profile rule {index}: select a root and at least one match field"
            ));
        }
        rules.push(Rule {
            rank,
            index,
            tests,
            root: root.into(),
        });
    }
    rules.sort_by_key(|r| r.rank);
    Ok(rules)
}
fn validate_action(cfg: &V, id: &str, a: &V) -> R<()> {
    match field(a, "type")? {
        "select_profile" => {
            let name = field(a, "profile")?;
            if !matches!(name, "@auto" | "default_root")
                && cfg["profiles"][name].is_null()
                && !list(&cfg["window_rules"])
                    .iter()
                    .any(|r| r["root_panel"] == name)
            {
                return Err(format!("{id}: unknown profile {name}"));
            }
        }
        "sequence" => {
            for (i, step) in list(&a["actions"]).iter().enumerate() {
                validate_action(cfg, id, step).map_err(|e| format!("{id} step {}: {e}", i + 1))?;
            }
        }
        "stack_op" => {
            if matches!(field(a, "op")?, "push" | "replace_root") {
                panel(cfg, field(a, "panel")?)?;
            }
        }
        "exec" => {
            if a["argv"][0].as_str().unwrap_or("").is_empty() {
                return Err(format!("{id}: expected argv"));
            }
        }
        "shortcut" => {
            combo(field(a, "combo")?)?;
        }
        "launch_app" => match (a["desktop_id"].as_str(), a["path"].as_str()) {
            (Some(d), None)
                if d.ends_with(".desktop") && !d.contains('/') && !d.starts_with('-') => {}
            (None, Some(p)) if expand(p).is_absolute() => {}
            _ => return Err(format!("{id}: expected desktop_id or absolute path")),
        },
        _ => {}
    }
    Ok(())
}
fn panel(cfg: &V, id: &str) -> R<()> {
    if cfg["panels"][id].is_null() {
        Err(format!("unknown panel {id}"))
    } else {
        Ok(())
    }
}
impl Deck {
    pub fn load(cfg: V, old: Option<&Self>) -> R<Self> {
        Self::load_for(cfg, old, old.map_or("default_root", |deck| deck.fallback))
    }
    pub fn load_for(cfg: V, old: Option<&Self>, fallback: &'static str) -> R<Self> {
        let rules = validate(&cfg)?;
        panel(&cfg, fallback)?;
        let path = cfg["globals"]["pins_state_path"]
            .as_str()
            .map(expand)
            .unwrap_or_else(|| default_path("XDG_STATE_HOME", "~/.local/state", "pins.json"));
        let pins = if let Some(prev) = old.filter(|o| o.path == path) {
            prev.pins.clone()
        } else if path.try_exists().map_err(|e| e.to_string())? {
            read(&path)?.as_array().ok_or("invalid pins file")?.clone()
        } else {
            vec![]
        };
        let mut d = Self {
            fallback,
            cfg,
            rules,
            rails: BTreeMap::new(),
            pins,
            path,
            window: old
                .map(|o| o.window.clone())
                .unwrap_or(json!({"app_id":"","title":"","output":""})),
        };
        d.check_pins(&d.pins)?;
        for i in list(&d.cfg["instances"]) {
            let id = field(i, "id")?;
            let root = d.root(id);
            let mut rail = Rail {
                stack: vec![root.into()],
                ..Rail::default()
            };
            if let Some(prev) = old.and_then(|o| o.rails.get(id)) {
                rail.revision = prev.revision.wrapping_add(1);
                rail.locked = prev.locked;
                rail.modifiers.clone_from(&prev.modifiers);
                let keep: Vec<_> = prev
                    .stack
                    .iter()
                    .take(d.depth())
                    .take_while(|p| panel(&d.cfg, p).is_ok())
                    .cloned()
                    .collect();
                if !keep.is_empty() {
                    rail.openers = prev.openers.iter().take(keep.len() - 1).cloned().collect();
                    rail.stack = keep
                }
            }
            d.rails.insert(id.into(), rail);
        }
        if let Some(old) = old {
            for id in d.ids() {
                if old.rails.contains_key(&id) && old.root(&id) != d.root(&id) {
                    d.follow(&id)
                }
            }
        }
        Ok(d)
    }
    fn check_pins(&self, pins: &[V]) -> R<()> {
        if pins.is_empty() {
            return Ok(());
        }
        let mut c = self.cfg.clone();
        c["pinned_items"] = json!(
            list(&c["pinned_items"])
                .iter()
                .chain(pins)
                .collect::<Vec<_>>()
        );
        validate(&c)?;
        Ok(())
    }
    pub fn log_level(&self) -> diagnostics::Level {
        serde_json::from_value(self.cfg["globals"]["log_level"].clone()).unwrap_or_default()
    }
    pub fn audit_limit(&self) -> usize {
        self.cfg["globals"]["audit_buffer_size"]
            .as_u64()
            .unwrap_or(20) as usize
    }
    fn depth(&self) -> usize {
        self.cfg["globals"]["max_stack_depth"].as_u64().unwrap_or(8) as usize
    }
    pub fn ids(&self) -> Vec<String> {
        self.rails.keys().cloned().collect()
    }
    fn instance(&self, id: &str) -> &V {
        list(&self.cfg["instances"])
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()
    }
    pub fn config(&self) -> &V {
        &self.cfg
    }
    fn matched(&self) -> Option<&Rule> {
        self.rules.iter().find(|r| {
            r.tests.iter().all(|(key, re)| {
                self.window[*key]
                    .as_str()
                    .is_some_and(|s| !s.is_empty() && re.is_match(s))
            })
        })
    }
    pub fn inspect(&self) -> V {
        let rule = self.matched();
        json!({"window":self.window,"profile":rule.map_or(self.fallback,|r|r.root.as_str()),"rule_index":rule.map(|r|r.index),
            "matched_by":rule.and_then(|r|r.tests.first()).map(|(key,_)|*key)})
    }
    pub fn profiles(&self) -> Vec<&str> {
        let mut ids = vec!["default_root"];
        for name in self.rules.iter().map(|r| r.root.as_str()).chain(
            self.cfg["profiles"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.keys().map(String::as_str)),
        ) {
            if !ids.contains(&name) {
                ids.push(name)
            }
        }
        ids
    }
    pub fn select(&mut self, id: &str, name: &str) -> R<()> {
        if name != "@auto" && !self.profiles().contains(&name) {
            return Err("unknown profile".into());
        }
        let root = if name == "@auto" {
            self.matched().map_or(self.fallback, |r| &r.root)
        } else {
            name
        }
        .to_owned();
        let rail = self.rails.get_mut(id).ok_or("unknown instance")?;
        rail.locked = name != "@auto";
        rail.revision = rail.revision.wrapping_add(1);
        rail.stack = vec![root];
        rail.openers.clear();
        Ok(())
    }
    fn root(&self, id: &str) -> &str {
        if self.instance(id)["auto_follow"] != false
            && let Some(rule) = self.matched()
        {
            return &rule.root;
        }
        self.fallback
    }
    fn follow(&mut self, id: &str) {
        if self.instance(id)["auto_follow"] == false {
            return;
        }
        let root = self.root(id).to_owned();
        let r = self.rails.get_mut(id).unwrap();
        if !r.locked && r.stack[0] != root {
            r.revision = r.revision.wrapping_add(1);
            r.openers.clear();
            r.stack = vec![root]
        }
    }
    pub fn focus(&mut self, q: &V) -> R<()> {
        if q["cmd"] == "mock_focus" {
            field(q, "app_id")?;
        }
        self.window = json!({"desktop_id":q["desktop_id"].as_str(),"gtk_id":q["gtk_id"].as_str(),"executable":q["executable"].as_str(),"app_id":q["app_id"].as_str().unwrap_or(""),"title":q["title"].as_str().unwrap_or(""),"output":q["output"].as_str().unwrap_or("")});
        for id in self.ids() {
            self.follow(&id)
        }
        Ok(())
    }
    fn visible(&self, id: &str) -> Vec<&V> {
        let mut out = vec![];
        for scope in ["global_pinned", "instance_pinned", "app_pinned"] {
            for b in list(&self.cfg["pinned_items"]).iter().chain(&self.pins) {
                if b["scope"] == scope
                    && match scope {
                        "instance_pinned" => b["instance_id"] == id,
                        "app_pinned" => b["app_id"] == self.window["app_id"],
                        _ => true,
                    }
                {
                    out.push(b)
                }
            }
        }
        out
    }
    pub fn primary_id(&self) -> &str {
        self.cfg["instances"][0]["id"].as_str().unwrap()
    }
    // Only the contiguous inline portion of the current stack is interactive.
    // Page transitions, cycles and pushes without a panel button start a new page.
    fn inline_parents(&self, rail: &Rail) -> Vec<V> {
        let mut parents = Vec::new();
        let mut seen = HashSet::new();
        seen.insert(rail.stack.last().unwrap());
        for (index, pair) in rail.stack.windows(2).enumerate().rev() {
            let child = &self.cfg["panels"][&pair[1]];
            let mode = child["submenu_mode"]
                .as_str()
                .or(self.cfg["globals"]["submenu_mode"].as_str());
            if mode != Some("inline") || !seen.insert(&pair[0]) {
                break;
            }
            let parent = &self.cfg["panels"][&pair[0]];
            let origin = rail.openers.get(index).and_then(Option::as_deref);
            let Some(opener) = list(&parent["buttons"]).iter().find(|b| {
                let a = &b["action"];
                origin.is_none_or(|id| b["id"] == id)
                    && a["type"] == "stack_op"
                    && a["op"] == "push"
                    && a["panel"] == pair[1]
            }) else {
                break;
            };
            parents.push(
                json!({"id":pair[0],"title":parent["title"],"buttons":parent["buttons"],
                "expanded":opener["id"],"depth":index+1,"return_to_root":parent["return_to_root"]}),
            );
        }
        parents.reverse();
        parents
    }

    pub fn snapshot(&self, id: &str) -> R<V> {
        let r = self.rails.get(id).ok_or("unknown instance")?;
        let p = r.stack.last().unwrap();
        let mut panel = self.cfg["panels"][p].clone();
        panel["id"] = json!(p);
        for (n, b) in panel["buttons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            b["slot"] = json!(n + 1);
            b["key"] = json!(
                b["key_hint"]
                    .as_str()
                    .or(self.cfg["globals"]["default_key_hints"][n].as_str())
                    .map(String::from)
                    .unwrap_or_else(|| if n < 10 {
                        ((n + 1) % 10).to_string()
                    } else {
                        String::new()
                    })
            )
        }
        let place = &self.instance(id)["placement"];
        let toolbar = list(&self.cfg["toolbar"])
            .iter()
            .chain(list(&self.cfg["profiles"][&r.stack[0]]["toolbar"]))
            .collect::<Vec<_>>();
        Ok(
            json!({"event":"state_update","instance_id":id,"stack":r.stack,"revision":r.revision,
            "breadcrumbs":r.stack.iter().map(|p|&self.cfg["panels"][p]["title"]).collect::<Vec<_>>(),
            "view_mode":self.cfg["globals"]["view_mode"].as_str().unwrap_or("grid"),
            "show_icons":self.cfg["globals"]["show_icons"]!=false,
            "profiles":self.profiles().into_iter().map(|p|json!({"id":p,"title":self.cfg["panels"][p]["title"],"icon":self.cfg["profiles"][p]["icon"]})).collect::<Vec<_>>(),
            "global_view_mode":self.cfg["globals"]["global_view_mode"].as_str().unwrap_or("grid"),
            "global_button_size_px":self.cfg["globals"]["global_button_size_px"].as_u64().unwrap_or(44),
            "button_size_px":self.cfg["globals"]["button_size_px"].as_u64().unwrap_or(0),
            "inline_parents":self.inline_parents(r),
            "toolbar":toolbar,"global_toolbar_count":list(&self.cfg["toolbar"]).len(),
            "hotplug_debounce_ms":self.cfg["globals"]["hotplug_debounce_ms"].as_u64().unwrap_or(400),
            "trackpad":self.instance(id)["trackpad"],"placement":place,"output_policy":self.instance(id)["output_policy"],
            "pin_strip":self.instance(id)["pin_strip"],"pinned":r.locked,"panel":panel,"pinned_items":self.visible(id),"active_window":self.window,"mode":place["mode"].as_str().unwrap_or("docked"),"passthrough":place["input_passthrough"]==true,"active_modifiers":r.modifiers.keys().collect::<Vec<_>>(),"locked_modifiers":r.modifiers.iter().filter_map(|(name,locked)|locked.then_some(name)).collect::<Vec<_>>(),"key_nav_active":false}),
        )
    }
    pub fn toggle_modifier(&mut self, id: &str, a: &V) -> R<()> {
        let modifiers = &mut self.rails.get_mut(id).ok_or("unknown instance")?.modifiers;
        let key = field(a, "modifier")?;
        let locked = a["locked"] == true;
        if modifiers.get(key) == Some(&locked) {
            modifiers.remove(key);
        } else {
            modifiers.insert(key.to_owned(), locked);
        }
        Ok(())
    }
    pub fn take_modifiers(&mut self, id: &str) -> R<Vec<String>> {
        let modifiers = &mut self.rails.get_mut(id).ok_or("unknown instance")?.modifiers;
        let active = modifiers.keys().cloned().collect();
        modifiers.retain(|_, locked| *locked);
        Ok(active)
    }
    pub fn trigger(&mut self, id: &str, q: &V) -> R<(V, Option<u64>, bool)> {
        let s = self.snapshot(id)?;
        let buttons = list(&s["panel"]["buttons"]);
        let mut owner = &s["panel"];
        let b = if q["cmd"] == "trigger_slot" {
            buttons.iter().find(|b| b["slot"] == q["slot"])
        } else {
            let key = field(q, "button_id")?;
            buttons
                .iter()
                .chain(list(&s["pinned_items"]))
                .chain(list(&s["toolbar"]))
                .find(|b| b["id"] == key)
                .or_else(|| {
                    for parent in list(&s["inline_parents"]) {
                        if let Some(b) = list(&parent["buttons"]).iter().find(|b| b["id"] == key) {
                            owner = parent;
                            return Some(b);
                        }
                    }
                    None
                })
        }
        .ok_or("button not visible")?;
        if b["safe_lock"] == true && q["confirmed"] != true {
            return Err("confirmation required".into());
        }
        let rail = self.rails.get_mut(id).ok_or("unknown instance")?;
        let in_panel = list(&owner["buttons"])
            .iter()
            .any(|item| item["id"] == b["id"]);
        // A parent button closes only its descendants. Toolbar and pinned
        // controls belong to the visible page, above every inline branch.
        let outside_depth = if in_panel {
            owner["depth"].as_u64()
        } else {
            s["inline_parents"][0]["depth"].as_u64()
        };
        let mut collapsed = false;
        let mut action = b["action"].clone();
        if action["type"] == "stack_op" && action["op"] == "push" {
            action["opener"] = b["id"].clone();
        }
        if let Some(depth) = outside_depth
            && action["opener"].is_string()
        {
            // Collapse this branch or replace it atomically, without intermediate snapshots.
            action["ancestor_depth"] = json!(depth);
            action["revision"] = json!(rail.revision);
            if owner["expanded"] == b["id"] {
                action["op"] = json!("collapse");
            }
        } else if let Some(depth) = outside_depth
            && action["type"] != "stack_op"
            && action["type"] != "select_profile"
        {
            rail.collapse_to(depth as usize);
            collapsed = true;
        }
        let home = b["return_to_root"]
            .as_bool()
            .unwrap_or(owner["return_to_root"] == true);
        let token = (home && rail.stack.len() > 1 && in_panel).then_some(rail.revision);
        Ok((action, token, collapsed))
    }
    // A delayed macro must never undo a later user or focus navigation.
    pub fn finish_trigger(&mut self, id: &str, token: Option<u64>) -> bool {
        if let Some(rail) = self.rails.get_mut(id)
            && token == Some(rail.revision)
        {
            rail.collapse_to(1);
            return true;
        }
        false
    }
    pub fn navigate(&mut self, id: &str, q: &V) -> R<()> {
        let max = self.depth();
        let r = self.rails.get_mut(id).ok_or("unknown instance")?;
        let depth = if let Some(n) = q["ancestor_depth"].as_u64() {
            if n == 0 || n >= r.stack.len() as u64 || q["revision"].as_u64() != Some(r.revision) {
                return Err("stale submenu".into());
            }
            n as usize
        } else {
            r.stack.len()
        };
        match field(q, "op")? {
            "collapse" if depth < r.stack.len() => r.stack.truncate(depth),
            "push" | "replace_root" => {
                let p = field(q, "panel")?;
                panel(&self.cfg, p)?;
                if q["op"] == "replace_root" {
                    r.stack.clear()
                } else if depth >= max {
                    return Err("maximum depth reached".into());
                }
                r.stack.truncate(depth);
                if !r.stack.is_empty() {
                    r.openers.resize(r.stack.len() - 1, None);
                    r.openers.push(q["opener"].as_str().map(String::from));
                }
                r.stack.push(p.into())
            }
            "pop" => r.stack.truncate((r.stack.len() - 1).max(1)),
            "home" | "pop_to_root" => r.stack.truncate(1),
            _ => return Err("unknown stack operation".into()),
        }
        r.openers.truncate(r.stack.len() - 1);
        r.revision = r.revision.wrapping_add(1);
        Ok(())
    }
    pub fn lock(&mut self, id: &str, q: &V) -> R<()> {
        self.rails.get_mut(id).ok_or("unknown instance")?.locked =
            q["pinned"].as_bool().ok_or("expected pinned boolean")?;
        self.follow(id);
        Ok(())
    }
    pub fn edit(&mut self, q: &V) -> R<()> {
        let mut pins = self.pins.clone();
        match field(q, "cmd")? {
            "pin_item" => pins.push(q["item"].clone()),
            "unpin_item" => {
                let id = field(q, "item_id")?;
                let n = pins
                    .iter()
                    .position(|p| p["id"] == id)
                    .ok_or("unknown user pin")?;
                pins.remove(n);
            }
            "reorder_pinned" => {
                let scope = field(q, "scope")?;
                let order = q["ordered_ids"].as_array().ok_or("expected ordered_ids")?;
                let mut items: Vec<_> = pins.iter_mut().filter(|p| p["scope"] == scope).collect();
                if items.is_empty()
                    || items.len() != order.len()
                    || items.iter().any(|b| !order.contains(&b["id"]))
                {
                    return Err("expected all user pin IDs in scope".into());
                }
                for (dst, id) in items.iter_mut().zip(order) {
                    **dst = self.pins.iter().find(|p| p["id"] == *id).unwrap().clone()
                }
            }
            _ => return Err("unknown pin operation".into()),
        }
        self.check_pins(&pins)?;
        let save = || -> std::io::Result<()> {
            fs::create_dir_all(self.path.parent().unwrap())?;
            let tmp = self
                .path
                .with_extension(format!("tmp-{}", std::process::id()));
            let mut options = fs::OpenOptions::new();
            #[cfg(unix)]
            options.mode(0o600);
            let mut file = options.create_new(true).write(true).open(&tmp)?;
            file.write_all(json!(pins).to_string().as_bytes())?;
            file.sync_all()?;
            fs::rename(tmp, &self.path)
        };
        save().map_err(|e| e.to_string())?;
        self.pins = pins;
        Ok(())
    }
}
pub fn combo(s: &str) -> R<Vec<u16>> {
    let mut codes = vec![];
    for token in s.to_ascii_lowercase().split('+') {
        let code = match token {
            "volumedown" => 114,
            "volumeup" => 115,
            "mute" => 113,
            "playpause" => 164,
            "previoustrack" => 165,
            "nexttrack" => 163,
            "brightnessdown" => 224,
            "brightnessup" => 225,
            "ctrl" | "control" => 29,
            "shift" => 42,
            "super" => 125,
            "alt" => 56,
            "left" => 105,
            "right" => 106,
            "up" => 103,
            "down" => 108,
            "enter" => 28,
            "tab" => 15,
            "space" => 57,
            "escape" | "esc" => 1,
            "backspace" => 14,
            "delete" => 111,
            "home" => 102,
            "pageup" => 104,
            "pagedown" => 109,
            "`" => 41,
            "\\" => 43,
            "end" => 107,
            "f11" => 87,
            "f12" => 88,
            t if t.starts_with('f') && matches!(t[1..].parse::<u16>(), Ok(1..=10)) => {
                58 + t[1..].parse::<u16>().unwrap()
            }
            t if t.len() == 1 => [
                ("1234567890-=", 2),
                ("qwertyuiop[]", 16),
                ("asdfghjkl;", 30),
                ("zxcvbnm,./", 44),
            ]
            .iter()
            .find_map(|(row, n)| row.find(t).map(|pos| n + pos as u16))
            .ok_or_else(|| format!("unsupported key {t}"))?,
            _ => return Err(format!("unsupported key {token}")),
        };
        if codes.contains(&code) {
            return Err("duplicate key".into());
        }
        codes.push(code)
    }
    Ok(codes)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> V {
        serde_json::from_str(include_str!("../../../config/example.json")).unwrap()
    }
    #[test]
    fn checks_commands_and_references() {
        let mut c = sample();
        assert!(validate(&c).is_ok());
        c["panels"]["default_root"]["buttons"][1]["action"]["panel"] = json!("absent");
        assert!(validate(&c).is_err());
        let mut c = sample();
        c["pinned_items"] = json!([{"id":"invalid","scope":"global_pinned","label":"Invalid","action":{"type":"exec","argv":[]}}]);
        assert!(validate(&c).is_err());
        let mut c = sample();
        c["window_rules"] = json!([{"root_panel":"default_root","match_app":"["}]);
        assert!(validate(&c).is_err());
    }
    #[test]
    fn depth_and_navigation() {
        let mut c = sample();
        c["globals"]["pins_state_path"] = json!("/dev/null-macro-deck-test-state");
        c["globals"]["max_stack_depth"] = json!(3);
        let mut d = Deck::load(c, None).unwrap();
        let id = "primary_rail";
        let push = json!({"op":"push","panel":"wm_root"});
        d.navigate(id, &push).unwrap();
        d.navigate(id, &push).unwrap();
        assert!(d.navigate(id, &push).is_err());
        d.navigate(id, &json!({"op":"pop"})).unwrap();
        assert_eq!(
            d.snapshot(id).unwrap()["stack"],
            json!(["default_root", "wm_root"])
        );
        d.navigate(id, &json!({"op":"home"})).unwrap();
        assert_eq!(d.snapshot(id).unwrap()["stack"], json!(["default_root"]));
    }
    #[test]
    fn return_policy_respects_overrides_and_new_navigation() {
        let mut cfg = sample();
        cfg["globals"]["pins_state_path"] = json!("/dev/null-macro-deck-test-state");
        cfg["panels"]["accessibility"]["buttons"][0]["return_to_root"] = json!(true);
        let mut deck = Deck::load(cfg, None).unwrap();
        let id = "primary_rail";
        let enter = json!({"op":"push","panel":"accessibility"});
        let slot = json!({"cmd":"trigger_slot","slot":1});
        deck.navigate(id, &enter).unwrap();
        let (_, old, _) = deck.trigger(id, &slot).unwrap();
        deck.navigate(id, &json!({"op":"pop"})).unwrap();
        deck.navigate(id, &enter).unwrap();
        assert!(!deck.finish_trigger(id, old));
        let (_, token, _) = deck.trigger(id, &slot).unwrap();
        assert!(deck.finish_trigger(id, token));
        assert_eq!(deck.snapshot(id).unwrap()["stack"], json!(["default_root"]));
    }

    #[test]
    fn inline_navigation_handles_nested_links_and_page_boundaries() {
        let mut cfg = sample();
        cfg["globals"]["pins_state_path"] = json!("/dev/null-macro-deck-test-state");
        cfg["globals"]
            .as_object_mut()
            .unwrap()
            .remove("submenu_mode");
        cfg["panels"]["workspaces"]["submenu_mode"] = json!("inline");
        cfg["panels"]["wm_root"]["submenu_mode"] = json!("inline");
        let nested = json!({"id":"nested","label":"Windows","action":{"type":"stack_op","op":"push","panel":"wm_root"}});
        cfg["panels"]["workspaces"]["buttons"]
            .as_array_mut()
            .unwrap()
            .push(nested);
        let mut deck = Deck::load(cfg, None).unwrap();
        let id = "primary_rail";
        let action = |deck: &mut Deck, key: &str| {
            deck.trigger(id, &json!({"cmd":"trigger_button","button_id":key}))
                .unwrap()
                .0
        };
        let activate = |deck: &mut Deck, key: &str| {
            let navigation = action(deck, key);
            deck.navigate(id, &navigation).unwrap();
        };
        for key in ["gnome_open_workspaces", "nested"] {
            activate(&mut deck, key);
        }
        let state = deck.snapshot(id).unwrap();
        assert_eq!(list(&state["inline_parents"]).len(), 2);
        assert_eq!(state["inline_parents"][1]["expanded"], "nested");
        action(&mut deck, "gnome_move_relative1");
        assert_eq!(
            deck.snapshot(id).unwrap()["stack"],
            json!(["default_root", "workspaces"])
        );
        activate(&mut deck, "nested");
        let stale = action(&mut deck, "gnome_open_workspaces");
        activate(&mut deck, "gnome_open_desktop");
        assert!(deck.navigate(id, &stale).is_err());
        let state = deck.snapshot(id).unwrap();
        assert_eq!(state["stack"], json!(["default_root", "desktop"]));
        assert_eq!(state["inline_parents"], json!([]));
    }

    #[test]
    fn key_codes() {
        assert_eq!(combo("Ctrl+Shift+P").unwrap(), vec![29, 42, 25]);
        assert_eq!(combo("Ctrl+Shift+`").unwrap(), vec![29, 42, 41]);
        assert_eq!(combo("Ctrl+\\").unwrap(), vec![29, 43]);
        assert!(combo("Alt+Unknown").is_err());
    }
}

#[cfg(test)]
mod macro_tests {
    use super::*;
    #[test]
    fn reject_invalid_steps_even_inside_nested_sequences() {
        let mut cfg: V =
            serde_json::from_str(include_str!("../../../config/example.json")).unwrap();
        for action in [
            json!({"type":"exec"}),
            json!({"type":"shortcut","combo":"Alt+Unknown"}),
            json!({"type":"gesture","kind":"scroll","steps":0}),
            json!({"type":"gesture","kind":"zoom","interval_ms":-1}),
            json!({"type":"gesture","kind":"unknown"}),
            json!({"type":"modifier_toggle","modifier":"Unknown"}),
            json!({"type":"sequence","actions":[]}),
            json!({"type":"stack_op","op":"push","panel":"invalid"}),
        ] {
            cfg["panels"]["default_root"]["buttons"][0]["action"] =
                json!({"type":"sequence","actions":[{"type":"sequence","actions":[action]}]});
            assert!(validate(&cfg).is_err(), "{action}");
        }
    }
}
