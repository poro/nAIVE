# nAIVE roadmap: work for a thousand agents

*Written 2026-12-22, at 0.1.28 (released) plus record/replay and the input
trace on master (#123–#125, not yet released).*

This is the next stretch of nAIVE, cut into work that many AI agents can do
at the same time. It lists about 970 tasks in families. Every task is one
agent, one branch, one pull request, files no other task touches, and a check
a machine can run to say it is done.

A thousand agents are not limited by the agents. They are limited by:

1. **Collisions.** Two agents editing the same file conflict, and someone has
   to merge by hand.
2. **Verification.** Work that only the maintainer can judge waits for the
   maintainer. A task without a machine-checkable "done" is not agent work.
3. **Throughput.** Each pull request runs 10–18 minutes of CI today, most of
   it on macOS runners, and master takes one merge at a time.
4. **Cost.** See [What it costs](#what-it-costs).

Phase 0 deals with those before the bulk starts. Phase 2 is the bulk.

## Where nAIVE stands

- 63,600 lines of Rust in seven crates; 390 Rust tests.
- About 120 Lua functions: 92 in the game API across 12 modules plus `swarm`,
  and 27 test helpers. 17 scene definition types (`*Def` in
  `crates/naive-core/src/scene.rs`). 24 MCP tools.
- 19 demos and 10 games. Every game replays bit for bit in CI and plays in
  the browser at [naive.dev/play](https://naive.dev/play).
- Platforms: macOS is primary. Linux builds and runs in CI with software
  Vulkan but is not supported for development. The web player runs on
  WebGPU. No Windows.
- New on master since 0.1.28: deterministic record and replay
  (`naive replay`, `naive_record`, `naive_replay`) and the input trace
  (`naive_input_trace`). See [determinism.md](determinism.md).
- Competition: Talos Engine (launched 2026-12-15, closed source, Windows and
  Linux) pitches the same idea. Its site lists a built-in critic and
  playtester, cross-machine replay checks and rollback multiplayer. nAIVE's
  edge is that it is open source, runs on the Mac and in the browser today,
  keeps projects as plain text and publishes its measurements. This roadmap
  closes the gaps in the agent loop (types, preflight checks, a playtester,
  cross-machine replay) and leans into that edge. It does not chase high-end
  rendering or massive multiplayer.

## Rules for every task

1. One agent, one task, one worktree under `.claude/worktrees/<branch>`, one
   pull request. Name the branch `<family>/<slug>`, for example
   `a3/entity-spawn`.
2. Touch only the paths your family owns (each table's "Owns" column). If you
   need a change anywhere else, stop and file an issue labelled
   `needs-integrator` instead of making it.
3. Never edit a [hot file](#hot-files). Integrator tasks change those, in
   batches.
4. Done means the family's check passes in CI, and the pull request says how
   it was verified and what was not (see `CLAUDE.md`). A change of more than
   about 500 lines of code gets `/code-review`, with its findings answered in
   the pull request.
5. When the engine stops you, file an issue labelled `engine-gap` with a
   minimal repro: a scene and script, ideally with a `.nrec` recording. Don't
   work around it in engine code from a content task.
6. Keep the simulation deterministic: no wall clock, no `HashMap` order
   reaching the simulation, randomness only from the run seed (`CLAUDE.md`).
7. Original work only. Games, art and briefs are new designs, not recreations
   of existing games.

## Hot files

Only integrator tasks edit these:

`Cargo.toml` (workspace), `Cargo.lock`, `crates/naive-core/src/command.rs`,
`crates/naive-core/src/scene.rs`, `crates/naive-sim/src/scripting.rs`
(registration), `crates/naive-client/src/demos.rs`,
`crates/naive-sim/tests/replay_games.rs` (its `GAMES` list),
`games/README.md`, `README.md`, `CLAUDE.md`, `site/index.html` and
`.github/workflows/*`.

Some lists are already discovered rather than edited: `naive test` runs every
file in a project's `tests/` directory, and `scripts/web-smoke.sh` and
`scripts/build-play-site.sh` pick up every `games/*/`. Phase 0 does the same
for the rest, so most families add files instead of editing lists.

## Phase 0: the harness

Do this with one to three agents before going past about twenty.

| ID | Task | Done when |
|----|------|-----------|
| P0.1 | Task board. `scripts/roadmap/gen-tasks.py` reads `docs/roadmap/tasks.yaml` (family, id, title, owned paths, check, size) and creates or updates GitHub issues labelled `roadmap` and `family:<id>`. An agent claims a task by assigning the issue and pushing its branch; a claim with no push for 24 hours lapses. | A dry run prints the issues; running it twice changes nothing the second time. |
| P0.2 | Agent brief. `docs/agents/brief.md`, the one page every agent reads first (these rules, how to build, how to run its family's check), and `.github/pull_request_template.md`. | A fresh agent given only the brief and an issue opens a correct pull request for an A3 task. |
| P0.3 | Path guard. A CI job fails a pull request from a `<family>/` branch that touches paths outside the family's entry in `docs/roadmap/ownership.yaml`. | Fixture pull requests inside and outside ownership pass and fail. |
| P0.4 | Discovery seams. `replay_games.rs` finds `games/*/recordings/example.nrec` instead of its `GAMES` list; `games/README.md` is generated from each game's own README; demos are listed from a directory instead of `demos.rs`; API docs and type files are found by glob. | Adding a game, demo, doc page or type file changes no existing file. |
| P0.5 | CI throughput. A merge queue on master; path filters so docs-only and game-only pull requests skip the full Rust matrix but still run what they need (`naive test`, the game's replay, its browser check); shared build caches. | A docs-only pull request finishes CI in under 3 minutes; a game-only one in under 8. |
| P0.6 | Prebuilt engine for agents. Every master commit publishes `naive`, `naive-player` and the web player as CI artifacts, and a script installs them, so content tasks never build Rust. | `scripts/agents/get-engine.sh` installs the latest master build in under a minute. |
| P0.7 | Scoreboard. `scripts/roadmap/status.py`: tasks open, claimed, merged and failed; merges per hour; CI minutes; agent cost per merged pull request. | It reports the real numbers for the current week. |
| P0.8 | Cost and time limits. The agent runner gives each task a spend cap and a wall-clock limit, and records both in the pull request. | A task that hits a limit stops and leaves its log. |
| P0.9 | Weekly releases. A scheduled job opens the version-bump pull request each week when master is green, so agent work reaches users. Needs the `HOMEBREW_TAP_DEPLOY_KEY` secret so the tap updates itself. | One weekly release goes out with no hand steps but the merge. |
| P0.10 | Dependency audit green again (the `serde_json` advisories behind the failing `rustsec` job). | `rustsec` passes on master. |
| P0.11 | Review at volume. `/code-review` runs on every roadmap pull request; engine-code families (A6 core, A7 core, B, D, F2, G, H, I3) also get a review from a second model. | Review findings appear on the pull request before merge. |
| P0.12 | Integrator. One agent owns the hot files and lands registrations from `needs-integrator` issues in batches, a few times a day. | `needs-integrator` issues close within a day. |

## Phase 1: ship what is built

Five tasks, mostly one after another, this week.

| ID | Task | Done when |
|----|------|-----------|
| P1.1 | Release 0.1.29 with record/replay and the input trace. | Released; the Homebrew tap and naive.dev/play run 0.1.29. |
| P1.2 | Bring the README and naive.dev up to date: replay and the input trace; the browser build (the README still calls it a clear-canvas demo); one consistent statement about Linux; the full MCP tool list. | No claim in either contradicts master. |
| P1.3 | Run Talos Engine's public "locked door" test (talosengine.ai/fieldwork/door-test.txt) on nAIVE with headless Claude Code and publish `docs/comparisons/door-test.md` with the method and raw results. | 3–5 runs scored on its four checks, sample size stated. |
| P1.4 | Cross-machine replay: replay the committed recordings on Linux in CI and compare with the hashes recorded on macOS; fix what differs if it is cheap, or document it. | A CI job proves it, or `determinism.md` explains what differs and why. |
| P1.5 | Triage the ten game dev logs (#82–#102): see family B0. | |

## Phase 2: the bulk

| Track | Families | Tasks | Needs from Phase 0 |
|-------|----------|-------|--------------------|
| [A. The agent loop](#a-the-agent-loop) | A1–A8 | 392 | P0.1–P0.4 |
| [B. Engine gaps the games found](#b-engine-gaps-the-games-found) | B0–B1 | 35 | P0.11 |
| [C. Games and templates](#c-games-and-templates) | C0–C3 | 244 (elastic) | P0.4, P0.6 |
| [D. Determinism and replay](#d-determinism-and-replay) | D1–D5 | 17 | P1.4 |
| [E. Web](#e-web) | E1–E4 | 30 | P0.5 |
| [F. Platforms](#f-platforms) | F1–F3 | 22 | decisions |
| [G. Engine features games need](#g-engine-features-games-need) | G1–G6 | 78 | P0.11 |
| [H. Small deterministic multiplayer](#h-small-deterministic-multiplayer) | H1–H2 | 10 | a decision |
| [I. Hardening](#i-hardening) | I1–I6 | 73 | P0.5 |
| [J. Evidence and teaching](#j-evidence-and-teaching) | J1–J3 | 55 | P0.6 |
| **Total** | | **about 956, plus Phases 0–1** | |

Games (C1) are elastic: add briefs and any number of extra agents have work.

### A. The agent loop

What an agent needs to get things right the first time: types, precise
errors, a preflight check, a playtester, and a benchmark that measures it.

| ID | One task per | Tasks | Owns | Done when |
|----|--------------|-------|------|-----------|
| A1 | Lua API module, for type definitions (12 modules, `swarm`, test helpers) | 14 | `types/naive/<module>.d.lua` | The Lua language server finds no undefined names or wrong-type calls in `games/` and `project/`. `naive init` shipping them is an integrator task. |
| A2 | Lua function, for its reference page | ~119 | `docs/api/<module>/<function>.md` | Signature, arguments, every error, determinism notes and an example that its A3 test runs. |
| A3 | Lua function, for conformance tests | ~119 | `project/tests/api/<module>_<function>.lua` | `naive test` passes; covers the normal case, each error and edge values; a replay of the test is identical. |
| A4 | Lua API module, for actionable errors | 12 | `crates/naive-sim/src/scripting/<module>.rs` | Every error names the argument, what was expected and what was given, and A3 tests assert the messages. Claims the module file: B and G tasks on the same module wait for it. |
| A5 | MCP tool, for docs and tests | 24 | `docs/mcp/<tool>.md`, `crates/naive-client/tests/mcp_<tool>.rs` | Each tool is tested through the command socket, including its error responses. |
| A6 | `naive check` rule (preflight, Talos's "critic"): one core task, then one rule each | 1 + 40 | Core: `crates/naive-sim/src/check/`. Rule: `check/rules/<rule>.rs` and `tests/check/<rule>/` | Each rule has a failing and a passing fixture and no false positives on any game or demo. Rules include: unknown component fields, missing assets, scripts reading actions not in `input/bindings.yaml`, keys bound twice, splats with no splat pass (#92), `scene.load` targets that don't exist, tags a script looks up that no scene has, test files with no tests. |
| A7 | Playtester `naive playtest`: three core tasks (goal format; a bot that drives toward goals through recorded input; a report of dead controls, soft locks and script errors), then goals for each game | 3 + 10 | Core: `crates/naive-sim/src/playtest/`. Goals: `games/<game>/playtest.yaml` | Finds a planted soft lock in a fixture; reaches every game's goals; every run is a replayable recording. |
| A8 | Agent benchmark prompt (one genre or mechanic each) | 50 | `bench/prompts/<id>/` | Holds the prompt and an acceptance test written by a different agent from the one that solves it. The test fails on the empty starter project and passes on a reference solution. The scoreboard (P0.7) reports runs. |

### B. Engine gaps the games found

The ten games each filed a dev log with a "Missing Features" list. Some items
are fixed on master; the rest are real gaps.

| ID | One task per | Tasks | Owns | Done when |
|----|--------------|-------|------|-----------|
| B0 | Game dev log (#82, #86, #88, #90, #92, #94, #96, #99, #100, #102) | 10 | The issue only | Every "Missing Features" item is closed with the pull request that fixed it, or filed as an `engine-gap` issue with a repro. |
| B1 | Engine gap | 25 | The module or modules the gap needs, declared in its issue | A Lua test shows the gap closed; the game that reported it, if it used a workaround, is simplified to use the fix. |

Known B1 items, from the dev logs and the [prompt-only comparison](comparisons/prompt-only-vs-naive.md):

- Lua control of the sun, ambient light and sky at runtime (#86; the comparison's one loss master has not fixed).
- The camera's forward vector, or the player's yaw and pitch, readable from Lua (#86).
- A capsule mesh, and procedural meshes with parameters, such as a thin torus (#86, The Clockmaker's Rooms).
- Normals for `mesh.create`, given or computed (#99).
- Trimesh colliders from runtime meshes (#99).
- Transforms queued against a spawn apply in the same frame (#99).
- `spawn_ex` accepts collider `mass` and `ccd` (#82).
- `play_sfx` pitch and pan (#94); the music position and sounds scheduled on game time (#96); a setting to stop the engine writing default sounds (#94).
- UI images and rounded rectangles (#96).
- `input.inject` resolves actions through `input/bindings.yaml` (#92).
- A splat pass in the `naive init` template, or a warning when splats cannot draw (#92).
- Swarm damage volumes that deal damage per second (#90).
- To confirm in B0: spawning and projectiles in the headless runner, and `get_game_value` for strings and tables (#82, #88, #90).

### C. Games and templates

Games are how nAIVE finds its gaps: ten games found every item in track B. A
game touches only its own folder, so this is the family that scales to any
number of agents.

| ID | One task per | Tasks | Owns | Done when |
|----|--------------|-------|------|-----------|
| C0 | Batch of 20 game briefs, from a genre-by-mechanic grid | 10 | `games/briefs/<batch>.md` | Each brief is an original design and names the engine features it exercises; no two briefs in the batch overlap. |
| C1 | Game | 200 (elastic) | `games/<slug>/` only | `naive test` passes; `recordings/example.nrec` replays identically in CI; it plays in the browser check; its dev log issue lists what was missing. |
| C2 | Demo: a Lua test and a recording | 19 | That demo's files under `project/` | The test passes and the recording replays identically. |
| C3 | Starter template for `naive init --template <genre>` | 15 | `templates/<genre>/` | The new project's tests pass and it plays in the browser. Wiring `--template` once is an integrator task. |

### D. Determinism and replay

nAIVE's answer to "same inputs, same result" should be the most checkable one
around.

| ID | Task | Tasks | Done when |
|----|------|-------|-----------|
| D1 | One fix per cross-machine difference P1.4 finds | ~5 | The CI job from P1.4 covers it. |
| D2 | Lints: Clippy's `disallowed-types` for `HashMap`/`HashSet` and `disallowed-methods` for wall-clock reads in simulation code | 2 | CI fails on a planted violation. |
| D3 | Record and replay in the web player; share a replay as a link on naive.dev/play | 5 | A recording made natively replays in the browser (same hashes where P1.4 says they should match). |
| D4 | Seek and rewind: snapshots every N frames, so a replay jumps to frame N without running from 0 | 3 | Seeking to any frame gives the same hash as playing to it. |
| D5 | GPU swarm results deterministic in the window (research first, fix if cheap) | 2 | Either a windowed swarm game replays identically, or `determinism.md` says why not. |

### E. Web

The platform nAIVE already ships and its competitors only preview.

| ID | Task | Tasks | Done when |
|----|------|-------|-----------|
| E1 | The web playground's next versions from [web-playground-plan.md](web-playground-plan.md): v2 demo browser, v3 live YAML editor, v4 MCP bridge | 10 | Each version's own checklist in that plan. |
| E2 | One browser parity gap each: external glTF buffers and images (listed as not done in the plan), audio, and whatever the browser check finds | 10 | The browser check passes the scene that shows the gap. |
| E3 | One size reduction each, measured against `WEB_WASM_GZIP_BUDGET` | 5 | The gzipped engine gets smaller and every game still plays. |
| E4 | `naive publish`: upload a web export and get a shareable naive.dev/play link | 5 | Needs a hosting decision first. |

### F. Platforms

| ID | Task | Tasks | Done when |
|----|------|-------|-----------|
| F1 | Linux as a supported development platform: `naive run`, `edit` and `test` checked on Linux in CI, a Linux release artifact, Homebrew on Linux | 5 | CI runs them on Linux; the README says Linux is supported. |
| F2 | Windows: the build, a CI job, the command socket on Windows, path handling, an installer | 15 | Needs a decision. Every game passes its tests on a Windows runner. |
| F3 | Phones: research what wgpu, Lua and the player need on iOS and Android | 2 | A written plan with a working spike. |

### G. Engine features games need

Only features a game, demo or benchmark asks for. Each task adds a demo or
test that shows it.

| ID | Task | Tasks | Owns | Done when |
|----|------|-------|------|-----------|
| G1 | Finish Tier 3: texturing, procedural meshes, picking | 5 | Renderer and mesh modules, per issue | Captures compared with master, as `CLAUDE.md` asks. |
| G2 | Tier 5 animation: skeletal animation from glTF skins, blending, animation events, vertex animation textures | 15 | `naive-core/src/animation.rs` and its users, per issue | A rigged character animates in a demo; replays are identical. |
| G3 | One material or effect per task in a shader library, each with a demo scene and a reference capture | 30 | `library/materials/<name>/` | Its capture matches the reference; it plays in the browser check. |
| G4 | Physics in Lua: joints, shape casts, collision layers and filters, sleeping | 10 | `scripting/physics.rs` after A4, per issue | A3-style tests for each new function. |
| G5 | Audio: buses, positional sound, music position (with B1's audio items) | 8 | `scripting/audio.rs` after A4, per issue | Tests for each new function. |
| G6 | UI: images, rounded rectangles, text styles, layout, focus and gamepad navigation | 10 | `scripting/ui.rs` after A4, per issue | A demo and captures with `include_ui`. |

### H. Small deterministic multiplayer

Needs a decision first. Deterministic replay already gives nAIVE the wire
format for lockstep: the inputs.

| ID | Task | Tasks | Done when |
|----|------|-------|-----------|
| H1 | Design: lockstep or rollback for 2–8 players, browser first, recordings as the wire format, desync detection from replay hashes | 1 | An approved plan in `docs/`. |
| H2 | The plan's pieces: a relay in `naive-server`, input delay or rollback, desync reports, rooms by code, tests with two headless clients | 9 | Two headless clients finish a game with matching hashes. |

### I. Hardening

| ID | One task per | Tasks | Owns | Done when |
|----|--------------|-------|------|-----------|
| I1 | Input surface, for fuzzing: scene YAML, `.nrec`, glTF, PLY, materials, render-pipeline YAML, `bindings.yaml`, command-socket JSON, Lua sandbox limits, `naive.yaml`, textures, splat files | 12 | `fuzz/fuzz_targets/<name>.rs` | Runs nightly with no crash; every crash it found is a regression test. |
| I2 | Simulation module, for property tests (physics wrapper, entity construction, scene snapshot round trip, recording encode and decode, input trace, CPU swarm, pathfinding, project paths) | 15 | `crates/naive-sim/tests/prop_<module>.rs` | The properties hold for a fixed seed set in CI. |
| I3 | Module that can panic on outside input (`unwrap`, `expect`, indexing) | 30 | That module | Bad input returns an error instead of a panic, with a test for each. |
| I4 | System, for a performance benchmark tracked in CI | 10 | `benches/<system>.rs` | A slowdown over a set threshold fails a nightly job. |
| I5 | Dependency audit (P0.10) | 1 | `Cargo.lock` (integrator) | `rustsec` is green. |
| I6 | Public claim kept honest: README, `CLAUDE.md` and site numbers generated or checked from the code | 5 | The check scripts | CI fails when a published number drifts from the code. |

### J. Evidence and teaching

| ID | Task | Tasks | Owns | Done when |
|----|------|-------|------|-----------|
| J1 | Studies: prompt-only vs nAIVE for games 3–10, one per game; Talos Engine's own tests once it has a Mac build; a Godot comparison | 10 | `docs/comparisons/` | Method, raw data and losses published, as in [prompt-only-vs-naive.md](comparisons/prompt-only-vs-naive.md). |
| J2 | Tutorial per mechanic, each a tested mini project and a page | 30 | `docs/tutorials/<slug>/` | Its project's tests pass and it plays in the browser. |
| J3 | naive.dev page per feature | 15 | `site/<feature>/` | Linked from the home page by the integrator. |

## Waves

Grow only when the numbers from the scoreboard (P0.7) hold.

| Wave | Agents | Work | Go to the next wave when |
|------|--------|------|--------------------------|
| 0 | 1–3 | Phases 0 and 1 | The harness is live, CI is green and the merge queue is on. |
| 1 | ~20 | A1, A2 and A3 for two modules, B0, C0, ten C1 games | At least 90% of pull requests merge without the maintainer; the path guard catches every violation. |
| 2 | ~100 | The rest of A2 and A3, A5, A6 rules, fifty C1 games, I1, I2 | CI waits stay under 30 minutes and cost per merged pull request stays in budget. |
| 3 | up to ~1,000 | Everything else; C1 takes any spare agents | The wave 2 numbers hold at ten times the load. |

Families that change shared engine code (A6 core, A7 core, B, D, F2, G, H, I3)
stay at a few agents at a time in every wave: they touch the same modules and
need review.

## What it costs

Rough, from one measured point: the [agent benchmark](agent-benchmark.md)
built a small tested game in 3 minutes for $1.26 at API prices.

- **Agents.** Content tasks (C1, A2, A3, J2) likely cost $1–5 each and
  engine tasks $5–30. About 970 tasks with retries come to roughly
  $5,000–15,000 at API prices. Measure in wave 1 and set the budget for each
  wave from that.
- **CI.** About 1,000 pull requests at two CI runs each and 10–18 minutes a
  run is 20,000–36,000 runner-minutes. nAIVE is public, so the minutes are
  free, but GitHub limits how many jobs (especially macOS jobs) run at once:
  at volume the queue, not the bill, is the limit. P0.5 and P0.6 shrink it.
- **The maintainer's time.** Only the decisions below, plus reviewing the
  engine-code families.

## Needs the maintainer

Not agent work:

- Approve this roadmap and the wave gates.
- Decide on Windows (F2), multiplayer (H) and hosting for `naive publish` (E4).
- Add the `HOMEBREW_TAP_DEPLOY_KEY` secret (P0.9) and, if wanted, a
  self-hosted macOS runner (P0.5).
- Set a budget for each wave.

## Not on this roadmap

High-end rendering (global illumination, ray tracing, virtualized geometry),
massive multiplayer, digital twins and a human-first editor. Others are
building those. nAIVE's lane is the open, plain-text, Mac-and-browser engine
that agents can read, test and replay.
