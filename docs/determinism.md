# Determinism, recording and replay

nAIVE can record the input of a run and replay it, so a bug that shows up
minutes into a game can be reproduced, the code changed, and the same input
replayed to check the fix. This page says what a replay promises, what it
does not, and how to use it. The design and the measurements behind it are
in [replay-plan.md](replay-plan.md).

## The promise

**The same build, started the same way, given the same input, produces the
same frames, on one machine.** Concretely, a replay reproduces every frame's
entity transforms, physics bodies (pose and velocities), Lua `game` table,
each script's own variables and the events the frame emitted, bit for bit.
That holds headless and in the window, and between them for everything the
simulation does on the CPU.

"Started the same way" means a fresh start of the recording's scene: a new
Lua VM seeded with the recording's `math.random` seed, new physics, events,
particles, tweens, pools, swarms and input, and the recorded viewport size.
Every recording begins with one and every replay begins with one.

"The same input" is more than key presses. A recording stores, for every
frame, the frame's time step and everything the simulation could read of
input: keys and mouse buttons going down and up, mouse motion, scroll, the
cursor position, whether the cursor is captured, whether the player
controller may run, the viewport size, and the editor's `run_lua` and
`emit_event` commands applied before the frame.

## What is not promised

- **Other machines and targets.** Float results can differ between CPUs,
  operating systems (their `sin`, `cos` and friends), native and the
  browser. A recording replays everywhere, but its stored hashes are only
  expected to match on the kind of machine that made it; the replay report
  says when the recording came from another engine version or machine
  (`same_engine: false`).
- **GPU swarms in the window.** Swarm hits and kills come back from the GPU
  a varying number of frames later, so a windowed game with a `gpu_swarm`
  does not repeat exactly. The headless runner simulates swarms on the CPU,
  which does repeat.
- **Editor edits other than `run_lua` and `emit_event`.** A replay stops
  before the frame that follows a `spawn_entity`, `modify_entity`,
  `destroy_entity` or `undo`, and says so.
- **Light userdata and C functions as table keys** still hash by address.
  nAIVE's API gives scripts neither.
- **`tostring` of a table or function** includes its address, which differs
  between runs. Don't use it as an id.
- **Scripts stopped by the wall-clock limit** stop at a time that varies.
  Only scripts that are already failing hit it.
- **Hot reload** during a recording changes the code partway through; the
  replay runs whatever code is on disk.

## How nAIVE gets there

The simulation was already deterministic for a given input and frame-time
sequence: the ten games in `games/` replayed bit for bit before any of this
existed. Rapier is deterministic on one machine without its
`enhanced-determinism` feature (which buys cross-platform results at the
cost of SIMD), and no Rust `HashMap` iteration order reaches the
simulation. What had to change:

- **Lua.** Stock Lua seeds its string hashing, `math.random` and
  `table.sort`'s pivot from the clock and memory addresses, and hashes
  table, function and userdata keys by address. nAIVE's vendored Lua
  (`third_party/lua-src`, patches listed in its README) uses a fixed string
  seed and pivot, and numbers every object in creation order to hash it as
  a key. `pairs()` therefore visits keys in the same order on every run
  that does the same things. Each run seeds `math.random` with a run seed
  (`ScriptRuntime::seed_random`; `math.randomseed()` with no argument draws
  from it too). `naive run` picks a new seed each run, so games still vary;
  a recording stores it; the headless test runner uses 0.
- **Event payloads** reach Lua listeners in key order.
- **Input and time step**, which the window gets from the operating system
  and the clock, are what a recording captures (above).

