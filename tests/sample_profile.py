"""Synthetic application with shortcuts and a submenu, independent of add-ons."""
import json
from pathlib import Path


def sample():
    cfg = json.loads(Path("config/example.json").read_text())
    assert cfg["toolbar"] == []
    assert cfg["instances"][0]["output_policy"] == {"mode":"primary"}
    assert set(cfg["profiles"]) == {"default_root", "gnome_calendar_root"}
    assert {rule["root_panel"] for rule in cfg["window_rules"]} == {"gnome_calendar_root"}
    assert {"firefox_root","vscode_root"}.isdisjoint(cfg["panels"])
    assert not any(b["action"].get("cmd", "").startswith(("screen_zoom_", "magnifying_lens"))
                   for b in cfg["panels"]["default_root"]["buttons"])

    def shortcut(key, combo):
        return dict(id=key, label=key, action=dict(type="shortcut", combo=combo))

    keys = dict(copy="Ctrl+C", paste="Ctrl+V", select="Ctrl+A", cut="Ctrl+X", undo="Ctrl+Z")
    cfg["panels"]["test_root"] = dict(title="Test", buttons=[
        dict(id="test_open", label="Tools", action=dict(type="stack_op", op="push", panel="test_tools")),
        shortcut("test_replace","Ctrl+Alt+R")])
    cfg["panels"]["test_tools"] = dict(title="Tools", buttons=[
        shortcut("tool_"+k, v) for k,v in keys.items()] + [shortcut("test_save", "Ctrl+S")])
    cfg["profiles"]["test_root"] = dict(toolbar=[shortcut("bar_"+k,v) for k,v in keys.items()])
    cfg["window_rules"].append(dict(match_app="^test-app$",root_panel="test_root"))
    cfg["panels"]["other_root"] = dict(title="Other", buttons=[shortcut("other_save","Ctrl+S")])
    cfg["profiles"]["other_root"] = {}
    cfg["window_rules"].extend([
        dict(match_desktop="^other[.]desktop$",root_panel="other_root"),
        dict(match_app="^other-app$",root_panel="other_root")])
    cfg["toolbar"] = [shortcut("bar_chord","Ctrl+Alt+Shift+Space"),
                      dict(id="bar_test",label="Test",action=dict(type="select_profile",profile="test_root"))]
    return cfg
