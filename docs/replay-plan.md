# Input recording and deterministic replay: plan

Status: approved by Mark on 2026-12-16 with the four recommended decisions. Being built in the three pull requests listed at the end; `docs/determinism.md` documents what has landed.

## Goal

An agent can reproduce a bug that shows up minutes into a game, change code,
and replay the same inputs to check the fix. Concretely:

- record a run's inputs to a file, from `naive run`, from the editor over the
  command socket, or from a headless test;
- replay the file headless (fast, in a subprocess, from MCP or a Lua test) or
  in the window, stop at frame N and `capture_frame` there;
- ask, for any frame, which bindings fired, which actions they produced and
  who read them, so "I pressed jump and nothing happened" has an answer;
- know what is and isn't deterministic, from the docs and from a replay that
  says where it diverged.

The promise is **same build + same start state + same inputs = same result,
on one machine**. Cross-platform float determinism (macOS vs Linux, native vs
browser, arm64 vs x86_64) is out of scope and the docs will say so.

## What I measured

A probe (`crates/naive-sim/tests/determinism_probe.rs`, not for merge) runs a
game headless through `TestRunner` with scripted input built from the game's
`input/bindings.yaml`: every bound key pressed in turn and held for 1–41
frames, left clicks every 1.5 s, mouse motion every third frame, the cursor
sweeping the window. After every frame it hashes the world: every registered
entity's transform (sorted by id), every Rapier body's pose and velocity, and
the Lua `game` table (deep, keys sorted). Each game ran 3,600 frames (60 s)
twice in one process and in two separate processes, once at a fixed 1/60 s
and once with a frame time that wobbles like the window's.

| Game | Fixed dt | Variable dt | Distinct states (transforms / bodies / Lua) |
|------|----------|-------------|---------------------------------------------|
| peg-orchard | identical | identical | 3,367 / 2,581 / 26 |
| lamplighter | identical | identical | 3,600 / 3,488 / 3,600 |
| pill-bug-siege | identical | identical | 3,600 / 3,544 / 1,364 |
| moth-light | identical | identical | 3,600 / 1 / 3,600 |
| deep-lens | identical | identical | 3,600 / 1 / 489 |
| chime-pond | identical | identical | 3,600 / 1 / 3,600 |
| lantern-lanes | identical | identical | 795 / 1 / 584 |
| thermal-glider | identical | identical | 3,600 / 1 / 494 |
| clockmaker | identical | identical | 3,600 / 2,991 / 3,458 |
| quarry-blast | identical | identical | 3,600 / 3,416 / 460 |

("identical" = every per-frame hash equal, in-process and across processes.
The distinct-state counts show the input really moved things; a "1" means the
game has no dynamic bodies.)

So **the headless simulation of all ten games is already deterministic** for
a given input and frame-time sequence. Rapier needs no `enhanced-determinism`
for this (that feature buys cross-platform results and costs SIMD speed).
Rust `HashMap` iteration order does not leak into the simulation: the only
sim-path loop over a map (`PhysicsWorld::sync_to_ecs`) writes each body's
own transform, so its order cannot matter.

The ten games are deterministic partly by luck. A second probe (a one-script
project that builds tables and calls `math.random` in `init`) shows three Lua
sources of divergence the games happen not to hit:

| Source | Two VMs in one process | Two processes |
|--------|------------------------|---------------|
| `pairs()` over string keys | different order | different order |
| `math.random` | different numbers | different numbers |
| `pairs()` over table / function keys | different order | different order |

Causes, from the vendored Lua 5.4.9 (`third_party/lua-src`):

- `lstate.c` seeds the string hash from `time(NULL)` and the addresses of the
  state, a local and `lua_newstate` (ASLR), so string keys land in different
  hash slots every run and `pairs()` visits them in a different order.
- `lmathlib.c` seeds `math.random` from `time(NULL)` and the state's address;
  the sandbox exposes `math.random` and `math.randomseed`.
- `ltable.c` hashes tables, closures and userdata as keys by their heap
  address.

21 of the demo scripts in `project/logic/` call `math.random`.

### Sources of divergence in the windowed engine (by reading the code)

