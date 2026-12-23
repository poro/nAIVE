# Development and release checks

Install Git LFS and materialize assets before building. The default native build
requires the pinned Slang SDK described in the README. Rust is pinned in CI so
Clippy changes do not introduce unrelated failures.

```sh
cargo fmt --all -- --check
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s scripts/agent-benchmark -p 'test_*.py' -v
cargo test --workspace --exclude naive-web --locked
cargo clippy --workspace --exclude naive-web --all-targets --locked -- -D warnings
cargo test --workspace --exclude naive-web --no-default-features --locked
cargo clippy --workspace --exclude naive-web --all-targets --no-default-features --locked -- -D warnings
(cd project && cargo run --locked -p naive-runtime --bin naive -- test)
cargo install cargo-audit --version 0.23.0 --locked
cargo audit
python3 scripts/release-smoke.py
```

Windows uses the same Cargo commands from PowerShell. Put the Slang SDK `bin` directory on `PATH` first so `slang.dll` loads (`$env:PATH = "$(Resolve-Path vendor)\bin;$env:PATH"`). CI runs `windows-latest` for unit tests, scene tests and Clippy. The Python release smoke test still talks to a Unix domain socket and is the Linux/macOS path; on Windows, exercise the named pipe with `naive edit --socket \\.\pipe\naive-runtime` and `naive_mcp.exe`.

The release smoke test builds optimized binaries without Slang, creates and bundles a fixture
project, launches the packaged runtime, loads a scene, drives the real command
socket, captures a PNG, and runs Lua tests. It also saves and reloads gameplay
components, initializes Lua and MCP spawns, checks collider and listener cleanup,
and transitions scenes through an `on_destroy` hook that edits its entity.
Linux CI uses Xvfb and Mesa software
Vulkan so this path is exercised without a physical display. Failed runs must
fail CI rather than silently skip rendering. This proves the built-in WGSL
distribution works independently of the source checkout and SDK. Bundles ship
`naive-player` rather than the `naive` binary that built them; the smoke test
checks that it links no Slang library and starts it from another directory with
no subcommand, so it must find the game packaged beside it. Use `--slang` to
build the `naive` CLI with Slang as an additional run, or `--no-build` to
exercise already-built release binaries.

`naive-player` is the `naive` program built without the `slang` feature. Build
it on its own (`cargo build --release -p naive-player`): cargo unifies features
across packages built together, so building it in the same invocation as
`naive-runtime`'s default features would link Slang into it. For that reason it
is not a default workspace member. `naive build` inspects every packaged
pipeline YAML, including the configured default pipeline outside `pipelines/`.
Each referenced project shader is required, wherever it lives inside the
project. With Slang, `.slang` entry points compile to `<name>.slang.wgsl`;
without Slang, that precompiled artifact must already exist. Direct `.wgsl`
references and artifact-only projects are also supported. Compilation errors,
invalid artifacts, and missing entry points fail the build before replacing an
existing bundle. Import-only modules compile as dependencies of referenced
entry points; they are not guessed from compiler error messages.

Pipelines select engine shaders explicitly with `shader: builtin:gbuffer`,
`builtin:shadow`, `builtin:gaussian_splat`, `builtin:deferred_light`,
`builtin:bloom`, `builtin:tonemap`, or `builtin:fxaa`. New projects and the demo
write `version: 2` and use these declarations, and can be bundled without the
SDK. In a version 2 pipeline every other reference is a project shader that
must exist and compile; a familiar pass name never lets a missing or failed
custom shader fall back to engine WGSL.

A splat pass with `builtin:gaussian_splat` draws in compute: when the sort runs
it also bins the splats into 16-pixel screen tiles, and every frame each tile
blends its pixels front to back (`crates/naive-client/src/splat/raster.rs`).
Write `raster: quads` on the pass to draw a quad per splat instead; a project's
own splat shader always draws quads. The (tile, splat) pair buffers start with
room for 3 pairs per splat of the cloud; a view that needs more, as when big
splats fill it, draws the quads for a frame or two while the next sort makes
room. A pass whose targets are not the viewport's size draws quads.

