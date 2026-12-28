// Stream the two agreed JSON members without extracting any archive paths.
use crate::model::{Model, defaults, text};
use macro_deck_core::{Deck, R, list};
use serde_json::{Value as V, json};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};
const LIMIT: u64 = 1024 * 1024;
fn tar() -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(
            std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                .join("System32/tar.exe"),
        );
        c.creation_flags(0x08000000);
        c
    }
    #[cfg(not(windows))]
    Command::new("/usr/bin/bsdtar")
}
fn member(path: &Path, name: &str) -> R<V> {
    let mut child = tar()
        .args(["-xOf"])
        .arg(path)
        .arg(name)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut data = vec![];
    let result = child
        .stdout
        .take()
        .unwrap()
        .take(LIMIT + 1)
        .read_to_end(&mut data);
    if result.is_err() || data.len() as u64 > LIMIT {
        let _ = child.kill();
    }
    if !child.wait().map_err(|e| e.to_string())?.success()
        || result.is_err()
        || data.len() as u64 > LIMIT
    {
        return Err(format!("Invalid or oversized {name}"));
    }
    serde_json::from_slice(&data).map_err(|e| e.to_string())
}
fn links(a: &V, stack: &mut Vec<String>) {
    if a["type"] == "stack_op" && a["panel"].is_string() {
        stack.push(text(&a["panel"]).to_owned())
    }
    for child in list(&a["actions"]) {
        links(child, stack)
    }
}
pub fn reachable(c: &V, root: &str, meta: &V) -> R<BTreeSet<String>> {
    let mut stack = vec![root.into()];
    let mut seen = BTreeSet::new();
    for b in list(&meta["toolbar"]) {
        links(&b["action"], &mut stack)
    }
    while let Some(k) = stack.pop() {
        if !seen.insert(k.clone()) {
            continue;
        }
        let panel = &c["panels"][&k];
        if !panel.is_object() {
            return Err(format!("Missing panel {k}"));
        }
        for b in list(&panel["buttons"]) {
            links(&b["action"], &mut stack)
        }
    }
    Ok(seen)
}
fn matches(rules: &V) -> V {
    V::Array(
        list(rules)
            .iter()
            .cloned()
            .map(|mut r| {
                if let Some(obj) = r.as_object_mut() {
                    obj.remove("root_panel");
                }
                r
            })
            .collect(),
    )
}
fn prefix(a: &mut V) {
    if let Some(p) = a["panel"].as_str() {
        a["panel"] = json!(format!("shared_windows_{p}"))
    }
    if a["profile"] == "default_root" {
        a["profile"] = json!("shared_windows_default_root")
    }
    if let Some(steps) = a.get_mut("actions").and_then(V::as_array_mut) {
        for x in steps {
            prefix(x)
        }
    }
}
fn portable(c: &V, id: &str) -> R<(V, V)> {
    let meta = &c["profiles"][id];
    let mut panels = json!({});
    let mut toolbar = meta["toolbar"].clone();
    let mut rules = V::Array(
        list(&c["window_rules"])
            .iter()
            .filter(|r| r["root_panel"] == id)
            .cloned()
            .collect(),
    );
    let desktop = id == "default_root";
    let root = if desktop {
        "shared_windows_default_root"
    } else {
        id
    };
    let rename = |buttons: &mut V| {
        if let Some(buttons) = buttons.as_array_mut() {
            for b in buttons {
                b["id"] = json!(format!("shared_windows_{}", text(&b["id"])));
                prefix(&mut b["action"])
            }
        }
    };
    if desktop {
        rename(&mut toolbar);
        for r in rules.as_array_mut().unwrap() {
            r["root_panel"] = json!(root)
        }
    }
    for k in reachable(c, id, meta)? {
        let mut panel = c["panels"][&k].clone();
        if desktop {
            rename(&mut panel["buttons"]);
            panels[format!("shared_windows_{k}")] = panel
        } else {
            panels[k] = panel
        }
    }
    let mut manifest = json!({"format":1,"root":root,"author":meta["author"].as_str().unwrap_or("Unknown"),
        "version":meta["version"].as_str().unwrap_or("1.0"),"description":meta["description"].as_str().unwrap_or(text(&c["panels"][id]["title"])),
        "applications":matches(&rules),"dependencies":meta["dependencies"].as_array().cloned().unwrap_or_default(),"compatibility":{"config":1}});
    if toolbar.is_array() {
        manifest["toolbar"] = toolbar
    }
    if meta["icon"].is_string() {
        manifest["icon"] = meta["icon"].clone()
    }
    Ok((manifest, json!({"panels":panels,"window_rules":rules})))
}
// Keep dotted names intact and never rely on the dialog to append a long extension.
pub fn export_path(mut path: std::path::PathBuf) -> std::path::PathBuf {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("macrodeck"))
    {
        path.as_mut_os_string().push(".macrodeck");
    }
    path
}

