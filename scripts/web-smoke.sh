#!/usr/bin/env bash
# Export games with `naive build --target web`, serve them, and play each in
# headless Chrome on WebGPU (scripts/web-smoke.mjs). Fails if any page does not
# start, raises a GPU error, panics or logs a warning. Screenshots and
# results.json go to target/web-smoke.
#
# Usage: scripts/web-smoke.sh [project ...]
#   With no projects: every game in games/ and every demo in project/.
#   NAIVE             naive binary that exports (default target/debug/naive)
#   NAIVE_WEB_PLAYER  web player folder (default web/, built by scripts/build-web.sh)
#   OUT               output folder (default target/web-smoke)
#   CHROME, CHROME_FLAGS, SETTLE  passed to scripts/web-smoke.mjs
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD

naive=${NAIVE:-target/debug/naive}
if [ ! -x "$naive" ]; then
  echo "No naive binary at $naive. Build one: cargo build -p naive-runtime --bin naive" >&2
  exit 1
fi
naive="$(cd "$(dirname "$naive")" && pwd)/$(basename "$naive")"
export NAIVE_WEB_PLAYER="${NAIVE_WEB_PLAYER:-$repo/web}"
if [ ! -f "$NAIVE_WEB_PLAYER/pkg/naive_web_bg.wasm" ]; then
  echo "No web player in $NAIVE_WEB_PLAYER. Build one: scripts/build-web.sh" >&2
  exit 1
fi
out="${OUT:-$repo/target/web-smoke}"

if [ $# -eq 0 ]; then
  set -- games/*/ project
fi

site=$(mktemp -d)
server=
cleanup() {
  if [ -n "$server" ]; then kill "$server" 2>/dev/null || true; fi
  rm -rf "$site"
}
trap cleanup EXIT

pages=()
for project in "$@"; do
  project=${project%/}
  if [ ! -f "$project/naive.yaml" ]; then
    echo "Skipping $project: no naive.yaml" >&2
    continue
  fi
  name=$(basename "$project")
  # Export from a copy so the project's own dist/ is left alone.
  copy="$site/.src/$name"
  mkdir -p "$copy"
  (cd "$project" && tar cf - --exclude ./dist --exclude ./target --exclude ./captures .) | (cd "$copy" && tar xf -)
  (cd "$copy" && "$naive" build --target web > "$site/.src/$name.log" 2>&1) || {
    cat "$site/.src/$name.log" >&2
    exit 1
  }
  mv "$copy"/dist/*-web "$site/$name"
  if [ "$name" = project ]; then
    # The demo project: one page per demo `naive demo` lists.
    for scene in $(grep -o 'scene_filename: "[^"]*"' crates/naive-client/src/demos.rs | cut -d'"' -f2); do
      pages+=("demo-${scene%.yaml}=$name/index.html?scene=scenes/$scene")
    done
  else
    pages+=("$name=$name/index.html")
  fi
done
if [ ${#pages[@]} -eq 0 ]; then
  echo "Nothing to play." >&2
  exit 1
fi

port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
# http.server, with a listen queue deep enough for the page's parallel downloads
# (its default of 5 resets connections).
python3 -c '
import functools, http.server, sys
http.server.ThreadingHTTPServer.request_queue_size = 128
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=sys.argv[2])
http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), handler).serve_forever()
' "$port" "$site" > /dev/null 2>&1 &
server=$!
disown "$server"
for _ in $(seq 50); do
  if curl -s -o /dev/null "http://127.0.0.1:$port/"; then break; fi
  sleep 0.2
done

node scripts/web-smoke.mjs "$out" "http://127.0.0.1:$port/" "${pages[@]}"
