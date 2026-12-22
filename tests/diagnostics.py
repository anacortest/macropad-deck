"""Private state, synthetic secrets, mock daemon and no live desktop."""
import json
import os
from pathlib import Path
import socket
import subprocess
import tarfile
import tempfile
import time

binary = Path("target/release").resolve()
secret = "TEST_SENSITIVE_DO_NOT_EXPORT"


def ctl(*args, fail=False):
    p = subprocess.run([binary / "macro-deckctl", *args], env=env,
                       capture_output=True, timeout=5, text=True)
    assert (p.returncode != 0) == fail, (args, p.stderr)
    return p.stdout.strip()


def report(online):
    name = Path(ctl("report-bug"))
    assert name.stat().st_mode & 0o777 == 0o600
    with tarfile.open(name) as archive:
        assert set(archive.getnames()) == {"doctor.json", "events.jsonl", "BUG.md"}
        data = {n: archive.extractfile(n).read().decode() for n in archive.getnames()}
    for text in data.values():
        assert secret not in text and tmp not in text
    assert json.loads(data["doctor.json"])["daemon_reachable"] is online
    return [json.loads(line) for line in data["events.jsonl"].splitlines()]


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    env = dict(HOME=tmp, XDG_STATE_HOME=tmp, XDG_RUNTIME_DIR=tmp, PATH="/usr/bin")
    assert report(False) == []
    cfg = json.loads(Path("config/example.json").read_text())
    cfg["globals"]["log_level"] = "debug"
    cfg["panels"]["default_root"]["buttons"].append(
        dict(id="private", label=secret, action=dict(type="exec", argv=["echo", secret], env={"X":secret})))
    config = root / "config.json"
    config.write_text(json.dumps(cfg))
    logs = root / "macro-deck/logs/events.jsonl"
    sock = root / "macro-deck.sock"
    daemon = subprocess.Popen([binary/"macro-deckd", "--mock", "--config", config], env=env)
    try:
        for i in range(200):
            if sock.exists():
                break
            time.sleep(.01)
        health = json.loads(ctl("doctor"))
        assert health["socket_mode"] == "0600" and health["daemon"]["mock"]
        assert health["daemon"]["log_level"] == "debug"
        ctl("mock-focus", secret, secret)
        assert secret in ctl("trigger-button", "primary_rail", "private")
        assert logs.stat().st_mode & 0o777 == 0o600
        assert secret not in logs.read_text()
        with socket.socket(socket.AF_UNIX) as ui:
            ui.connect(str(sock))
            ui.sendall(b'{"cmd":"ui_event","event":"button"}\n')
            assert json.loads(ui.recv(4096))["result"] == "ok"
        events = report(True)
        assert any(e.get("action") == "exec" for e in events)
        assert any(e["event"] == {"ui":"button"} for e in events)
        config.write_text("{}")
        ctl("reload-config",fail=True)
        assert not json.loads(ctl("doctor"))["daemon"]["config_valid"]
        cfg["globals"]["log_level"] = "error"
        config.write_text(json.dumps(cfg))
        ctl("reload-config")
        before = logs.read_bytes()
        ctl("trigger-button", "primary_rail", "private")
        assert logs.read_bytes() == before
        cfg["globals"]["log_level"] = "info"
        config.write_text(json.dumps(cfg))
        ctl("reload-config")
        for _ in range(5):
            with logs.open("ab") as f:
                f.truncate(1024*1024)
            ctl("trigger-button", "primary_rail", "private")
        assert len(list(logs.parent.glob("events.jsonl*"))) == 4
    finally:
        daemon.terminate()
        daemon.wait(timeout=3)
    with logs.open("a") as f:
        f.write(json.dumps(dict(event="started",level="info",timestamp_ms=1,mock=True,extra=secret))+"\n")
        f.write(secret+"\n")
    assert secret not in ctl("logs")
    assert report(False)[-1]["event"] == "stopped"
    print("diagnostics passed")
