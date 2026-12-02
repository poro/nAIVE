#!/usr/bin/env bash
# Build naive.dev/play: every game in games/ exported for the web, sharing one
# copy of the web player, so a browser downloads the engine once for all of
# them. Writes target/play-site, which web/play/wrangler.jsonc serves at /play/:
#
#   index.html          the games, from the cards in site/games.html
#   main.js, audio-unlock.js, pkg/   the web player
#   <game>/index.html   one game's page (web/play/game.html)
#   <game>/game/        its content and files.json, from naive build --target web
#
# Usage: scripts/build-play-site.sh
#   NAIVE             naive binary that exports (default target/debug/naive)
#   NAIVE_WEB_PLAYER  web player folder (default web/, built by scripts/build-web.sh)
#   OUT               output folder (default target/play-site)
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
out="${OUT:-$repo/target/play-site}"

rm -rf "$out"
mkdir -p "$out/pkg"
cp "$NAIVE_WEB_PLAYER/pkg/naive_web.js" "$NAIVE_WEB_PLAYER/pkg/naive_web_bg.wasm" "$out/pkg/"
cp "$NAIVE_WEB_PLAYER/main.js" "$NAIVE_WEB_PLAYER/audio-unlock.js" "$out/"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
games=()
for project in games/*/; do
  game=$(basename "$project")
  [ -f "$project/naive.yaml" ] || continue
  # Export from a copy so the game's own dist/ is left alone.
  copy="$work/$game"
  mkdir -p "$copy"
  (cd "$project" && tar cf - --exclude ./dist --exclude ./target --exclude ./captures .) | (cd "$copy" && tar xf -)
  (cd "$copy" && "$naive" build --target web > "$work/$game.log" 2>&1) || {
    cat "$work/$game.log" >&2
    exit 1
  }
  mkdir -p "$out/$game"
  mv "$copy"/dist/*-web/game "$out/$game/game"
  games+=("$game")
done
if [ ${#games[@]} -eq 0 ]; then
  echo "No games in games/." >&2
  exit 1
fi

python3 - "$out" "${games[@]}" <<'PY'
"""Write the play pages: the list of games from site/games.html, and one page per game."""
import html, json, pathlib, re, sys

out = pathlib.Path(sys.argv[1])
games = sys.argv[2:]
games_page = pathlib.Path("site/games.html").read_text()
template = pathlib.Path("web/play/game.html").read_text()

def one(pattern, text, what):
    found = re.findall(pattern, text, re.S)
    if len(found) != 1:
        sys.exit(f"build-play-site: expected one {what} in site/games.html, found {len(found)}")
    return found[0]

# The site's navigation, with Play as the current page.
nav = one(r"<nav>.*?</nav>", games_page, "<nav>")
nav = nav.replace(' class="active"', "").replace('<a href="/play/">Play</a>', '<a href="/play/" class="active">Play</a>')

# The desktop engine writes a 2.6 MB ambient track into every project it runs,
# and the page downloads every file before a game starts: leave the track out
# of games whose scripts and scenes never name it.
GENERATED = "assets/audio/cosmic_ambient.wav"
for game in games:
    content = out / game / "game"
    manifest_path = content / "files.json"
    manifest = json.loads(manifest_path.read_text())
    texts = [p for p in content.rglob("*") if p.suffix in {".lua", ".yaml", ".yml", ".json"} and p != manifest_path]
    if GENERATED in manifest["files"] and not any("cosmic_ambient" in p.read_text(errors="ignore") for p in texts):
        (content / GENERATED).unlink()
        manifest["files"].remove(GENERATED)
        manifest_path.write_text(json.dumps(manifest, indent=2))

# Each game's page.
for game in games:
    name = json.loads((out / game / "game" / "files.json").read_text())["name"]
    page = (template.replace("{{NAV}}", nav)
            .replace("{{NAME}}", html.escape(name))
            .replace("{{GAME}}", game))
    (out / game / "index.html").write_text(page)

# The list: site/games.html with its cards pointing at the players, and only
# the games that were built.
cards = re.findall(r'<a class="game-card" href="/game-([^"]+)\.html">.*?</a>\n', games_page, re.S)
listed = [game for game in cards if game in games]
missing = sorted(set(games) - set(cards))
if missing:
    sys.exit(f"build-play-site: no card in site/games.html for {', '.join(missing)}")
grid = "".join(
    re.search(rf'<a class="game-card" href="/game-{re.escape(game)}\.html">.*?</a>\n', games_page, re.S)
    .group(0).replace(f'href="/game-{game}.html"', f'href="/play/{game}/"')
    for game in listed)
page = games_page.replace(one(r"<nav>.*?</nav>", games_page, "<nav>"), nav)
page = page.replace(one(r"<title>.*?</title>", page, "<title>"), "<title>Play — nAIVE Engine</title>")
page = page.replace(one(r'<meta name="description" content="[^"]*">', page, "description"),
                    '<meta name="description" content="Play the nAIVE games in your browser, on WebGPU, with nothing to install.">')
page = page.replace(one(r'<div class="doc-header">.*?</div>\n    </div>', page, "doc-header"),
                    '<div class="doc-header">\n      <h1>Play in your browser</h1>\n'
                    f'      <div class="doc-meta"><span>{len(listed)} games</span><span>WebGPU, nothing to install</span></div>\n'
                    '    </div>')
body = one(r'<div class="doc-content game-post">\n(.*?)\n    </div>\n  </div>\n</div>\n\n<footer>', page, "page body")
page = page.replace(body, f"""<p class="pitch">Every nAIVE game runs in the browser: the same engine as the desktop, built for WebAssembly and drawn with WebGPU. Pick one to play.</p>
<p>You need a keyboard and a browser with WebGPU: Chrome or Edge, or Safari 26 or later. The engine downloads once and every game shares it. Each game's <a href="/games.html">post</a> says how to play it and how it was built.</p>
<div class="game-grid">
{grid}</div>""")
(out / "index.html").write_text(page)
print(f"play site: {len(games)} games in {out}")
PY