The engine runs the same schedule (`sim/frame.rs`), but it feeds it
differently. Each of these makes two windowed runs differ, and is why games
played over the socket behave differently from headless (issue #102):

1. **Frame time is wall-clock** (`Engine::update_frame_timing`, capped at
   0.1 s). Scripts' `update(dt)`, the character controller, tweens,
   particles, projectile ages, animations and the event bus all integrate the
   frame's `dt`; physics runs in fixed 1/120 s steps from an accumulator fed
   by it. Same inputs at different frame times give different results.
2. **Input lands at frame boundaries set by timing.** Window events arrive
   between frames; socket `inject_input` key presses are queued and applied
   at the end of the *next* frame, injected mouse motion in the current one.
   Which frame sees an input depends on when it arrived.
3. **Start state.** A run started mid-session inherits the Lua VM's globals,
   the event log, the particle and camera-shake seeds, pool ids and the swarm
   spawn sequence from what ran before.
4. **Viewport size** feeds `screen_to_ray`, `world_to_screen` and
   `ui.screen_width` (mouse aim in pill-bug-siege, chime-pond). Headless uses
   a default size; the window uses its own and can be resized.
5. **Cursor capture and editor mode** gate the player controller and raw
   mouse motion (`update_cursor_capture`, `player_control_allowed`).
6. **GPU swarms** report kills and hits through asynchronous readbacks that
   land a variable number of frames later, and their neighbour sums may
   depend on GPU thread order. The headless runner uses the CPU reference
   simulation instead.
7. **Editor commands** that change the world (`run_lua`, `emit_event`,
   `spawn_entity`, `modify_entity`, `destroy_entity`, `undo`) are not input.
8. **Hot reload** (`poll_changes`) can swap scripts mid-run.
9. **Wall-clock CPU limits**: a script stopped for running too long stops at
   a time that varies. This only matters for scripts that are already failing.

## Design

### The unit of recording is a frame, with its `dt`

Inputs are read per frame: `update(dt)` and the player controller run once
per frame, and every `fixed_update` within a frame sees that frame's input.
So a recording stores, per frame (one pass of `FRAME_PHASES`), the frame's
`dt` and its input. Replaying the same `dt` sequence reproduces the fixed
physics steps exactly (the accumulator sees the same numbers), so "step N" in
every tool below means frame N, and the docs say how many physics steps a
frame holds. Recording the window's real `dt` keeps play feeling normal while
recording; forcing a fixed `dt` in the window would put the game in slow
motion whenever a frame runs long.

### What a frame record holds

What the simulation can observe of input, captured at the `Input` phase after
every source (window, socket, test injection) has had its say:

- keys and mouse buttons that went down and up this frame, and the held set
  when it differs from what those imply (a tap inside one frame);
- mouse delta, scroll delta, cursor position (when it moved), cursor
  captured (when it changed);
- whether the player controller was allowed (false in editor mode);
- the viewport size, when it changed;
- `run_lua` code and `emit_event` payloads the editor applied before this
  frame, so agent-driven sessions replay too;
- a state hash of the world after the frame (below).

Replay writes the recorded input straight into `InputState` at the `Input`
phase and runs the frame with the recorded `dt`, so live window events and
socket input cannot leak in. `spawn_entity`, `modify_entity`,
`destroy_entity` and `undo` during a recording are recorded as markers; a
replay stops there with a message saying the run can't be reproduced past
that frame (v1; they could be recorded later).

### File format

JSON Lines (`*.nrec`), written under the project's `recordings/`: readable
by agents, diffable, and small (about 20 bytes per quiet frame, so roughly
0.7 MB for five minutes at 120 fps). Line 1 is a header:

```json
{"format":"naive-recording","version":1,"engine":"0.1.28","build":"<git sha>","target":"aarch64-apple-darwin","project":"Peg Orchard","scene":"scenes/main.yaml","seed":1234,"viewport":[1280,720],"bindings":"<hash>","editor":false}
```

then one line per frame, empty fields left out:

```json
{"f":812,"dt":0.0083,"down":["Space"],"mouse":[3,-1],"h":"9b0439248467951b"}
```

### Fresh start

Every recording and every replay starts from a fresh start of its scene: a
new Lua VM (seeded, below), event bus, physics world, particles, camera
shake, tweens, pools, swarms and entity command queue: what `naive run` has
at its first frame. `naive run --record` records from the first frame;
the `record start` command restarts the current scene fresh and records from
there. The header names the scene, the Lua seed, the viewport and a hash of
the bindings, so a replay can say when the project changed under it.

### State hash and divergence reports

`naive-sim` gets one `state_hash` that both hosts use: transforms (sorted by
entity id), Rapier bodies (pose, linear and angular velocity), the Lua
`game` table and each script's `self` (deep, sorted keys, bounded), this
frame's events, and CPU swarm counts. It returns the parts separately, so a
replay can report not just "diverged at frame 812" but "at frame 812,
`seed_3`'s transform differs; Lua `game.score` 450 vs 300". Stored hashes
are compared only when the header's build and target match the replaying
engine; otherwise the replay says so and checks only that it runs.

### Determinism fixes

1. **Lua string hash seed**: define `luai_makeseed(L)` as a constant in the
   `third_party/lua-src` build (one `config.define`). `pairs()` over string
   keys then visits them in the same order every run with the same history.
2. **`math.random`**: seed it from a per-run seed when the VM is created
   (`ScriptRuntime::seed_random`), and make `math.randomseed()` with no
   argument draw from that seed instead of the clock. `naive run` keeps a
   fresh seed each run so games still vary; the recording stores it and the
   replay reuses it. The headless test runner uses seed 0, so tests that use
   randomness become repeatable.
3. **Table and function keys** (decision 1 below): give every Lua object a
   sequence number at creation and hash table keys by it instead of by
   address; about 15 lines in `lobject.h`, `lstate.c/h`, `lgc.c` and
   `ltable.c` of the vendored Lua. Objects are created in the same order on
   every replay, so the numbers match. Light userdata and light C functions
   still hash by address; nAIVE's API hands scripts neither.
4. **Event payloads** reach Lua by iterating a Rust `HashMap`, so insertion
   order varies, and with it `pairs(e.data)` order when keys collide. Insert
   them in sorted key order.
5. **Windowed engine**: recording captures items 1, 2, 4 and 5 of the list
   above; replay feeds them back and turns hot reload off. Fresh start fixes
   3. Editor commands are item 7. GPU swarms (6) are decision 3.

Not changed: the character controller and scripts keep integrating the frame
`dt`. With the `dt` sequence recorded this is reproducible; moving the
controller into fixed steps would make it frame-rate independent, which is a
gameplay change, not a replay requirement.

### Replay hosts

- **Headless**: `naive replay <file> [--to N] [--trace] [--json]` runs the
  recording in `TestRunner` and reports frames run, the first divergence,
  script errors and the final state summary. MCP runs it in the supervised
  subprocess `run_tests` already uses, so a long replay never blocks the
  editor and a hung game is killed at its deadline.
- **Window**: the `replay` command restarts the scene fresh, fast-forwards
  simulation-only frames (no rendering, so thousands of frames take well
  under a second for these games) to frame N, renders frame N, optionally
  captures it, and leaves the engine paused there so `query_entity`,
  `run_lua` and `capture_frame` look at that exact moment. `runtime_control
  step` then advances the replay one recorded frame at a time.
- **Lua tests**: `replay(path, {to = N})` in the test VM returns
  `{frames = ..., diverged_at = nil | N, errors = {...}}` and leaves the
  runner at frame N, so a test can assert on `get_game_value` afterwards.
  `record(path)` / `stop_recording()` let a test write a recording from its
  own scripted input.

### Commands and MCP tools

Added to `naive-core/src/command.rs` (so the socket and MCP share them):

| Tool | Arguments | Does |
|------|-----------|------|
| `naive_record` | `action`: start, stop or status; `path` | Start (fresh scene start) or stop recording in the running engine; status reports the frame count and file. |
| `naive_replay` | `path`; `to_frame`; `capture_at` (frames); `include_ui`; `headless` | Replay in the window (stop and pause at `to_frame`, PNGs at each `capture_at` frame) or headless in a subprocess. Reports the first divergence. |
| `naive_input_trace` | `frame` or `from`/`to`; `action` | The input trace below, for the live engine's recent frames or a replay's. |

`naive run --record <file>` and `naive run --replay <file>` cover the same
from the command line. Long replays get a longer response timeout than the
5 s default, as `run_tests` does.

### Input trace

While tracing (always on during replay, a rolling 10 s buffer live),
`InputState` logs every read of an action with who read it:

```json
{"frame":812,"raw":[{"key":"Space","down":true}],
 "actions":[{"action":"jump","from":"Space","state":"just_pressed"}],
 "reads":[
   {"by":"engine.player_controller","action":"jump","query":"just_pressed","result":true,
    "outcome":"ignored: not grounded"},
   {"by":"script logic/player.lua (player)","action":"jump","query":"just_pressed","result":true}],
 "gates":{"paused":false,"cursor_captured":true,"editor":false,"player_control":true}}
```

Readers are labelled `engine.*` (player controller, cursor capture, editor
camera, debug keys) or `script <file> (<entity>)`, from the entity the Lua
API is running for. The trace also lists keys that went down but are bound to
no action, and actions read that no key produced. That answers "I pressed
jump and nothing happened" as one of: the key isn't bound to `jump`; nothing
read `jump` that frame; the player controller didn't run (cursor not
captured, editor mode, paused); it ran and ignored the jump (not grounded);
or a script read it and did nothing.

