#!/usr/bin/env bash
# Copy a game's runtime files into web/<name>/ with files.json, the list the
# page fetches. Tests, tools, logs and READMEs stay behind.
#
# Usage: scripts/stage-web-game.sh games/peg-orchard [name]
set -euo pipefail
cd "$(dirname "$0")/.."
src="${1:?usage: $0 <game-dir> [name]}"
name="${2:-game}"
out="web/$name"
rm -rf "$out"
mkdir -p "$out"
python3 - "$src" "$out" <<'PY'
import json, os, shutil, sys
src, out = sys.argv[1], sys.argv[2]
skip_dirs = {"tests", "tools", ".git"}
skip_files = {"README.md", ".gitignore", "dev.log"}
files = []
for root, dirs, names in os.walk(src):
    dirs[:] = sorted(d for d in dirs if d not in skip_dirs)
    for name in sorted(names):
        if name in skip_files:
            continue
        rel = os.path.relpath(os.path.join(root, name), src)
        os.makedirs(os.path.join(out, os.path.dirname(rel)), exist_ok=True)
        shutil.copy2(os.path.join(root, name), os.path.join(out, rel))
        files.append(rel)
with open(os.path.join(out, "files.json"), "w") as f:
    json.dump(files, f, indent=1)
print(f"staged {len(files)} files in {out}")
PY
