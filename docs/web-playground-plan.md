# Web Playground — Roadmap

Goal: collapse "first taste" friction for nAIVE from *install Rust + slang SDK + clone repo* down to *open a URL*.

## v0 — Proof of life (DONE)

- `crates/naive-web` cdylib that compiles to `wasm32-unknown-unknown`.
- `web/` static frontend: canvas + tiny JS loader.
- `scripts/build-web.sh` wraps `wasm-pack`.
- Renders a clear color via WebGPU. No naive-client coupling yet.

Validates: toolchain (cargo → wasm-pack → ESM → WebGPU init → canvas draw).

Run locally:

```bash
cargo install wasm-pack    # one-time
./scripts/build-web.sh
python3 -m http.server -d web 8000
# open http://localhost:8000/
```

## v1 — The engine in the browser (DONE)

`naive-web` now runs the real engine (`naive-client`, no Slang) on WebGPU.
`scripts/build-web.sh games/peg-orchard` builds it and stages the game; Peg
Orchard loads, renders and plays in Chrome, with Lua, physics, input and audio.

What it took:

| Area | Browser build |
|------|---------------|
| Lua (mlua) | Patched `third_party/lua-src` builds C Lua against wasi-libc (`spikes/lua-wasm`) |
| Files | `naive_core::files`: the page installs the game's files in memory; every loader reads through it |
| Project paths | Resolved lexically in memory (no symlinks to follow) |
| GPU start | `init_gpu` runs on `spawn_local`; the engine finishes when it's ready |
| Window | The page's `<canvas id="naive-canvas">`, or a new one |
| Surface | Canvases have no sRGB format: the engine renders through an sRGB view |
| Shaders | Built-in G-buffer, forward and FXAA shaders fixed for WGSL uniformity rules, which browsers enforce and naga doesn't |
| Clock | `web_time::Instant` |
| Audio | kira on Web Audio; `web/audio-unlock.js` resumes it on the first input |
| notify, tokio, ureq, libc, chrono | Native only: no hot reload, command socket, dev-log upload or remote beautify |

Not done yet: external glTF buffers and images.

## v1.5 — `naive build --target web` (DONE)

`naive build --target web` writes `dist/<name>-web/`: the page, the web
player and the game's content with `game/files.json`. It copies the player
from `NAIVE_WEB_PLAYER`, Homebrew's `share/naive/web`, `naive-web-player/`
beside the binary, or the source checkout's `web/`, and warns when the
player's version differs from `naive`'s. Each release builds the player once
(`web-player` job in `release.yml`) and attaches
`naive-web-player-X.Y.Z.tar.gz`; the Homebrew formula installs it.

## v1.6 — Every game and demo (DONE)

All ten games in `games/` and the 19 `naive demo` demos run in Chrome and
render like the desktop; the games take their keys and mouse. One built-in
shader needed a fix: the deferred lighting + splat composite pass ended in
`discard` with no `return`, which Chrome rejects (missing return at end of
function) and naga accepts. `built_in_shaders_return_on_every_path` now holds
every built-in WGSL shader to that rule natively, and `scripts/web-smoke.sh`
plays every game and demo in headless Chrome and fails on any GPU error,
panic or warning.

Known gaps: pointer lock is untested where the browser grants it (after Esc
releases it, the engine may keep the cursor hidden and not lock again); the
smoke test runs locally, since CI runners have no GPU.

## v1.7 — naive.dev/play (DONE)

Every game plays at `naive.dev/play/<game>/`, and `naive.dev/play/` lists
them. A Cloudflare Worker with static assets serves the routes `naive.dev/play`
and `naive.dev/play/*` (`web/play/wrangler.jsonc`, `assets.base_path = "/play"`);
the rest of naive.dev comes from `site/` as before. All games share one copy
of the web player, so a browser downloads the engine once: 12.5 MB of wasm,
3.5 MB over the wire with Cloudflare's brotli. `scripts/build-play-site.sh`
assembles it (the game list is built from the cards in `site/games.html`,
each game page from `web/play/game.html`), and `scripts/deploy-play-site.sh`
builds and deploys it. Each game's post on naive.dev links to its player.

Deploys run from a machine with wrangler signed in; deploying from CI would
need a Cloudflare API token as a repository secret.

## v1.8 — Browser CI and size (DONE)

- CI's Browser job (macOS: its GPU gives headless Chrome a real WebGPU
  adapter; Linux runners only get SwiftShader) builds the engine for the web,
  checks its gzipped size against `WEB_WASM_GZIP_BUDGET`, and plays every
  game and demo with `scripts/web-smoke.sh`.
- Size: the `web` Cargo profile (one codegen unit, `opt-level = "s"`) plus
  `wasm-opt -O3` take the engine from 12.5 MB (3.70 MB gzipped) to 7.3 MB
  (2.78 MB gzipped). Lua's errors, `pcall` and the script CPU limit still work
  after wasm-opt.
- The page's event loop waits for animation frames instead of polling, which
  kept a CPU core busy between frames: 15.9 ms of main-thread work per frame
  fell to 0.6-0.8 ms.

## v2 — Demo browser in the browser

- Bake the 19 embedded demo YAML + Lua scripts (already `include_str!`'d) into wasm.
- Pre-compile each demo's shaders to WGSL via host `build.rs` (runs slang on the dev machine, emits `OUT_DIR/wgsl/*.wgsl`, `include_str!`'d into the wasm).
- URL routes: `/demo/<slug>` deep-links to a specific demo.
- "View source" panel showing YAML + Lua for the active demo.

## v3 — Live YAML editor

- Monaco editor pinned to the active scene's YAML.
- Edit → debounce → recompile scene → hot-swap without reload.
- Lua console with output stream.

## v4 — MCP bridge

- Optional WebSocket relay so a remote Claude/GPT agent can drive the in-browser engine via the existing MCP JSON-RPC interface.
- Same protocol as the native `naive_mcp` Unix-socket server, transport swapped to WS.

## Hosting

The `web/` directory and every `naive build --target web` export are fully
static, so any host works. naive.dev/play is a Cloudflare Worker with static
assets (see v1.7).

WebGPU requires HTTPS in production. Cross-origin isolation (`COOP: same-origin`, `COEP: require-corp`) is **not** required for WebGPU itself but is needed if/when we add `SharedArrayBuffer`-based threading.

## Risks

| Risk                                 | Mitigation                                       |
|--------------------------------------|--------------------------------------------------|
| WebGPU browser coverage              | Detect + show fallback message (v0 already does) |
| Slang at wasm runtime                | Pre-bake WGSL; defer slang-in-browser            |
| wasm binary size                     | wasm-opt -O3, gzip; demos load on demand         |
| Lua via mlua on wasm                 | Works: `spikes/lua-wasm` runs the sandbox in Chrome, Firefox and Safari |
| Cross-platform shader behavior       | CI runs both native + wasm demo render tests     |