#[test]
fn export_names() {
    for (input, expected) in [
        ("My profile", "My profile.macrodeck"),
        ("Éditeur.v2", "Éditeur.v2.macrodeck"),
        ("Word.MACRODECK", "Word.MACRODECK"),
    ] {
        assert_eq!(export_path(input.into()), Path::new(expected));
    }
}

pub fn export(c: &V, id: &str, dest: &Path) -> R<()> {
    let (meta, data) = portable(c, id)?;
    let dir = std::env::temp_dir().join(format!(
        "macrodeck-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let write = || -> std::io::Result<()> {
        for (name, v) in [("manifest.json", meta), ("profile.json", data)] {
            let bytes = serde_json::to_vec_pretty(&v)?;
            if bytes.len() as u64 > LIMIT {
                return Err(std::io::Error::other("Profile too large"));
            }
            fs::write(dir.join(name), bytes)?;
        }
        fs::write(
            dir.join("README.md"),
            c["profiles"][id]["readme"]
                .as_str()
                .unwrap_or("Macro Deck for Windows"),
        )?;
        fs::write(
            dir.join("LICENSE"),
            c["profiles"][id]["license"]
                .as_str()
                .unwrap_or("No license specified."),
        )?;
        let out = tar()
            .current_dir(&dir)
            .args([
                "-acf",
                "bundle.zip",
                "manifest.json",
                "profile.json",
                "README.md",
                "LICENSE",
            ])
            .status()?;
        if !out.success() {
            return Err(std::io::Error::other("ZIP export failed"));
        }
        let bytes = fs::read(dir.join("bundle.zip"))?;
        fs::File::create_new(dest)?.write_all(&bytes)
    };
    let result = write();
    let _ = fs::remove_dir_all(dir);
    result.map_err(|e| e.to_string())
}
pub fn review(m: &Model, path: &Path) -> R<(V, V, V)> {
    let mut bytes = vec![];
    fs::File::open(path)
        .and_then(|f| f.take(10 * LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > 10 * LIMIT as usize || !bytes.starts_with(b"PK") {
        return Err("Expected .macrodeck ZIP up to 10 MiB".into());
    }
    let meta = member(path, "manifest.json")?;
    let data = member(path, "profile.json")?;
    let cfg = merge(m.deck.config(), &meta, &data)?;
    Deck::load(cfg.clone(), Some(&m.deck))?;
    Ok((cfg, meta, data))
}
fn merge(old: &V, meta: &V, data: &V) -> R<V> {
    let root = text(&meta["root"]);
    if matches!(root, "default_root" | "@auto" | "")
        || meta["format"] != 1
        || meta["compatibility"]["config"] != 1
        || !data["window_rules"].is_array()
        || meta["applications"] != matches(&data["window_rules"])
        || list(&data["window_rules"])
            .iter()
            .any(|r| r["root_panel"] != root)
    {
        return Err("Unsupported profile or rules".into());
    }
    let panels = data["panels"].as_object().ok_or("Missing panels")?;
    if reachable(data, root, meta)?.len() != panels.len() {
        return Err("Unlinked panels".into());
    }
    let mut c = old.clone();
    for (k, v) in panels {
        if !c["panels"][k].is_null() {
            return Err(format!("Already installed: {k}"));
        }
        c["panels"][k] = v.clone()
    }
    c["profiles"][root] = meta.clone();
    if c["window_rules"].is_null() {
        c["window_rules"] = json!([])
    }
    c["window_rules"]
        .as_array_mut()
        .unwrap()
        .extend_from_slice(list(&data["window_rules"]));
    Ok(c)
}
/// Apply the reviewed bundle to both copies, persisting only the approved import.
/// Validate both before writing so a draft conflict cannot leave a partial install.
pub fn install(live: &mut Model, draft: &mut Model, baseline: &mut V, meta: &V, data: &V) -> R<()> {
    let pending = Deck::load(merge(draft.deck.config(), meta, data)?, Some(&draft.deck))?;
    live.save_from_settings(merge(baseline, meta, data)?, baseline)?;
    *baseline = live.deck.config().clone();
    draft.deck = pending;
    Ok(())
}
pub fn restore(m: &mut Model, choice: &str) -> R<()> {
    let mut c = m.deck.config().clone();
    let d = defaults();
    let restoring = |id: &str| choice == id || choice == "all" && !d["profiles"][id].is_null();
    let mut protected = BTreeSet::new();
    for id in m.deck.profiles() {
        if !restoring(id) {
            protected.extend(reachable(&c, id, &c["profiles"][id])?)
        }
    }
    for id in d["profiles"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|id| restoring(id))
    {
        for k in reachable(&d, id, &d["profiles"][id])? {
            if protected.contains(&k) && c["panels"][&k] != d["panels"][&k] {
                return Err(format!("{k} shared with another profile"));
            }
            c["panels"][&k] = d["panels"][&k].clone();
        }
        c["profiles"][id] = d["profiles"][id].clone();
    }
    c["window_rules"] = V::Array(
        list(&c["window_rules"])
            .iter()
            .filter(|r| !restoring(text(&r["root_panel"])))
            .chain(
                list(&d["window_rules"])
                    .iter()
                    .filter(|r| restoring(text(&r["root_panel"]))),
            )
            .cloned()
            .collect(),
    );
    m.save(c)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_keeps_edits_separate_and_checks_disk() {
        let dir = std::env::temp_dir().join(format!("deck-install-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("config.json");
        let mut live = Model::open(path.clone()).unwrap();
        let mut draft = Model::open(path.clone()).unwrap();
        draft.draft = true;
        let mut baseline = draft.deck.config().clone();
        let (meta, data) = portable(&baseline, "default_root").unwrap();
        let installed = merge(&baseline, &meta, &data).unwrap();
        let mut edits = baseline.clone();
        edits["panels"]["default_root"]["title"] = json!("Unsaved title");
        draft.save(edits.clone()).unwrap();

        // Simulate another writer while the review dialog is open.
        let original = fs::read(&path).unwrap();
        fs::write(&path, serde_json::to_vec(&edits).unwrap()).unwrap();
        assert!(install(&mut live, &mut draft, &mut baseline, &meta, &data).is_err());
        assert_eq!(live.deck.config(), &baseline);
        assert_eq!(draft.deck.config(), &edits);
        assert_eq!(macro_deck_core::read(&path).unwrap(), edits);
        fs::write(&path, original).unwrap();

        install(&mut live, &mut draft, &mut baseline, &meta, &data).unwrap();
        assert_eq!(baseline, installed);
        assert_eq!(live.deck.config(), &installed);
        assert_eq!(draft.deck.config(), &merge(&edits, &meta, &data).unwrap());
        assert!(install(&mut live, &mut draft, &mut baseline, &meta, &data).is_err());
        // Cancel drops the draft. The approved profile survives reopening.
        let pending = draft.deck.config().clone();
        drop(draft);
        assert_eq!(Model::open(path.clone()).unwrap().deck.config(), &installed);
        // Save changes with the post-install baseline must also preserve the profile.
        live.save_from_settings(pending.clone(), &baseline).unwrap();
        assert_eq!(macro_deck_core::read(&path).unwrap(), pending);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn exchange() {
        let c = defaults();
        let (meta, data) = portable(&c, "default_root").unwrap();
        let other = merge(&c, &meta, &data).unwrap();
        Deck::load(other.clone(), None).unwrap();
        assert!(merge(&other, &meta, &data).is_err());
        let mut bad = data;
        bad["window_rules"] = json!([{"root_panel":"clipboard"}]);
        assert!(merge(&c, &meta, &bad).is_err());
    }
}
#[cfg(test)]
#[test]
fn file_roundtrip() {
    if !cfg!(windows) && !Path::new("/usr/bin/bsdtar").is_file() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("deck-archive-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut m = Model::open(dir.join("config.json")).unwrap();
    let path = dir.join("sample.macrodeck");
    export(m.deck.config(), "default_root", &path).unwrap();
    assert!(export(m.deck.config(), "default_root", &path).is_err());
    let (c, _, _) = review(&m, &path).unwrap();
    assert_eq!(m.deck.profiles().len(), 4);
    m.save(c).unwrap();
    assert_eq!(m.deck.profiles().len(), 5);
    assert!(review(&m, &path).is_err());
    restore(&mut m, "all").unwrap();
    assert_eq!(m.deck.profiles().len(), 5);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "set MACRO_DECK_TEST_PROFILES to an extracted suite's windows directory"]
fn suite_roundtrip() {
    let source = std::path::PathBuf::from(std::env::var_os("MACRO_DECK_TEST_PROFILES").unwrap());
    let dir = std::env::temp_dir().join(format!("deck suite É-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut m = Model::open(dir.join("config.json")).unwrap();
    let mut draft = Model::open(m.path.clone()).unwrap();
    draft.draft = true;
    let mut baseline = draft.deck.config().clone();
    let mut count = 0;
    for file in fs::read_dir(source).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "macrodeck") {
            continue;
        }
        let (_, meta, data) = review(&draft, &path).unwrap();
        install(&mut m, &mut draft, &mut baseline, &meta, &data).unwrap();
        assert_eq!(
            macro_deck_core::read(&m.path).unwrap(),
            *draft.deck.config()
        );
        let exported = export_path(dir.join(format!("Profile {count}.v1")));
        export(m.deck.config(), text(&meta["root"]), &exported).unwrap();
        assert_eq!(member(&exported, "profile.json").unwrap(), data);
        count += 1;
    }
    assert!(count > 0);
    fs::remove_dir_all(dir).unwrap();
}
