#!/usr/bin/python3
"""Per-user installation. Never request root or replace the user's configuration."""
import argparse
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile

source = Path(__file__).resolve().parent
parser = argparse.ArgumentParser()
parser.add_argument("--check", action="store_true", help="Only check the session, dependencies and configuration")
args = parser.parse_args()
if os.geteuid() == 0:
    raise SystemExit("Run as your desktop user, without sudo.")
arch = (source/"arch.txt").read_text().strip()
if platform.machine() != arch:
    raise SystemExit(f"This archive requires {arch}. Rebuild for {platform.machine()}.")
required = (source/"glibc.txt").read_text().strip().removeprefix("GLIBC_")
libc, version = platform.libc_ver()
if libc != "glibc" or tuple(map(int,version.split("."))) < tuple(map(int,required.split("."))):
    raise SystemExit(f"This build requires glibc {required} or later. Rebuild on the target distribution.")
data = Path(os.environ.get("XDG_DATA_HOME",Path.home()/".local/share"))/"macro-deck"
config = Path(os.environ.get("XDG_CONFIG_HOME",Path.home()/".config"))/"macro-deck/config.json"
bindir = Path.home()/".local/bin"

def run(*argv):
    result = subprocess.run(argv, text=True, stdout=subprocess.PIPE)
    if result.returncode:
        raise SystemExit(result.returncode)
    return result.stdout.strip()

def copy(src,dest):
    dest.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        staged = Path(tmp)/dest.name
        shutil.copy2(src,staged)
        os.replace(staged,dest)

def install():
    desktop = run(source/"bin/macro-deckd","--check-install")
    run(source/"bin/macro-deckctl","validate",config if config.exists() else source/"example.json")
    print(f"Checks passed for {desktop}.")
    if args.check:
        return
    for name in ("macro-deckd","macro-deckctl","macro-deck"):
        copy(source/"bin"/name,bindir/name)
    for name in ("LICENSE","editor/settings.py","editor/profiles.py","hyprland/shell.qml"):
        copy(source/name,data/name)
    if not config.exists():
        copy(source/"example.json",config)
        config.chmod(0o600)
    # Keep both frontends available when switching sessions.
    extension = source/"macro-deck@local.shell-extension.zip"
    copy(extension,data/extension.name)
    if desktop == "gnome":
        run("gnome-extensions","install","--force",extension)
        print("Log out and back in, then run gnome-extensions enable macro-deck@local")
    print("Start with ~/.local/bin/macro-deck --mock or omit --mock for real actions.")
    print("If a daemon is already running, restart it to use the new binaries.")

try:
    install()
except OSError as error:
    raise SystemExit(f"Install failed: {error}")
