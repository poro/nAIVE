# Spike: nAIVE's Lua in the browser

**Question.** Can nAIVE's sandboxed Lua (mlua over C Lua 5.4) run on
`wasm32-unknown-unknown`? That's the only WebAssembly target wgpu's WebGPU
backend supports, and the one wasm-bindgen needs. Without the change below,
`cargo check -p naive-sim --features scripting --target wasm32-unknown-unknown`
fails in `mlua-sys` with "don't know how to build Lua for
wasm32-unknown-unknown". mlua only supports the browser through Emscripten,
which wgpu's WebGPU backend can't use.

**Answer: yes.** The sandbox runs in Chrome, Firefox and Safari. All 16 checks
give exactly the same output as native, including Lua errors raised through
Rust callbacks and both script limits.

## What it took

- **Lua for the browser target.** `third_party/lua-src` is lua-src 551.0.2
  (the crate mlua-sys builds Lua with), trimmed to Lua 5.4.9, with one added
  target. It compiles Lua with clang against wasi-libc's headers and links
  wasi-libc's `libc.a` and `libsetjmp.a`. Lua's errors (setjmp/longjmp)
  become WebAssembly exceptions (the exnref encoding). `l_signalT` is a plain
  `int`, since WebAssembly has no signals. The root `Cargo.toml` swaps it in
  with `[patch.crates-io]`; native builds compile exactly as before.
- **No system imports.** wasi-libc expects a WASI host for files, clocks and
  the environment. `third_party/lua-src/wasm/wasi_stubs.c` defines those calls
  inside the module: file calls fail, the environment is empty and the clock
  reads zero (Lua only uses it to seed string hashing). The sandbox loads no
  `io`, `os` or `package` library, so scripts can't reach any of them. The
  module imports nothing but wasm-bindgen's own glue.
- **A clock that works in browsers.** `std::time::Instant::now()` panics on
  `wasm32-unknown-unknown`. `naive-sim` now uses `web_time::Instant`, which is
  `std::time::Instant` on native targets. `web-time` was already in the
  lockfile through winit.

## The checks

`src/lib.rs` runs 16 Lua snippets, each on a fresh `ScriptRuntime` (the same
sandbox, CPU hook and memory cap games get), and records each result or error
message. `run.sh` runs them natively and in Node and diffs the outputs.
`index.html` runs them in a browser and compares them with the native results.

They cover arithmetic; number formatting and parsing (`%.14g`, `%q` hex
floats, `tonumber` on hex floats); `pcall`; an uncaught error; and errors
raised by the Rust pattern library. They also cover a Lua error thrown inside a
Lua function that a Rust callback (`string.gsub`) called; an error in a
`table.sort` comparator; patterns; utf8; loading text chunks and refusing
binary chunks; the CPU limit, with and without `pcall` around it; and the
256 MB memory limit.

| Where | Result |
|---|---|
| Node 26.13 | 16/16 match native |
| Chrome 156 (the Claude app's browser pane) | 16/16 |
| Chrome 158, headless | 16/16 |
| Firefox 150, headless, driven over WebDriver BiDi | 16/16 |
| Safari 27.2 (reported through the server log) | 16/16 |

## Speed and size

These are single runs on an M4 Max with nothing else running:

| Check | Native | Node | Chrome 156 | Safari 27.2 |
|---|---|---|---|---|
| `fib(27)`, recursive | 18.9 ms | 29.2 ms | 28.5 ms | 27 ms |
| Spin until the 50M-instruction CPU limit | 105.6 ms | 268.8 ms | 256.1 ms | 287 ms |
| Allocate until the 256 MB memory limit | 399.5 ms | 824.6 ms | 675.1 ms | not reported |

Lua runs 1.4 to 2.7 times slower than native. The instruction limit counts
the same instructions everywhere, so scripts get the same amount of work per
call. Each call still has a 4-second wall-clock limit, so a script running near
the instruction limit has less time headroom in a browser.

The browser module is 710 KB, 257 KB gzipped or 209 KB with brotli, before
`wasm-opt`. That covers C Lua, the parts of wasi-libc it uses and nAIVE's
scripting layer.

## Not covered

- **naive-sim's own tests.** They weren't run on wasm, because they read
  project files from disk. That waits for the virtual file system (phase 1).
- **The engine API.** `entity`, `physics`, `events` and the rest need the
  world, which needs project files.
- **Rust panics in callbacks.** Natively mlua turns these into Lua errors. On
  `wasm32-unknown-unknown`, panics abort, so a panic in a callback stops the
  whole module. Panics are bugs either way, but in the browser they take the
  game down.
- **Older browsers.** Exceptions use the newer exnref encoding, and a browser
  that only has the legacy encoding won't load the module. Every browser above
  loaded it; older ones weren't tried.
- **CI.** There's no CI job yet. The runner needs clang with the WebAssembly
  exception flags and a wasi-libc sysroot; phase 1 adds the job.
- **Upstream.** The patch belongs upstream in lua-src (mlua-rs/lua-src-rs);
  once it's there, `third_party/lua-src` can go.

## Run it

```sh
brew install llvm wasi-libc
cargo install wasm-bindgen-cli --version 0.2.130 --locked
rustup target add wasm32-unknown-unknown
spikes/lua-wasm/run.sh
python3 -m http.server -d spikes/lua-wasm 8000   # then open http://localhost:8000/
```

This crate keeps its own workspace and lockfile, so the main build and CI
don't need a WebAssembly C toolchain.
