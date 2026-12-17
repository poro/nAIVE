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

Recording and replaying in the window, the `naive_record`, `naive_replay`
and `naive_input_trace` tools, and `naive run --record/--replay` come in
the next pull requests of [replay-plan.md](replay-plan.md).