nAIVE has no engine UI that takes input (its `ui` is draw-only), so today no
reader "eats" an input from another: every reader sees the same state. The
trace therefore reports who read what, and the engine gates that stopped a
reader from running, rather than a consumer (decision 2).

### Tests

- For each of the ten games, a Rust test records 60 s of the probe's
  scripted input headless, replays the recording, and requires identical
  per-frame state hashes; a second replay in a fresh VM must match too. This
  runs in `cargo test`, so CI checks it on macOS and Linux (each against
  itself; no hashes are compared across machines).
- The Lua probe above becomes a regression test: string-keyed `pairs()`,
  `math.random` and table-keyed `pairs()` give the same results in two VMs.
- Unit tests for the format (round trip, unknown fields, version check),
  for replay overriding live input, for divergence reports naming the part
  that differs, and for the trace's readers and gates.
- A Lua test per game (`tests/test_replay.lua`) replays a short recording
  committed in `games/<game>/recordings/` with the `replay()` helper and
  asserts it runs without divergence or errors.
- Engine: a native test records a few frames with variable `dt` and live
  window events, replays them through the window host and compares hashes
  (no GPU needed for the simulation-only path), plus the `#[ignore]`d GPU
  test style already used for capture, for "capture at frame N".

### Docs

`docs/determinism.md`: what is deterministic (same build, same machine, same
start, same inputs; headless and window alike), what is not (other machines
or targets, the browser, GPU swarms, light userdata keys, `tostring` of a
table, which prints an address, scripts stopped by the wall-clock limit,
editor edits other than `run_lua` and `emit_event`), and how to use
recording, replay and the trace. CLAUDE.md gets the new tools in its MCP
table and a line in Key Source Files for `naive-sim/src/replay.rs`.

