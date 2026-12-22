"""Portable Macro Deck bundles and local daemon API. Uses only Python's standard library."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import sys
import zipfile

LIMIT = 1024 * 1024
MATCHES = ("match_desktop", "match_gtk", "match_app", "match_executable", "match_title")


def rpc(cmd, **values):
    request = json.dumps(dict(id=1, cmd=cmd, **values), ensure_ascii=False).encode() + b'\n'
    if len(request) > LIMIT:
        raise ValueError("Request exceeds daemon 1 MiB limit")
    with socket.socket(socket.AF_UNIX) as sock:
        sock.settimeout(4)
        sock.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], 'macro-deck.sock'))
        sock.sendall(request)
        with sock.makefile('rb') as stream:
            reply = json.loads(stream.readline(2 * LIMIT))
    if "error" in reply:
        raise ValueError(reply["error"]["message"])
    return reply["result"]


def roots(cfg):
    return list(dict.fromkeys(["default_root", *cfg.get("profiles", {}),
                               *(r["root_panel"] for r in cfg.get("window_rules", []))]))


def actions(action):
    yield action
    if action["type"] == "sequence":
        for step in action["actions"]:
            yield from actions(step)


def buttons(panels):
    for panel in panels.values():
        yield from panel["buttons"]


def profile_buttons(panels, meta):
    yield from buttons(panels)
    yield from meta.get("toolbar",[])


def reachable(panels, root, meta=None):
    selected, todo = {}, [root]
    for b in (meta or {}).get("toolbar",[]):
        for a in actions(b["action"]):
            if a["type"]=="stack_op" and a.get("op") in ("push","replace_root"):
                todo.append(a["panel"])
    while todo:
        key = todo.pop()
        if key in selected:
            continue
        selected[key] = panels[key]
        for button in panels[key]["buttons"]:
            for a in actions(button["action"]):
                if a["type"] == "stack_op" and a.get("op") in ("push", "replace_root"):
                    todo.append(a["panel"])
    return selected


def restore_profiles(cfg, defaults, selected):
    """Build a draft without replacing global preferences or user-created roots."""
    result = copy.deepcopy(cfg)
    builtins = roots(defaults)
    targets = builtins if selected == "@all" else [selected]
    if not set(targets).issubset(builtins):
        raise ValueError("Choose a built-in profile")
    protected = set()
    for root in roots(cfg):
        if root not in targets:
            protected.update(reachable(cfg["panels"], root, cfg.get("profiles", {}).get(root)))
    for root in targets:
        meta = defaults["profiles"][root]
        panels = reachable(defaults["panels"], root, meta)
        for key, panel in panels.items():
            if key in protected and result["panels"][key] != panel:
                raise ValueError(f"Panel {key} is shared with another profile. Duplicate it before restoring.")
            result["panels"][key] = copy.deepcopy(panel)
        result.setdefault("profiles", {})[root] = copy.deepcopy(meta)
    rules = [r for r in cfg.get("window_rules", []) if r["root_panel"] not in targets]
    rules.extend(copy.deepcopy(r) for r in defaults["window_rules"] if r["root_panel"] in targets)
    result["window_rules"] = rules
    return result


def export_profile(cfg, root, filename):
    meta = copy.deepcopy(cfg.get("profiles", {}).get(root, {}))
    panels = copy.deepcopy(reachable(cfg["panels"], root,meta))
    rules = [dict(r) for r in cfg.get("window_rules", []) if r["root_panel"] == root]
    if root == "default_root":
        # Importing a desktop layout must never replace the local fallback.
        ids = {key: "shared_gnome_" + key for key in panels}
        root = ids[root]
        panels = {ids[key]: panel for key,panel in panels.items()}
        for rule in rules:
            rule["root_panel"] = root
        for b in profile_buttons(panels,meta):
            b["id"] = "shared_gnome_" + b["id"]
            for a in actions(b["action"]):
                if a.get("profile")=="default_root":
                    a["profile"]=root
                if a.get("panel") in ids:
                    a["panel"] = ids[a["panel"]]
    manifest = dict(format=1, root=root, author=meta.get("author", "Unknown"),
                    version=meta.get("version", "1.0"), description=meta.get("description", panels[root]["title"]),
                    applications=[{k:v for k,v in r.items() if k in MATCHES} for r in rules],
                    dependencies=meta.get("dependencies", []), compatibility={"config": 1})
    files = {"manifest.json": json.dumps(manifest, indent=2).encode(),
             "README.md": meta.get("readme",manifest["description"]).encode(),
             "LICENSE": meta.get("license","No license specified.").encode()}
    for b in [meta,*profile_buttons(panels,meta)]:
        icon = b.get("icon", "")
        if icon.startswith("/"):
            src = Path(icon)
            if src.suffix.lower() not in (".png", ".svg") or not src.is_file() or src.stat().st_size > LIMIT:
                raise ValueError("Expected PNG or SVG under 1 MiB")
            data = src.read_bytes()
            key = "icons/" + hashlib.sha256(data).hexdigest() + src.suffix.lower()
            files[key] = data
            b["icon"] = key
    for key in ("icon","toolbar"):
        if key in meta:
            manifest[key]=meta[key]
    files["manifest.json"]=json.dumps(manifest,indent=2).encode()
    files["profile.json"] = json.dumps(dict(panels=panels, window_rules=rules), indent=2).encode()
    validate_sizes(files)
    with zipfile.ZipFile(filename, "x", zipfile.ZIP_DEFLATED) as z:
        for name, body in files.items():
            z.writestr(name, body)


def validate_sizes(files):
    if len(files) > 128 or sum(map(len, files.values())) > 8 * LIMIT or any(len(b) > LIMIT for b in files.values()):
        raise ValueError("Bundle exceeds 128 entries, 1 MiB per file or 8 MiB total")


def read_bundle(filename):
    if Path(filename).stat().st_size > 10 * LIMIT:
        raise ValueError("Archive too large")
    files = {}
    with zipfile.ZipFile(filename) as z:
        entries = z.infolist()
        if len(entries) > 128 or sum(i.file_size for i in entries) > 8 * LIMIT:
            raise ValueError("Archive too large")
        for entry in entries:
            name = entry.filename
            allowed = name in ("manifest.json", "profile.json", "README.md", "LICENSE")
            if not allowed and not re.fullmatch(r"icons/[\w-]+\.(png|svg)", name):
                raise ValueError("Unexpected archive path")
            if name in files or entry.file_size > LIMIT or entry.external_attr >> 28 == 10:
                raise ValueError("Duplicate, oversized or linked archive member")
            files[name] = z.read(entry)
    validate_sizes(files)
    meta = json.loads(files["manifest.json"])
    data = json.loads(files["profile.json"])
    root = meta["root"]
    if meta["format"] != 1 or meta["compatibility"]["config"] != 1 or root in ("default_root","@auto"):
        raise ValueError("Unsupported profile format or reserved root")
    if not all(isinstance(meta[k],str) for k in ("author","version","description","root")) or not all(
            isinstance(meta[k],list) for k in ("dependencies","applications")):
        raise ValueError("Invalid manifest fields")
    if set(data) != {"window_rules","panels"} or any(r["root_panel"] != root for r in data["window_rules"]):
        raise ValueError("Profile may only define its own rules and panels")
    if set(reachable(data["panels"],root,meta)) != set(data["panels"]):
        raise ValueError("Unreachable panel")
    if meta["applications"] != [{k:v for k,v in r.items() if k in MATCHES} for r in data["window_rules"]]:
        raise ValueError("Manifest and profile application identifiers disagree")
    meta["license"] = files.get("LICENSE",b"").decode()
    meta["readme"] = files.get("README.md",b"").decode()
    for b in [meta,*profile_buttons(data["panels"],meta)]:
        icon = b.get("icon", "")
        if "/" in icon and not (icon.startswith("icons/") and icon in files):
            raise ValueError("Local files must be bundled")
    return meta, data, files


def review(bundle):
    meta, data, _ = bundle
    commands = [a for b in profile_buttons(data["panels"],meta) for a in actions(b["action"])
                if a["type"] in ("exec", "launch_app", "wm_command", "shortcut")]
    return json.dumps(dict(profile=meta["root"], author=meta["author"], version=meta["version"],
                           dependencies=meta["dependencies"], rules=data["window_rules"],
                           commands=commands), indent=2)


def install(cfg, bundle):
    # Only called after approval. Keep the reviewed bytes, never reopen the archive.
    meta, data, files = bundle
    cfg = copy.deepcopy(cfg)
    meta = copy.deepcopy(meta)
    data = copy.deepcopy(data)
    if set(data["panels"]) & set(cfg["panels"]):
        raise ValueError("Profile panel ID already installed")
    assets = Path(os.environ.get("XDG_DATA_HOME",Path.home()/".local/share"))/"macro-deck/icons"
    created = []
    try:
        for b in [meta,*profile_buttons(data["panels"],meta)]:
            key = b.get("icon","")
            if key.startswith("icons/"):
                payload = files[key]
                assets.mkdir(parents=True,exist_ok=True)
                dest = assets/(hashlib.sha256(payload).hexdigest()+Path(key).suffix)
                if not dest.exists():
                    with dest.open("xb") as out:
                        created.append(dest)
                        out.write(payload)
                elif dest.read_bytes() != payload:
                    raise ValueError("Conflicting icon")
                b["icon"] = str(dest)
        cfg.setdefault("profiles",{})[meta["root"]] = meta
        cfg["panels"].update(data["panels"])
        cfg.setdefault("window_rules",[]).extend(data["window_rules"])
        return cfg, created
    except Exception:
        for path in created:
            path.unlink(missing_ok=True)
        raise


def import_approved(base, bundle):
    cfg, created = install(base, bundle)
    try:
        rpc("save_config", base=base, config=cfg)
    except Exception:
        for path in created:
            path.unlink(missing_ok=True)
        raise
    return cfg


def main():
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest='operation',required=True)
    export = commands.add_parser("export_profile")
    export.add_argument("root")
    export.add_argument("filename")
    imp = commands.add_parser("import_profile")
    imp.add_argument("filename")
    imp.add_argument("--approve", action="store_true")
    restore = commands.add_parser("restore_profile")
    restore.add_argument("root", help="Built-in profile ID or @all")
    restore.add_argument("--approve", action="store_true")
    args = parser.parse_args()
    if args.operation == "restore_profile":
        base = rpc("get_config")
        draft = restore_profiles(base, rpc("defaults"), args.root)
        if not args.approve:
            raise ValueError("Restore " + args.root + " including buttons and matching rules. Repeat with --approve.")
        rpc("save_config", base=base, config=draft)
        print("Restored", args.root)
        return
    if args.operation == "export_profile":
        export_profile(rpc("get_config"),args.root,args.filename)
        print(args.filename)
    else:
        bundle = read_bundle(args.filename)
        print(review(bundle))
        if not args.approve:
            raise ValueError("Review actions and rerun with --approve only if trusted")
        import_approved(rpc("get_config"),bundle)
        print("Installed",bundle[0]["root"])


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        sys.exit(str(error))
