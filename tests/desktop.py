"""Optional live session check. Launch only a temporary marker writer."""
from pathlib import Path
import tempfile, subprocess, os, time, json

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    apps = root/"applications"
    apps.mkdir()
    marker = root/"launched"
    desktop_id = "macro-deck-local-test.desktop"
    (apps/desktop_id).write_text(
        f"[Desktop Entry]\nType=Application\nName=Macro Deck test\nExec=/usr/bin/touch {marker}\n"
    )
    env = dict(os.environ, XDG_DATA_HOME=tmp, XDG_RUNTIME_DIR=tmp, XDG_STATE_HOME=tmp)
    if "WAYLAND_DISPLAY" in env:
        env["WAYLAND_DISPLAY"]=str(Path(os.environ["XDG_RUNTIME_DIR"])/env["WAYLAND_DISPLAY"])
    def item(name, desktop):
        return dict(id=name,label=name,action=dict(type="launch_app",desktop_id=desktop))
    config = root/"config.json"
    config.write_text(json.dumps(dict(version=1,instances=[dict(id="test")],
        panels=dict(default_root=dict(title="Test",buttons=[
            item("good",desktop_id),item("bad","macro-deck-absent-test.desktop")])))))
    p = subprocess.Popen(["target/release/macro-deckd","--headless","--config",config],env=env)
    try:
        for i in range(100):
            if (root/"macro-deck.sock").exists(): break
            time.sleep(.01)
        for key in ["good","bad"]:
            result=subprocess.run(["target/release/macro-deckctl","trigger-button","test",key],env=env,timeout=5)
            assert (result.returncode==0)==(key=="good")
        for i in range(100):
            if marker.exists(): break
            time.sleep(.01)
        assert marker.exists()
        print("desktop launch passed")
    finally:
        p.terminate()
        p.wait(timeout=3)
