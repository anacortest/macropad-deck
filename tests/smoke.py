"""Run from repository root after cargo build --release."""
import json, os, subprocess, tempfile, time, sys
from pathlib import Path
from sample_profile import sample
from contextlib import contextmanager

binary = Path(sys.argv[1] if len(sys.argv)>1 else "target/release").resolve()
rail = "primary_rail"

def ctl(*args, fail=False):
    p = subprocess.run([binary/"macro-deckctl", *args], env=env, capture_output=True, timeout=4)
    assert (p.returncode != 0) == fail, (args,p.stdout,p.stderr)
    return p.stderr if fail else json.loads(p.stdout)

@contextmanager
def daemon(*args):
    p = subprocess.Popen([binary/"macro-deckd","--headless","--config",config,*args],env=env)
    try:
        for i in range(200):
            if sock.exists(): break
            assert p.poll() is None
            time.sleep(.01)
        assert sock.stat().st_mode & 0o777 == 0o600
        yield p
    finally:
        p.terminate()
        p.wait(timeout=3)

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    env = dict(HOME=tmp,XDG_RUNTIME_DIR=tmp,PATH=tmp+":/usr/bin",YDOTOOL_SOCKET=tmp+"/missing")
    sock = root/"macro-deck.sock"
    config = root/"config.json"
    cfg = sample()
    cfg["instances"].append({"id":"second"})
    cfg["pinned_items"]=[
        dict(id="pin_term",scope="global_pinned",label="Terminal",action=dict(type="launch_app",desktop_id="foot.desktop")),
        dict(id="pin_copy",scope="instance_pinned",instance_id=rail,label="Copy",action=dict(type="shortcut",combo="Ctrl+C"))]
    for name in ("ydotool","gtk-launch","test-script"):
        file = root/name
        file.write_text('#!/bin/sh\necho "$# $* $VAR" > "$HOME/'+name+'.log"\n')
        file.chmod(0o700)
    cfg["panels"]["default_root"]["buttons"] += [
        dict(id="script",label="Run",action=dict(type="exec",argv=["test-script","two words"],cwd=tmp,env={"VAR":"works"})),
        dict(id="missing",label="Missing",action=dict(type="exec",argv=["/nonexistent"])),
        dict(id="launch",label="Launch",action=dict(type="launch_app",path=str(root/"test-script"),args=["detached"]))]
    cfg["panels"]["default_root"]["buttons"].append(
        dict(id="stop",label="Stop on failure",action=dict(type="sequence",actions=[
            dict(type="exec",argv=["true"]),
            dict(type="gesture",kind="zoom"),
            dict(type="exec",argv=["touch",str(root/"unexpected")])])))
    config.write_text(json.dumps(cfg))
    def state(): return ctl("state",rail)
    def trigger(key,*args,**kw): return ctl("trigger-button",rail,key,*args,**kw)
    with daemon("--mock") as p:
        assert trigger("script")["simulated"]
        assert not (root/"test-script.log").exists()
        trigger("gnome_open_macros")
        trigger("shift_once")
        assert state()["active_modifiers"] == ["Shift"]
        assert ctl("state","second")["active_modifiers"] == []
        trigger("ctrl_lock")
        ctl("reload-config")
        assert state()["locked_modifiers"] == ["Ctrl"]
        start=time.monotonic()
        result=trigger("select_copy")
        assert time.monotonic()-start >= .08
        assert result["steps"][0]["codes"] == [29,42,30]
        assert result["steps"][1]["codes"] == [29,46]
        assert state()["active_modifiers"] == ["Ctrl"]
        trigger("ctrl_lock")
        assert state()["active_modifiers"] == []
        assert trigger("swipe_left")["wheel"] == [-1,0]
        assert trigger("swipe_right")["wheel"] == [1,0]
        assert not (root/"ydotool.log").exists()
        ctl("stack-op",rail,"home")
        watch = subprocess.Popen([binary/"macro-deckctl","watch",rail],env=env,stdout=subprocess.PIPE)
        try:
            assert json.loads(watch.stdout.readline())["stack"]==["default_root"]
            start=time.monotonic()
            ctl("trigger-slot",rail,"2")
            assert json.loads(watch.stdout.readline())["stack"][-1]=="wm_root"
            print("dispatch and update ms", (time.monotonic()-start)*1000)
        finally:
            watch.terminate()
            watch.wait()
        assert ctl("state","second")["stack"]==["default_root"]
        ctl("mock-focus","test-app")
        trigger("test_open")
        ctl("mock-focus","test-app","different title")
        assert state()["global_toolbar_count"] == 2
        for key,codes in [("copy",[29,46]),("paste",[29,47]),("select",[29,30]),
                          ("cut",[29,45]),("undo",[29,44])]:
            assert trigger("tool_"+key)["codes"] == codes
            assert trigger("bar_"+key)["codes"] == codes
            assert state()["stack"]==["test_root"]
            trigger("test_open")
        cfg["panels"]["test_tools"]["buttons"][0]["safe_lock"]=True
        config.write_text(json.dumps(cfg))
        ctl("reload-config")
        assert b"confirmation" in trigger("tool_copy",fail=True)
        trigger("tool_copy","--confirmed")
        ctl("set-pin",rail,"true")
        ctl("mock-focus","other-app")
        assert state()["stack"][-1]=="test_tools"
        for key in ["p1","p2"]:
            ctl("pin-item",json.dumps(dict(id=key,label=key,scope="global_pinned",action=dict(type="exec",argv=["true"]))))
        ctl("reorder-pinned","global_pinned","p2","p1")
        ctl("unpin-item","pin_term",fail=True)
        config.write_text("{}")
        ctl("reload-config",fail=True)
        assert state()["pinned"]
        cfg["panels"]["test_tools"]["title"]="Changed"
        start=time.monotonic()
        config.write_text(json.dumps(cfg))
        while state()["panel"]["title"]!="Changed":
            assert time.monotonic()-start<1
            time.sleep(.01)
        print("reload ms",(time.monotonic()-start)*1000)
        ctl("set-pin",rail,"false")
        assert state()["stack"]==["other_root"]
        print(next(line for line in Path(f"/proc/{p.pid}/status").read_text().splitlines() if line.startswith("VmRSS")))
    with daemon():
        assert state()["stack"]==["default_root"]
        assert [x["id"] for x in state()["pinned_items"]][1:3]==["p2","p1"]
        ctl("unpin-item","p1")
        trigger("missing",fail=True)
        trigger("script")
        assert (root/"test-script.log").read_text().strip()=="1 two words works"
        assert trigger("launch")["pid"]>0
        trigger("pin_term")
        assert "foot.desktop" in (root/"gtk-launch.log").read_text()
        trigger("pin_copy")
        assert "29:1 46:1 46:0 29:0" in (root/"ydotool.log").read_text()
        ctl("select-profile",rail,"test_root")
        trigger("bar_cut")
        assert "29:1 45:1 45:0 29:0" in (root/"ydotool.log").read_text()
        ctl("select-profile",rail,"default_root")
        log = root/"ydotool.log"
        log.write_text("")
        (root/"ydotool").write_text(
            '#!/bin/sh\necho "$*" >> "$HOME/ydotool.log"\n'
            'if [ -f "$HOME/fail" ] && [ "$1" = mousemove ]; then exit 1; fi\n')
        trigger("gnome_open_macros")
        trigger("select_copy")
        assert log.read_text().splitlines() == [
            "key 29:1 30:1 30:0 29:0", "key 29:1 46:1 46:0 29:0"]
        start=time.monotonic()
        trigger("scroll_down")
        assert time.monotonic()-start >= .06
        assert log.read_text().splitlines()[2:] == ["mousemove --wheel -- 0 -1"]*3
        ctl("stack-op",rail,"home")
        (root/"fail").touch()
        assert b"sequence step 2" in trigger("stop",fail=True)
        assert not (root/"unexpected").exists()
        assert log.read_text().splitlines()[-3:] == [
            "key 29:1","mousemove --wheel -- 0 1","key 29:0"]
        (root/"ydotool").unlink()
        trigger("pin_copy",fail=True)
        assert ctl("audit")[0]["action"]=="shortcut"
        assert "detached" in (root/"test-script.log").read_text()
    print("smoke passed")
