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

Not done yet: external glTF buffers and images, and a size pass (the engine
is 12.5 MB, 3.7 MB gzipped, before `wasm-opt`).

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

The `web/` directory is fully static. Any host works:

- GitHub Pages (publish `web/` from a build action)
- Cloudflare Pages
- Vercel static deployment
- The existing naive.dev origin (drop `web/` at `/play/`)

WebGPU requires HTTPS in production. Cross-origin isolation (`COOP: same-origin`, `COEP: require-corp`) is **not** required for WebGPU itself but is needed if/when we add `SharedArrayBuffer`-based threading.

## Risks

| Risk                                 | Mitigation                                       |
|--------------------------------------|--------------------------------------------------|
| WebGPU browser coverage              | Detect + show fallback message (v0 already does) |
| Slang at wasm runtime                | Pre-bake WGSL; defer slang-in-browser            |
| wasm binary size                     | wasm-opt -O3, gzip; demos load on demand         |
| Lua via mlua on wasm                 | Works: `spikes/lua-wasm` runs the sandbox in Chrome, Firefox and Safari |
| Cross-platform shader behavior       | CI runs both native + wasm demo render tests     |