Pipelines written up to 0.1.22 say `version: 1`, and keep their 0.1.22
meaning: rasterize and shadow passes use `builtin:gbuffer` and
`builtin:shadow` whatever file they name (0.1.22 never read those files), and
a fullscreen or splat pass whose shader file does not exist uses the engine
shader its name matches (`splat`, `light`, `bloom`, `tonemap`, `fxaa`). A
version 1 shader file that does exist is used and must compile. The engine and
`naive build` log each pass they map; to make the mapping explicit, write the
logged `builtin:` references and `version: 2`. Mesh shaders must use the
engine's instanced storage-buffer layout; `builtin:gbuffer` and
`builtin:shadow` provide that layout. Built-in fullscreen shaders select their
binding layout independently of the pass name. Custom fullscreen passes retain
the existing name convention: `tonemap`, `fxaa`, or `bloom` in the pass name
selects that layout; other names select the lighting layout.

The release smoke fixture ends with a custom pass outside `shaders/` and checks
its cyan/magenta pixel markers in the relocated Slang-free player. `--slang`
removes its checked-in artifact to prove fresh compilation. Release publishing
also waits for tests and launches a relocated copy of the final macOS demo app,
checking that its packaged deferred pipeline loads and renders.

The Slang-free job deliberately installs no SDK. It tests built-in WGSL and
headless simulation; it does not validate runtime Slang compilation. The web
crate is checked separately for `wasm32-unknown-unknown`.

Dependency auditing also runs weekly to catch newly disclosed advisories.
Upgrade affected dependencies rather than adding broad advisory exclusions.
Unmaintained transitive dependencies may still produce warnings; track these
separately from exploitable vulnerabilities.

Editor commands are implemented in `naive-client/src/engine/commands.rs`.
The shared command types and MCP tool schemas live in `naive-core/src/command.rs`.
Lua APIs are grouped under `scripting/`; GPU swarm setup, flow-field solving,
CPU reference simulation and shader code live under `swarm/`.

Trimesh collider cooking uses a cache per physics world, with least recently
used entries evicted above 64 entries or 8 MiB of input geometry key bytes.
This byte limit covers stored vertex/index keys, not the total cooked-shape heap.
Keys match the exact vertex and triangle index contents after mesh scale is
applied; changes to the resulting scaled geometry cause a new cook. The first
cook retains VHACD resolution 256 and concavity 0.002. Run
`cargo run --release --locked -p naive-sim --example collider_cooking -- 64`
for a reproducible cold add followed by warm adds of the same procedural cube.
The optional count is 1–10000 (default 64). The example prints cold time, warm
median/max and cache statistics: unchanged geometry should show one cook and
one hit per warm add. Timings have no pass/fail threshold.

`naive test --timeout-seconds 30` and MCP `run_tests` use the same supervised
subprocess. The whole suite, including discovery, has a hard deadline (default
30 seconds, configurable from 1 to 300). The worker is killed and reaped on
timeout or normal engine shutdown. Its console output is limited to 1 MiB and
its structured result to 4 MiB. The editor admits one suite at a time and keeps
processing commands; `editor_status.tests_running` reports admission state.
The socket and MCP bridge wait for the selected deadline plus five seconds,
and the bridge continues answering other requests while a suite runs.

Discovery and each test's source/body also have cumulative limits of 50 million
Lua instructions, 256 MiB of Lua memory and 30 seconds of wall time. Rust frame
waits check the same deadline. Tests use restricted libraries; filesystem and
process access, coroutines, debug hooks, runtime code generation and Lua
finalizers are unavailable. Catching an exhausted budget cannot produce a pass.

