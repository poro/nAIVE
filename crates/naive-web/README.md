# naive-web

nAIVE in the browser: the same engine as the desktop (`naive-client`), built
for `wasm32-unknown-unknown` and drawn through WebGPU. The page fetches a
game's files, hands them to the engine with `add_file`, and calls `run_game`.

## Ship a game

`naive build --target web` in a game's folder writes `dist/<name>-web/`, a
static site with this page, the player and the game. Releases attach the
player as `naive-web-player-<version>.tar.gz`, and Homebrew installs it
in `share/naive/web`, where `naive build` finds it. Set `NAIVE_WEB_PLAYER` to
use a player you built yourself (the `web/` folder below).

## Build the player and run a game

```bash
brew install llvm wasi-libc                      # clang + libc to build Lua
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
scripts/build-web.sh games/peg-orchard           # builds web/pkg, stages web/game
python3 -m http.server -d web 8000               # open http://localhost:8000/
```

`scripts/stage-web-game.sh <game-dir> [name]` stages another game in
`web/<name>/`; open it with `?game=<name>`. `?scene=` and `?pipeline=`
override the game's defaults.

## naive.dev/play

`scripts/build-play-site.sh` builds every game in `games/` into one site with
a shared player (`target/play-site`), and `scripts/deploy-play-site.sh`
deploys it to the Cloudflare Worker behind `naive.dev/play`
(`web/play/wrangler.jsonc`). Run it after a release, or after changing a game
or the engine, so the games there run the current engine.

## Check every game and demo

```bash
scripts/build-web.sh                             # the player, in web/
cargo build -p naive-runtime --bin naive         # the exporter
scripts/web-smoke.sh                             # or: scripts/web-smoke.sh games/peg-orchard
```

CI runs it on every pull request (the Browser job, on a macOS runner, whose
GPU gives headless Chrome a real WebGPU adapter), along with a budget on the
engine's gzipped size. The Browser job is a required check on master.

`scripts/web-smoke.sh` exports each game in `games/` and the demo project
with `naive build --target web`, serves them, and plays each page (the ten
games and the 19 `naive demo` demos) in headless Chrome on WebGPU. It fails on
a page that doesn't start, a GPU error, a panic or a logged warning, and
leaves screenshots and `results.json` in `target/web-smoke/`. A page that
stops answering (a hung main thread or GPU) fails after 20 seconds with
Chrome's last log lines, and the run moves on. It needs Chrome and Node 22+.

## Size

`scripts/build-web.sh` builds with the `web` Cargo profile (one codegen unit,
`opt-level = "s"`) and runs `wasm-opt -O3` when binaryen is installed: the
engine is 7.3 MB of wasm, 2.8 MB gzipped (3.7 MB before). Size-tuned code costs
about 7% more CPU per frame in a physics-heavy demo, under 1 ms a frame.

## What differs from the desktop

- **Files** come from memory (`naive_core::files`), installed by the page
  before the game starts; there is no disk and no hot reload.
- **Shaders** must be WGSL. Built-in pipelines need nothing; a game with its
  own Slang shaders needs the `.slang.wgsl` files `naive build` writes.
- **glTF** must be GLB or use data URIs; external `.bin` and image files are
  not loaded yet.
- **Canvas size** comes from the page: give `#naive-canvas` a CSS size and
  the engine renders at that size (in device pixels) and follows it when the
  page resizes it.
- **The frame loop** waits for the browser's animation frames instead of
  polling, so a game uses the main thread only while it works on a frame
  (under 1 ms a frame for the demos), not all of it.
- **Audio** starts on the player's first key press, click or touch
  (`web/audio-unlock.js`), as browsers require.
- **No command socket**, so MCP tools, `naive test` and `dev.log` upload stay
  native.
- **Mouse look** follows the mouse even when the browser refuses pointer
  lock. Not yet checked where it is granted: when Esc releases the lock, the
  engine may not see the key, keep the cursor hidden and not lock again.

## Browser support

Needs WebGPU: Chrome and Edge 113+, Safari 26+, Firefox where WebGPU is on.
The page says so when `navigator.gpu` is missing.