## Where the code goes

| Piece | Place |
|-------|-------|
| Format, recorder, player, state hash, divergence report, trace | `crates/naive-sim/src/replay.rs` (+ `replay/` if it grows) |
| Hook at the `Input` phase for record/replay, `dt` override | `crates/naive-sim/src/sim/frame.rs` (shared by both hosts) |
| Read logging and reader labels | `crates/naive-sim/src/input.rs`, `scripting/input.rs` |
| Lua seed, `math.random` seeding, sorted payloads | `third_party/lua-src`, `scripting.rs`, `sim.rs` |
| Headless replay, `replay()`/`record()` test helpers | `test_runner.rs` |
| Fresh restart, window replay, capture at N | `naive-client/src/engine/` (new `replay.rs`) |
| Commands and tool schemas | `naive-core/src/command.rs`, `naive-client/src/engine/commands.rs` |
| CLI flags and `naive replay` | `naive-client/src/cli.rs`, `naive-runtime` |

## Pull requests

Each gets `/code-review` (each is over 500 lines), Auto-fix and auto-merge.

1. **Deterministic simulation and headless replay** (naive-sim, lua-src):
   the four determinism fixes, `replay.rs` (format, recorder, player, state
   hash, divergence), the `Input`-phase hook, `naive replay`, the Lua
   `replay()`/`record()` helpers, the ten-game replay tests, the Lua
   regression test and `docs/determinism.md`. About 1,200 lines.
2. **Recording and replay in the engine, over the socket and MCP**: fresh
   restart, recording `dt`/viewport/gates/editor commands, window replay with
   fast-forward, pause and capture at frame N, `naive_record` and
   `naive_replay`, `naive run --record/--replay`. About 900 lines.
3. **Input trace**: read logging, reader labels, engine gates,
   `naive_input_trace`, the trace in `naive replay --trace` and the test
   helper `input_trace(frame)`. About 600 lines.

## Decisions for Mark

1. **Table-keyed `pairs()`**: patch the vendored Lua so table keys hash by a
   creation number (recommended; ~15 lines of C, a few bytes per Lua
   object, makes the promise hold for ordinary scripts), or leave it and
   document "don't depend on `pairs()` order over table keys".
2. **Input consumption**: v1 reports readers and engine gates only
   (recommended). Alternative: add `input.consume(action)` so a Lua menu can
   take an action from later readers in the same frame, with the trace
   naming the consumer. It can't stop the player controller, which runs
   before scripts, without reordering the frame.
3. **GPU swarms**: v1 documents that windowed swarm outcomes aren't
   deterministic (recommended for now). Follow-up options: deliver readbacks
   at a fixed frame latency, or run the CPU simulation while recording.
4. **Recordings in git**: commit one short recording per game for the Lua
   replay test (recommended; a few KB each), and leave `recordings/` out of
   `.gitignore` for games so agents can attach repro files to issues.
