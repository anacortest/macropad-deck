"""Check release artifacts without installing or starting a desktop session."""
from pathlib import Path
import hashlib
import io
import tarfile
import zipfile

root = Path(__file__).resolve().parents[1]
version = (root / "packaging/version").read_text().strip()
dist = root / "target/releases" / ("v" + version)
license_text = (root / "LICENSE").read_bytes()
checks = (dist / "SHA256SUMS").read_text().splitlines()
assert len(checks) == 7
for line in checks:
    digest, filename = line.split("  ", 1)
    payload = (dist / filename).read_bytes()
    assert hashlib.sha256(payload).hexdigest() == digest, filename
    if filename.endswith(".AppImage"):
        assert payload[:4] == b"\x7fELF" and payload[8:11] == b"AI\x02"
        assert int.from_bytes(payload[18:20], "little") == (183 if "aarch64" in filename else 62)
    elif filename.endswith(".tar.gz"):
        with tarfile.open(fileobj=io.BytesIO(payload)) as t:
            name = filename.removesuffix(".tar.gz")
            arch = t.extractfile(name + "/arch.txt").read().decode().strip()
            assert name.endswith("-" + arch)
            assert t.extractfile(name + "/LICENSE").read() == license_text
            for binary in ("macro-deckd", "macro-deckctl"):
                data = t.extractfile(name + "/bin/" + binary).read()
                assert int.from_bytes(data[18:20], "little") == {"x86_64":62,"aarch64":183}[arch]
                assert str(Path.home()).encode() not in data
    elif filename.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(payload)) as bundle:
            assert bundle.testzip() is None
            if "portable" in filename:
                assert bundle.read("LICENSE.txt") == license_text
                portable = bundle.read("MacroDeck.exe")
                assert portable.startswith(b"MZ")
            else:
                assert bundle.read("LICENSE") == license_text
                assert "extension.js" in bundle.namelist()
                assert "prefs.js" in bundle.namelist()
    elif filename.endswith(".exe"):
        installer = payload
        assert installer.startswith(b"MZ") and license_text in installer
assert portable in installer
print("Release payloads, architecture headers, licenses and SHA256SUMS passed")