Undo snapshots are committed after a command completes or enters code that may
mutate the scene. A failed Lua command can therefore still be undone. Definite
no-op failures preserve existing history, including at the 32-step limit, and
an unsuccessful undo keeps its entry for a retry. Restoration remains a scene
snapshot: scripts restart and Lua variables/velocities are not restored.

Scene saves retain resolved entity definitions, including script paths, physics,
gameplay components, camera modes, mesh flags and unknown authored components.
Snapshots overlay supported live edits and write through a temporary file before
replacing the destination. They are scene-authoring snapshots: Lua state,
velocities and simulation progress are not savegame data. Saving fails explicitly
for transient projectiles, visibility/material overrides, generated meshes or
runtime texture changes that the scene schema cannot represent.

Entity creation uses the scene constructors, then initializes pending scripts
after ECS borrows have ended. Destruction calls `on_destroy` while the entity is
still accessible, then removes physics, scripts and entity-owned event listeners.
Script reloads keep the last working environment and state if loading or
`on_reload` fails. State nested beyond 256 tables rejects the reload safely.
When a replacement registers event listeners, they replace that entity's old
listeners. If it registers none, subscriptions created by `init` remain active
and share the current `self` table; `init` is not replayed. Those retained
callbacks keep their previous code and captured locals until explicitly replaced
from `on_reload`. These lifecycle paths are shared by native and headless code.

Project paths reject absolute paths, parent traversal and symlinks escaping the
project. The command socket is local developer control: access is limited to
the engine's user. Use a private directory and an explicit `--socket` for
concurrent instances. Processes running as the same user remain trusted.

An existing socket path is replaced only when it is a socket owned by the same
user that refuses connections, which is what a crashed or killed engine leaves.
A live engine, another user's socket, a symlink or any other file is never
touched. The server limits connections to 16, queued commands to 64 and
requests to 1 MiB; waits for responses and client input have timeouts. A game
started from a bundle opens no socket unless `--socket` is given.

glTF external resources currently require plain relative URIs; schemes and
percent-encoded paths are rejected. Packaging refuses symlinks in content and
output directories and requires a safe ASCII project name. Project confinement
assumes an untrusted process is not simultaneously modifying the project tree.

## Shipping a macOS app

`naive build` produces `dist/<name>.app`, signed ad hoc so it runs on the Mac
that built it. Gatekeeper blocks ad-hoc-signed apps downloaded from the
internet, so an app for other people must be signed with a Developer ID
Application certificate (Apple Developer Program) and notarized:

```sh
codesign --force --options runtime --timestamp \
  --sign "Developer ID Application: <Name> (<TEAMID>)" dist/<name>.app
ditto -c -k --keepParent dist/<name>.app <name>.zip
xcrun notarytool submit <name>.zip --apple-id <id> --team-id <TEAMID> \
  --password <app-specific-password> --wait
xcrun stapler staple dist/<name>.app
```

Zip the stapled app again for distribution. The release workflow runs these
steps when the signing secrets are configured.

## Homebrew tap deploy key

After publishing a release, the release workflow's `homebrew` job points
`Formula/naive.rb` in `poro/homebrew-tap` at it and pushes the change
(`scripts/update-homebrew-tap.sh`). The workflow token cannot push to another
repository, so the job uses a deploy key that can write to the tap and nothing
else. Set it up once:

```sh
ssh-keygen -t ed25519 -N "" -C "nAIVE release workflow" -f tap-key
gh repo deploy-key add tap-key.pub --repo poro/homebrew-tap --allow-write \
  --title "nAIVE release workflow"
gh secret set HOMEBREW_TAP_DEPLOY_KEY --repo poro/nAIVE < tap-key
rm tap-key tap-key.pub
```

Without the `HOMEBREW_TAP_DEPLOY_KEY` secret the job only warns, and the tap
stays on the previous release until someone runs
`scripts/update-homebrew-tap.sh X.Y.Z <tap checkout> --push`.
