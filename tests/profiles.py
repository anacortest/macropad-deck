"""Run after a release build with /usr/bin/python -B under xvfb-run."""
import copy
import json
import os
from pathlib import Path
from sample_profile import sample
import subprocess
import sys
import tempfile
import time
import zipfile

sys.path.insert(0,str(Path("frontends/gnome").resolve()))
import profiles as api

def ctl(*args, fail=False):
    p = subprocess.run(["target/release/macro-deckctl",*args],capture_output=True,text=True,timeout=6)
    assert (p.returncode != 0) == fail, (args,p.stdout,p.stderr)
    return p.stdout+p.stderr if fail else p.stdout

def test(root):
    cfg = api.rpc("get_config")
    rail = "primary_rail"
    def focus(**attrs):
        api.rpc("focus_window",app_id="test-app",**attrs)
        return json.loads(ctl("inspect-window"))
    calendar = "gnome_calendar_root"
    for attrs in [dict(desktop_id="org.gnome.Calendar.desktop"), dict(gtk_id="org.gnome.Calendar"),
                  dict(app_id="org.gnome.Calendar"), dict(app_id="gnome-calendar"), dict(executable="gnome-calendar")]:
        api.rpc("focus_window", **attrs)
        assert api.rpc("inspect_window")["profile"] == calendar
    codes = {b["id"]: json.loads(ctl("trigger-button", rail, b["id"]))["codes"]
             for b in cfg["panels"][calendar]["buttons"]}
    assert len(codes) == 16
    assert codes["gnome_calendar_previous_view"] == [29, 104]
    assert codes["gnome_calendar_next_view"] == [29, 109]
    assert codes["gnome_calendar_shortcuts"] == [29, 42, 53]
    api.rpc("focus_window", app_id="org.gnome.Shell.CalendarServer")
    assert api.rpc("inspect_window")["profile"] == "default_root"
    assert focus(desktop_id="other.desktop")["profile"]=="other_root"
    assert focus()["matched_by"]=="app_id"
    ctl("select-profile",rail,"other_root")
    focus()
    assert api.rpc("state",instance_id=rail)["stack"]==["other_root"]
    ctl("select-profile",rail,"@auto")
    assert api.rpc("state",instance_id=rail)["stack"]==["test_root"]
    def trigger(key):
        return json.loads(ctl("trigger-button",rail,key))
    def stack():
        return api.rpc("state",instance_id=rail)["stack"]
    assert trigger("bar_chord")["codes"] == [29,56,42,57]
    ctl("trigger-button",rail,"gnome_magnifying_lens",fail=True)
    trigger("bar_test")
    assert trigger("test_replace")["codes"] == [29,56,19]
    trigger("test_open")
    assert trigger("bar_copy")["codes"] == [29,46]
    assert stack()==["test_root"]
    ctl("select-profile",rail,"default_root")
    ctl("trigger-button",rail,"bar_copy",fail=True)
    assert not api.rpc("state",instance_id=rail)["pinned_items"]
    trigger("gnome_open_accessibility")
    for cmd in ("screen_keyboard","magnifying_lens","screen_zoom_in","screen_zoom_out","screen_zoom_off","high_contrast","reduced_motion"):
        assert trigger("gnome_"+cmd)["action"]["cmd"]==cmd
    ctl("stack-op",rail,"home")
    trigger("gnome_open_system")
    for cmd in ("power_off","restart","logout","switch_user","suspend","lock_screen"):
        key="gnome_"+cmd
        assert "confirmation" in ctl("trigger-button",rail,key,fail=True)
        result=json.loads(ctl("trigger-button",rail,key,"--confirmed"))
        assert result["simulated"] and result["action"]["cmd"]==cmd
    ctl("stack-op",rail,"home")
    trigger("gnome_open_workspaces")
    def snapshot():
        return api.rpc("state",instance_id=rail)
    assert snapshot()["inline_parents"][0]["expanded"]=="gnome_open_workspaces"
    assert trigger("gnome_activities")["action"]["cmd"] == "overview"
    assert stack()==["default_root"]
    trigger("gnome_open_workspaces")
    trigger("gnome_open_wm_root")
    assert stack()==["default_root","wm_root"]
    ctl("trigger-button",rail,"gnome_focus_workspace1",fail=True)
    trigger("gnome_open_wm_root")
    assert stack()==["default_root"]
    before=api.rpc("get_config")
    updated=copy.deepcopy(before)
    updated["globals"].update(global_view_mode="compact",global_button_size_px=48,button_size_px=64)
    updated["panels"]["workspaces"]["submenu_mode"]="page"
    api.rpc("save_config",base=before,config=updated)
    trigger("gnome_open_workspaces")
    assert snapshot()["inline_parents"]==[]
    trigger("bar_chord")
    assert stack()==["default_root","workspaces"]
    assert snapshot()["global_view_mode"]=="compact" and snapshot()["view_mode"]=="grid"
    assert snapshot()["global_button_size_px"]==48 and snapshot()["button_size_px"]==64
    ctl("trigger-button",rail,"gnome_open_wm_root",fail=True)
    api.rpc("save_config",base=updated,config=before)
    trigger("gnome_move_relative1")
    assert stack()==["default_root","workspaces"]
    trigger("bar_chord")
    assert stack()==["default_root"]
    trigger("gnome_open_workspaces")
    trigger("gnome_focus_workspace1")
    assert stack()==["default_root"]
    ctl("select-profile",rail,"@auto")
    for mode in ("detailed","compact","text","grid"):
        api.rpc("appearance",view_mode=mode)
        assert api.rpc("state",instance_id=rail)["view_mode"]==mode
    api.rpc("appearance",show_icons=False)
    try:
        api.rpc("save_config",base=cfg,config=cfg)
        raise AssertionError("stale write")
    except ValueError as e:
        assert "Stale" in str(e)
    api.rpc("appearance",show_icons=True)
    for key, attrs in [("match_executable",{"executable":"test-app"}),("match_title",{"title":"test-app"})]:
        before=api.rpc("get_config")
        changed=copy.deepcopy(before)
        changed["window_rules"].append({"root_panel":"other_root",key:"^test-app$"})
        api.rpc("save_config",base=before,config=changed)
        api.rpc("focus_window",app_id="",**attrs)
        assert api.rpc("inspect_window")["profile"]=="other_root"
        api.rpc("save_config",base=changed,config=before)
    file=root/"test-app.macrodeck"
    ctl("export-profile","test_root",str(file))
    assert "Ctrl+C" in api.review(api.read_bundle(file))
    assert api.read_bundle(file)[0]["toolbar"][0]["id"]=="bar_copy"
    assert set(api.read_bundle(file)[1]["panels"])=={"test_root","test_tools"}
    ctl("import-profile",str(file),"--approve",fail=True)
    default=root/"gnome.macrodeck"
    ctl("export-profile","default_root",str(default))
    ctl("import-profile",str(default),"--approve")
    assert "shared_gnome_default_root" in api.rpc("get_config")["panels"]
    svg=root/"local.svg"
    svg.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><circle r="5"/></svg>')
    marker=root/"unexpected"
    item=dict(id="new_action",label="Test",icon=str(svg),action=dict(type="sequence",actions=[
        dict(type="exec",argv=["touch",str(marker)])]))
    sample=dict(panels={"new_app":dict(title="New",buttons=[item])},
                window_rules=[dict(root_panel="new_app",match_gtk="^alt$")])
    file=root/"new.macrodeck"
    api.export_profile(sample,"new_app",file)
    before=api.rpc("get_config")
    assert "touch" in ctl("import-profile",str(file),fail=True)
    assert api.rpc("get_config")==before
    ctl("import-profile",str(file),"--approve")
    assert not marker.exists()
    assert focus(gtk_id="alt")["profile"]=="new_app"
    icon=api.rpc("get_config")["panels"]["new_app"]["buttons"][0]["icon"]
    assert Path(icon).read_bytes()==svg.read_bytes()
    with zipfile.ZipFile(file,"a") as z:
        z.writestr("../out","oops")
    ctl("import-profile",str(file),"--approve",fail=True)
    assert not (root/"out").exists()
    ctl("import-profile","target/text-editor.macrodeck","--approve")
    assert focus(desktop_id="org.gnome.TextEditor.desktop")["profile"]=="community_text_editor"
    original=api.rpc("get_config")
    edited=copy.deepcopy(original)
    edited["panels"]["default_root"]["title"]="Custom desktop"
    edited["panels"]["other_root"]["title"]="Custom other"
    edited["panels"][calendar]["title"]="Custom calendar"
    edited["globals"]["button_size_px"]=67
    api.rpc("save_config",base=original,config=edited)
    ctl("restore-profile","default_root",fail=True)
    assert api.rpc("get_config")==edited
    ctl("restore-profile","default_root","--approve")
    restored=api.rpc("get_config")
    defaults=api.rpc("defaults")
    assert restored["panels"]["default_root"]==defaults["panels"]["default_root"]
    assert restored["panels"][calendar]["title"]=="Custom calendar"
    assert restored["panels"]["other_root"]["title"]=="Custom other"
    ctl("restore-profile","community_text_editor","--approve",fail=True)
    ctl("restore-profile","@all","--approve")
    restored=api.rpc("get_config")
    assert restored["panels"][calendar]==defaults["panels"][calendar]
    assert set(defaults["profiles"])=={"default_root", calendar}
    assert restored["panels"]["other_root"]==edited["panels"]["other_root"]
    assert restored["panels"]["default_root"]==defaults["panels"]["default_root"]
    for key in ("globals","instances","toolbar","pinned_items"):
        assert restored[key]==edited[key]
    assert restored["panels"]["community_text_editor"]==edited["panels"]["community_text_editor"]
    assert focus(desktop_id="org.gnome.TextEditor.desktop")["profile"]=="community_text_editor"
    import settings as ui
    outputs={"A":{"match":"DP-1","fingerprint":"a"*64},"B":{"match":"HDMI-1","fingerprint":"b"*64}}
    assert ui.monitor_selection(outputs,dict(mode="pinned_output",match="DP-1",fingerprint="b"*64))=="B"
    assert ui.monitor_selection(outputs,dict(mode="pinned_output",match="DP-1"))=="A"
    assert ui.monitor_selection(outputs,dict(mode="pinned_output",match="DP-2")) is None
    assert ui.monitor_selection(outputs,dict(mode="active_output"))=="Follow focused window"
    assert ui.monitor_selection(outputs,dict(mode="primary"))=="Primary monitor"
    saved=api.rpc("get_config")
    try:
        api.rpc("appearance",instance_id=rail,output_policy={"mode":"pinned_output"})
        raise AssertionError("missing connector accepted")
    except ValueError:
        assert api.rpc("get_config")==saved
    app=ui.Adw.Application(application_id="org.local.MacroDeck.Test",flags=ui.Gio.ApplicationFlags.NON_UNIQUE)
    app.register()
    editor=ui.Editor(app)
    assert editor.pages["Global"].get_first_child() is not None
    assert editor.pages["Exchange"].get_first_child() is not None
    appearance=list(editor.pages["Appearance"])
    titles=[w for w in appearance if w.has_css_class("title-2")]
    assert [w.get_label() for w in titles]==["Display and dock","Profile buttons and navigation","Trackpad","Draft preview"]
    assert isinstance(titles[2].get_prev_sibling(),ui.Gtk.Separator)
    stable=next(w.get_first_child().get_next_sibling() for w in appearance
                if isinstance(w.get_first_child(),ui.Gtk.Label) and w.get_first_child().get_label()=="Stabilize cursor")
    assert stable.get_active()
    stable.set_active(False)
    assert editor.cfg["instances"][0]["trackpad"]["stable_cursor"] is False
    editor.cfg["panels"]["default_root"]["title"]="Unsaved desktop"
    editor.restore("default_root")
    dialog=editor.window.get_visible_dialog()
    assert dialog is not None
    dialog.emit("response","restore")
    dialog.force_close()
    assert editor.cfg["panels"]["default_root"]==editor.defaults["panels"]["default_root"]
    assert editor.cfg["instances"][0]["trackpad"]["stable_cursor"] is False
    assert api.rpc("get_config")==saved
    logging=editor.pages["Diagnostics"].get_first_child().get_last_child()
    logging.set_selected(4)
    assert editor.cfg["globals"]["log_level"]=="debug"
    editor.choose_root("test_root")
    editor.duplicate()
    editor.submenu()
    editor.delete()
    editor.new_profile()
    editor.edit_button(None)
    editor.choose_root("default_root")
    for mode in ui.MODES:
        editor.cfg["globals"]["view_mode"]=mode
        editor.preview()
    for b in api.buttons(editor.cfg["panels"]):
        editor.action_editor(ui.box(),copy.deepcopy(b["action"]),editor.window)
    editor.save()
    assert editor.cfg == api.rpc("get_config")
    for win in app.get_windows():
        win.close()
    print("Profiles, approval, portable icons and GTK editor passed")

with tempfile.TemporaryDirectory() as tmp:
    root=Path(tmp)
    os.environ.update(HOME=tmp,XDG_RUNTIME_DIR=tmp,XDG_DATA_HOME=tmp,XDG_STATE_HOME=tmp,
                      GSETTINGS_BACKEND="memory",GTK_A11Y="none")
    config=root/"config.json"
    config.write_text(json.dumps(sample()))
    p=subprocess.Popen(["target/release/macro-deckd","--mock","--config",config])
    try:
        for i in range(100):
            if (root/"macro-deck.sock").exists():break
            time.sleep(.02)
        test(root)
    finally:
        p.terminate()
        p.wait(timeout=3)
