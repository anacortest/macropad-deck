"""Negative startup checks and automatic profile routing without a real desktop."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

binary=Path("target/release").resolve()
with tempfile.TemporaryDirectory() as tmp:
    env=dict(HOME=tmp, XDG_RUNTIME_DIR=tmp, PATH=tmp, XDG_SESSION_TYPE="x11",
             XDG_CURRENT_DESKTOP="KDE", WAYLAND_DISPLAY="missing")
    for desktop,expected in [("KDE","Unsupported"),("GNOME","GNOME Shell 51"),("Hyprland","socket2")]:
        env["XDG_CURRENT_DESKTOP"]=desktop
        p=subprocess.run([binary/"macro-deckd"],env=env,text=True,capture_output=True,timeout=4)
        assert p.returncode==2 and all(msg in p.stderr for msg in
            [expected,"Wayland","ydotoold","gtk-launch"]),p
        assert not (Path(tmp)/"macro-deck.sock").exists()
    for desktop,root in [("GNOME","default_root"),("Hyprland","hyprland_root")]:
        env.update(XDG_CURRENT_DESKTOP=desktop,XDG_SESSION_TYPE="wayland")
        def ctl(*args):
            return json.loads(subprocess.check_output([binary/"macro-deckctl",*args],env=env,timeout=3))
        p=subprocess.Popen([binary/"macro-deckd","--mock","--config","config/example.json"],env=env)
        try:
            for _ in range(100):
                if (Path(tmp)/"macro-deck.sock").exists(): break
                time.sleep(.02)
            rail=ctl("status")["primary"]
            assert ctl("status")["desktop"]==desktop.lower()
            assert ctl("state",rail)["stack"]==[root]
            ctl("mock-focus","firefox")
            assert ctl("state",rail)["stack"]==[root]
            ctl("mock-focus","code")
            assert ctl("state",rail)["stack"]==[root]
            ctl("mock-focus","other")
            assert ctl("state",rail)["stack"]==[root]
            ctl("select-profile",rail,"default_root")
            ctl("select-profile",rail,"@auto")
            assert ctl("state",rail)["stack"]==[root]
        finally:
            p.terminate()
            p.wait(timeout=3)
print("Startup failure reporting and desktop fallbacks passed")
