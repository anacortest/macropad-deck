#!/usr/bin/env bash
# Package the frontend and reference profile without installing either.
set -eu
mkdir -p target
gnome-extensions pack --force --out-dir=target --extra-source="$PWD/LICENSE" --extra-source=client.js \
  --extra-source=contacts.js --extra-source=trackpad.js --extra-source=profiles.py --extra-source=settings.py frontends/gnome
(cd community/text-editor && zip -q -FS ../../target/text-editor.macrodeck manifest.json profile.json README.md LICENSE icons/*)