Rules for engine code, so it stays this way: no wall-clock reads in the
simulation (use the frame's `dt`), no iteration over a `HashMap` or
`HashSet` where the order reaches scripts, physics or entity creation (sort
first, or use a `Vec` or `BTreeMap`), and no randomness except from the run
seed. `crates/naive-sim/tests/replay_games.rs` replays 30 s of every game
in CI and fails on any frame that differs.

## Recording format

A recording (`.nrec`) is JSON Lines: a header, then one line per frame.

```json
{"format":"naive-recording","version":1,"engine":"0.1.28","target":"aarch64-macos","host":"headless","scene":"scenes/main.yaml","seed":0,"viewport":[1280,720],"player_control":true,"files":{"logic/game.lua":"…"}}
{"f":0,"dt":0.016666668,"h":"400a6dc7.8202df01.4bf81feb.4fd0bfc1","snapshot":{…}}
{"f":28,"dt":0.012813384,"down":["ArrowLeft"],"cursor":[935.6,471.4],"h":"1161e68c.ff3bd6ce.06cf4b73.4fd0bfc1"}
```

| Field | Meaning |
|-------|---------|
| `f`, `dt` | Frame index from 0, and its time step in seconds |
| `down`, `up` | Keys and mouse buttons that went down or up, by their bindings names (`Space`, `W`, `Left`) |
| `held` | Everything held, only when `down`/`up` don't imply it (a key released and pressed again within a frame) |
| `mouse`, `scroll` | Motion this frame, when there was any |
| `cursor`, `captured`, `control`, `viewport` | Cursor position, cursor capture, whether the player controller may run, viewport size: each only when it changed |
| `commands` | `run_lua` / `emit_event` applied before the frame, or an `unreplayable` marker |
| `h` | The world after the frame: transforms, bodies, Lua and events, 32 bits each |
| `snapshot` | Every 120 frames, entity positions and the `game` table, so a divergence report can name what differs |

The header's `files` holds a hash of every `.lua` and `.yaml` file in the
project when the recording started, so a replay can list what changed since.

## Using it

### Headless, from the command line

```sh
naive replay recordings/bug.nrec            # one-line summary
naive replay recordings/bug.nrec --json     # the full report
naive replay recordings/bug.nrec --to 812   # stop after frame 812
```

The report:

```json
{
  "recorded_frames": 3600,
  "frames_run": 3600,
  "diverged_at": 812,
  "differences": ["lua", "frame 840: game.lives 2 → 3"],
  "same_engine": true,
  "changed_files": ["logic/player.lua"],
  "final_state": "5be0d303.8202df01.9ac819de.4fd0bfc1"
}
```

`diverged_at` is the first frame whose world differs from the recording;
`differences` names the parts that differ, then what the next snapshot
shows. After a fix, a divergence is the point: it shows where the new code
first behaves differently. Without code changes and on the same machine,
there should be none.

### In Lua tests

```lua
function test_the_jump_bug_is_fixed()
    -- Replay a recording of the bug, then check the outcome.
    local report = replay("recordings/missed_jump.nrec")
    assert(report.frames_run == report.recorded_frames)
    assert(get_game_value("jumps") == 3)
end

function test_record_my_own_run()
    scene.load("scenes/main.yaml")
    record()                        -- restarts the scene fresh and records
    input.inject("jump", "press")
    wait_frames(30)
    stop_recording("recordings/jump.nrec")
    local report = replay()         -- replays what was just recorded
    assert(report.diverged_at == nil)
end
```

`replay(path, {to = n})` stops after frame `n` and leaves the runner there,
so `get_game_value` and `get_position` read that moment. Every game in
`games/` keeps a 10 s example in `recordings/example.nrec`.

### In the engine and over MCP

Record while playing, or while an agent drives the game over the command
socket:

```sh
naive run --record recordings/bug.nrec   # written when the window closes
naive run --replay recordings/bug.nrec   # watch it again, in real time
```

| Tool | Does |
|------|------|
| `naive_record` `{action: "start"}` | Restart the current scene fresh (new run seed) and record from its first frame; ends a replay that is still loaded |
| `naive_record` `{action: "stop", path}` | Write the recording (default `recordings/run-<time>.nrec`) |
| `naive_record` `{action: "status"}` | Whether recording or replaying, the frame, and the running replay's report |
| `naive_replay` `{path, headless: true}` | Replay in a separate `naive replay` process and return its report; the window is untouched |
| `naive_replay` `{path, to_frame, capture_at, include_ui}` | Replay in the window: fast-forward (simulation only; sounds skipped, music held until normal play) to `to_frame`, write `captures/replay_<frame>.png` for each `capture_at` frame, and pause there |

After `naive_replay` pauses at frame N, `naive_query_entity`,
`naive_run_lua` and `naive_capture_frame` look at that exact moment, and
`naive_runtime_control {action: "resume"}` continues the replay in real
time. While a replay runs, the window's own input is ignored and scene and
script edits on disk wait until it ends.

During a recording, `naive_run_lua` and `naive_emit_event` are recorded and
replayed. `naive_inject_input` needs no special handling: what it injects
is input like any other. `naive_spawn_entity`, `naive_modify_entity`,
`naive_destroy_entity`, `naive_undo` and hot reloads of scenes or scripts
are marked in the recording, and a replay stops before them.

A typical loop for a bug that shows up minutes in:

1. `naive_record {action: "start"}`, play (or drive the game) until the
   bug happens, `naive_record {action: "stop", path: "recordings/bug.nrec"}`.
2. `naive_replay {path: "recordings/bug.nrec", to_frame: N, capture_at: [N]}`
   to look at the moment it goes wrong.
3. Change the code, then `naive_replay {path: "recordings/bug.nrec",
   headless: true}`: `diverged_at` shows where the new code first behaves
   differently, and a Lua test with `replay()` keeps the fix checked.

## The input trace: "I pressed jump and nothing happened"

Every frame, the input state notes which keys and mouse buttons went down
or up, which actions the bindings turned them into, which keys went down
bound to no action, every read of an action (who asked, which query, what
they got, and for the engine what it did with it), and whether the player
controller could run. The engine keeps the last 10 s; a replay can keep any
range.

```sh
naive replay recordings/bug.nrec --trace 800:830     # sentences per frame
naive replay recordings/bug.nrec --trace 812 --json  # the full frames
```

| Tool | Does |
|------|------|
| `naive_input_trace` `{action: "jump"}` | The running engine's last second, only what concerns `jump` |
| `naive_input_trace` `{from, to}` | Those frames, while the engine still keeps them |
| `naive_input_trace` `{path, frame, action}` | Replay the recording headless and trace that frame (the recording's frame numbers) |

In Lua tests, `input_trace(from, to, action)` returns the same frames.

A frame reads like this:

```json
{"frame": 812,
 "changes": [{"key": "Space", "down": true}],
 "actions": [{"action": "jump", "from": "Space", "state": "just_pressed"}],
 "reads": [
   {"by": "engine.player_controller", "action": "jump", "query": "just_pressed", "result": true,
    "outcome": "ignored: not on the ground"},
   {"by": "script logic/menu.lua (pause_menu)", "action": "jump", "query": "just_pressed", "result": true}],
 "cursor_captured": true, "player_controller": "ran",
 "summary": ["Space went down: jump",
             "jump read by engine.player_controller (just_pressed true, ignored: not on the ground), script logic/menu.lua (pause_menu) (just_pressed true)"]}
```

and the summary names each way a press can come to nothing:

| Summary line | Meaning |
|--------------|---------|
| `K went down: bound to no action` | The key isn't in `input/bindings.yaml` for any action |
| `fire: nothing read "fire" this frame` | The action fired but no script or engine part asked about it |
| `player controller off: cursor not captured` / `off: not allowed here` | The engine's controller did not run: the window hasn't captured the cursor yet, or the editor's free camera has the keys |
| `jump read by engine.player_controller (just_pressed true, ignored: not on the ground)` | It ran and ignored the jump |
| `jump read by script logic/menu.lua (pause_menu) (just_pressed true)` | A script got the press; what it did with it is up to the script |

nAIVE's `ui` only draws, so no part of the engine takes an input away from
another: every reader of a frame sees the same input. The trace therefore
lists everyone who read an action rather than one consumer; a menu that
"eats" a key is a script that reads it, and shows up here as one.
